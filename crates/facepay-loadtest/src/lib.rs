//! Load generator for the biometric worker, run by `cargo xtask load-test`.
//!
//! It sends synthetic frames only — arithmetic, never a person's picture — to a running worker over
//! NATS, step by step with more concurrent clients each time, and reports throughput, latency
//! percentiles, the share of requests shed with `unavailable` and of timeouts, and the limit that
//! gave the most answers within the latency target. `--path embedding` skips NATS and calls the
//! models from threads of this process, to measure what one model run costs.

#![allow(clippy::print_stdout, clippy::print_stderr)]

mod bench;
pub mod cli;
mod generator;
mod options;
mod report;
mod stats;
mod synthetic;

pub use bench::ThreadBench;
pub use bench::Work;
pub use generator::LoadGenerator;
pub use options::LoadPath;
pub use options::Options;
pub use options::OptionsError;
pub use report::Report;
pub use stats::Recommendation;
pub use stats::Sample;
pub use stats::StepResult;
pub use stats::Verdict;
pub use synthetic::SyntheticFrames;
