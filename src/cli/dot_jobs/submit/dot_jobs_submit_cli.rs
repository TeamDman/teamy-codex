use super::super::dot_jobs_cli::REQUEST_BUDGET;
use crate::cli::output::CliOutput;
use crate::dot_jobs::{DotJobClient, MAX_JOB_TEXT_BYTES};
use arbitrary::Arbitrary;
use eyre::{Context, bail, eyre};
use facet::Facet;
use std::io::{self, IsTerminal, Read};

/// Read a UTF-8 prompt from standard input and submit one job.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsSubmitArgs;

impl DotJobsSubmitArgs {
    #[expect(
        clippy::map_err_ignore,
        reason = "The invalid UTF-8 bytes belong to the private prompt"
    )]
    pub(in crate::cli::dot_jobs) async fn invoke(
        self,
        client: &DotJobClient,
    ) -> eyre::Result<CliOutput> {
        let Self = self;
        let stdin = io::stdin();
        if stdin.is_terminal() {
            bail!("provide the Dot job prompt on piped or redirected standard input");
        }

        let mut bytes = Vec::new();
        stdin
            .lock()
            .take((MAX_JOB_TEXT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .wrap_err("failed to read the Dot job prompt")?;
        if bytes.len() > MAX_JOB_TEXT_BYTES {
            bail!("Dot job prompt exceeds {MAX_JOB_TEXT_BYTES} bytes");
        }
        let prompt = String::from_utf8(bytes).map_err(|_| eyre!("Dot job prompt must be UTF-8"))?;
        Ok(CliOutput::facet(
            client.submit(&prompt).await?,
            REQUEST_BUDGET,
        ))
    }
}
