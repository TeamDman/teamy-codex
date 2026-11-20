use super::ActiveThreadsArchiveFilter;
use super::ActiveThreadsReport;
use super::ActiveThreadsReportCoverage;
use super::ActiveThreadsReportLatestCommand;
use super::ActiveThreadsReportThread;
use super::ActiveThreadsRequest;
use super::wire::LoadedThreadListPage;
use super::wire::LoadedThreadListParams;
use super::wire::ThreadHistoryPageParams;
use super::wire::ThreadItemsPage;
use super::wire::ThreadListPage;
use super::wire::ThreadListParams;
use super::wire::ThreadReadParams;
use super::wire::ThreadReadResponse;
use super::wire::ThreadRuntimeStatus;
use super::wire::ThreadSummary;
use super::wire::ThreadTurnsPage;
use crate::codex_app_server_stdio::AppServerStdio;
use eyre::bail;
use std::collections::HashSet;
use std::io::BufRead;
use std::io::Write;

const PAGE_LIMIT: u32 = 100;
const MAX_PAGES: usize = 100;
const MAX_HISTORY_PAGES: usize = 4;

/// Inspect metadata and bounded command history through supported RPCs only.
///
/// # Errors
/// Returns an error on invalid requests or a failed metadata query.
pub fn inspect<R: BufRead, W: Write>(
    client: &mut AppServerStdio<R, W>,
    request: &ActiveThreadsRequest,
) -> eyre::Result<ActiveThreadsReport> {
    if request.limit == Some(0) {
        bail!("--limit must be greater than zero");
    }
    let mut report = ActiveThreadsReport {
        data: vec![],
        coverage: ActiveThreadsReportCoverage::new(request.isolated),
    };
    collect_persisted(client, request, &mut report)?;
    // Loaded sessions may be ephemeral or absent from persisted/sidebar metadata.
    if !request.isolated
        && request.archive_filter != ActiveThreadsArchiveFilter::Archived
        && enrich_loaded(client, &mut report).is_err()
    {
        report.coverage.complete = false;
        report
            .coverage
            .issues
            .push("loaded-session RPC unavailable; persisted metadata only".into());
    }
    let mut seen_ids = HashSet::new();
    report
        .data
        .retain(|thread| seen_ids.insert(thread.id.clone()));
    report.coverage.unknown_threads = report
        .data
        .iter()
        .filter(|thread| thread.status == "unknown")
        .count();
    if request.active_only {
        report.data.retain(|thread| is_active(&thread.status));
    }
    report.data.sort_by(|a, b| {
        b.last_activity_ms
            .cmp(&a.last_activity_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    if let Some(limit) = request.limit {
        report.coverage.truncated = report.data.len().saturating_sub(limit);
        report.data.truncate(limit);
        if report.coverage.truncated > 0 {
            report.coverage.complete = false;
        }
    }
    enrich_history(client, &mut report);
    if report.coverage.unknown_threads > 0 {
        report.coverage.complete = false;
        report
            .coverage
            .issues
            .push("unloaded or unrecognized statuses remain unknown; excluded by --active".into());
    }
    Ok(report)
}

fn collect_persisted<R: BufRead, W: Write>(
    client: &mut AppServerStdio<R, W>,
    request: &ActiveThreadsRequest,
    report: &mut ActiveThreadsReport,
) -> eyre::Result<()> {
    let archives = match request.archive_filter {
        ActiveThreadsArchiveFilter::NonArchived => vec![false],
        ActiveThreadsArchiveFilter::Archived => vec![true],
        ActiveThreadsArchiveFilter::All => vec![false, true],
    };
    for archived in archives {
        let mut cursor = None;
        let mut seen = HashSet::new();
        for page_index in 0..MAX_PAGES {
            let page: ThreadListPage = client.observe_rpc(
                "thread/list",
                ThreadListParams {
                    limit: PAGE_LIMIT,
                    cursor: cursor.as_deref(),
                    source_kinds: vec![
                        "cli",
                        "vscode",
                        "exec",
                        "appServer",
                        "subAgent",
                        "subAgentReview",
                        "subAgentCompact",
                        "subAgentThreadSpawn",
                        "subAgentOther",
                        "unknown",
                    ],
                    use_state_db_only: true,
                    archived,
                },
            )?;
            if page.data.len() > PAGE_LIMIT as usize {
                bail!("thread/list exceeded page limit");
            }
            for thread in page.data {
                report.data.push(project_thread(thread, request.isolated));
            }
            cursor = page.next_cursor;
            let Some(next) = cursor.as_ref() else {
                break;
            };
            if !seen.insert(next.clone()) {
                bail!("thread/list repeated a cursor");
            }
            if page_index + 1 == MAX_PAGES {
                report.coverage.complete = false;
                report
                    .coverage
                    .issues
                    .push("thread pagination capped at 100 pages".into());
            }
        }
    }
    Ok(())
}

fn enrich_history<R: BufRead, W: Write>(
    client: &mut AppServerStdio<R, W>,
    report: &mut ActiveThreadsReport,
) {
    for thread in &mut report.data {
        if let Ok(page) = client.observe_rpc::<_, ThreadTurnsPage>(
            "thread/turns/list",
            ThreadHistoryPageParams {
                thread_id: &thread.id,
                cursor: None,
                limit: 1,
                sort_direction: "desc",
            },
        ) {
            thread.latest_turn_status = page.data.first().map(|turn| clean_text(&turn.status, 40));
        }
        match latest_command(client, &thread.id) {
            Ok((command, availability)) => {
                thread.latest_command = command;
                thread.latest_command_availability = availability.into();
            }
            Err(_) => {
                thread.latest_command_availability =
                    "unavailable: history RPC rejected or unsupported".into();
            }
        }
    }
}

fn project_thread(thread: ThreadSummary, isolated: bool) -> ActiveThreadsReportThread {
    ActiveThreadsReportThread {
        status: project_status(thread.status.as_ref(), isolated),
        id: thread.id,
        title: clean_text(thread.name.as_deref().unwrap_or("(untitled)"), 200),
        last_activity_ms: [thread.created_at, thread.updated_at, thread.recency_at]
            .into_iter()
            .flatten()
            .max()
            .and_then(|v| v.checked_mul(1000)),
        observed_at_ms: chrono::Utc::now().timestamp_millis(),
        latest_command: None,
        latest_turn_status: None,
        latest_command_availability: "unavailable".into(),
    }
}

fn enrich_loaded<R: BufRead, W: Write>(
    client: &mut AppServerStdio<R, W>,
    report: &mut ActiveThreadsReport,
) -> eyre::Result<()> {
    let mut cursor = None;
    let mut seen = HashSet::new();
    for _ in 0..MAX_PAGES {
        let page: LoadedThreadListPage = client.observe_rpc(
            "thread/loaded/list",
            LoadedThreadListParams {
                limit: PAGE_LIMIT,
                cursor: cursor.as_deref(),
            },
        )?;
        if page.data.len() > PAGE_LIMIT as usize {
            bail!("loaded list exceeded page limit");
        }
        for id in page.data {
            match client.observe_rpc::<_, ThreadReadResponse>(
                "thread/read",
                ThreadReadParams {
                    thread_id: &id,
                    include_turns: false,
                },
            ) {
                Ok(response) if response.thread.id == id => {
                    let row = project_thread(response.thread, false);
                    if let Some(existing) = report.data.iter_mut().find(|thread| thread.id == id) {
                        *existing = row;
                    } else {
                        report.data.push(row);
                    }
                }
                _ => {
                    report.coverage.complete = false;
                    report
                        .coverage
                        .issues
                        .push("one loaded-session metadata read failed; status unknown".into());
                    if let Some(row) = report.data.iter_mut().find(|thread| thread.id == id) {
                        row.status = "unknown".into();
                    } else {
                        report.data.push(ActiveThreadsReportThread {
                            id,
                            title: "(unavailable)".into(),
                            status: "unknown".into(),
                            last_activity_ms: None,
                            observed_at_ms: chrono::Utc::now().timestamp_millis(),
                            latest_command: None,
                            latest_turn_status: None,
                            latest_command_availability: "unavailable".into(),
                        });
                    }
                }
            }
        }
        cursor = page.next_cursor;
        let Some(next) = cursor.as_ref() else {
            return Ok(());
        };
        if !seen.insert(next.clone()) {
            bail!("loaded list repeated a cursor");
        }
    }
    bail!("loaded pagination capped");
}

fn latest_command<R: BufRead, W: Write>(
    client: &mut AppServerStdio<R, W>,
    id: &str,
) -> eyre::Result<(Option<ActiveThreadsReportLatestCommand>, &'static str)> {
    let mut cursor = None;
    let mut seen = HashSet::new();
    for _ in 0..MAX_HISTORY_PAGES {
        let page: ThreadItemsPage = client.observe_rpc(
            "thread/items/list",
            ThreadHistoryPageParams {
                thread_id: id,
                cursor: cursor.as_deref(),
                limit: PAGE_LIMIT,
                sort_direction: "desc",
            },
        )?;
        if page.data.len() > PAGE_LIMIT as usize {
            bail!("history exceeded page limit");
        }
        // Descending canonical item order is authoritative even when timestamps are absent.
        for entry in page.data {
            if entry.item.kind == "commandExecution" {
                let Some(command) = entry.item.command else {
                    return Ok((None, "unavailable: command field absent"));
                };
                return Ok((
                    Some(ActiveThreadsReportLatestCommand {
                        id: entry.item.id,
                        display: safe_command(&command),
                        status: entry.item.status,
                        started_at_ms: entry.started_at_ms,
                        arguments_redacted: true,
                    }),
                    "available",
                ));
            }
        }
        cursor = page.next_cursor;
        let Some(next) = cursor.as_ref() else {
            return Ok((None, "none recorded"));
        };
        if !seen.insert(next.clone()) {
            bail!("history repeated a cursor");
        }
    }
    Ok((None, "unavailable: history search capped at 400 items"))
}

fn project_status(status: Option<&ThreadRuntimeStatus>, isolated: bool) -> String {
    if isolated {
        return "unknown".into();
    }
    let Some(status) = status else {
        return "unknown".into();
    };
    match status.kind.as_str() {
        "active" => {
            let flags = status.active_flags.as_deref().unwrap_or_default();
            if flags.iter().any(|v| v == "waitingOnApproval") {
                "waiting_approval"
            } else if flags.iter().any(|v| v == "waitingOnUserInput") {
                "waiting_input"
            } else if flags
                .iter()
                .all(|v| matches!(v.as_str(), "waitingOnApproval" | "waitingOnUserInput"))
            {
                "running"
            } else {
                "unknown"
            }
        }
        "idle" => "idle",
        "systemError" => "system_error",
        // NotLoaded is not evidence of idle or completion in another runtime.
        _ => "unknown",
    }
    .into()
}

#[must_use]
pub fn is_active(status: &str) -> bool {
    matches!(status, "running" | "waiting_approval" | "waiting_input")
}

/// Fail closed: arbitrary scripts and all argument values are withheld.
#[must_use]
pub fn safe_command(command: &str) -> String {
    let mut words = command.split_whitespace();
    let executable = words.next().unwrap_or_default();
    let allowed = [
        "cargo",
        "git",
        "rg",
        "rustc",
        "rustup",
        "pwsh",
        "powershell",
        "python",
        "python3",
        "uv",
        "node",
        "npm",
        "codex",
        "teamy-codex",
    ];
    if !allowed.contains(&executable) {
        return "[command withheld; arguments redacted]".into();
    }
    let verb = words.next().unwrap_or_default();
    let safe_verb = match executable {
        "cargo" => ["test", "build", "check", "clippy", "fmt"].contains(&verb),
        "git" => ["status", "diff", "log", "show"].contains(&verb),
        _ => false,
    };
    if safe_verb {
        format!("{executable} {verb} [arguments redacted]")
    } else {
        format!("{executable} [arguments redacted]")
    }
}

#[must_use]
pub fn clean_text(text: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    let mut used = 0;
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take_while(|c| {
            used += c.width().unwrap_or(0);
            used <= width
        })
        .collect()
}

#[cfg(test)]
#[path = "inspect_tests.rs"]
mod tests;
