use super::OutputFormat;
use std::io::Write;
use teamy_cancellation::CancellationScope;

pub(super) trait CliOutputValue {
    fn write_to(
        &self,
        format: OutputFormat,
        stdout_is_terminal: bool,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()>;
}
