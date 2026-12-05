//! Logging terstruktur untuk output CLI.
//! Output berupa pasangan key=value pada stderr agar mudah di-parse oleh
//! agent monitoring / log aggregator.

use std::io::Write;
use std::sync::Mutex;

type LogWriter = Box<dyn Fn(&str) + Send + Sync>;

static LOG_WRITER: Mutex<Option<LogWriter>> = Mutex::new(None);

/// Setel penulis log kustom (untuk tes atau integrasi monitoring).
#[allow(dead_code)]
pub fn set_log_writer<F>(writer: F)
where
    F: Fn(&str) + Send + Sync + 'static,
{
    *LOG_WRITER.lock().unwrap() = Some(Box::new(writer));
}

/// Tulis satu baris log terstruktur ke stderr (atau penulis kustom).
pub fn log_line(fields: &[(&str, &str)]) {
    let mut line = String::new();
    for (i, (k, v)) in fields.iter().enumerate() {
        if i > 0 {
            line.push(' ');
        }
        line.push_str(k);
        line.push('=');
        // Escape nilai yang mengandung spasi atau tanda sama dengan.
        if v.contains(' ') || v.contains('=') {
            line.push('"');
            line.push_str(v);
            line.push('"');
        } else {
            line.push_str(v);
        }
    }
    let output = format!("{}\n", line);
    if let Some(w) = LOG_WRITER.lock().unwrap().as_ref() {
        w(&output);
    } else {
        let _ = std::io::stderr().write_all(output.as_bytes());
    }
}

/// Log event dengan level, pesan, dan field tambahan.
#[allow(dead_code)]
pub fn log_event(level: &str, message: &str, extra: &[(&str, &str)]) {
    let mut fields: Vec<(&str, &str)> = vec![("level", level), ("msg", message)];
    fields.extend_from_slice(extra);
    log_line(&fields);
}

/// Log awal run.
pub fn log_run_start(run_id: &str, kind: &str, suite: &str) {
    log_event(
        "info",
        "run_start",
        &[("run_id", run_id), ("kind", kind), ("suite", suite)],
    );
}

/// Log akhir run.
pub fn log_run_end(run_id: &str, kind: &str, pass: usize, fail: usize) {
    log_event(
        "info",
        "run_end",
        &[
            ("run_id", run_id),
            ("kind", kind),
            ("pass", &pass.to_string()),
            ("fail", &fail.to_string()),
        ],
    );
}

/// Log error terstruktur.
#[allow(dead_code)]
pub fn log_error(context: &str, error: &str) {
    log_event("error", context, &[("error", error)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_line_captures_output() {
        let captured = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let cap2 = captured.clone();
        set_log_writer(move |s| {
            cap2.lock().unwrap().push_str(s);
        });

        log_line(&[("level", "info"), ("msg", "test")]);
        let out = captured.lock().unwrap().clone();
        assert!(out.contains("level=info"));
        assert!(out.contains("msg=test"));
    }

    #[test]
    fn log_event_escapes_values_with_spaces() {
        let captured = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let cap2 = captured.clone();
        set_log_writer(move |s| {
            cap2.lock().unwrap().push_str(s);
        });

        log_event("info", "hello world", &[("key", "value with space")]);
        let out = captured.lock().unwrap().clone();
        assert!(out.contains(r#"key="value with space""#));
    }
}
