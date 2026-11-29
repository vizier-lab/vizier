//! An app's functions (`specs/071-agent-apps` research D6): saved scripts of the app that run
//! with its driver's tools. A script in the app's chat calls them like any tool; the page and
//! the app's schedules call them in the driver's host with no turn ([`call_in_host`]).

use std::{sync::Arc, time::Duration};

use anyhow::Result;
use serde_json::{Value, json};
use tracing::Instrument;

use super::{
    AppTurnContext,
    manifest::{AppFunction, Manifest},
    requirements,
};
use crate::{
    agents::{
        agent::{VizierAgent, model::usage},
        tools::{CatalogueEntry, ToolCategory, ToolContext, ToolRouter, ToolTarget, turn_source::BridgeEnv},
    },
    custom_tools::{run::failure_summary, schema},
    llm::types::ToolDefinition,
    sandbox::{ExecutionReport, SandboxLimits, docs::python_identifier},
    schema::{
        AppCall, AppCallOutcome, VizierAttachment, VizierChannelId, VizierResponse,
        VizierResponseContent, VizierSession,
    },
    storage::{VizierStorage, app::AppStorage, user::UserStorage},
};

/// The largest result a call with no turn may return: it crosses the bus.
const MAX_OUTPUT_BYTES: usize = 512 * 1024;

/// The category an app's functions are listed under: its name as an identifier, with `_app`
/// when a built-in category, an addon or a connected server has that name.
pub fn category_name(app_name: &str, reserved: &[String]) -> String {
    let name = python_identifier(app_name.trim()).to_lowercase();
    let name = name.trim_matches('_');
    let name = if name.is_empty() { "app" } else { name };
    let taken = ToolCategory::ALL.iter().any(|c| c.name() == name)
        || reserved.iter().any(|r| r == name);
    if taken {
        format!("{name}_app")
    } else {
        name.to_string()
    }
}

/// A function as a script's catalogue lists it; `off` says why it cannot run under this driver.
pub(crate) fn entry(
    function: &AppFunction,
    category: String,
    source: &'static str,
    off: Option<String>,
) -> CatalogueEntry {
    let description = match off {
        Some(reason) => format!("{} Unavailable under this driver: {reason}.", function.description),
        None => function.description.clone(),
    };
    CatalogueEntry {
        name: function.name.clone(),
        category,
        target: ToolTarget::Turn { source },
        definition: ToolDefinition {
            name: function.name.clone(),
            description,
            parameters: function.input_schema.clone(),
        },
        ends_turn: false,
    }
}

/// Run `function`'s script with `input`, already validated, in `ctx`, the app's own context.
/// A function works with the app and never changes it, whoever calls it.
async fn execute(
    router: &ToolRouter,
    ctx: &ToolContext,
    function: &AppFunction,
    input: Value,
    timeout: Duration,
) -> (ExecutionReport, Vec<VizierAttachment>) {
    let mut nested = ctx.clone();
    nested.custom.chain.push(function.name.clone());
    if let Some(app) = &ctx.app {
        let mut app = (**app).clone();
        app.can_edit = false;
        nested.app = Some(Arc::new(app));
    }
    let limits = SandboxLimits {
        timeout,
        tools_enabled: true,
    };
    crate::agents::tools::python::run_script(
        router,
        &function.script,
        limits,
        timeout,
        &nested,
        None,
        Some(input),
    )
    .await
}

fn validated(function: &AppFunction, arguments: &Value) -> Result<Value, String> {
    schema::validate(&function.input_schema, arguments).map_err(|errors| errors.join("; "))
}

/// One call of `function` from a script in the app's chat or its own work.
pub(crate) async fn call_from_script(
    function: &AppFunction,
    arguments: String,
    ctx: &ToolContext,
    env: &BridgeEnv<'_>,
) -> Result<VizierResponse> {
    let name = &function.name;
    let reply = |response: Value| VizierResponse {
        timestamp: crate::time::now(),
        content: VizierResponseContent::ToolResponse { response },
        attachments: vec![],
        ..Default::default()
    };
    if let Some(reason) = ctx.app.as_ref().and_then(|app| app.report.unavailable(name)) {
        return Ok(reply(json!({ "status": "unavailable", "reason": reason })));
    }
    if let Some(start) = ctx.custom.chain.iter().position(|running| running == name) {
        let mut path: Vec<&str> = ctx.custom.chain[start..].iter().map(String::as_str).collect();
        path.push(name);
        anyhow::bail!("{name}: cycle {}", path.join(" → "));
    }
    let arguments: Value = match arguments.trim() {
        "" => Value::Null,
        text => serde_json::from_str(text)?,
    };
    let input = validated(function, &arguments)
        .map_err(|errors| anyhow::anyhow!("{name}: invalid input: {errors}"))?;
    let span = crate::agents::tools::execute_tool_span(name, None);
    let (report, attachments) = execute(env.router, ctx, function, input, env.tool_timeout)
        .instrument(span)
        .await;
    if let Ok(mut nested) = env.nested.lock() {
        *nested = report.tool_calls.clone();
    }
    if !report.ok {
        anyhow::bail!("{}", failure_summary(name, &report));
    }
    let mut response = reply(report.result);
    response.attachments = attachments;
    Ok(response)
}

