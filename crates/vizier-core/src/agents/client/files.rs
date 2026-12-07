//! Files a client names on a tool result. It uploads them first, the way a person's
//! attachments are uploaded, and these checks run before the answer reaches the turn.

use serde_json::Value;

use crate::{
    file_manager::FileManager,
    schema::VizierSession,
    storage::{VizierStorage, session_file::SessionFileStorage},
};

use super::connection::ClientFile;

/// The most files one result may name.
pub const MAX_FILES: usize = 10;

/// Check the `files` field of a `client_tool_result` for `session`. A refusal is the message
/// to send back; the call stays pending, so the client may answer again.
///
/// A file is accepted on the same terms as a person's attachment (an upload id), and only
/// once per conversation. Uploads record no owner, so nothing stricter can be checked.
pub async fn check_files(
    file_manager: &FileManager,
    storage: &VizierStorage,
    session: &VizierSession,
    files: Option<&Value>,
) -> Result<Vec<ClientFile>, String> {
    let entries = match files {
        None | Some(Value::Null) => return Ok(vec![]),
        Some(Value::Array(entries)) => entries,
        Some(_) => return Err("files must be an array".into()),
    };
    if entries.is_empty() {
        return Ok(vec![]);
    }
    if entries.len() > MAX_FILES {
        return Err(format!("a result may name at most {MAX_FILES} files"));
    }

    let held = storage.list_session_files(session).await.map_err(|e| {
        tracing::warn!("failed to list session files for a client tool result: {e}");
        "the files could not be checked".to_string()
    })?;

    let mut checked: Vec<ClientFile> = vec![];
    for entry in entries {
        let Some(file_id) = entry.get("file_id").and_then(Value::as_str) else {
            return Err("every file needs a file_id".into());
        };
        let see = match entry.get("see") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(see)) => *see,
            Some(_) => return Err("see must be true or false".into()),
        };
        if checked.iter().any(|file| file.file_id == file_id)
            || held.iter().any(|file| file.file_id == file_id)
        {
            return Err(format!("file {file_id} is already in this conversation"));
        }
        // Upload ids are UUIDs: anything else (a path, an artifact id) is not looked up.
        let blob = match uuid::Uuid::parse_str(file_id) {
            Ok(_) => file_manager.locate(file_id).await.ok().flatten(),
            Err(_) => None,
        };
        let Some(blob) = blob else {
            return Err(format!("file {file_id} is not an upload"));
        };
        checked.push(ClientFile {
            file_id: file_id.to_string(),
            filename: blob.meta.key.file_name().to_string(),
            size: blob.meta.size,
            see,
        });
    }
    Ok(checked)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        config::VizierConfig, dependencies::VizierDependencies, schema::VizierChannelId,
    };

    #[tokio::test]
    async fn only_a_new_upload_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let deps = VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let session = VizierSession(
            "agent-1".into(),
            VizierChannelId::from_web("alice", "web"),
            Some("t".into()),
        );
        let upload = deps.file_manager.upload("shot.png", vec![1, 2, 3]).await.unwrap();
        let check = async |files: Value| {
            check_files(&deps.file_manager, &deps.storage, &session, Some(&files)).await
        };

        assert_eq!(
            check(json!([{ "file_id": upload.id, "see": true }])).await,
            Ok(vec![ClientFile {
                file_id: upload.id.clone(),
                filename: "shot.png".into(),
                size: 3,
                see: true,
            }])
        );
        assert_eq!(check(json!([])).await, Ok(vec![]));
        assert_eq!(
            check_files(&deps.file_manager, &deps.storage, &session, None).await,
            Ok(vec![])
        );

        let unknown = uuid::Uuid::new_v4().to_string();
        for refused in [
            json!("shot.png"),
            json!([{ "see": true }]),
            json!([{ "file_id": upload.id, "see": "yes" }]),
            json!([{ "file_id": unknown }]),
            json!([{ "file_id": "../uploads" }]),
            json!([{ "file_id": "" }]),
            json!([{ "file_id": upload.id }, { "file_id": upload.id }]),
            json!(vec![json!({ "file_id": upload.id }); MAX_FILES + 1]),
        ] {
            assert!(check(refused.clone()).await.is_err(), "{refused}");
        }

        deps.storage
            .add_session_file(&session, "shot.png", "image/png", 3, &upload.id)
            .await
            .unwrap();
        let error = check(json!([{ "file_id": upload.id }])).await.unwrap_err();
        assert!(error.contains("already in this conversation"), "{error}");
    }
}
