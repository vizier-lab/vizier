//! The app tools as a per-turn source: offered
//! only while the turn works on an app ([`ToolContext::app`]), so never in another conversation,
//! a scheduled task, a dream, Discord or Telegram.

use std::collections::HashSet;

use crate::{
    agents::tools::{
        CatalogueEntry, CategorySummary, ToolCategory, ToolContext, ToolRouter, ToolTarget,
        VizierToolDyn, flagged_definition,
        turn_source::{BridgeEnv, TurnToolSource},
    },
    error::VizierError,
    schema::{VizierResponse, VizierResponseContent},
};

use super::{
    AppTurnContext, functions,
    stage_tools::{
        AppDetailsTool, AppDiscard, AppManifest, AppMigrate, AppPatch, AppPromote, AppRemove, AppSave, AppWrite,
        GUIDE,
    },
    tools::{AppFiles, AppFunctions, AppQuery, AppRead, AppSchedules, AppSetBadge},
};

/// The tools that check a manifest against the names of the driver's other tools.
const NEEDS_KNOWN: &[&str] = &["app_manifest", "app_migrate", "app_details", "app_save"];

pub struct AppSource;

/// The category of the app's functions in this turn.
fn function_category(router: &ToolRouter, app: &AppTurnContext) -> String {
    functions::category_name(&app.app.name, &router.client_reserved_categories())
}

impl AppSource {
    pub const ID: &'static str = "app";
}

/// The app tools this turn may use. A context that may not change the app has none of the
/// changing tools, so they are absent from the catalogue and a script's reach; a locked app
/// keeps only `app_discard`, to drop what was staged before the lock.
fn offered(app: &AppTurnContext, known: HashSet<String>) -> Vec<Box<dyn VizierToolDyn + Send + Sync>> {
    let mut tools: Vec<Box<dyn VizierToolDyn + Send + Sync>> = vec![Box::new(AppRead)];
    if app.can_edit && !app.app.locked {
        tools.push(Box::new(AppWrite));
        tools.push(Box::new(AppPatch));
        tools.push(Box::new(AppPromote));
        tools.push(Box::new(AppRemove));
        tools.push(Box::new(AppManifest { known: known.clone() }));
        tools.push(Box::new(AppMigrate { known: known.clone() }));
        tools.push(Box::new(AppDetailsTool { known: known.clone() }));
        tools.push(Box::new(AppSave { known }));
    }
    if app.can_edit {
        tools.push(Box::new(AppDiscard));
    }
    tools.push(Box::new(AppQuery));
    tools.push(Box::new(AppFunctions));
    tools.push(Box::new(AppFiles));
    tools.push(Box::new(AppSchedules));
    tools.push(Box::new(AppSetBadge));
    tools
}

#[async_trait::async_trait]
impl TurnToolSource for AppSource {
    fn id(&self) -> &'static str {
        Self::ID
    }

    async fn entries(&self, router: &ToolRouter, ctx: &ToolContext) -> Vec<CatalogueEntry> {
        let Some(app) = &ctx.app else {
            return vec![];
        };
        let mut entries: Vec<CatalogueEntry> = offered(app, HashSet::new())
            .iter()
            .map(|tool| CatalogueEntry {
                name: tool.tool_name(),
                category: ToolCategory::Apps.name().to_string(),
                target: ToolTarget::Turn { source: Self::ID },
                definition: flagged_definition(tool.as_ref()),
                ends_turn: tool.ends_turn(),
            })
            .collect();
        // The app's own functions, under the app's name.
        let category = function_category(router, app);
        entries.extend(app.manifest.functions.iter().map(|function| {
            let off = app.report.unavailable(&function.name);
            functions::entry(function, category.clone(), Self::ID, off)
        }));
        entries
    }

    fn categories(&self, router: &ToolRouter, ctx: &ToolContext) -> Vec<CategorySummary> {
        let Some(app) = &ctx.app else {
            return vec![];
        };
        let mut categories = vec![CategorySummary {
            name: ToolCategory::Apps.name().into(),
            description: ToolCategory::Apps.description().into(),
        }];
        if !app.manifest.functions.is_empty() {
            categories.push(CategorySummary {
                name: function_category(router, app),
                description: format!("The functions of the app {}", app.app.name),
            });
        }
        categories
    }

    fn output_schema(&self, ctx: &ToolContext, name: &str) -> Option<serde_json::Value> {
        let app = ctx.app.as_ref()?;
        offered(app, HashSet::new())
            .iter()
            .find(|tool| tool.tool_name() == name)
            .map(|tool| tool.output_schema())
            .or_else(|| app.manifest.function(name)?.output_schema.clone())
    }

    async fn describe_extra(&self, ctx: &ToolContext, name: &str) -> Option<serde_json::Value> {
        ctx.app.as_ref()?;
        (name == "app_save").then(|| serde_json::json!({ "guide": GUIDE }))
    }

    async fn call(
        &self,
        name: &str,
        arguments: String,
        ctx: &ToolContext,
        env: &BridgeEnv<'_>,
    ) -> anyhow::Result<VizierResponse> {
        let Some(app) = &ctx.app else {
            return Err(VizierError("app_unavailable: this conversation is not an app's".into()).into());
        };
        if let Some(function) = app.manifest.function(name) {
            return functions::call_from_script(function, arguments, ctx, env).await;
        }
        // A saved function may not take the name of a tool the driver has besides the app's own.
        let known = if NEEDS_KNOWN.contains(&name) {
            crate::agents::tools::turn_catalogue(env.router, ctx)
                .await
                .into_iter()
                .filter(|entry| entry.target != ToolTarget::Turn { source: Self::ID })
                .map(|entry| entry.name)
                .collect()
        } else {
            HashSet::new()
        };
        // The offer is re-checked, so a script cannot reach a changing tool by knowing its name.
        let Some(tool) = offered(app, known)
            .into_iter()
            .find(|tool| tool.tool_name() == name)
        else {
            return Err(VizierError(format!("tool_not_offered: {name} is not available here")).into());
        };
        let output = tool.tool_call(arguments, ctx).await?;
        Ok(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::ToolResponse {
                response: serde_json::from_str(&output)?,
            },
            attachments: vec![],
            ..Default::default()
        })
    }
}
