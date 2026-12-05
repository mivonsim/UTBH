//! Tampilan output hasil test dan benchmark pada stdout / stderr.

use std::process::ExitCode;
use utbh_core::{Status, TestOutcome};

/// Kode keluar terstruktur per kategori kegagalan.
#[repr(u8)]
#[derive(Copy, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ExitKind {
    /// Sukses (semua PASS).
    Success = 0,
    /// Kegagalan correctness (test FAIL).
    TestFail = 1,
    /// Kesalahan konfigurasi (suite tidak ditemukan, definisi tidak valid, dll.).
    ConfigError = 2,
    /// Kesalahan I/O (tidak dapat menulis hasil, permission denied, dll.).
    IoError = 3,
    /// Kesalahan internal yang tidak terduga.
    InternalError = 4,
}

impl ExitKind {
    pub fn as_exit_code(&self) -> ExitCode {
        ExitCode::from(*self as u8)
    }
}

pub fn fail(msg: &str) -> ExitCode {
    eprintln!("error: {}", msg);
    ExitKind::ConfigError.as_exit_code()
}

pub fn fail_io(msg: &str) -> ExitCode {
    eprintln!("error: {}", msg);
    ExitKind::IoError.as_exit_code()
}

pub fn finish(outcomes: &[TestOutcome]) -> ExitCode {
    if outcomes.iter().any(|o| o.status == Status::Fail) {
        ExitKind::TestFail.as_exit_code()
    } else {
        ExitKind::Success.as_exit_code()
    }
}

pub fn print_test_results(outcomes: &[TestOutcome]) {
    println!("\n{:<28} {:<14} {:<8} DETAIL", "TEST", "CATEGORY", "RESULT");
    println!("{}", "-".repeat(78));
    for o in outcomes {
        let result = match o.status {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
        };
        let detail = if let Some(v) = &o.validation {
            if v.matched {
                "correctness ok".to_string()
            } else {
                format!("mismatches={}", v.mismatches)
            }
        } else if let Some(e) = &o.error {
            e.clone()
        } else {
            "-".into()
        };
        println!("{:<28} {:<14} {:<8} {}", o.name, o.category, result, detail);

        // Benchmark metrics dilaporkan terpisah dari correctness.
        if !o.metrics.is_empty() {
            let mut line = String::from("    metrics: ");
            for (i, m) in o.metrics.iter().enumerate() {
                if i > 0 {
                    line.push_str(", ");
                }
                line.push_str(&format!("{}={:.3} {}", m.name, m.value, m.unit));
            }
            println!("{}", line);
        }
    }
    let pass = outcomes.iter().filter(|o| o.status == Status::Pass).count();
    let fail = outcomes.iter().filter(|o| o.status == Status::Fail).count();
    println!("{}", "-".repeat(78));
    println!("Total: {} PASS, {} FAIL\n", pass, fail);
}
