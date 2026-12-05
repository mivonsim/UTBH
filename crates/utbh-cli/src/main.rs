//! `utbh` — Universal Test Benchmark Hardware CLI.
//!
//! Berjalan **di dalam guest OS yang di-boot `mivon emu`** (guest), bukan di host.
//!
//! ```sh
//! utbh discover
//! utbh test cpu
//! utbh benchmark memory
//! utbh run universal
//! utbh fuzz soc --seed 1 --iterations 64
//! utbh report
//! utbh trace <run-id>
//! ```

mod args;
mod compare;
mod list;
mod logging;
mod printer;
mod profile;
mod report;
mod runner;

use clap::Parser;
use std::process::ExitCode;
use utbh_core::register_signal_handler;

fn main() -> ExitCode {
    register_signal_handler();
    let cli = args::Cli::parse();
    runner::execute_cli(cli)
}
