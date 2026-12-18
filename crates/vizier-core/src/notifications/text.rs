//! The one place notification wording is written (`specs/029-webui-notifications/
//! contracts/notification-sources.md`). Every sentence is built from stored facts — a task
//! title, a journal count, a job kind and state, an integration name and action, a reply count —
//! never from model output, a secret or an integration setting value.

use crate::schema::{
    EventAction, IntegrationFamily, NotificationTone, TaskRunState,
    agent_change::{AgentChange, AgentChangeAction},
};

/// `{who} added {what}.` and friends, as the old feed worded it.
pub fn changed(action: EventAction) -> &'static str {
    match action {
        EventAction::Created => "added",
        EventAction::Edited => "changed",
        EventAction::Enabled => "switched on",
        EventAction::Disabled => "switched off",
        EventAction::Deleted => "deleted",
        EventAction::Unlinked => "unlinked",
        EventAction::GrantOn => "let the agent manage its own",
        EventAction::GrantOff => "stopped the agent managing its own",
        EventAction::Connected => "connected",
        EventAction::Disconnected => "disconnected",
    }
}

/// The integrations page a family lives on.
pub fn integrations_page(family: IntegrationFamily) -> &'static str {
    match family {
        IntegrationFamily::Channel => "channels",
        IntegrationFamily::Addon => "addons",
        IntegrationFamily::Mcp => "mcp",
    }
}

pub fn integration_changed(actor: &str, action: EventAction, name: &str) -> String {
    let what = match action {
        EventAction::GrantOn | EventAction::GrantOff => format!("{name} integrations"),
        _ => name.to_string(),
    };
    format!("{actor} {} {what}.", changed(action))
}

/// A self-management grant switched on or off: `{who} let the agent manage its own mcp
/// integrations.`
pub fn integration_grant(actor: &str, family: IntegrationFamily, on: bool) -> String {
    let verb = if on {
        "let the agent manage its own"
    } else {
        "stopped the agent managing its own"
    };
    format!("{actor} {verb} {} integrations.", family.as_str())
}

/// A task run that ended, or `None` while it is still running.
pub fn task_run(title: &str, state: TaskRunState) -> Option<(String, NotificationTone)> {
    let (what, tone) = match state {
        TaskRunState::Answered => ("answered", NotificationTone::Default),
        TaskRunState::NoResponse => ("ended without an answer", NotificationTone::Failed),
        TaskRunState::Interrupted => ("was interrupted", NotificationTone::Failed),
        TaskRunState::Running => return None,
    };
    Some((format!("Task “{title}” {what}."), tone))
}

pub fn dream(reviewed: u64) -> String {
    match reviewed {
        1 => "Dreamed: reviewed 1 journal entry.".to_string(),
        n => format!("Dreamed: reviewed {n} journal entries."),
    }
}

pub const DREAM_FAILED: &str = "A dream stopped before it finished.";

/// A detached script reached a final state. A cancelled one says nothing: the agent
/// cancelled it and is told so in its own turn.
pub fn background_work(
    intent: &str,
    state: crate::schema::DetachedScriptState,
) -> Option<(String, NotificationTone)> {
    use crate::schema::DetachedScriptState as S;
    let (outcome, tone) = match state {
        S::Succeeded => ("finished", NotificationTone::Success),
        S::Failed => ("failed", NotificationTone::Failed),
        S::TimedOut => ("ran out of time", NotificationTone::Failed),
        S::Interrupted => ("was interrupted by a restart", NotificationTone::Failed),
        S::Running | S::Cancelled => return None,
    };
    let intent = intent.trim().trim_end_matches('.');
    let what = if intent.is_empty() {
        "Background work".to_string()
    } else {
        let mut chars = intent.chars();
        let first: String = chars.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        format!("{first}{}", chars.as_str())
    };
    Some((format!("{what}: {outcome}."), tone))
}

/// A WebUI conversation's reply, for the person whose conversation it is.
pub fn app_driver_lost(app: &str, agent: &str) -> String {
    format!("{app} has no driver: {agent} was deleted")
}

/// `carol changed Research through Steward.` Names only.
pub fn agent_changed(change: &AgentChange) -> String {
    use AgentChangeAction as Action;
    let (who, agent, via) = (&change.asked_by_name, &change.agent_name, &change.via_agent_name);
    let integration = change.target.as_deref().unwrap_or("an integration");
    let what = match change.action {
        Action::Created => format!("created {agent}"),
        Action::Edited => format!("changed {agent}"),
        Action::Deleted => format!("deleted {agent}"),
        Action::IntegrationAdded => format!("added {integration} to {agent}"),
        Action::IntegrationEdited => format!("changed {integration} on {agent}"),
        Action::IntegrationRemoved => format!("removed {integration} from {agent}"),
    };
    format!("{who} {what} through {via}.")
}

pub fn app_schedule_failed(app: &str, schedule: &str, reason: &str) -> String {
    format!("{app}: the {schedule} schedule failed: {reason}")
}

