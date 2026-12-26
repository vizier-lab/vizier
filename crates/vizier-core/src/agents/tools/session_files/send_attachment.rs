use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    agents::{
        subagents::{is_consultee, is_worker},
        tools::{ToolCategory, ToolContext, VizierTool},
    },
    error::VizierError,
    schema::{VizierAttachment, VizierAttachmentContent, subagent::MAX_DELEGATED_FILES},
    storage::{VizierStorage, artifact::ArtifactStorage, session_file::SessionFileStorage},
};

/// Queue a file for the turn's reply. A worker's or a consulted agent's reply is a delegated
/// message with a limit, refused here while the agent can still act on it.
async fn queue(ctx: &ToolContext, attachment: VizierAttachment) -> Result<(), VizierError> {
    let mut pending = ctx.pending_attachments.lock().await;
    if (is_worker(ctx) || is_consultee(ctx)) && pending.len() >= MAX_DELEGATED_FILES {
        return Err(VizierError(format!(
            "'{}' was not attached: a message to the agent you work for carries at most {MAX_DELEGATED_FILES} files",
            attachment.filename
        )));
    }
    pending.push(attachment);
    Ok(())
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SendAttachmentArgs {
    #[schemars(description = "name of the artifact to send as an attachment")]
    pub artifact: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SendAttachmentOutput {
    pub filename: String,
    pub status: String,
}

pub struct SendAttachment {
    pub storage: Arc<VizierStorage>,
}

#[async_trait::async_trait]
impl VizierTool for SendAttachment {
    type Input = SendAttachmentArgs;
    type Output = SendAttachmentOutput;

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Files)
    }

    fn name() -> String {
        "send_attachment".to_string()
    }

    fn description(&self) -> String {
        "Queue one of this agent's permanent artifacts to be sent with your response. Session files are transient: promote one with `promote_artifact` first. The current artifact content is served at send time, so a later update or deletion is reflected."
            .to_string()
    }

    async fn call(
        &self,
        args: Self::Input,
        ctx: &ToolContext,
    ) -> Result<Self::Output, VizierError> {
        let artifact = self
            .storage
            .get_artifact_by_name(&ctx.session.0, &args.artifact)
            .await
            .map_err(|e| VizierError(e.to_string()))?;
        let Some(artifact) = artifact else {
            if self
                .storage
                .get_session_file(&ctx.session, &args.artifact)
                .await
                .ok()
                .flatten()
                .is_some()
            {
                return Err(VizierError(format!(
                    "'{}' is a session file, not an artifact. Promote it with `promote_artifact` first.",
                    args.artifact
                )));
            }
            return Err(VizierError(format!(
                "no artifact named '{}' on this agent",
                args.artifact
            )));
        };

        let filename = artifact.attachment_filename();
        let content = VizierAttachmentContent::Artifact {
            agent_id: artifact.agent_id.clone(),
            artifact_id: artifact.id.clone(),
            available: None,
        };
        queue(ctx, VizierAttachment { filename: filename.clone(), content }).await?;

        Ok(SendAttachmentOutput {
            filename,
            status: "sent".into(),
        })
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SendSessionFileArgs {
    #[schemars(description = "the session file to attach, as list_session_files names it")]
    pub filename: String,
}

pub struct SendSessionFile {
    pub storage: Arc<VizierStorage>,
}

#[async_trait::async_trait]
impl VizierTool for SendSessionFile {
    type Input = SendSessionFileArgs;
    type Output = SendAttachmentOutput;

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Files)
    }

    fn name() -> String {
        "send_session_file".to_string()
    }

    fn description(&self) -> String {
        "Attach one of this conversation's session files to your response, as it is now, without keeping it as an artifact. The attachment goes away if the conversation's files are cleared; to keep the file, promote it with `promote_artifact` and use `send_attachment`."
            .to_string()
    }

    async fn call(
        &self,
        args: Self::Input,
        ctx: &ToolContext,
    ) -> Result<Self::Output, VizierError> {
        let file = self
            .storage
            .get_session_file(&ctx.session, &args.filename)
            .await
            .map_err(|e| VizierError(e.to_string()))?
            .ok_or_else(|| {
                VizierError(format!(
                    "no session file named '{}' in this conversation; list_session_files shows them",
                    args.filename
                ))
            })?;

        let content = VizierAttachmentContent::Local(format!("/api/v1/files/{}", file.file_id));
        queue(ctx, VizierAttachment { filename: file.filename.clone(), content }).await?;

        Ok(SendAttachmentOutput {
            filename: file.filename,
            status: "sent".into(),
        })
    }
}
