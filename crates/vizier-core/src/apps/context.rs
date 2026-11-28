//! The per-turn app context (`specs/071-agent-apps` research D7): resolved once when a turn of
//! an app conversation starts, then used by the system prompt and the app tools.

use std::sync::Arc;

use super::{AppTurnContext, access, turn::Report};
use crate::{dependencies::VizierDependencies, schema::VizierSession, storage::app::AppStorage};

/// The app of this session, when apps are on, the session is an app conversation, its agent is
/// the app's driver, and the person may still use that agent. Re-checked every turn (FR-026).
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
    Some(Arc::new(AppTurnContext {
        app,
        manifest,
        tables,
        // The requirement check of a driver arrives with driver switching (US4).
        report: Report::default(),
        tab_open,
        can_edit: true,
        service: Some(apps.clone()),
    }))
}
