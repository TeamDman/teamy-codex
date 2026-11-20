use super::AppServerTurnFinalStatus;
use super::AppServerTurnOutcome;
use super::MAX_MESSAGES_PER_PHASE;
use super::wire::AppServerCompletedTurn;
use super::wire::AppServerItemCompletedNotification;
use super::wire::AppServerTurnCompletedNotification;
use eyre::Context;
use eyre::ContextCompat;
use eyre::bail;
use facet_json::RawJson;

const MAX_FINAL_MESSAGE_BYTES: usize = 64 * 1024;

pub(super) struct AppServerTurnAccumulator {
    pub(super) thread_id: String,
    pub(super) turn_id: Option<String>,
    pub(super) completion: Option<AppServerCompletedTurn>,
    last_message: Option<(String, String, bool)>,
    events_seen: u32,
    pub(super) requests_declined: u32,
}

impl AppServerTurnAccumulator {
    pub(super) fn new(thread_id: &str) -> Self {
        Self {
            thread_id: thread_id.to_owned(),
            turn_id: None,
            completion: None,
            last_message: None,
            events_seen: 0,
            requests_declined: 0,
        }
    }

    pub(super) fn bind_turn_id(&mut self, turn_id: &str) -> eyre::Result<()> {
        self.turn_id = Some(turn_id.to_owned());
        if self
            .completion
            .as_ref()
            .is_some_and(|completion| completion.id != turn_id)
        {
            bail!("turn/completed referred to a different turn");
        }
        Ok(())
    }

    pub(super) fn observe(
        &mut self,
        method: &str,
        params: Option<&RawJson<'_>>,
    ) -> eyre::Result<()> {
        self.events_seen = self
            .events_seen
            .checked_add(1)
            .context("app-server event count overflow")?;
        if self.events_seen > MAX_MESSAGES_PER_PHASE {
            bail!("app-server turn emitted too many events");
        }
        match method {
            "turn/completed" => {
                let params = params.context("turn/completed omitted params")?;
                let event: AppServerTurnCompletedNotification =
                    facet_json::from_str(params.as_str())
                        .wrap_err("invalid turn/completed event")?;
                if event.thread_id == self.thread_id {
                    if self.completion.is_some() {
                        bail!("duplicate turn/completed event");
                    }
                    if self
                        .turn_id
                        .as_ref()
                        .is_some_and(|turn_id| *turn_id != event.turn.id)
                    {
                        bail!("turn/completed referred to a different turn");
                    }
                    self.completion = Some(event.turn);
                }
            }
            "item/completed" => {
                let params = params.context("item/completed omitted params")?;
                let event: AppServerItemCompletedNotification =
                    facet_json::from_str(params.as_str())
                        .wrap_err("invalid item/completed event")?;
                if event.thread_id == self.thread_id
                    && event.item.kind == "agentMessage"
                    && let Some(text) = event.item.text
                {
                    if text.len() > MAX_FINAL_MESSAGE_BYTES {
                        bail!("agent final message exceeds size limit");
                    }
                    let is_final = event.item.phase.as_deref() == Some("final_answer");
                    if is_final
                        || event.item.phase.is_none()
                            && !self
                                .last_message
                                .as_ref()
                                .is_some_and(|(_, _, was_final)| *was_final)
                    {
                        self.last_message = Some((event.turn_id, text, is_final));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn into_outcome(self) -> eyre::Result<AppServerTurnOutcome> {
        let turn_id = self
            .turn_id
            .context("turn/start did not return a turn id")?;
        let completion = self.completion.context("turn/completed was not received")?;
        let status = match completion.status.as_str() {
            "completed" => AppServerTurnFinalStatus::Completed,
            "interrupted" => AppServerTurnFinalStatus::Interrupted,
            "failed" => AppServerTurnFinalStatus::Failed,
            other => {
                bail!("invalid terminal turn status: {other}");
            }
        };
        let error_message = completion.error.map(|error| error.message);
        if status == AppServerTurnFinalStatus::Failed && error_message.is_none() {
            bail!("failed turn omitted error details");
        }
        let final_message = self
            .last_message
            .and_then(|(message_turn_id, text, _)| (message_turn_id == turn_id).then_some(text));
        Ok(AppServerTurnOutcome {
            thread_id: self.thread_id,
            turn_id,
            status,
            error_message,
            final_message,
            events_seen: self.events_seen,
            requests_declined: self.requests_declined,
        })
    }
}
