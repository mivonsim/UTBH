//! Generator laporan gabungan markdown (.utbh-report.md) dari riwayat eksekusi di results/.

use std::path::Path;
use utbh_core::{RunResult, Status, SCHEMA_VERSION};

/// Render `.utbh-report` (markdown) dari semua run di results/.
pub fn render_report(results_dir: &Path) -> Result<String, String> {
    let mut runs = Vec::new();
    let mut skipped = 0usize;
    let entries = match std::fs::read_dir(results_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "tidak ada hasil di {} (jalankan utbh test/run dulu)",
                results_dir.display()
            ));
        }
        Err(e) => return Err(format!("{}: {}", results_dir.display(), e)),
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json")
            && p.to_string_lossy().ends_with(".utbh-result.json")
        {
            match RunResult::load(&p) {
                Ok(r) => runs.push(r),
                Err(e) => {
                    skipped += 1;
                    eprintln!("skip {}: {}", p.display(), e);
                }
            }
        }
    }
    if runs.is_empty() && skipped == 0 {
        return Err(format!("tidak ada hasil di {}", results_dir.display()));
    }
    runs.sort_by_key(|r| r.unix_time);

    let mut out = String::from("# UTBH Report\n\n");
    out.push_str(&format!("Schema version: {}\n\n", SCHEMA_VERSION));
    if skipped > 0 {
        out.push_str(&format!(
            "PERINGATAN: {} file hasil rusak dilewati.\n\n",
            skipped
        ));
    }

    for r in &runs {
        out.push_str(&format!(
            "## {} — {} `{}` ({})\n\n",
            r.kind, r.suite, r.run_id, r.unix_time
        ));
        out.push_str(&format!(
            "Hardware: {} {} / {} cores / {} GiB\n\n",
            r.hardware.cpu.architecture,
            r.hardware.cpu.model,
            r.hardware.cpu.cores,
            r.hardware.memory.capacity_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
        ));
        if let Some(f) = &r.fuzz {
            out.push_str(&format!(
                "Fuzz: seed={} iterations={} PASS={} FAIL={}\n\n",
                f.base_seed, f.iterations, f.passed, f.failed
            ));
        }

        out.push_str("| Test | Category | Result | Latency | Throughput | Bandwidth | GFLOPS |\n");
        out.push_str("|---|---|---|---|---|---|---|\n");
        for o in &r.outcomes {
            let res = match o.status {
                Status::Pass => "PASS",
                Status::Fail => "FAIL",
            };
            let get = |name: &str| {
                o.metric(name)
                    .map(|m| format!("{:.3} {}", m.value, m.unit))
                    .unwrap_or_else(|| "-".into())
            };
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} |\n",
                o.name,
                o.category,
                res,
                get("latency"),
                get("throughput"),
                get("bandwidth"),
                get("gflops"),
            ));

            // Metrik di luar kolom utama (cycles, latency_min, stress_*) tetap
            // terlihat, bukan hilang dari laporan.
            let extras: Vec<String> = o
                .metrics
                .iter()
                .filter(|m| {
                    !matches!(
                        m.name.as_str(),
                        "latency" | "throughput" | "bandwidth" | "gflops"
                    )
                })
                .map(|m| format!("{}={:.3} {}", m.name, m.value, m.unit))
                .collect();
            if !extras.is_empty() {
                out.push_str(&format!(
                    "| ↳ {} | | | {} | | | |\n",
                    o.name,
                    extras.join(", ")
                ));
            }
        }
        out.push('\n');
    }

    out.push_str(
        "> Testing menjawab \"benar?\", benchmark menjawab \"seberapa cepat?\". \
         Skor tunggal tidak pernah menjadi satu-satunya hasil.\n",
    );

    // Tulis file juga.
    std::fs::create_dir_all(results_dir)
        .map_err(|e| format!("{}: {}", results_dir.display(), e))?;
    let path = results_dir.join(".utbh-report.md");
    utbh_core::write_atomic(&path, out.as_bytes())
        .map_err(|e| format!("{}: {}", path.display(), e))?;
    eprintln!("report → {}", path.display());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use utbh_core::{HardwareReport, Metric, TestOutcome};

    #[test]
    fn missing_results_dir_is_reported_clearly() {
        let dir = std::env::temp_dir().join(format!("utbh-report-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let err = render_report(&dir).unwrap_err();
        assert!(err.contains("tidak ada hasil"), "err = {}", err);
    }

    #[test]
    fn report_keeps_non_headline_metrics() {
        let dir = std::env::temp_dir().join(format!("utbh-report-metrics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let outcome = TestOutcome {
            name: "stress_x".into(),
            category: "cpu".into(),
            status: Status::Pass,
            duration_ns: 0,
            validation: None,
            metrics: vec![
                Metric {
                    name: "latency".into(),
                    value: 10.0,
                    unit: "ns".into(),
                },
                Metric {
                    name: "stress_degradation_ratio".into(),
                    value: 1.5,
                    unit: "x".into(),
                },
            ],
            error: None,
        };
        let run = RunResult::new(
            "r",
            "stress",
            "cpu",
            HardwareReport::default(),
            vec![outcome],
            None,
        );
        run.save(&dir).unwrap();

        let text = render_report(&dir).unwrap();
        assert!(
            text.contains("stress_degradation_ratio=1.500 x"),
            "metrik stress harus tampil:\n{}",
            text
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
