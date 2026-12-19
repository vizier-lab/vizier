//! Export and import of agents. Every rule is in `vizier_core::service::agent_file`; these
//! handlers only read the request and write the answer.

use axum::{
    Extension,
    body::Body,
    extract::{Path, Query, State},
    http::header,
    response::{IntoResponse, Response},
};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{
    api::v1::integrations::{failure, ok, svc},
    auth::Principal,
    models::response::APIResponse,
    state::HTTPState,
};
use vizier_core::agent_file::{ExportChoice, ExportSummary, Part};
use vizier_core::service::{ServiceError, agent_file as service};

/// What to put in the file.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// Comma-separated: `memories`, `journal`, `artifacts`, `history`. Empty saves a Vizierfile.
    #[serde(default)]
    pub parts: Option<String>,
    /// `1` to include schedules with their on or off.
    #[serde(default)]
    pub schedules: Option<String>,
    /// `1` to include triggers with their on or off.
    #[serde(default)]
    pub triggers: Option<String>,
}

impl ExportQuery {
    fn choice(&self) -> Result<ExportChoice, ServiceError> {
        let mut parts = Vec::new();
        for name in self.parts.as_deref().unwrap_or("").split(',').filter(|p| !p.trim().is_empty()) {
            let part = Part::parse(name).ok_or_else(|| ServiceError::invalid(format!("unknown part '{name}'")))?;
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        let on = |flag: &Option<String>| matches!(flag.as_deref(), Some("1" | "true" | "yes"));
        Ok(ExportChoice { parts, schedules: on(&self.schedules), triggers: on(&self.triggers) })
    }
}

#[utoipa::path(
    get,
    tag = "agents",
    operation_id = "agent_export_summary",
    path = "/agents/{agent_id}/export/summary",
    params(("agent_id" = String, Path, description = "Agent ID")),
    responses(
        (status = 200, description = "What each part would hold, and whether chat history may go", body = APIResponse<ExportSummary>),
        (status = 403, description = "Only the agent's owner, or someone who manages every agent, may export it"),
        (status = 404, description = "No such agent")
    )
)]
pub async fn export_summary(
    Path(agent_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Response {
    match service::summary(&svc(&state), &user, &agent_id).await {
        Ok(summary) => ok(StatusCode::OK, summary),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    get,
    tag = "agents",
    operation_id = "agent_export",
    path = "/agents/{agent_id}/export",
    params(("agent_id" = String, Path, description = "Agent ID"), ExportQuery),
    responses(
        (status = 200, description = "The file: a `.vz` (application/zip) with parts, a Vizierfile (application/yaml) without", content_type = "application/zip"),
        (status = 400, description = "An unknown part"),
        (status = 403, description = "Not the owner or a manager of every agent, or chat history without the permission to share conversations"),
        (status = 404, description = "No such agent")
    )
)]
pub async fn export(
    Path(agent_id): Path<String>,
    Query(query): Query<ExportQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Response {
    let choice = match query.choice() {
        Ok(choice) => choice,
        Err(e) => return failure(e, None),
    };
    let exported = match service::export(&svc(&state), &user, &agent_id, &choice).await {
        Ok(exported) => exported,
        Err(e) => return failure(e, None),
    };
    // The temp file goes when the last chunk is read: the stream owns it.
    let file = match tokio::fs::File::open(exported.file.path()).await {
        Ok(file) => file,
        Err(e) => return failure(ServiceError::Internal(e.to_string()), None),
    };
    let len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let held = exported.file;
    let stream = futures::stream::unfold((file, Some(held)), |(mut file, held)| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; 256 * 1024];
        match file.read(&mut buf).await {
            Ok(0) => {
                drop(held);
                None
            }
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), (file, held)))
            }
            Err(e) => Some((Err(e), (file, None))),
        }
    });
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, exported.content_type.to_string()),
            (header::CONTENT_LENGTH, len.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", exported.file_name.replace('"', "")),
            ),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}
