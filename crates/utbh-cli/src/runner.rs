//! Orkestrasi eksekusi subcommand CLI: discover, test, benchmark, run, fuzz, report, trace.

use std::path::Path;
use std::process::ExitCode;
use utbh_api::{HardwareApi, MivonHardwareApi};
use utbh_core::{RunResult, Status, TestDef, TestOutcome};
use utbh_discovery::{discover, format_report};

use crate::args::{Cli, Command};
use crate::logging::{log_run_end, log_run_start};
use crate::printer::{fail, fail_io, finish, print_test_results, ExitKind};
use crate::report::render_report;

pub fn execute_cli(cli: Cli) -> ExitCode {
    let api = MivonHardwareApi::new();

    // Profil: preset suite + iterasi. Flag eksplisit selalu menang.
    let profile = match &cli.profile {
        Some(path) => match crate::profile::Profile::load(path) {
            Ok(p) => {
                if let Err(e) = p.validate() {
                    return fail(&e);
                }
                println!("profil: {} — {}", p.name, p.description);
                Some(p)
            }
            Err(e) => return fail(&e),
        },
        None => None,
    };
    let prof = profile.as_ref();
    let suites_of = |flag: &Option<String>| -> Vec<String> {
        crate::profile::Profile::resolve_suite_opt(prof, flag.as_deref())
    };

    match cli.command {
        Command::Discover => {
            let d = discover(&api);
            print!("{}", format_report(&d));
            ExitCode::SUCCESS
        }
        Command::List => match crate::list::render(&cli.suites) {
            Ok(listing) => {
                print!("{}", listing.text);
                if listing.had_errors {
                    ExitCode::FAILURE
                } else {
                    ExitCode::SUCCESS
                }
            }
            Err(e) => fail(&e),
        },
        Command::Test { suite } => {
            let suites = suites_of(&suite);
            let label = suite_label(&suites);
            let run_id = utbh_core::new_run_id();
            log_run_start(&run_id, "test", &label);
            match load_multi(&cli.suites, &suites) {
                Ok(defs) => {
                    let outcomes = utbh_test::run_all(&defs);
                    print_test_results(&outcomes);
                    if let Err(e) = save_traces(&defs, &outcomes, &api, &cli.results, &run_id) {
                        return fail_io(&e);
                    }
                    if let Err(e) =
                        save_run(&cli.results, &run_id, "test", &label, &api, &outcomes, None)
                    {
                        return fail_io(&e);
                    }
                    log_run_end(
                        &run_id,
                        "test",
                        outcomes.iter().filter(|o| o.status == Status::Pass).count(),
                        outcomes.iter().filter(|o| o.status == Status::Fail).count(),
                    );
                    finish(&outcomes)
                }
                Err(e) => fail(&e),
            }
        }
        Command::Benchmark {
            suite,
            iterations,
            warmup,
        } => {
            let suites = suites_of(&suite);
            let label = suite_label(&suites);
            let iterations = iterations.or_else(|| prof.and_then(|p| p.iterations));
            if matches!(iterations, Some(0)) {
                return fail("--iterations harus > 0");
            }
            let warmup = crate::profile::Profile::resolve(warmup, prof.and_then(|p| p.warmup), 3);
            let run_id = utbh_core::new_run_id();
            log_run_start(&run_id, "benchmark", &label);
            match load_multi(&cli.suites, &suites) {
                Ok(defs) => {
                    let cfg = utbh_benchmark::BenchConfig { warmup, iterations };
                    // Benchmark selalu bersama correctness — jangan ukur yang salah.
                    let mut outcomes = Vec::new();
                    for def in &defs {
                        let mut o = utbh_test::run(def);
                        if matches!(o.status, Status::Pass) {
                            o.metrics = utbh_benchmark::run(def, &api, &cfg);
                        } else {
                            // Benchmark dilewati karena test FAIL — catat alasan agar
                            // operator tidak bingung kenapa metrik hilang.
                            o.error = Some(format!(
                                "benchmark dilewati: test gagal ({})",
                                o.error.as_deref().unwrap_or("tidak diketahui")
                            ));
                        }
                        outcomes.push(o);
                    }
                    print_test_results(&outcomes);
                    if let Err(e) = save_traces(&defs, &outcomes, &api, &cli.results, &run_id) {
                        return fail_io(&e);
                    }
                    if let Err(e) = save_run(
                        &cli.results,
                        &run_id,
                        "benchmark",
                        &label,
                        &api,
                        &outcomes,
                        None,
                    ) {
                        return fail_io(&e);
                    }
                    log_run_end(
                        &run_id,
                        "benchmark",
                        outcomes.iter().filter(|o| o.status == Status::Pass).count(),
                        outcomes.iter().filter(|o| o.status == Status::Fail).count(),
                    );
                    finish(&outcomes)
                }
                Err(e) => fail(&e),
            }
        }
        Command::Run {
            suite,
            iterations,
            warmup,
        } => {
            let suites = suites_of(&suite);
            let label = suite_label(&suites);
            let iterations = iterations.or_else(|| prof.and_then(|p| p.iterations));
            if matches!(iterations, Some(0)) {
                return fail("--iterations harus > 0");
            }
            let warmup = crate::profile::Profile::resolve(warmup, prof.and_then(|p| p.warmup), 3);
            let run_id = utbh_core::new_run_id();
            log_run_start(&run_id, "run", &label);
            match load_multi(&cli.suites, &suites) {
                Ok(defs) => {
                    let cfg = utbh_benchmark::BenchConfig { warmup, iterations };
                    let mut outcomes = Vec::new();
                    for def in &defs {
                        let mut o = utbh_test::run(def);
                        if matches!(o.status, Status::Pass) {
                            o.metrics = utbh_benchmark::run(def, &api, &cfg);
                        } else {
                            o.error = Some(format!(
                                "benchmark dilewati: test gagal ({})",
                                o.error.as_deref().unwrap_or("tidak diketahui")
                            ));
                        }
                        outcomes.push(o);
                    }
                    print_test_results(&outcomes);
                    if let Err(e) = save_traces(&defs, &outcomes, &api, &cli.results, &run_id) {
                        return fail_io(&e);
                    }
                    if let Err(e) =
                        save_run(&cli.results, &run_id, "run", &label, &api, &outcomes, None)
                    {
                        return fail_io(&e);
                    }
                    log_run_end(
                        &run_id,
                        "run",
                        outcomes.iter().filter(|o| o.status == Status::Pass).count(),
                        outcomes.iter().filter(|o| o.status == Status::Fail).count(),
                    );
                    finish(&outcomes)
                }
                Err(e) => fail(&e),
            }
        }
        Command::Fuzz {
            suite,
            seed,
            iterations,
        } => {
            let suites = suites_of(&suite);
            let iterations = crate::profile::Profile::resolve(
                iterations,
                prof.and_then(|p| p.fuzz_iterations),
                64,
            );
            let cfg = utbh_fuzz::FuzzConfig { seed, iterations };
            if let Err(e) = cfg.validate() {
                return fail(&e);
            }

            let run_id = utbh_core::new_run_id();

            println!(
                "UTBH Fuzz — suites={} seed={} iterations={}",
                suites.join("+"),
                seed,
                iterations
            );
            // Scope fuzz per suite — jalankan tiap suite, gabung hasil.
            let mut passed = 0usize;
            let mut failed = 0usize;
            let mut minimized = 0usize;
            let mut cancelled = false;
            let mut all_cases = Vec::new();
            for (i, s) in suites.iter().enumerate() {
                // Seed per suite beda tapi deterministik dari seed dasar.
                let suite_cfg = utbh_fuzz::FuzzConfig {
                    seed: seed.wrapping_add(i as u64),
                    ..cfg
                };
                let report = utbh_fuzz::fuzz(s, &suite_cfg);
                passed += report.passed;
                failed += report.failed;
                minimized += report.minimized_count();
                cancelled = cancelled || report.cancelled;
                all_cases.extend(report.cases);
            }

            for c in &all_cases {
                if !c.passed {
                    println!("  FAIL  {} (seed={})", c.def.test.name, c.seed);
                    if let Some(m) = &c.minimized {
                        println!(
                            "        minimized → elements={} (repro: seed={})",
                            m.input.elements, c.seed
                        );
                    }
                }
            }
            println!(
                "\nFuzz result: {} PASS / {} FAIL / {} minimized{}",
                passed,
                failed,
                minimized,
                if cancelled { " (dibatalkan)" } else { "" }
            );

            // Setiap kasus FAIL → trace. Semua outcome (PASS dan FAIL) disimpan
            // ke result file untuk lengkapnya data fuzz.
            let mut outcomes: Vec<TestOutcome> = Vec::new();
            for c in &all_cases {
                if !c.passed {
                    println!("  FAIL  {} (seed={})", c.def.test.name, c.seed);
                    if let Some(m) = &c.minimized {
                        println!(
                            "        minimized → elements={} (repro: seed={})",
                            m.input.elements, c.seed
                        );
                    }
                }
                let o = utbh_test::run(&c.def);
                if !c.passed {
                    if let Some(t) = utbh_trace::from_failure(&c.def, &o, &api, &run_id) {
                        if let Err(e) = utbh_trace::save(&t, &cli.results) {
                            return fail_io(&format!("gagal menulis trace {}: {}", t.test, e));
                        }
                    }
                }
                outcomes.push(o);
            }

            let summary = utbh_core::FuzzSummary {
                base_seed: seed,
                iterations: iterations * suites.len(),
                passed,
                failed,
            };
            if let Err(e) = save_run(
                &cli.results,
                &run_id,
                "fuzz",
                &suites.join("+"),
                &api,
                &outcomes,
                Some(summary),
            ) {
                return fail_io(&e);
            }
            if failed > 0 {
                ExitKind::TestFail.as_exit_code()
            } else {
                ExitKind::Success.as_exit_code()
            }
        }
        Command::Stress {
            suite,
            iterations,
            window,
        } => {
            let suites = suites_of(&suite);
            let label = suite_label(&suites);
            let iterations = crate::profile::Profile::resolve(
                iterations,
                prof.and_then(|p| p.stress_iterations),
                100,
            );
            let window =
                crate::profile::Profile::resolve(window, prof.and_then(|p| p.stress_window), 20);
            if iterations == 0 || window == 0 {
                return fail("--iterations dan --window harus > 0");
            }
            let run_id = utbh_core::new_run_id();
            log_run_start(&run_id, "stress", &label);
            match load_multi(&cli.suites, &suites) {
                Ok(defs) => {
                    let cfg = utbh_stress::StressConfig { iterations, window };
                    println!(
                        "UTBH Stress — suites={} iterations={} window={}",
                        suites.join("+"),
                        iterations,
                        window
                    );
                    let mut reports = Vec::new();
                    for def in &defs {
                        let r = utbh_stress::stress(def, &api, &cfg);
                        reports.push(r);
                    }
                    let outcomes: Vec<TestOutcome> =
                        reports.iter().map(utbh_stress::to_outcome).collect();
                    // FAIL di stress juga harus punya trace (Layer 7).
                    if let Err(e) = save_traces(&defs, &outcomes, &api, &cli.results, &run_id) {
                        return fail_io(&e);
                    }
                    print_test_results(&outcomes);
                    for r in &reports {
                        if let Some(first) = r.first_fail_at {
                            println!(
                                "  {} — FAIL pertama di iterasi {}/{}",
                                r.test, first, r.iterations
                            );
                        }
                        if r.degraded() {
                            println!(
                                "  {} — degradasi latensi {:.2}x (window awal vs akhir)",
                                r.test,
                                r.degradation_ratio.unwrap_or(0.0)
                            );
                        }
                    }
                    if let Err(e) = save_run(
                        &cli.results,
                        &run_id,
                        "stress",
                        &label,
                        &api,
                        &outcomes,
                        None,
                    ) {
                        return fail_io(&e);
                    }
                    log_run_end(
                        &run_id,
                        "stress",
                        outcomes.iter().filter(|o| o.status == Status::Pass).count(),
                        outcomes.iter().filter(|o| o.status == Status::Fail).count(),
                    );
                    finish(&outcomes)
                }
                Err(e) => fail(&e),
            }
        }
        Command::Report => match render_report(&cli.results) {
            Ok(text) => {
                print!("{}", text);
                ExitKind::Success.as_exit_code()
            }
            Err(e) => fail_io(&e),
        },
        Command::Compare { a, b } => {
            let run_a = match RunResult::load(&a) {
                Ok(r) => r,
                Err(e) => return fail_io(&e),
            };
            let run_b = match RunResult::load(&b) {
                Ok(r) => r,
                Err(e) => return fail_io(&e),
            };
            let comparison = crate::compare::compare(&run_a, &run_b);
            print!("{}", crate::compare::render(&comparison));
            if comparison.schema_a != comparison.schema_b {
                // Format berbeda: perbandingan tidak bermakna, jangan lulus diam-diam.
                ExitKind::ConfigError.as_exit_code()
            } else if comparison.regressions.is_empty() && comparison.metric_regressions.is_empty()
            {
                ExitKind::Success.as_exit_code()
            } else {
                ExitKind::TestFail.as_exit_code()
            }
        }
        Command::Trace { run_id } => match utbh_trace::load_all(&cli.results, &run_id) {
            Ok(traces) => {
                for (i, t) in traces.iter().enumerate() {
                    if i > 0 {
                        println!();
                    }
                    print!("{}", utbh_trace::render(t));
                }
                ExitKind::Success.as_exit_code()
            }
            Err(e) => fail_io(&e),
        },
    }
}

