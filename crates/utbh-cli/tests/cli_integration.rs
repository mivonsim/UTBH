//! Integrasi CLI end-to-end: setiap subcommand dijalankan sebagai binary asli.
//!
//! Fixture ditulis ke direktori sementara supaya test tidak bergantung pada
//! `suites/` repo dan tidak menulis ke `results/` kerja.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TINY: &str = r#"[test]
name = "tiny_add"
category = "cpu.vector"
description = "fixture integrasi CLI"

[input]
elements = 64
type = "f32"
seed = 7

[operation]
op = "add"

[validation]
mode = "exact"

[benchmark]
metrics = ["latency", "throughput", "bandwidth", "cycles"]
iterations = 2
"#;

fn utbh() -> Command {
    Command::new(env!("CARGO_BIN_EXE_utbh"))
}

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Fixture {
        let root =
            std::env::temp_dir().join(format!("utbh-cli-it-{}-{}", std::process::id(), label));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("suites/tiny")).unwrap();
        fs::write(root.join("suites/tiny/add.utbh"), TINY).unwrap();
        Fixture { root }
    }

    fn suites(&self) -> PathBuf {
        self.root.join("suites")
    }

    fn results(&self) -> PathBuf {
        self.root.join("results")
    }

    fn run(&self, args: &[&str]) -> Output {
        utbh()
            .arg("--suites")
            .arg(self.suites())
            .arg("--results")
            .arg(self.results())
            .args(args)
            .output()
            .expect("jalankan utbh")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn files_ending_with(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.to_string_lossy().ends_with(suffix))
                .collect()
        })
        .unwrap_or_default()
}

fn result_files(dir: &Path) -> Vec<PathBuf> {
    files_ending_with(dir, ".utbh-result.json")
}

fn load_result(path: &Path) -> serde_json::Value {
    let bytes = fs::read(path).expect("baca result");
    serde_json::from_slice(&bytes).expect("result JSON valid")
}

#[test]
fn cli_help_works() {
    let output = utbh().arg("--help").output().expect("jalankan utbh --help");
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(
        text.contains("Universal") || text.contains("utbh"),
        "{}",
        text
    );
}

#[test]
fn cli_discover_works() {
    let output = utbh()
        .arg("discover")
        .output()
        .expect("jalankan utbh discover");
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("UTBH Hardware Discovery"), "{}", text);
    assert!(text.contains("CPU"));
}

#[test]
fn cli_list_works() {
    let f = Fixture::new("list");
    let output = f.run(&["list"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("tiny/"), "{}", text);
    assert!(text.contains("tiny_add"), "{}", text);
}

#[test]
fn cli_test_writes_schema_valid_result_without_trace() {
    let f = Fixture::new("test");
    let output = f.run(&["test", "tiny"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));
    assert!(stdout(&output).contains("PASS"));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 1, "satu run = satu result");
    let run = load_result(&results[0]);
    assert_eq!(run["schema_version"], 1);
    assert_eq!(run["kind"], "test");
    assert_eq!(run["suite"], "tiny");
    assert_eq!(run["outcomes"][0]["status"], "PASS");
    assert!(
        files_ending_with(&f.results(), ".utbh-trace.json").is_empty(),
        "test PASS tidak boleh menghasilkan trace"
    );
}