fn refused(status: &str, reason: impl Into<String>) -> AppCallOutcome {
    AppCallOutcome::Refused {
        status: status.into(),
        reason: reason.into(),
    }
}

/// One call with no turn, in the host of the agent that drives the app: the page's, or a
/// schedule's. Nothing is written to any conversation. The gateway has checked who may ask;
/// this re-checks what only the host knows (contracts/agents-client.md).
pub(crate) async fn call_in_host(agent: Arc<VizierAgent>, call: AppCall) -> AppCallOutcome {
    let deps = agent.dependencies();
    let Some(apps) = deps.apps.clone() else {
        return refused("unavailable", "apps are off");
    };
    let app = match deps.storage.get_app(&call.app_id).await {
        Ok(Some(app)) => app,
        Ok(None) => return refused("not_found", "the app was removed"),
        Err(e) => return refused("unavailable", format!("the app could not be read: {e}")),
    };
    if app.driver_agent_id.as_deref() != Some(agent.agent_id()) {
        return refused("unavailable", "the app has another driver now");
    }
    let owner = match deps.storage.get_user_by_id(&app.owner_user_id).await {
        Ok(Some(user)) => user.username,
        _ => return refused("unavailable", "the app's owner is gone"),
    };
    let session = VizierSession(
        agent.agent_id().to_string(),
        VizierChannelId::App(owner, app.id.clone()),
        Some(app.last_topic.clone()),
    );
    let Some(context) = super::context::for_turn(deps, &session).await else {
        return refused("unavailable", "this agent may not drive the app");
    };
    let mut context: AppTurnContext = (*context).clone();
    if call.version != context.app.current_version {
        let manifest: Manifest = match apps.manifest(&context.app, call.version).await {
            Ok(Some(manifest)) => manifest,
            _ => return refused("not_found", "the app has no such version"),
        };
        context.report = requirements::reports(deps, &manifest, &[agent.agent_id().to_string()])
            .await
            .pop()
            .unwrap_or_default();
        context.manifest = manifest;
    }
    context.can_edit = false;
    let Some(function) = context.manifest.function(&call.function).cloned() else {
        return refused("not_found", format!("the app has no function {}", call.function));
    };
    if let Some(reason) = context.report.unavailable(&function.name) {
        return refused("unavailable", reason);
    }
    let input = match validated(&function, &call.input) {
        Ok(input) => input,
        Err(errors) => return refused("invalid_input", errors),
    };

    let tools = agent.tool_snapshot();
    let ctx = agent.app_call_context(session.clone(), Arc::new(context)).await;
    let timeout = agent
        .tool_timeout()
        .min(Duration::from_millis(call.deadline_ms.max(1)));
    // Model calls the function's tools make are the app's usage (FR-035).
    let turn = usage::TurnId::app_function();
    let scope = usage::UsageScope::turn(Some(session), &turn, 0);
    tracing::info!(agent_id = agent.agent_id(), app_id = %call.app_id, function = %function.name, "app function called");
    let span = crate::agents::tools::execute_tool_span(&function.name, None);
    let run = usage::MEDIA_SCOPE.scope(
        scope,
        execute(&tools.router, &ctx, &function, input, timeout).instrument(span),
    );
    let report = match tokio::time::timeout(timeout, run).await {
        Ok((report, _attachments)) => report,
        Err(_) => {
            return AppCallOutcome::Failed {
                report: json!({
                    "ok": false,
                    "error": { "message": format!("the function ran longer than {}s", timeout.as_secs()) }
                }),
            };
        }
    };
    if !report.ok {
        return AppCallOutcome::Failed {
            report: serde_json::to_value(&report).unwrap_or_else(|_| json!({ "ok": false })),
        };
    }
    if report.result.to_string().len() > MAX_OUTPUT_BYTES {
        return refused(
            "too_large",
            format!("the function returned more than {} KiB", MAX_OUTPUT_BYTES / 1024),
        );
    }
    AppCallOutcome::Ok {
        output: report.result,
    }
}