fn load(root: &Path, suite: &str) -> Result<Vec<TestDef>, String> {
    utbh_core::load_suite(root, suite)
}

/// Load beberapa suite (`all`/`universal` di dalam daftar = semua), hasil
/// digabung tanpa duplikat nama test.
fn load_multi(root: &Path, suites: &[String]) -> Result<Vec<TestDef>, String> {
    let mut all = Vec::new();
    for s in suites {
        all.extend(load(root, s)?);
    }
    all.sort_by(|a, b| a.test.name.cmp(&b.test.name));

    // Nama duplikat tidak boleh dibuang diam-diam: hasil run/compare akan
    // ambigu. Laporkan sebagai error konfigurasi.
    let mut seen = std::collections::HashSet::new();
    let mut duplicates: Vec<String> = all
        .iter()
        .filter(|d| !seen.insert(d.test.name.clone()))
        .map(|d| d.test.name.clone())
        .collect();
    duplicates.sort();
    duplicates.dedup();
    if !duplicates.is_empty() {
        return Err(format!(
            "nama test duplikat antar file/suite: {}",
            duplicates.join(", ")
        ));
    }

    if all.is_empty() {
        return Err(format!("tidak ada test dari suite {:?}", suites));
    }
    Ok(all)
}

/// Label suite untuk laporan (`cpu+cache`, `universal`, ...).
fn suite_label(suites: &[String]) -> String {
    if suites.len() == 1 {
        suites[0].clone()
    } else {
        suites.join("+")
    }
}

