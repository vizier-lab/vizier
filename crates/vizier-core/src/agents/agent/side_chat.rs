//! The agent side of `/btw`:
//! one tool-less completion beside the host conversation. The prompt prefix is what the
//! next host turn would see — the same system prompts, the checkpoint handover, the host
//! history replayed through `VizierModel::replay` — then the exchange's earlier
//! turns, then the question. Nothing here touches history, hooks, storage writes, session
//! events or the tool loop: no tools run, no trace is left.

use anyhow::Result;
use tokio::time::Instant;
use tracing::Instrument;

use super::system_prompt::context::{context_md, with_context};
use super::system_prompt::side_chat::{SIDE_CHAT_MD, SIDE_CHAT_NO_TOOLS};
use crate::agents::agent::model::{self, RouteInput, usage::{TurnId, UsageScope}};
use crate::agents::agent::{
    VizierAgent, checkpoint_context, has_image_attachments, judge_message, judged_reply, pruned_completion_request,
    route_message_text, routing_history, text_of,
};
use crate::llm::types::{AssistantPart, Message, Part};
use crate::plugins::hooks::Who;
use crate::schema::{
    AgentActivity, SessionHistory, VizierRequest, VizierResponse, VizierResponseContent,
    VizierResponseStats, VizierSession,
};
use crate::storage::history::HistoryStorage;

impl VizierAgent {
    /// One answer for one `/btw` ask. The caller (`run_btw`) has already loaded the host
    /// history up to this request's timestamp; this only assembles the prompt and makes the
    /// single completion. The reply's `history_uid` is `None`: it is never saved.
    pub async fn side_chat(
        &self,
        req: VizierRequest,
        session: VizierSession,
        history: Vec<SessionHistory>,
        handover: Option<String>,
    ) -> Result<VizierResponse> {
        let span = self.invoke_agent_span(&req, &session, false);
        self.side_chat_inner(req, session, history, handover)
            .instrument(span)
            .await
    }

    async fn side_chat_inner(
        &self,
        mut req: VizierRequest,
        session: VizierSession,
        history: Vec<SessionHistory>,
        handover: Option<String>,
    ) -> Result<VizierResponse> {
        // The one snapshot this answer uses, system prompt and tool list alike (G2).
        let snapshot = self.current_tools().await?;
        let gate = &snapshot.integrations.gate;
        let who = Who {
            session: session.clone(),
            asker: crate::agents::asker::Asker::from_request(&req),
            redactor: snapshot.integrations.redactor(),
            leaves_no_record: true,
        };
        judge_message(gate, &who, &mut req).await.map_err(|denied| anyhow::anyhow!(denied.for_sender()))?;
        let model = self.model_for(AgentActivity::Chat).await?;
        if let Some(text) = req.to_prompt().ok().filter(|prompt| !prompt.trim().is_empty()) {
            let (earlier, last, chat_tokens) = routing_history(&history, &text);
            let input = RouteInput {
                message: Some(text),
                earlier,
                has_images: has_image_attachments(&req),
                chat_tokens,
                last,
                session: Some(session.clone()),
                embedder: self.indexer.as_ref().and_then(|i| i.embedder()),
            };
            if let Err(e) = model.choose_with_route(&self.deps, &self.config, input).await {
                tracing::debug!("side chat route choice failed: {e}");
            }
        }
        let mut messages = self
            .prepare_system_prompts(&snapshot.categories, &session)
            .await;
        if let Some(handover) = handover {
            messages.push(checkpoint_context(handover));
        }
        messages.extend(model.replay(&history));
        // The side exchange's earlier turns, oldest first, exactly as they happened above.
        if let crate::schema::VizierRequestContent::Btw(exchange) = &req.content {
            for turn in &exchange.turns {
                messages.push(Message::User(vec![Part::Text(turn.question.clone())]));
                messages.push(Message::Assistant(vec![AssistantPart::Text(
                    turn.answer.clone(),
                )]));
            }
        }

        // The question, frontmattered like any turn's message, wrapped with the context
        // block (empty — no memory passages, no skills, no reactions — as the contract
        // pins) plus the side-chat framing.
        let message = with_context(
            Message::User(vec![Part::Text(req.to_prompt()?)]),
            format!("{}\n\n{SIDE_CHAT_MD}", context_md(&[], &[], None, None)),
        );

        // One round, bounded by the agent's `prompt_timeout`: the same deadline the host
        // conversation's completion races against. Tool definitions stay (providers reject
        // a history holding tool calls when no tools are), but `tool_choice: none` asks for
        // text.
        let now = Instant::now();
        let prompt_timeout = *self.config.prompt_timeout;
        let response = model
            .complete_until(
                // The host turn's pruned prefix, so an aside shares its cache.
                pruned_completion_request(&messages, &message, &snapshot.tools().await?, true).0,
                Some(now + prompt_timeout),
                &UsageScope::turn(Some(session.clone()), &TurnId::new(), 1),
            )
            .await?;

        let usage = response.usage;
        let stats = VizierResponseStats {
            input_tokens: usage.input_tokens,
            cached_input_tokens: usage.cached_input_tokens,
            cache_creation_input_tokens: usage.cache_creation_input_tokens,
            total_cached_input_tokens: usage.cached_input_tokens,
            total_input_tokens: usage.input_tokens,
            total_output_tokens: usage.output_tokens,
            total_tokens: usage.total_tokens,
            total_cache_creation_input_tokens: usage.cache_creation_input_tokens,
            duration: now.elapsed(),
            current_context_size: Some(usage.input_tokens),
            context_window: model.context_window(),
            depth_exhausted: false,
            ended_by_tool: None,
            provider: Some(model.info().provider.clone()),
            model: Some(model.info().model.clone()),
            route: model.route_info(),
            also_used: model.also_used(),
        };

        // A call the model still made (some providers ignore `tool_choice: none`) is
        // dropped; when nothing textual is left the answer is the fixed no-tools notice.
        let text = text_of(&response.content);
        let content = if text.trim().is_empty() {
            SIDE_CHAT_NO_TOOLS.to_string()
        } else {
            judged_reply(gate, &who, text, &[]).await
        };

        Ok(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Message {
                content,
                stats: Some(stats),
            },
            attachments: vec![],
            ..Default::default()
        })
    }
}
