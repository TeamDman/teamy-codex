use super::OutputFormat;
use super::cli_output_value::CliOutputValue;
use super::write_facet::write_facet;
use facet::Facet;
use std::io::Write;
use teamy_cancellation::CancellationScope;

pub(super) struct FacetCliOutput<T> {
    pub(super) value: T,
}

impl<T> CliOutputValue for FacetCliOutput<T>
where
    T: Facet<'static> + 'static,
{
    fn write_to(
        &self,
        format: OutputFormat,
        stdout_is_terminal: bool,
        writer: &mut dyn Write,
        _cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        write_facet(writer, format, stdout_is_terminal, &self.value)
    }
}
