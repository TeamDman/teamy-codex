use super::OutputFormat;
use eyre::Context;
use facet::Facet;
use facet_json::SerializeOptions;
use facet_pretty::ColorMode;
use facet_pretty::PrettyPrinter;
use std::io::Write;

pub(super) fn write_facet<T: Facet<'static>>(
    writer: &mut dyn Write,
    format: OutputFormat,
    stdout_is_terminal: bool,
    value: &T,
) -> eyre::Result<()> {
    match format {
        OutputFormat::Text => {
            let text = PrettyPrinter::new()
                .with_colors(if stdout_is_terminal {
                    ColorMode::Always
                } else {
                    ColorMode::Never
                })
                .format(value);
            write_terminated(writer, &text)
        }
        OutputFormat::Json => {
            let options = SerializeOptions::new().pretty();
            facet_json::to_writer_std_with_options(&mut *writer, value, &options)
                .wrap_err("failed to serialize command output as JSON")?;
            writer
                .write_all(b"\n")
                .wrap_err("failed to terminate command output")
        }
        OutputFormat::Csv => {
            let row = facet_csv::to_string(value)
                .wrap_err("failed to serialize command output as CSV")?;
            write_terminated(writer, &row)
        }
    }
}

pub(super) fn write_terminated(writer: &mut dyn Write, text: &str) -> eyre::Result<()> {
    writer
        .write_all(text.as_bytes())
        .wrap_err("failed to write command output")?;
    if !text.ends_with('\n') {
        writer
            .write_all(b"\n")
            .wrap_err("failed to terminate command output")?;
    }
    Ok(())
}
