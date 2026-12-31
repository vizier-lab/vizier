//! The agent side of a reflection: the prompt the chat's next turn would have, then one
//! instruction, so the provider's cached prefix is reused. The tool calls are the dream's: run
//! here, saved nowhere in the chat, and nobody hears the reply.

use std::sync::Arc;

use anyhow::Result;
use tokio::sync::Mutex;
use tracing::Instrument;

use super::system_prompt::context::{context_md, with_context};
use super::system_prompt::reactions::reaction_digest;
use crate::agents::agent::{VizierAgent, checkpoint_context};
use crate::agents::tools::ToolContext;
use crate::learning::stretch::Stretch;
use crate::llm::types::{Message, Part};
use crate::plugins::hooks::{MessageKind, Who};
use crate::schema::{
    AgentActivity,
    VizierChannelId, VizierRequest, VizierRequestContent, VizierSession,
};
use crate::storage::scratch::ScratchStorage;

impl VizierAgent {
    /// Reflects on `stretch` of `chat` and returns the agent's answer. `reflection_id` names
    /// the reflection in what its changes record.
    pub(crate) async fn reflect(
        &self,
        chat: &VizierSession,
        reflection_id: &str,
        stretch: &Stretch,
        instruction: String,
    ) -> Result<String> {
        let session = VizierSession(
            chat.0.clone(),
            VizierChannelId::Reflection(Box::new(chat.clone())),
            Some(reflection_id.to_string()),
        );
        let request = VizierRequest {
            timestamp: crate::time::now(),
            content: VizierRequestContent::Unattended(instruction.clone()),
            ..Default::default()
        };
        let span = self.invoke_agent_span(&request, &session, true);
        self.reflect_inner(chat, session, stretch, instruction)
            .instrument(span)
            .await
    }

    async fn reflect_inner(
        &self,
        chat: &VizierSession,
        session: VizierSession,
        stretch: &Stretch,
        instruction: String,
    ) -> Result<String> {
        let model = self.model_for(AgentActivity::Learning).await?;
        let snapshot = self.current_tools().await?;
        // Every definition the chat's turns send, though fewer may be called: a shorter list
        // would break the cached prefix.
        let tools = snapshot.tools().await?;
        let mut history = self
            .prepare_system_prompts(&snapshot.categories, chat)
            .await;
        if let Some(handover) = stretch.handover.clone() {
            history.push(checkpoint_context(handover));
        }
        history.extend(model.replay(&stretch.history));

        let ctx = ToolContext {
            handoff: Default::default(),
            direct_message: None,
            gate: snapshot.integrations.gate.clone(),
            loaded_images: Default::default(),
            client: None,
            questions: crate::questions::QuestionsHandle::new(self.deps.questions.clone()),
            interactive: false,
            asker: Default::default(),
            session: session.clone(),
            pending_attachments: Arc::new(Mutex::new(vec![])),
            hooks: None,
            background_depth: 0,
            subagent_depth: 0,
            consultation_chain: vec![],
            deadline: None,
            run_choice: Some(model.choice().clone()),
            dream_sources: vec![chat.clone()],
            secret_redactor: snapshot.integrations.redactor(),
            detached: false,
            parent_detached_id: None,
            custom: Default::default(),
        };

        let passed = ctx.gate.message(&Who::from(&ctx), MessageKind::Task, &instruction, vec![]).await;
        let instruction = passed.map_err(|denied| anyhow::anyhow!(denied.for_sender()))?.value;
        let message = with_context(
            Message::User(vec![Part::Text(instruction)]),
            context_md(
                &[],
                &[],
                None,
                reaction_digest(&stretch.history, 0).as_deref(),
            ),
        );
        let answer = self
            .unattended_prompt(
                &snapshot,
                &model,
                message,
                history,
                tools,
                None,
                &self.deps,
                &ctx,
                true,
            )
            .await
            // A secret the pass came across never reaches the journal.
            .map(|(answer, _)| ctx.secret_redactor.text(&answer));

        // Files its tool calls left behind belong to a session nobody will open again.
        if let Err(e) = self.deps.storage.clear_scratch(&session).await {
            tracing::debug!(agent_id = %session.0, "could not clear a reflection's scratch files: {e}");
        }
        answer
    }
}
