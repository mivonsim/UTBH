//! Util waktu: run id + timestamp unix.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static RUN_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_run_id() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    // Counter monotonik mencegah collide bila clock sistem di-set mundur
    // atau dua run terjadi dalam mikrodetik yang sama.
    let counter = RUN_ID_COUNTER.fetch_add(1, Ordering::SeqCst);
    // PID mencegah dua run paralel menimpa file hasil yang sama.
    format!(
        "{}-{:06}-{}-{}",
        d.as_secs(),
        d.subsec_micros(),
        std::process::id(),
        counter
    )
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_id_format() {
        let id = new_run_id();
        let parts: Vec<&str> = id.split('-').collect();
        assert_eq!(parts.len(), 4, "format secs-micros-pid-counter: {}", id);
        assert!(parts[0].chars().all(|c| c.is_ascii_digit()));
        assert_eq!(parts[1].len(), 6);
        assert_eq!(parts[2].parse::<u32>().unwrap(), std::process::id());
        assert!(parts[3].chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn run_id_unique_even_same_microsecond() {
        let a = new_run_id();
        let b = new_run_id();
        assert_ne!(a, b, "run-id harus unik meski dalam mikrodetik yang sama");
    }

    #[test]
    fn timestamps_monotonic_enough() {
        let a = now_unix();
        let b = now_unix();
        assert!(b >= a);
    }
}
