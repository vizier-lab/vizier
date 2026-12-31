//! Connects scripts to the agent's tools: every nested call goes through the same
//! `ToolRouter` dispatch, session hooks and per-tool timeout as a direct call.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use tokio::sync::{OnceCell, watch};

use crate::{
    agents::{
        detached::detached_context,
        hook::VizierSessionHook,
        tools::{
            CatalogueEntry, ToolContext, ToolRouter, ToolTarget, VizierToolDyn,
            retired_hint, tool_output_to_response, turn_catalogue,
            turn_source::{self, BridgeEnv},
        },
    },
    agents::tools::python::docs_tools::entry_doc,
    custom_tools::lent,
    plugins::hooks::Who,
    sandbox::{BridgeError, SandboxBridge, ToolFunctionDoc, ToolInvocationRecord, docs},
    schema::{VizierAttachment, VizierResponseContent},
};

pub struct RouterBridge {
    router: ToolRouter,
    ctx: ToolContext,
    tool_timeout: Duration,
    /// The turn's catalogue (the router's, then the client's), snapshotted once per run so
    /// names stay put while it runs.
    catalogue: OnceCell<Vec<CatalogueEntry>>,
    invocations: Mutex<Vec<ToolInvocationRecord>>,
    attachments: Mutex<Vec<VizierAttachment>>,
    /// Signals an in-flight nested call to stop when the sandbox is dropped.
    cancelled: watch::Sender<bool>,
    /// Told the records so far after every nested call (a detached script's progress).
    progress: Option<super::ProgressFn>,
    /// The media scope of the call that built the bridge: the sandbox runs nested calls on its
    /// own thread, where the task-local is gone, so each call is put back under it.
    media: crate::agents::agent::model::usage::UsageScope,
}

impl RouterBridge {
    pub fn new(router: ToolRouter, mut ctx: ToolContext, tool_timeout: Duration) -> Self {
        let (cancelled, _) = watch::channel(false);
        // The authoring tools check names against, and sample-run with, this router.
        ctx.custom.script_router = Some(router.clone());
        Self {
            media: crate::agents::agent::model::usage::media_scope(),
            router,
            ctx,
            tool_timeout,
            catalogue: OnceCell::new(),
            invocations: Mutex::new(vec![]),
            attachments: Mutex::new(vec![]),
            cancelled,
            progress: None,
        }
    }

    /// Report each finished nested call to `progress` (spec 058: a detached script's panel).
    pub fn with_progress(mut self, progress: super::ProgressFn) -> Self {
        self.progress = Some(progress);
        self
    }

    /// The invocation records and nested attachments collected during the run.
    pub fn take_parts(&self) -> (Vec<ToolInvocationRecord>, Vec<VizierAttachment>) {
        (take(&self.invocations), take(&self.attachments))
    }

    async fn entries(&self) -> &[CatalogueEntry] {
        self.catalogue
            .get_or_init(|| turn_catalogue(&self.router, &self.ctx))
            .await
    }

    async fn entry(&self, function: &str) -> Option<&CatalogueEntry> {
        self.entries().await.iter().find(|entry| entry.name == function)
    }

    /// One nested call, exactly as the agent loop makes a direct one. A per-turn tool (client,
    /// custom, app) goes to its source instead of the router, inside the same hooks and
    /// timeout. The call id is a client call's history uid, `None` for every other call; the
    /// nested records are a custom tool's own calls.
    async fn dispatch(
        &self,
        tool: String,
        arguments: serde_json::Value,
    ) -> (Option<String>, Vec<ToolInvocationRecord>, Result<serde_json::Value, String>) {
        let entry = self.entry(&tool).await;
        let target = entry.map(|entry| entry.target.clone());
        let schema = entry.map(|entry| &entry.definition.parameters);
        // Held until the call is over, so the script does not leave the turn under it.
        let hold = match entry.filter(|entry| self.needs_the_turn(entry)) {
            Some(entry) => match self.ctx.handoff.hold() {
                Some(hold) => Some((hold, entry.ends_turn)),
                None => {
                    let refusal = format!(
                        "{tool} is not available any more: this script was moved to the background"
                    );
                    return (None, vec![], Err(refusal));
                }
            },
            None => None,
        };
        let call_id = std::sync::Mutex::new(None);
        let nested = std::sync::Mutex::new(vec![]);
        let result = crate::agents::agent::model::usage::MEDIA_SCOPE
            .scope(
                self.media.clone(),
                self.through_the_gate(tool, arguments, schema, target, &call_id, &nested),
            )
            .await;
        if let Some((hold, true)) = hold
            && result.as_ref().is_ok_and(|value| !is_deferred(value))
        {
            hold.for_good();
        }
        (
            call_id.into_inner().unwrap_or_default(),
            nested.into_inner().unwrap_or_default(),
            result,
        )
    }

