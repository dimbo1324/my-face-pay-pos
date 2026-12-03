//! Task runner and quality gate. Run with `cargo xtask <command>`; the command list is
//! in `internal/ai/project/11-commands.md`. The binary (`main.rs`) only calls [`cli::run`].

#![allow(clippy::print_stdout, clippy::print_stderr)]

mod admin_docs;
mod agents;
mod android_logs;
mod audit_chain;
mod backup;
mod calibration;
mod ci_logs;
mod clean_safe;
pub mod cli;
mod commit_message;
mod database;
mod demo_timing;
mod device_report;
mod dist;
mod doctor;
mod entry_points;
mod formatter;
mod gate;
mod hooks;
mod load_test;
mod log_level;
mod log_terminal;
mod pki;
mod resources;
mod shell;
mod spacing;
mod stand;
mod strip_manifest;
mod toolchain;
mod web_console;
mod workspace;