/// Sanitasi komponen path untuk mencegah path traversal.
///
/// Hanya izinkan alfanumerik ASCII, `-`, dan `_`. Semua karakter lain
/// (termasuk `/`, `\`, `.`, `..`) diganti dengan `_`.
fn safe_path_component(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Tulis trace untuk setiap outcome FAIL (Layer 7).
///
/// Jika penulisan satu trace gagal, lanjutkan trace lainnya dan kumpulkan
/// semua error. Laporan akhir mengandung semua error yang terjadi.
#[allow(clippy::too_many_arguments)]
fn save_traces(
    defs: &[TestDef],
    outcomes: &[TestOutcome],
    api: &dyn HardwareApi,
    results_dir: &Path,
    run_id: &str,
) -> Result<(), String> {
    let safe_run_id = safe_path_component(run_id);
    let mut errors = Vec::new();
    for (def, outcome) in defs.iter().zip(outcomes.iter()) {
        if let Some(t) = utbh_trace::from_failure(def, outcome, api, &safe_run_id) {
            match utbh_trace::save(&t, results_dir) {
                Ok(p) => println!("trace → {}", p.display()),
                Err(e) => errors.push(format!("gagal menulis trace {}: {}", t.test, e)),
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} trace gagal ditulis: {}",
            errors.len(),
            errors.join("; ")
        ))
    }
}

fn save_run(
    results_dir: &Path,
    run_id: &str,
    kind: &str,
    suite: &str,
    api: &dyn HardwareApi,
    outcomes: &[TestOutcome],
    fuzz: Option<utbh_core::FuzzSummary>,
) -> Result<(), String> {
    let discovery = discover(api);
    let mut run = RunResult::new(
        run_id.to_string(),
        kind.to_string(),
        safe_path_component(suite),
        discovery.report,
        outcomes.to_vec(),
        fuzz,
    );
    run.set_finished_at();
    match run.save(results_dir) {
        Ok(p) => {
            println!("result → {}", p.display());
            Ok(())
        }
        Err(e) => Err(format!("gagal menulis hasil: {}", e)),
    }
}
