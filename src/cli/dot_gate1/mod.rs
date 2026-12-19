mod config;
mod dot_gate1_cli;
mod dot_gate1_command;
#[cfg(all(windows, feature = "dot-gate1"))]
mod run;
#[cfg(all(windows, feature = "dot-jobs"))]
mod wake;

pub use dot_gate1_cli::DotGate1Args;
pub use dot_gate1_command::DotGate1Command;