#[test]
fn cli_benchmark_reports_multiple_metrics() {
    let f = Fixture::new("benchmark");
    let output = f.run(&["benchmark", "tiny", "--iterations", "2", "--warmup", "0"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 1);
    let run = load_result(&results[0]);
    assert_eq!(run["kind"], "benchmark");
    let metrics = run["outcomes"][0]["metrics"]
        .as_array()
        .expect("metrics harus array");
    let names: Vec<&str> = metrics.iter().filter_map(|m| m["name"].as_str()).collect();
    for want in ["latency", "throughput", "bandwidth", "cycles"] {
        assert!(names.contains(&want), "hilang {}: {:?}", want, names);
    }
    assert!(metrics.len() >= 3, "bukan skor tunggal: {:?}", names);
}

#[test]
fn cli_run_report_and_compare() {
    let f = Fixture::new("report");

    let first = f.run(&["run", "tiny"]);
    assert!(first.status.success(), "stderr={}", stderr(&first));
    let second = f.run(&["run", "tiny"]);
    assert!(second.status.success(), "stderr={}", stderr(&second));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 2, "run-id harus unik");
    let a = results[0].to_str().unwrap();
    let b = results[1].to_str().unwrap();

    let report = f.run(&["report"]);
    assert!(report.status.success(), "stderr={}", stderr(&report));
    let report_text = stdout(&report);
    assert!(report_text.contains("UTBH Report"), "{}", report_text);
    assert!(report_text.contains("tiny_add"), "{}", report_text);

    let comparison = f.run(&["compare", a, b]);
    assert!(
        comparison.status.success(),
        "stderr={}",
        stderr(&comparison)
    );
    assert!(stdout(&comparison).contains("tidak ada perubahan"));
}

#[test]
fn cli_unknown_suite_fails_with_hint() {
    let f = Fixture::new("unknown");
    let output = f.run(&["test", "tidak_ada"]);
    assert!(!output.status.success());
    let err = stderr(&output);
    assert!(err.contains("tidak ditemukan"), "stderr={}", err);
    assert!(err.contains("tiny"), "error harus menyebut suite tersedia");
}

