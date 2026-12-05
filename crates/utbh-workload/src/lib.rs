//! `utbh-workload` — Layer 3: Workload Engine.
//!
//! **1 file = 1 tanggung jawab:**
//! - [`op`] — parsing & klasifikasi operasi
//! - [`exec`] — eksekusi workload serial per operasi
//! - [`exec_parallel`] — eksekusi atomik & multicore (atomic correctness,
//!   parallel reduce)
//!
//! Workload tidak mengukur — ukur oleh Benchmark (Layer 5). Workload hanya
//! mengeksekusi dan menghasilkan output untuk divalidasi Layer 6.

pub mod exec;
pub mod exec_parallel;
pub mod op;

pub use exec::{execute, execute_inputs, WorkloadOutput};
pub use exec_parallel::{atomic_add, atomic_add_with_pin, parallel_sum, parallel_sum_with_pin};
pub use op::Op;