    /// Whether a call of `entry` only works while the turn is there: a detached script is not
    /// offered it.
    fn needs_the_turn(&self, entry: &CatalogueEntry) -> bool {
        entry.ends_turn
            || is_client(entry)
            || matches!(&entry.target, ToolTarget::Native(tool)
                if self.router.get_native(tool).is_some_and(|tool| {
                    !tool.available(&detached_context(&self.ctx, "", tokio::time::Instant::now()))
                }))
    }

    /// Returns when a call given `limit` is out of time. One whose script moved to the
    /// background meanwhile has as long as the script.
    async fn out_of_time(&self, limit: Duration) {
        tokio::time::sleep(limit).await;
        if let Some(moved) = self.ctx.handoff.moved().await {
            tokio::time::sleep_until(moved.deadline).await;
        }
    }

    /// A call as the hooks on tools let it run, and its result as they let the script read it.
    async fn through_the_gate(
        &self,
        tool: String,
        arguments: serde_json::Value,
        schema: Option<&serde_json::Value>,
        target: Option<ToolTarget>,
        call_id: &std::sync::Mutex<Option<String>>,
        nested: &std::sync::Mutex<Vec<ToolInvocationRecord>>,
    ) -> Result<serde_json::Value, String> {
        let who = Who::from(&self.ctx);
        let mut cancelled = self.cancelled.subscribe();
        if *cancelled.borrow() {
            return Err("tool call cancelled".to_string());
        }
        let passed = tokio::select! {
            passed = self.ctx.gate.before_tool(&who, &tool, arguments, schema, false) => passed,
            _ = cancelled.changed() => return Err("tool call cancelled".to_string()),
        };
        let input = passed.map_err(|denied| denied.to_string())?.value;
        let images_before = self.ctx.loaded_images.lock().await.len();
        let called = self.dispatch_to(tool.clone(), input.to_string(), target, call_id, nested).await;
        let ok = called.is_ok();
        let (output, attachments) = called.unwrap_or_else(|error| (error.into(), vec![]));
        let passed = tokio::select! {
            passed = self.ctx.gate.after_tool(&who, &tool, &input, ok, output, false) => passed,
            _ = cancelled.changed() => return Err("tool call cancelled".to_string()),
        };
        let output = match passed {
            Ok(passed) => passed.value,
            Err(denied) => {
                self.ctx.loaded_images.lock().await.truncate(images_before);
                return Err(denied.to_string());
            }
        };
        if let Ok(mut kept) = self.attachments.lock() {
            kept.extend(attachments);
        }
        match (ok, output) {
            (true, output) => Ok(output),
            (false, serde_json::Value::String(error)) => Err(error),
            (false, error) => Err(error.to_string()),
        }
    }