#[test]
fn cli_trace_without_failure_is_an_error() {
    let f = Fixture::new("trace");
    let output = f.run(&["trace", "run-tidak-ada"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("tidak ada trace"));
}

#[test]
fn cli_fuzz_is_deterministic_and_passes() {
    let f = Fixture::new("fuzz");
    let first = f.run(&["fuzz", "tiny", "--seed", "1", "--iterations", "8"]);
    assert!(first.status.success(), "stderr={}", stderr(&first));
    let text = stdout(&first);
    assert!(text.contains("Fuzz result"), "{}", text);
    assert!(text.contains("0 FAIL"), "{}", text);

    let second = f.run(&["fuzz", "tiny", "--seed", "1", "--iterations", "8"]);
    assert!(second.status.success(), "stderr={}", stderr(&second));
    // Seed sama → hasil sama (reproducible).
    let pass_line = |s: &str| {
        s.lines()
            .find(|l| l.contains("Fuzz result"))
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(pass_line(&text), pass_line(&stdout(&second)));
}

#[test]
fn cli_stress_reports_no_failure() {
    let f = Fixture::new("stress");
    let output = f.run(&["stress", "tiny", "--iterations", "6", "--window", "2"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));
    assert!(stdout(&output).contains("UTBH Stress"));
}

#[test]
fn cli_fails_when_result_cannot_be_written() {
    let f = Fixture::new("unwritable");
    // results/ sebagai file biasa → create_dir_all gagal.
    fs::write(f.results(), b"not a directory").unwrap();

    let output = f.run(&["test", "tiny"]);
    assert!(
        !output.status.success(),
        "artefak gagal ditulis tidak boleh exit 0"
    );
    assert!(
        stderr(&output).contains("gagal menulis hasil"),
        "stderr={}",
        stderr(&output)
    );
}

#[test]
fn cli_rejects_zero_iterations_and_window() {
    let f = Fixture::new("zero");
    let cases: [&[&str]; 4] = [
        &["benchmark", "tiny", "--iterations", "0"],
        &["run", "tiny", "--iterations", "0"],
        &["fuzz", "tiny", "--iterations", "0"],
        &["stress", "tiny", "--window", "0"],
    ];
    for args in cases {
        let output = f.run(args);
        assert!(!output.status.success(), "harus ditolak: {:?}", args);
        assert!(
            stderr(&output).contains("> 0"),
            "{:?}: stderr={}",
            args,
            stderr(&output)
        );
    }
}

#[test]
fn cli_duplicate_test_names_are_rejected() {
    let f = Fixture::new("duplicate");
    fs::create_dir_all(f.suites().join("extra")).unwrap();
    fs::write(f.suites().join("extra/dup.utbh"), TINY).unwrap();

    let output = f.run(&["test", "universal"]);
    assert!(!output.status.success(), "duplikat harus ditolak");
    assert!(
        stderr(&output).contains("duplikat"),
        "stderr={}",
        stderr(&output)
    );
}

#[test]
fn cli_rejects_invalid_test_definition() {
    let f = Fixture::new("invalid");
    let invalid = TINY.replace("mode = \"exact\"", "mode = \"approximate\"");
    fs::write(f.suites().join("tiny/add.utbh"), invalid).unwrap();

    let output = f.run(&["test", "tiny"]);
    assert!(!output.status.success(), "mode tak dikenal harus ditolak");
    assert!(
        stderr(&output).contains("validation.mode"),
        "stderr={}",
        stderr(&output)
    );
}

// ===== Phase 1: Repository discovery and architecture mapping =====

#[test]
fn phase1_discover_reports_hardware_layers() {
    let output = utbh()
        .arg("discover")
        .output()
        .expect("jalankan utbh discover");
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("UTBH Hardware Discovery"), "{}", text);
    assert!(text.contains("CPU"), "{}", text);
    assert!(text.contains("Memory"), "{}", text);
    assert!(text.contains("Interconnect"), "{}", text);
}

#[test]
fn phase1_list_shows_all_suites_and_tests() {
    let f = Fixture::new("phase1-list");
    let output = f.run(&["list"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("tiny/"), "{}", text);
    assert!(text.contains("tiny_add"), "{}", text);
}

// ===== Phase 2: Static analysis and implementation inspection =====

#[test]
fn phase2_loader_rejects_zero_elements() {
    let f = Fixture::new("phase2-zero");
    let bad = TINY.replace("elements = 64", "elements = 0");
    fs::write(f.suites().join("tiny/add.utbh"), bad).unwrap();

    let output = f.run(&["test", "tiny"]);
    assert!(!output.status.success(), "elements=0 harus ditolak");
    assert!(
        stderr(&output).contains("elements"),
        "stderr={}",
        stderr(&output)
    );
}

#[test]
fn phase2_loader_rejects_unknown_dtype() {
    let f = Fixture::new("phase2-dtype");
    let bad = TINY.replace("type = \"f32\"", "type = \"f128\"");
    fs::write(f.suites().join("tiny/add.utbh"), bad).unwrap();

    let output = f.run(&["test", "tiny"]);
    assert!(
        !output.status.success(),
        "dtype tidak dikenal harus ditolak"
    );
    assert!(
        stderr(&output).contains("input.type"),
        "stderr={}",
        stderr(&output)
    );
}

// ===== Phase 3: Functional correctness and runtime verification =====

#[test]
fn phase3_test_cpu_suite_passes() {
    let f = Fixture::new("phase3-test");
    let output = f.run(&["test", "tiny"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));
    assert!(stdout(&output).contains("PASS"));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 1);
    let run = load_result(&results[0]);
    assert_eq!(run["outcomes"][0]["status"], "PASS");
}

#[test]
fn phase3_benchmark_reports_separate_metrics() {
    let f = Fixture::new("phase3-bench");
    let output = f.run(&["benchmark", "tiny", "--iterations", "3", "--warmup", "1"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 1);
    let run = load_result(&results[0]);
    let metrics = run["outcomes"][0]["metrics"]
        .as_array()
        .expect("metrics harus array");
    let names: Vec<&str> = metrics.iter().filter_map(|m| m["name"].as_str()).collect();
    // Harus ada beberapa metrik terpisah, bukan satu skor tunggal.
    assert!(names.len() >= 2, "harus multi-metrik, dapat: {:?}", names);
    assert!(!names.contains(&"score"), "tidak boleh ada skor tunggal");
}

#[test]
fn phase3_run_produces_result_and_report() {
    let f = Fixture::new("phase3-run");
    let output = f.run(&["run", "tiny"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 1);

    let report = f.run(&["report"]);
    assert!(report.status.success(), "stderr={}", stderr(&report));
    assert!(stdout(&report).contains("UTBH Report"));
}

// ===== Phase 4: Security and dependency assessment =====

#[test]
fn phase4_rejects_path_traversal_suite_name() {
    let f = Fixture::new("phase4-traversal");
    let output = f.run(&["test", "../escape"]);
    assert!(!output.status.success(), "traversal harus ditolak");
    let err = stderr(&output);
    assert!(
        err.contains("tidak ditemukan") || err.contains("error"),
        "stderr={}",
        err
    );
}

#[test]
fn phase4_rejects_unknown_validation_mode() {
    let f = Fixture::new("phase4-mode");
    let invalid = TINY.replace("mode = \"exact\"", "mode = \"none\"");
    fs::write(f.suites().join("tiny/add.utbh"), invalid).unwrap();

    let output = f.run(&["test", "tiny"]);
    assert!(
        !output.status.success(),
        "mode none harus ditolak dari suite"
    );
    assert!(
        stderr(&output).contains("validation.mode"),
        "stderr={}",
        stderr(&output)
    );
}

#[test]
fn phase4_result_file_is_schema_valid() {
    let f = Fixture::new("phase4-schema");
    let output = f.run(&["test", "tiny"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 1);
    let run = load_result(&results[0]);
    assert_eq!(run["schema_version"], 1);
    assert!(!run["run_id"].as_str().unwrap().is_empty());
    assert!(run["unix_time"].as_u64().unwrap() > 0);
    assert!(!run["kind"].as_str().unwrap().is_empty());
    assert!(!run["suite"].as_str().unwrap().is_empty());
    assert!(run["hardware"].is_object());
    assert!(run["outcomes"].is_array());
}

// ===== Phase 5: Reliability, performance, and stress testing =====

#[test]
fn phase5_fuzz_is_deterministic() {
    let f = Fixture::new("phase5-fuzz");
    let first = f.run(&["fuzz", "tiny", "--seed", "7", "--iterations", "8"]);
    assert!(first.status.success(), "stderr={}", stderr(&first));
    let text1 = stdout(&first);

    let second = f.run(&["fuzz", "tiny", "--seed", "7", "--iterations", "8"]);
    assert!(second.status.success(), "stderr={}", stderr(&second));
    let text2 = stdout(&second);

    // Bandingkan hanya baris "Fuzz result" (deterministik), karena run-id
    // di baris "result →" mengandung timestamp yang berbeda tiap run.
    let fuzz_line = |s: &str| {
        s.lines()
            .find(|l| l.contains("Fuzz result"))
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(
        fuzz_line(&text1),
        fuzz_line(&text2),
        "fuzz harus deterministik untuk seed yang sama"
    );
    assert!(text1.contains("0 FAIL"), "{}", text1);
}

#[test]
fn phase5_stress_reports_stability() {
    let f = Fixture::new("phase5-stress");
    let output = f.run(&["stress", "tiny", "--iterations", "10", "--window", "3"]);
    assert!(output.status.success(), "stderr={}", stderr(&output));
    assert!(stdout(&output).contains("UTBH Stress"));
}

#[test]
fn phase5_rejects_zero_iterations_and_window() {
    let f = Fixture::new("phase5-zero");
    let cases: [&[&str]; 4] = [
        &["benchmark", "tiny", "--iterations", "0"],
        &["run", "tiny", "--iterations", "0"],
        &["fuzz", "tiny", "--iterations", "0"],
        &["stress", "tiny", "--window", "0"],
    ];
    for args in cases {
        let output = f.run(args);
        assert!(!output.status.success(), "harus ditolak: {:?}", args);
        assert!(
            stderr(&output).contains("> 0"),
            "{:?}: stderr={}",
            args,
            stderr(&output)
        );
    }
}

// ===== Phase 6: Deployment and operational readiness =====

#[test]
fn phase6_report_generates_markdown() {
    let f = Fixture::new("phase6-report");
    let run = f.run(&["run", "tiny"]);
    assert!(run.status.success(), "stderr={}", stderr(&run));

    let report = f.run(&["report"]);
    assert!(report.status.success(), "stderr={}", stderr(&report));
    let text = stdout(&report);
    assert!(text.contains("UTBH Report"), "{}", text);
    assert!(text.contains("tiny_add"), "{}", text);
}

#[test]
fn phase6_compare_shows_no_change_for_identical_runs() {
    let f = Fixture::new("phase6-compare");
    let first = f.run(&["run", "tiny"]);
    assert!(first.status.success(), "stderr={}", stderr(&first));
    let second = f.run(&["run", "tiny"]);
    assert!(second.status.success(), "stderr={}", stderr(&second));

    let results = result_files(&f.results());
    assert_eq!(results.len(), 2, "run-id harus unik");
    let a = results[0].to_str().unwrap();
    let b = results[1].to_str().unwrap();

    let comparison = f.run(&["compare", a, b]);
    assert!(
        comparison.status.success(),
        "stderr={}",
        stderr(&comparison)
    );
    assert!(stdout(&comparison).contains("tidak ada perubahan"));
}

#[test]
fn phase6_fails_when_result_cannot_be_written() {
    let f = Fixture::new("phase6-unwritable");
    // results/ sebagai file biasa → create_dir_all gagal.
    fs::write(f.results(), b"not a directory").unwrap();

    let output = f.run(&["test", "tiny"]);
    assert!(
        !output.status.success(),
        "artefak gagal ditulis tidak boleh exit 0"
    );
    assert!(
        stderr(&output).contains("gagal menulis hasil"),
        "stderr={}",
        stderr(&output)
    );
}

// ===== Phase 7: Evidence collection and final assessment =====

#[test]
fn phase7_full_e2e_run_universal() {
    let f = Fixture::new("phase7-e2e");
    // Jalankan semua subcommand utama secara berurutan.
    let discover = f.run(&["discover"]);
    assert!(
        discover.status.success(),
        "discover gagal: {}",
        stderr(&discover)
    );

    let list = f.run(&["list"]);
    assert!(list.status.success(), "list gagal: {}", stderr(&list));

    let test = f.run(&["test", "tiny"]);
    assert!(test.status.success(), "test gagal: {}", stderr(&test));
    assert!(stdout(&test).contains("PASS"));

    let bench = f.run(&["benchmark", "tiny", "--iterations", "2", "--warmup", "0"]);
    assert!(
        bench.status.success(),
        "benchmark gagal: {}",
        stderr(&bench)
    );

    let run = f.run(&["run", "tiny"]);
    assert!(run.status.success(), "run gagal: {}", stderr(&run));

    let report = f.run(&["report"]);
    assert!(report.status.success(), "report gagal: {}", stderr(&report));

    // Verifikasi file hasil ada dan valid.
    let results = result_files(&f.results());
    assert!(!results.is_empty(), "harus ada setidaknya satu file hasil");
    for p in &results {
        let run = load_result(p);
        assert_eq!(run["schema_version"], 1, "{:?} harus schema v1", p);
        assert!(run["outcomes"].is_array(), "{:?} outcomes harus array", p);
    }
}

#[test]
fn phase7_trace_without_failure_is_an_error() {
    let f = Fixture::new("phase7-trace");
    let output = f.run(&["trace", "run-tidak-ada"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("tidak ada trace"));
}
