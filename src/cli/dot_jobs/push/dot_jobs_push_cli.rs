use super::dot_push_batch_receipt::DotPushBatchReceipt;
use super::dot_push_result::DotPushResult;
use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use eyre::Context;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use figue as args;
use std::env;
use std::io::IsTerminal;
use std::io::Read;
use std::io::{self};
use std::path::PathBuf;
use std::time::Duration;
use teamy_cancellation::CancellationScope;
use teamy_dot_bridge_protocol::ExcerptState;
use teamy_dot_bridge_protocol::MAX_EXCERPT_BYTES;
use teamy_dot_bridge_protocol::Receipt;
use teamy_dot_bridge_protocol::RelayState;
use teamy_dot_bridge_protocol::SubmitExcerpt;
use teamy_dot_bridge_protocol::managed;
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use uuid::Uuid;

const PUSH_RPC_TIMEOUT: Duration = Duration::from_secs(45);

/// Push text directly to the verified private Dot chat through the running local relay.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsPushArgs {
    /// Message text to send. Omit to read UTF-8 text from piped standard input.
    #[facet(args::positional)]
    #[arbitrary(default)]
    text: Option<String>,
    /// Canonical routing UUID. Defaults to the connection selected by config set.
    #[facet(args::named)]
    #[arbitrary(default)]
    connection: Option<String>,
    /// Alternate settings directory for isolated relay state.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
    /// Optional canonical session UUID for grouping multiple sequential CLI pushes.
    #[facet(args::named)]
    #[arbitrary(default)]
    session: Option<String>,
    /// Starting positive sequence number (defaults to 1).
    #[facet(args::named)]
    #[arbitrary(default)]
    sequence: Option<u32>,
}

impl DotJobsPushArgs {
    pub(crate) async fn invoke(self, cancellation: CancellationScope) -> eyre::Result<CliOutput> {
        let start_sequence = self.sequence.unwrap_or(1);
        ensure!(start_sequence >= 1, "--sequence must be at least 1");

        let session_id = match self.session {
            Some(value) => managed::parse_id(&value)?,
            None => Uuid::new_v4(),
        };

        let raw_text = match self.text {
            Some(text) => text,
            None => read_stdin_utf8().await?,
        };
        let chunks = split_utf8_chunks(&raw_text, MAX_EXCERPT_BYTES);
        ensure!(!chunks.is_empty(), "message text cannot be empty");

        let chunk_count =
            u32::try_from(chunks.len()).wrap_err("message exceeds u32 sequence capacity")?;
        let last_offset = chunk_count.saturating_sub(1);
        ensure!(
            start_sequence.checked_add(last_offset).is_some(),
            "sequence number would overflow u32 across {} chunks",
            chunks.len()
        );

        let root_dir = lifecycle::root_dir(self.config_dir)?;
        let id = lifecycle::connection_in(&root_dir, self.connection.as_deref())?;
        let paired = managed::probe_in(&root_dir, id, &env::current_exe()?)
            .await
            .map_err(|state| {
                eyre!(
                    "local Dot relay is not connected ({state:?}); start and connect the relay first"
                )
            })?;
        ensure!(
            paired.status.state == RelayState::DeliveryReady,
            "Dot relay is not delivery ready (state: {:?}, wake: {:?}); ensure the tunnel is online and recipient is verified",
            paired.status.state,
            paired.status.wake
        );

        let session_str = session_id.to_string();
        let mut batches = Vec::with_capacity(chunks.len());
        for (index, chunk) in chunks.into_iter().enumerate() {
            cancellation.bail_if_cancelled()?;
            let offset = u32::try_from(index).wrap_err("batch index overflowed u32")?;
            let sequence = start_sequence
                .checked_add(offset)
                .ok_or_else(|| eyre!("sequence number overflowed u32"))?;
            let batch_id = Uuid::new_v4().to_string();
            let excerpt = SubmitExcerpt {
                batch_id: batch_id.clone(),
                session_id: session_str.clone(),
                sequence,
                text: chunk,
            };
            let receipt = tokio::select! {
                () = cancellation.cancelled() => {
                    cancellation.bail_if_cancelled()?;
                    bail!("Dot push cancelled");
                }
                result = timeout(
                    PUSH_RPC_TIMEOUT,
                    paired.client.submit_excerpt(paired.pairing.clone(), excerpt),
                ) => result
                    .wrap_err_with(|| format!("timed out pushing batch {sequence} ({batch_id})"))?
                    .map_err(|error| eyre!("push RPC failed for batch {sequence} ({batch_id}): {error:?}"))?,
            };
            match receipt {
                Receipt::Accepted(ExcerptState::DeliveryFailed) => {
                    bail!(
                        "Dot webhook delivery failed for batch {sequence} ({batch_id}); verify the tunnel and listener"
                    );
                }
                Receipt::Accepted(state) => {
                    batches.push(DotPushBatchReceipt {
                        batch_id,
                        sequence,
                        state,
                    });
                }
                Receipt::Rejected(reason) => {
                    bail!("Dot relay rejected batch {sequence} ({batch_id}): {reason:?}");
                }
            }
        }

        Ok(CliOutput::facet(
            DotPushResult {
                session_id: session_str,
                batches,
            },
            None,
        ))
    }
}

