use super::usage_history_scan_candidate::UsageHistoryScanCandidate;
use crate::usage::records::UsageRecord;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct UsageHistoryNativeRecords {
    pub unique: BTreeMap<String, UsageRecord>,
    pub modern: usize,
    pub legacy: usize,
    pub duplicates: usize,
    pub suppressed: usize,
    pub attribution_conflicts: usize,
}

impl UsageHistoryNativeRecords {
    pub fn deduplicate(candidates: Vec<UsageHistoryScanCandidate>) -> eyre::Result<Self> {
        let modern_turns = candidates
            .iter()
            .filter(|c| c.modern)
            .map(|c| (c.record.thread_id.clone(), c.turn.clone()))
            .collect::<BTreeSet<_>>();
        let mut result = Self::default();
        for UsageHistoryScanCandidate {
            record,
            turn,
            modern,
        } in candidates
        {
            if !modern && modern_turns.contains(&(record.thread_id.clone(), turn)) {
                result.suppressed += 1;
                continue;
            }
            if let Some(old) = result.unique.get_mut(&record.response_id) {
                if old.tokens != record.tokens || old.thread_id != record.thread_id {
                    eyre::bail!("conflicting native response identity; refusing to double-count");
                }
                if old.effective_model != record.effective_model
                    || old.effective_effort != record.effective_effort
                {
                    old.effective_model = None;
                    old.effective_effort = None;
                    result.attribution_conflicts += 1;
                }
                if old.completed_at.is_empty() && !record.completed_at.is_empty() {
                    record.completed_at.clone_into(&mut old.completed_at);
                }
                result.duplicates += 1;
                continue;
            }
            if modern {
                result.modern += 1;
            } else {
                result.legacy += 1;
            }
            result.unique.insert(record.response_id.clone(), record);
        }
        Ok(result)
    }
}