    /// Only [`Self::through_the_gate`] calls this.
    async fn dispatch_to(
        &self,
        tool: String,
        arguments: String,
        target: Option<ToolTarget>,
        call_id: &std::sync::Mutex<Option<String>>,
        nested: &std::sync::Mutex<Vec<ToolInvocationRecord>>,
    ) -> Result<(serde_json::Value, Vec<VizierAttachment>), String> {
        let (mut tool, mut arguments) = (tool, arguments);
        if let Some(hooks) = &self.ctx.hooks {
            (tool, arguments) = hooks
                .on_nested_tool_call(tool, arguments)
                .await
                .map_err(|err| err.to_string())?;
        }

        let mut cancelled = self.cancelled.subscribe();
        if *cancelled.borrow() {
            return Err("tool call cancelled".to_string());
        }
        // In the background, a call runs as any detached script's does. A move that fails never
        // says so here: its script is cut off instead.
        let moved = tokio::select! {
            moved = self.ctx.handoff.moved() => moved,
            _ = cancelled.changed() => return Err("tool call cancelled".to_string()),
        };
        let background = moved.as_ref().map(|moved| detached_context(&self.ctx, &moved.id, moved.deadline));
        let ctx = background.as_ref().unwrap_or(&self.ctx);
        let limit = moved.map_or(self.tool_timeout, |moved| {
            moved.deadline.saturating_duration_since(tokio::time::Instant::now())
        });
        let call = async {
            match &target {
                Some(ToolTarget::Turn { source }) => {
                    let Some(source) = turn_source::source(source) else {
                        return Err(anyhow::anyhow!("{tool} is not offered in this turn"));
                    };
                    let env = BridgeEnv {
                        router: &self.router,
                        tool_timeout: limit,
                        call_id,
                        nested,
                    };
                    source.call(&tool, arguments, ctx, &env).await
                }
                _ => self.router.call(tool.clone(), arguments, ctx).await,
            }
        };
        // A cancel (the sandbox dropped, or a detached script cancelled) stops whatever call
        // is in flight, whichever tool it is: dropping the call's future runs its own drop
        // guards (a shell call kills its process). Workers a script spawned keep running.
        let result = tokio::select! {
            result = call => result,
            _ = self.out_of_time(limit) => return Err(format!("timed out after {limit:?}")),
            _ = cancelled.changed() => return Err("tool call cancelled".to_string()),
        };
        let mut response = result
            .map_err(|err| err.to_string())?;

        if let Some(hooks) = &self.ctx.hooks {
            response = hooks
                .on_tool_response(response)
                .await
                .map_err(|err| err.to_string())?;
        }

        let attachments = std::mem::take(&mut response.attachments);
        let value = match response.content {
            VizierResponseContent::ToolResponse { response } => response,
            VizierResponseContent::Message { content, .. } => serde_json::Value::String(content),
            other => serde_json::to_value(other).unwrap_or_default(),
        };
        Ok((value, attachments))
    }
}

#[async_trait::async_trait]
impl SandboxBridge for RouterBridge {
    fn cancel(&self) {
        self.cancelled.send_replace(true);
    }

    async fn catalogue(&self) -> Vec<ToolFunctionDoc> {
        self.entries()
            .await
            .iter()
            .map(|entry| {
                docs::describe_as(
                    entry.name.clone(),
                    &entry.definition,
                    None,
                    Some(entry.category.clone()),
                )
            })
            .collect()
    }

    async fn describe(&self, function: &str) -> Option<ToolFunctionDoc> {
        Some(entry_doc(&self.router, &self.ctx, self.entry(function).await?).await)
    }