async fn read_stdin_utf8() -> eyre::Result<String> {
    spawn_blocking(|| {
        let stdin = io::stdin();
        if stdin.is_terminal() {
            bail!("provide message text as an argument or pipe UTF-8 text on standard input");
        }
        let mut text = String::new();
        stdin
            .lock()
            .read_to_string(&mut text)
            .wrap_err("could not read UTF-8 message text from standard input")?;
        Ok(text)
    })
    .await
    .wrap_err("stdin reader task failed")?
}

fn split_utf8_chunks(input: &str, max_bytes: usize) -> Vec<String> {
    let mut rest = input.trim();
    if rest.is_empty() || max_bytes == 0 {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    while !rest.is_empty() {
        if rest.len() <= max_bytes {
            if !rest.trim().is_empty() {
                chunks.push(rest.to_owned());
            }
            break;
        }
        let mut boundary = max_bytes;
        while boundary > 0 && !rest.is_char_boundary(boundary) {
            boundary -= 1;
        }
        if boundary == 0 {
            break;
        }
        let window = &rest[..boundary];
        let preferred_min = boundary / 2;
        let split_at = window
            .rfind('\n')
            .filter(|&pos| pos >= preferred_min)
            .map(|pos| pos + 1)
            .or_else(|| {
                window
                    .rfind(|ch: char| ch.is_ascii_whitespace())
                    .filter(|&pos| pos >= preferred_min)
                    .map(|pos| pos + 1)
            })
            .unwrap_or(boundary);
        let (head, tail) = rest.split_at(split_at);
        let chunk = head.trim();
        if !chunk.is_empty() {
            chunks.push(chunk.to_owned());
        }
        rest = tail.trim_start_matches(['\r', '\n']);
        if rest.trim().is_empty() {
            break;
        }
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_unicode_and_multiline_text_without_exceeding_limit() {
        assert_eq!(split_utf8_chunks("   \n\t ", MAX_EXCERPT_BYTES).len(), 0);
        assert_eq!(
            split_utf8_chunks("  hello dot  ", MAX_EXCERPT_BYTES),
            vec!["hello dot"]
        );

        let emoji_run = "🦀".repeat(700);
        let chunks = split_utf8_chunks(&emoji_run, MAX_EXCERPT_BYTES);
        assert!(chunks.len() >= 2);
        for chunk in &chunks {
            assert!(chunk.len() <= MAX_EXCERPT_BYTES);
            assert_ne!(chunk.trim(), "");
        }
        assert_eq!(chunks.concat(), emoji_run);

        let lines: Vec<String> = (1..=120)
            .map(|idx| format!("line {idx:03}: build artifact verified"))
            .collect();
        let joined = lines.join("\n");
        let multiline_chunks = split_utf8_chunks(&joined, MAX_EXCERPT_BYTES);
        assert!(multiline_chunks.len() >= 2);
        for chunk in &multiline_chunks {
            assert!(chunk.len() <= MAX_EXCERPT_BYTES);
        }
        assert_eq!(multiline_chunks.join("\n"), joined);
    }
}
