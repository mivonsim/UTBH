//! Flag pembatalan global untuk graceful shutdown saat menerima SIGINT/SIGTERM.
//!
//! Digunakan stress/fuzz loop untuk memeriksa apakah proses harus berhenti
//! segera, sehingga run dapat dibatalkan dengan aman tanpa meninggalkan
//! state parial.

use std::sync::atomic::{AtomicBool, Ordering};

static CANCELLED: AtomicBool = AtomicBool::new(false);

/// Mengembalikan `true` bila proses telah menerima sinyal pembatalan.
pub fn is_cancelled() -> bool {
    CANCELLED.load(Ordering::SeqCst)
}

/// Tandai proses sebagai dibatalkan. Dipakai signal handler.
pub fn set_cancelled() {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Reset flag pembatalan (untuk tes).
pub fn reset_for_test() {
    CANCELLED.store(false, Ordering::SeqCst);
}

/// Daftarkan handler SIGINT dan SIGTERM yang mengatur flag pembatalan.
/// Hanya dipanggil sekali di awal `main` CLI.
#[cfg(target_os = "linux")]
pub fn register_signal_handler() {
    use libc::{signal, SIGINT, SIGTERM};
    unsafe {
        signal(SIGINT, on_signal as *const () as usize);
        signal(SIGTERM, on_signal as *const () as usize);
    }
}

extern "C" fn on_signal(_signum: libc::c_int) {
    set_cancelled();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_flag_starts_false() {
        assert!(!is_cancelled());
    }

    #[test]
    fn set_and_check_cancelled() {
        set_cancelled();
        assert!(is_cancelled());
        reset_for_test();
        assert!(!is_cancelled());
    }
}