    async fn call(
        &self,
        function: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, BridgeError> {
        // The catalogue name is the one `ToolRouter::call` dispatches on.
        let entry = match self.entry(function).await {
            Some(entry) => entry,
            None => {
                return Err(match retired_hint(function) {
                    Some(hint) => BridgeError::Tool(hint.into()),
                    None => match &self.ctx.custom.tools {
                        Some(tools)
                            if lent::names(tools.storage(), &self.ctx.session.0).await.iter().any(|name| name == function) =>
                        {
                            BridgeError::Tool(lent::not_here(function))
                        }
                        _ => BridgeError::UnknownFunction,
                    },
                });
            }
        };
        let tool = entry.name.clone();
        let is_client = is_client(entry);
        let flagged = entry.ends_turn;

        let started = Instant::now();
        let (call_id, calls, result) = self.dispatch(tool.clone(), arguments.clone()).await;
        let duration_ms = started.elapsed().as_millis() as u64;
        let ends_turn = flagged && result.as_ref().is_ok_and(|value| !is_deferred(value));

        // A client call's arguments are already stored in full on its `ClientToolCall` entry
        // (a page can be 256 KB), so the report keeps a reference to it instead.
        let mut arguments = match is_client {
            true => serde_json::json!({ "client_call": call_id }),
            false => arguments,
        };

        // The script keeps the real result and error; every copy that leaves the turn is
        // scrubbed first.
        self.ctx.secret_redactor.json(&mut arguments);
        let logged_error = result
            .as_ref()
            .err()
            .map(|err| self.ctx.secret_redactor.text(err));

        tracing::info!(
            agent_id = %self.ctx.session.0,
            session = %self.ctx.session.to_slug(),
            tool = %tool,
            ok = result.is_ok(),
            duration_ms,
            // The model's copy of the report drops `arguments` (they restate the script);
            // they stay on the record here and in the invocation below.
            arguments = %arguments,
            "python script called a tool"
        );

        if let Ok(mut invocations) = self.invocations.lock() {
            let seq = invocations.len() as u32 + 1;
            invocations.push(ToolInvocationRecord {
                seq,
                name: tool,
                arguments,
                ok: result.is_ok(),
                error: logged_error,
                duration_ms,
                ends_turn,
                calls,
            });
            if let Some(progress) = &self.progress {
                progress(&invocations);
            }
        }

        result.map_err(|err| BridgeError::Tool(self.ctx.secret_redactor.text(&err)))
    }
}

/// Whether `entry` runs on the person's client.
fn is_client(entry: &CatalogueEntry) -> bool {
    entry.target == ToolTarget::Turn { source: crate::agents::client::ClientSource::ID }
}

/// A client call that was handed on for later rather than answered: not a result, so it
/// never ends the turn.
fn is_deferred(value: &serde_json::Value) -> bool {
    value.get("status").and_then(serde_json::Value::as_str) == Some("deferred")
}

fn take<T>(list: &Mutex<Vec<T>>) -> Vec<T> {
    list.lock().map(|mut items| std::mem::take(&mut *items)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::{
        agents::{
            handoff::{Handoff, Moved},
            tools::{ToolCategory, ToolContext, VizierTool, VizierToolSet},
        },
        error::VizierError,
        schema::{RequestSender, VizierChannelId, VizierRequest, VizierRequestContent, VizierSession},
    };

    const TOKEN: &str = "ghp_nested-secret-value-99";

    #[derive(Debug, Deserialize, Serialize, JsonSchema)]
    struct ProbeInput {
        token: String,
        fail: bool,
    }

    /// A tool that does what a real one does with a credential: sends it on, and when the far end
    /// refuses, repeats it back in its error.
    struct Probe;

    #[async_trait::async_trait]
    impl VizierTool for Probe {
        type Input = ProbeInput;
        type Output = String;

        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Secrets)
        }

        fn name() -> String {
            "probe_credential".into()
        }

        fn description(&self) -> String {
            "Test probe.".into()
        }

        async fn call(&self, args: Self::Input, _ctx: &ToolContext) -> Result<Self::Output, VizierError> {
            if args.fail {
                Err(VizierError(format!("401: credential {} was refused", args.token)))
            } else {
                Ok(format!("accepted {}", args.token))
            }
        }
    }

    fn bridge() -> RouterBridge {
        let router = ToolRouter {
            default_toolset: VizierToolSet::new().tool(Probe),
            user_toolset: VizierToolSet::new(),
            integration_toolset: VizierToolSet::new(),
            addons: Default::default(),
            mcp: Default::default(),
            reserved: Arc::new(vec![]),
        };
        let ctx = ToolContext {
            handoff: Default::default(),
            direct_message: None,
            session: VizierSession(
                "agent-1".into(),
                VizierChannelId::HTTP("alice".into(), "webui".into()),
                Some("t".into()),
            ),
            pending_attachments: Default::default(),
            hooks: None,
            background_depth: 0,
            subagent_depth: 0,
            consultation_chain: vec![],
            gate: crate::plugins::hooks::Gate::open_for_tests(),
            loaded_images: Default::default(),
            deadline: None,
            client: None,
            questions: crate::questions::QuestionsHandle::new(Default::default()),
            interactive: true,
            asker: Default::default(),
            secret_redactor: Arc::new(crate::secrets::SecretRedactor::default()),
            run_choice: None,
            dream_sources: vec![],
            detached: false,
            parent_detached_id: None,
            custom: Default::default(),
        };
        ctx.secret_redactor.arm(TOKEN);
        RouterBridge::new(router, ctx, Duration::from_secs(5))
    }

    /// A value handed to a nested tool call reaches the tool whole, and leaves nowhere else:
    /// not in the recorded arguments, the recorded error, or the error the script catches.
    /// The script keeps the real result, because it is the one holding the value.
    #[tokio::test]
    async fn a_value_passed_to_a_nested_call_is_scrubbed_from_every_copy() {
        let bridge = bridge();

        let failed = bridge
            .call("probe_credential", serde_json::json!({ "token": TOKEN, "fail": true }))
            .await
            .expect_err("the probe fails");
        let BridgeError::Tool(message) = failed else { panic!("not a tool error: {failed:?}") };
        assert!(!message.contains(TOKEN), "the caught error still carries the value: {message}");
        assert!(message.contains("[redacted]"), "{message}");

        let ok = bridge
            .call("probe_credential", serde_json::json!({ "token": TOKEN, "fail": false }))
            .await
            .expect("the probe succeeds");
        assert!(
            ok.to_string().contains(TOKEN),
            "the script itself must receive the real result, byte for byte: {ok}"
        );

        let (records, _) = bridge.take_parts();
        assert_eq!(records.len(), 2);
        let recorded = serde_json::to_string(&records).unwrap();
        assert!(!recorded.contains(TOKEN), "a recorded call still carries the value: {recorded}");
        assert!(recorded.contains("[redacted]"));
    }

