//! The per-turn app context: resolved once when a turn of
//! an app conversation starts, then used by the system prompt and the app tools.

use std::sync::Arc;

use super::{AppTurnContext, access, functions, requirements};
use crate::{dependencies::VizierDependencies, schema::VizierSession, storage::app::AppStorage};

/// The app of this session, when apps are on, the session is an app conversation, its agent is
/// the app's driver, and the person may still use that agent. Re-checked every turn.
pub async fn for_turn(
    deps: &VizierDependencies,
    session: &VizierSession,
) -> Option<Arc<AppTurnContext>> {
    let app_id = session.1.app_id()?;
    let apps = deps.apps.as_ref()?;
    let app = match deps.storage.get_app(app_id).await {
        Ok(app) => app?,
        Err(e) => {
            tracing::warn!(app_id, "could not read the app: {e}");
            return None;
        }
    };
    let app = access::app_of_session(&deps.storage, session, app).await?;
    let manifest = match apps.manifest(&app, app.current_version).await {
        Ok(manifest) => manifest?,
        Err(e) => {
            tracing::warn!(app_id, "could not read the app's manifest: {e}");
            return None;
        }
    };
    let tables = apps.tables(&app.id).await.unwrap_or_else(|e| {
        tracing::warn!(app_id, "could not list the app's tables: {e}");
        vec![]
    });
    let tab_open = apps.is_open(session);
    let report = requirements::reports(deps, &manifest, std::slice::from_ref(&session.0))
        .await
        .pop()
        .unwrap_or_default();
    let failing = super::schedules::summaries(&deps.storage, &app.id, 0)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(app_id, "could not read the app's schedules: {e}");
            vec![]
        })
        .into_iter()
        .filter_map(|schedule| {
            let episode = schedule.episode?;
            let since = chrono::DateTime::from_timestamp_millis(episode.since)?
                .with_timezone(&chrono::Local);
            Some(format!(
                "{} since {} ({} failures): {}",
                schedule.name,
                crate::time::display(since),
                episode.failures,
                episode.last_reason
            ))
        })
        .collect();
    let staged = match apps.staged(&app).await {
        Ok(Some(staged)) => match apps.staged_summary(&app, &staged).await {
            Ok(summary) => Some(super::staged::staged_line(staged.base_version, &summary)),
            Err(e) => {
                tracing::warn!(app_id, "could not summarise the staged change: {e}");
                None
            }
        },
        Ok(None) => None,
        Err(e) => {
            tracing::warn!(app_id, "could not read the staged change: {e}");
            None
        }
    };
    Some(Arc::new(AppTurnContext {
        failing,
        staged,
        app,
        manifest,
        tables,
        report,
        tab_open,
        can_edit: true,
        service: Some(apps.clone()),
    }))
}
