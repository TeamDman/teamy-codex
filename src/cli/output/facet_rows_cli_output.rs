use super::OutputFormat;
use super::cli_output_value::CliOutputValue;
use super::write_facet::write_facet;
use super::write_facet::write_terminated;
use facet::Facet;
use std::io::Write;
use teamy_cancellation::CancellationScope;

pub(super) struct FacetRowsCliOutput<T> {
    pub(super) rows: Vec<T>,
}

impl<T> CliOutputValue for FacetRowsCliOutput<T>
where
    T: Facet<'static> + 'static,
{
    fn write_to(
        &self,
        format: OutputFormat,
        stdout_is_terminal: bool,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        if format != OutputFormat::Csv {
            return write_facet(writer, format, stdout_is_terminal, &self.rows);
        }
        if self.rows.is_empty() {
            return write_terminated(writer, "");
        }
        for row in &self.rows {
            cancellation.bail_if_cancelled()?;
            write_facet(writer, format, stdout_is_terminal, row)?;
        }
        Ok(())
    }
}