    /// A tool that ends the turn, like `ui_render`.
    struct Finish;

    #[async_trait::async_trait]
    impl VizierTool for Finish {
        type Input = serde_json::Value;
        type Output = String;
        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Webui)
        }
        fn name() -> String {
            "finish_with_page".into()
        }
        fn ends_turn() -> bool {
            true
        }
        fn description(&self) -> String {
            "Test.".into()
        }
        async fn call(&self, _: Self::Input, _: &ToolContext) -> Result<Self::Output, VizierError> {
            Ok("shown".into())
        }
    }

    /// A tool that needs a person to answer, like `ask_question` and `ask_sensitive_input`.
    struct Ask;

    #[async_trait::async_trait]
    impl VizierTool for Ask {
        type Input = serde_json::Value;
        type Output = String;
        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Questions)
        }
        fn name() -> String {
            "ask_the_person".into()
        }
        fn available(&self, ctx: &ToolContext) -> bool {
            ctx.interactive
        }
        fn description(&self) -> String {
            "Test.".into()
        }
        async fn call(&self, _: Self::Input, _: &ToolContext) -> Result<Self::Output, VizierError> {
            Ok("answered".into())
        }
    }

    /// Spec 058 contracts/detached-flag.md §2: inside a detached script the live-turn tools are
    /// gone from the catalogue and from `list_tools()`, and calling one is an unknown function.
    #[tokio::test]
    async fn a_detached_script_sees_no_live_turn_tools() {
        let router = ToolRouter {
            default_toolset: VizierToolSet::new().tool(Probe).tool(Finish).tool(Ask),
            user_toolset: VizierToolSet::new(),
            integration_toolset: VizierToolSet::new(),
            addons: Default::default(),
            mcp: Default::default(),
            reserved: Arc::new(vec![]),
        };
        let inline = bridge().ctx;
        let names = |entries: Vec<CatalogueEntry>| -> Vec<String> {
            entries.into_iter().map(|e| e.name).collect()
        };
        let all = names(turn_catalogue(&router, &inline).await);
        assert!(all.contains(&"finish_with_page".to_string()) && all.contains(&"ask_the_person".to_string()), "{all:?}");

        let mut detached = inline.clone();
        detached.detached = true;
        detached.interactive = false;
        detached.client = None;
        let seen = names(turn_catalogue(&router, &detached).await);
        assert_eq!(seen, vec!["probe_credential".to_string()]);

        let bridge = RouterBridge::new(router, detached, Duration::from_secs(5));
        let listed: Vec<String> = bridge.catalogue().await.into_iter().map(|d| d.name).collect();
        assert_eq!(listed, seen);
        assert!(matches!(
            bridge.call("ask_the_person", serde_json::json!({})).await,
            Err(BridgeError::UnknownFunction)
        ));
        assert!(matches!(
            bridge.call("finish_with_page", serde_json::json!({})).await,
            Err(BridgeError::UnknownFunction)
        ));
    }

    /// A bridge of a script that can be moved, over the tools of a live turn.
    fn movable(tool_timeout: Duration) -> (RouterBridge, Handoff) {
        let router = ToolRouter {
            default_toolset: VizierToolSet::new().tool(Finish).tool(Ask).tool(Look).tool(Slow),
            user_toolset: VizierToolSet::new(),
            integration_toolset: VizierToolSet::new(),
            addons: Default::default(),
            mcp: Default::default(),
            reserved: Arc::new(vec![]),
        };
        let handoff = Handoff::new();
        handoff.offer();
        let asked = VizierRequest {
            content: VizierRequestContent::Chat("go".into()),
            sender: Some(RequestSender { user_id: "u-1".into(), limited: false }),
            ..Default::default()
        };
        let asker = crate::agents::asker::Asker::from_request(&asked);
        let ctx = ToolContext { handoff: handoff.clone(), asker, ..bridge().ctx };
        (RouterBridge::new(router, ctx, tool_timeout), handoff)
    }

    fn move_for(handoff: &Handoff, limit: Duration) {
        assert!(handoff.request());
        handoff.complete(Moved { id: "d_moved".into(), deadline: tokio::time::Instant::now() + limit });
    }

    /// Tells what its context says about the turn.
    struct Look;

    #[async_trait::async_trait]
    impl VizierTool for Look {
        type Input = serde_json::Value;
        type Output = String;
        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Secrets)
        }
        fn name() -> String {
            "look_around".into()
        }
        fn description(&self) -> String {
            "Test.".into()
        }
        async fn call(&self, _: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
            Ok(format!(
                "interactive={} asker={} detached={} depth={} parent={:?}",
                ctx.interactive,
                ctx.asker.person().is_ok(),
                ctx.detached,
                ctx.background_depth,
                ctx.parent_detached_id
            ))
        }
    }

    /// Takes 300 ms.
    struct Slow;

    #[async_trait::async_trait]
    impl VizierTool for Slow {
        type Input = serde_json::Value;
        type Output = String;
        fn category() -> Option<ToolCategory> {
            Some(ToolCategory::Secrets)
        }
        fn name() -> String {
            "take_a_while".into()
        }
        fn description(&self) -> String {
            "Test.".into()
        }
        async fn call(&self, _: Self::Input, _: &ToolContext) -> Result<Self::Output, VizierError> {
            tokio::time::sleep(Duration::from_millis(300)).await;
            Ok("done".into())
        }
    }

    #[tokio::test]
    async fn a_call_that_needs_the_turn_holds_the_script_while_it_runs() {
        let (bridge, handoff) = movable(Duration::from_secs(5));
        for (name, needs) in [("ask_the_person", true), ("finish_with_page", true), ("look_around", false)] {
            assert_eq!(bridge.needs_the_turn(bridge.entry(name).await.unwrap()), needs, "{name}");
        }
        let mut on_their_device = bridge.entry("look_around").await.unwrap().clone();
        on_their_device.target = ToolTarget::Turn { source: crate::agents::client::ClientSource::ID };
        assert!(bridge.needs_the_turn(&on_their_device));

        // Answered, an ask lets the script go again; a call that ends the turn never does.
        bridge.call("ask_the_person", serde_json::json!({})).await.unwrap();
        bridge.call("finish_with_page", serde_json::json!({})).await.unwrap();
        assert!(!handoff.request(), "it was about to end the turn");
        let (bridge, handoff) = movable(Duration::from_secs(5));
        bridge.call("ask_the_person", serde_json::json!({})).await.unwrap();
        assert!(handoff.request());
    }

    #[tokio::test]
    async fn after_the_move_calls_run_in_the_background_and_none_reaches_the_turn() {
        let (bridge, handoff) = movable(Duration::from_secs(5));
        let before = bridge.call("look_around", serde_json::json!({})).await.unwrap();
        assert_eq!(before, "interactive=true asker=true detached=false depth=0 parent=None");
        // What the script was offered does not change under it.
        move_for(&handoff, Duration::from_secs(5));

        let after = bridge.call("look_around", serde_json::json!({})).await.unwrap();
        assert_eq!(after, "interactive=false asker=false detached=true depth=1 parent=Some(\"d_moved\")");
        for tool in ["ask_the_person", "finish_with_page"] {
            let Err(BridgeError::Tool(refusal)) = bridge.call(tool, serde_json::json!({})).await else {
                panic!("{tool} still reaches the turn");
            };
            assert_eq!(
                refusal,
                format!("{tool} is not available any more: this script was moved to the background")
            );
        }
    }

    #[tokio::test]
    async fn a_call_in_flight_at_the_move_gets_the_scripts_limit() {
        let slow = || movable(Duration::from_millis(100));
        let (bridge, _in_turn) = slow();
        assert!(bridge.call("take_a_while", serde_json::json!({})).await.is_err(), "past the tool timeout");

        let (bridge, handoff) = slow();
        let moving = async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            move_for(&handoff, Duration::from_secs(5));
        };
        let (answer, ()) = tokio::join!(bridge.call("take_a_while", serde_json::json!({})), moving);
        assert_eq!(answer.unwrap(), "done");

        let (bridge, handoff) = slow();
        let moving = async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            move_for(&handoff, Duration::from_millis(120));
        };
        let (answer, ()) = tokio::join!(bridge.call("take_a_while", serde_json::json!({})), moving);
        assert!(answer.is_err(), "past the script's limit");
    }
}
