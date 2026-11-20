use super::OutputFormat;
use super::cli_output_value::CliOutputValue;
use super::facet_cli_output::FacetCliOutput;
use super::facet_rows_cli_output::FacetRowsCliOutput;
use core::fmt::Debug;
use core::fmt::Formatter;
use core::fmt::Result as FmtResult;
use eyre::Context;
use facet::Facet;
use std::io::Write;
use std::time::Duration;
use teamy_cancellation::CancellableWriter;
use teamy_cancellation::CancellationScope;

pub struct CliOutput {
    value: Option<Box<dyn CliOutputValue>>,
    pub elapsed_duration_warn_threshold: Option<Duration>,
}

impl Debug for CliOutput {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("CliOutput")
            .field("has_value", &self.value.is_some())
            .field(
                "elapsed_duration_warn_threshold",
                &self.elapsed_duration_warn_threshold,
            )
            .finish()
    }
}

impl CliOutput {
    #[must_use]
    pub const fn none(elapsed_duration_warn_threshold: Option<Duration>) -> Self {
        Self {
            value: None,
            elapsed_duration_warn_threshold,
        }
    }

    #[must_use]
    pub fn facet<T>(value: T, elapsed_duration_warn_threshold: Option<Duration>) -> Self
    where
        T: Facet<'static> + 'static,
    {
        Self {
            value: Some(Box::new(FacetCliOutput { value })),
            elapsed_duration_warn_threshold,
        }
    }

    #[must_use]
    pub fn facet_rows<T>(rows: Vec<T>, elapsed_duration_warn_threshold: Option<Duration>) -> Self
    where
        T: Facet<'static> + 'static,
    {
        Self {
            value: Some(Box::new(FacetRowsCliOutput { rows })),
            elapsed_duration_warn_threshold,
        }
    }

    /// # Errors
    ///
    /// Returns an error if rendering or writing the selected format fails, or
    /// if the supplied scope accepts cancellation. Written bytes are retained.
    pub fn emit_to<W: Write + ?Sized>(
        self,
        writer: &mut W,
        requested_format: Option<OutputFormat>,
        stdout_is_terminal: bool,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        let Some(output) = self.value else {
            return Ok(());
        };
        let format = requested_format.unwrap_or(if stdout_is_terminal {
            OutputFormat::Text
        } else {
            OutputFormat::Json
        });
        let mut writer = CancellableWriter::new(writer, cancellation);
        output.write_to(format, stdout_is_terminal, &mut writer, cancellation)?;
        writer.flush().wrap_err("failed to flush command output")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teamy_cancellation::CancellationToken;

    #[derive(Facet, Debug)]
    struct ExampleReport {
        name: String,
        count: u32,
    }

    fn example_output() -> FacetCliOutput<ExampleReport> {
        FacetCliOutput {
            value: ExampleReport {
                name: String::from("example"),
                count: 3,
            },
        }
    }

    fn example_rows_output() -> FacetRowsCliOutput<ExampleReport> {
        FacetRowsCliOutput {
            rows: vec![
                ExampleReport {
                    name: String::from("first"),
                    count: 1,
                },
                ExampleReport {
                    name: String::from("second"),
                    count: 2,
                },
            ],
        }
    }

    fn render(output: CliOutput, format: OutputFormat) -> String {
        let mut bytes = Vec::new();
        CancellationToken::new()
            .with_scope(|cancellation| {
                output.emit_to(&mut bytes, Some(format), false, &cancellation)
            })
            .expect("output should write successfully");
        String::from_utf8(bytes).expect("output should be UTF-8")
    }

    #[test]
    fn budget_metadata_preserves_json_and_csv_rows() {
        for format in [OutputFormat::Json, OutputFormat::Csv, OutputFormat::Text] {
            let render = |threshold| {
                let receipt = CliOutput::facet_rows(example_rows_output().rows, threshold);
                render(receipt, format)
            };
            assert_eq!(render(None), render(Some(Duration::from_secs(1))));
        }
    }

    #[test]
    fn renders_json() {
        let rendered = render(
            CliOutput::facet(example_output().value, None),
            OutputFormat::Json,
        );
        assert!(rendered.contains("\"name\": \"example\""));
    }

    #[test]
    fn renders_csv() {
        let rendered = render(
            CliOutput::facet(example_output().value, None),
            OutputFormat::Csv,
        );
        assert!(rendered.contains("example"));
        assert!(rendered.contains('3'));
    }

    #[test]
    fn renders_text() {
        let rendered = render(
            CliOutput::facet(example_output().value, None),
            OutputFormat::Text,
        );
        assert!(rendered.contains("example"));
    }

    #[test]
    fn renders_flat_rows_as_csv() {
        let rendered = render(
            CliOutput::facet_rows(example_rows_output().rows, None),
            OutputFormat::Csv,
        );
        assert_eq!(rendered, "first,1\nsecond,2\n");
    }

    #[test]
    fn renders_flat_rows_as_json_and_text() {
        let json = render(
            CliOutput::facet_rows(example_rows_output().rows, None),
            OutputFormat::Json,
        );
        let text = render(
            CliOutput::facet_rows(example_rows_output().rows, None),
            OutputFormat::Text,
        );
        for rendered in [json, text] {
            assert!(rendered.contains("first"));
            assert!(rendered.contains("second"));
        }
    }
}