pub fn chat_replied() -> &'static str {
    "Replied in your conversation."
}

pub fn agent_ready(name: &str) -> String {
    format!("{name} is ready.")
}

pub fn agent_start_failed(error: &str, retry_secs: Option<i64>) -> String {
    let retry = retry_secs
        .map(|s| format!(" Retrying in {}s.", s.max(0)))
        .unwrap_or_default();
    let error = error.trim_end_matches('.');
    format!("Failed to start: {error}.{retry}")
}

pub fn task_href(agent_id: &str, slug: &str, run_id: i64) -> String {
    format!("/{agent_id}/tasks?task={slug}&run={run_id}")
}

pub fn dream_href(agent_id: &str, cycle_id: &str) -> String {
    format!("/{agent_id}/learning?cycle={cycle_id}")
}

pub fn chat_href(agent_id: &str) -> String {
    format!("/{agent_id}/chat")
}

pub fn config_href(agent_id: &str) -> String {
    format!("/{agent_id}/config")
}

pub fn integrations_href(agent_id: &str, family: IntegrationFamily) -> String {
    format!("/{agent_id}/integrations/{}", integrations_page(family))
}

pub fn trigger_href(agent_id: &str, slug: &str, run_id: Option<i64>) -> String {
    match run_id {
        Some(run) => format!("/{agent_id}/triggers?trigger={slug}&run={run}"),
        None => format!("/{agent_id}/triggers?trigger={slug}"),
    }
}

pub fn trigger_result(title: &str) -> String {
    format!("Trigger \u{201c}{title}\u{201d} reported")
}

pub fn trigger_run_failed(title: &str) -> String {
    format!("Trigger \u{201c}{title}\u{201d}: a run did not finish")
}

pub fn trigger_summary(title: &str, unimportant: usize, quiet: usize) -> String {
    format!(
        "Trigger \u{201c}{title}\u{201d}: {unimportant} unimportant event(s), {quiet} run(s) with nothing to report"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_runs_say_how_they_ended_and_only_running_is_silent() {
        assert_eq!(
            task_run("Morning digest", TaskRunState::Answered),
            Some((
                "Task “Morning digest” answered.".into(),
                NotificationTone::Default
            ))
        );
        assert_eq!(
            task_run("Morning digest", TaskRunState::NoResponse),
            Some((
                "Task “Morning digest” ended without an answer.".into(),
                NotificationTone::Failed
            ))
        );
        assert_eq!(
            task_run("Morning digest", TaskRunState::Interrupted),
            Some((
                "Task “Morning digest” was interrupted.".into(),
                NotificationTone::Failed
            ))
        );
        assert_eq!(task_run("Morning digest", TaskRunState::Running), None);
    }

    #[test]
    fn dreams_are_singular_or_plural() {
        assert_eq!(dream(1), "Dreamed: reviewed 1 journal entry.");
        assert_eq!(dream(4), "Dreamed: reviewed 4 journal entries.");
    }

    #[test]
    fn background_work_speaks_once_it_is_over_and_not_when_cancelled() {
        use crate::schema::DetachedScriptState as S;
        assert_eq!(
            background_work("check the vendor pages.", S::Succeeded),
            Some(("Check the vendor pages: finished.".into(), NotificationTone::Success))
        );
        assert_eq!(background_work("", S::Failed).unwrap().0, "Background work: failed.");
        assert!(background_work("x", S::Cancelled).is_none());
        assert!(background_work("x", S::Running).is_none());
    }

    #[test]
    fn integration_wording_reads_as_a_sentence() {
        assert_eq!(
            integration_changed("ana", EventAction::Created, "Work Discord"),
            "ana added Work Discord."
        );
        assert_eq!(
            integration_changed("scribe", EventAction::GrantOn, "mcp"),
            "scribe let the agent manage its own mcp integrations."
        );
        assert_eq!(
            integration_grant("ana", IntegrationFamily::Mcp, false),
            "ana stopped the agent managing its own mcp integrations."
        );
    }

    #[test]
    fn start_failure_keeps_the_error_and_optional_retry() {
        assert_eq!(
            agent_start_failed("bad key", Some(2)),
            "Failed to start: bad key. Retrying in 2s."
        );
        assert_eq!(
            agent_start_failed("bad key.", None),
            "Failed to start: bad key."
        );
    }

    #[test]
    fn hrefs_point_at_their_destinations() {
        assert_eq!(task_href("a", "brief", 812), "/a/tasks?task=brief&run=812");
        assert_eq!(dream_href("a", "c1"), "/a/learning?cycle=c1");
        assert_eq!(integrations_href("a", IntegrationFamily::Addon), "/a/integrations/addons");
        assert_eq!(config_href("a"), "/a/config");
    }

    /// A reply notifies with a fixed sentence, built from nothing the turn handled: a notification
    /// has no route by which a supplied value could reach it (US5 #4).
    #[test]
    fn a_chat_reply_notification_carries_no_content() {
        assert_eq!(chat_replied(), "Replied in your conversation.");
    }
}
