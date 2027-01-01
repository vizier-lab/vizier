//! What the window asks while an app's conversation is open: the tools to declare on its
//! requests with what the app is now, and the calls of those tools. The app is the one the
//! window shows, never one the model names.

use std::sync::Arc;

use anyhow::{Result, anyhow};
use base64::Engine as _;
use serde_json::{Value, json};

use super::{
    host::AppsHost,
    routes::Changed,
    store::{AppStore, UNTITLED},
    tools::{self, Ctx, Upload},
};
use crate::{backend::Backend, ipc::IpcError};

/// An app's conversations are on a WebUI side channel of its own, `vizier-webui-<app id>`.
const CHANNEL: &str = "vizier-webui";

fn failed(e: impl std::fmt::Display) -> IpcError {
    IpcError::other(e.to_string())
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, IpcError> {
    tokio::task::spawn_blocking(work).await.map_err(failed)?.map_err(failed)
}

/// `{tools, category, notes}` for the requests of the app's conversations.
pub async fn declarations(host: &Arc<AppsHost>, backend: &dyn Backend, app_id: &str) -> Result<Value, IpcError> {
    let (host, key, app_id) = (host.clone(), backend.browser_profile_key(), app_id.to_string());
    blocking(move || {
        let store = host.store(&key)?;
        let app = store.get(&app_id)?.ok_or_else(|| anyhow!("app not found"))?;
        Ok(json!({
            "tools": tools::declarations(app.locked),
            "category": { "name": tools::CATEGORY, "description": tools::CATEGORY_DESCRIPTION },
            "notes": notes(&store, &app_id)?,
        }))
    })
    .await
}

/// What the app is now, for the head of the turn.
fn notes(store: &AppStore, app_id: &str) -> Result<Vec<String>> {
    let app = store.get(app_id)?.ok_or_else(|| anyhow!("app not found"))?;
    let version = match (app.current_version, app.latest_version) {
        (0, _) => "a draft with no version yet".to_string(),
        (current, latest) if current == latest => format!("running version {current}"),
        (current, latest) => format!("running version {current} of {latest}"),
    };
    let lock = if app.locked { ", locked by the person" } else { "" };
    let mut notes = vec![format!(
        "The person has the app \"{}\" open beside this chat: {version}{lock}. The app_ tools work on it.",
        app.name
    )];
    if !app.name_by_person && app.name == UNTITLED {
        notes.push("The app has no name yet: suggest a name and icon with app_details.".to_string());
    }
    let tables = store.database(app_id)?.tables()?;
    if !tables.is_empty() {
        let list: Vec<String> = tables.iter().map(|t| format!("{} ({} rows)", t.name, t.rows)).collect();
        notes.push(format!("The app's tables: {}.", list.join(", ")));
    }
    if let Some(staged) = store.staged(app_id)? {
        notes.push(format!(
            "A change is staged on version {}. Nothing of it is saved until app_save.",
            staged.base_version
        ));
    }
    Ok(notes)
}

fn segment(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// The files of the conversation the call comes from.
async fn uploads(backend: &dyn Backend, app_id: &str, agent_id: &str, topic_id: &str) -> Result<Vec<Upload>, IpcError> {
    let path = format!(
        "/agents/{}/channel/{CHANNEL}-{}/topic/{}/files",
        segment(agent_id),
        segment(app_id),
        segment(topic_id)
    );
    let listed = backend.api("GET", &path, None, vec![]).await?;
    if listed.status != 200 {
        return Ok(vec![]);
    }
    let data = &listed.body["data"];
    let rows = data.as_array().or_else(|| data["items"].as_array());
    Ok(rows
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some(Upload {
                id: row["file_id"].as_str()?.to_string(),
                name: row["filename"].as_str()?.to_string(),
                size: row["size"].as_u64().unwrap_or(0),
                media_type: row["mime_type"].as_str().unwrap_or("application/octet-stream").to_string(),
            })
        })
        .collect())
}

pub struct CallRequest {
    pub app_id: String,
    pub agent_id: String,
    pub topic_id: String,
    pub tool: String,
    pub args: Value,
}

/// Run one tool. `{result, files: [{name, content}]}`, and what it changed.
pub async fn call(host: &Arc<AppsHost>, backend: &dyn Backend, request: CallRequest) -> Result<(Value, Option<Changed>), IpcError> {
    let CallRequest {
        app_id,
        agent_id,
        topic_id,
        tool,
        args,
    } = request;
    let uploads = uploads(backend, &app_id, &agent_id, &topic_id).await?;
    // The newest of the conversation's files with that id or name.
    let wanted = tools::wants(&tool, &args)
        .and_then(|wanted| uploads.iter().rev().find(|u| u.id == wanted || u.name == wanted).cloned());
    let fetched = match wanted {
        Some(upload) => {
            let reply = backend
                .get(&format!("/api/v1/files/{}", segment(&upload.id)), None, &[], &[])
                .await?;
            (reply.status == 200).then_some((upload, reply.body))
        }
        None => None,
    };
    let (host, key) = (host.clone(), backend.browser_profile_key());
    blocking(move || {
        let store = host.store(&key)?;
        anyhow::ensure!(store.get(&app_id)?.is_some(), "app_unavailable: the app was removed");
        let ctx = Ctx {
            store: &store,
            app_id: &app_id,
            uploads: &uploads,
            fetched,
        };
        let reply = tools::call(&tool, args, ctx)?;
        let files: Vec<Value> = reply
            .files
            .iter()
            .map(|file| {
                json!({ "name": file.name, "content": base64::engine::general_purpose::STANDARD.encode(&file.bytes) })
            })
            .collect();
        let changed = reply.changed.map(|what| Changed {
            app_id: app_id.clone(),
            what,
        });
        Ok((json!({ "result": reply.value, "files": files }), changed))
    })
    .await
}
