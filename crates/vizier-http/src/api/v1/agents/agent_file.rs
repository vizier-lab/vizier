//! Export and import of agents. Every rule is in `vizier_core::service::agent_file`; these
//! handlers only read the request and write the answer.

use axum::{
    Extension, Json,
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
use axum_extra::extract::{Multipart, multipart::MultipartRejection};
use vizier_core::agent_file::{ExportChoice, ExportSelection, ExportSummary, ImportChoices, ImportPlan, Part};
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
        service::export_choice(self.parts.as_deref(), self.schedules.as_deref(), self.triggers.as_deref())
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
    send(service::export(&svc(&state), &user, &agent_id, &choice).await).await
}

#[utoipa::path(
    post,
    tag = "agents",
    operation_id = "agent_export_selected",
    path = "/agents/{agent_id}/export",
    params(("agent_id" = String, Path, description = "Agent ID")),
    request_body = ExportSelection,
    responses(
        (status = 200, description = "The file: a `.vz` (application/zip) when it holds a part or an integration's settings, a Vizierfile (application/yaml) otherwise", content_type = "application/zip"),
        (status = 400, description = "An unknown part"),
        (status = 403, description = "Not the owner or a manager of every agent, or chat history without the permission to share conversations"),
        (status = 404, description = "No such agent"),
        (status = 409, description = "`export_items_gone`: the agent no longer has some of the listed items, named in `items`. No file is made")
    )
)]
pub async fn export_selected(
    Path(agent_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(selection): Json<ExportSelection>,
) -> Response {
    let choice = match service::export_selection(selection) {
        Ok(choice) => choice,
        Err(e) => return failure(e, None),
    };
    send(service::export(&svc(&state), &user, &agent_id, &choice).await).await
}

/// The finished file as a download, or why there is none.
async fn send(exported: Result<service::Exported, ServiceError>) -> Response {
    let exported = match exported {
        Ok(exported) => exported,
        // Which items are gone is read with its code.
        Err(e @ ServiceError::Conflict { .. }) => return refuse(e),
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

/// The largest file an import reads: the format's own limit on everything in it.
pub const MAX_IMPORT_BYTES: usize = 8 * 1024 * 1024 * 1024;

/// The upload, spooled to a temp file removed when the request ends, and the choices beside it.
struct Upload {
    file: tempfile::NamedTempFile,
    choices: Option<String>,
}

/// A request without a file, whether it isn't a form at all or the form has no file in it.
fn no_file() -> ServiceError {
    ServiceError::invalid("the upload needs a 'file' part")
}

/// Read after the permission check: a request that isn't a form is refused like one with no
/// file, the same answer gRPC gives a request whose `file` is empty.
async fn read_upload(multipart: Result<Multipart, MultipartRejection>) -> Result<Upload, ServiceError> {
    use tokio::io::AsyncWriteExt;
    let mut multipart = multipart.map_err(|_| no_file())?;
    let bad = |e: &dyn std::fmt::Display| ServiceError::invalid(format!("not a readable upload: {e}"));
    let mut file = None;
    let mut choices = None;
    while let Some(mut field) = multipart.next_field().await.map_err(|e| bad(&e))? {
        match field.name() {
            Some("file") => {
                let spool = tempfile::NamedTempFile::new().map_err(|e| ServiceError::Internal(e.to_string()))?;
                let mut out = tokio::fs::File::create(spool.path()).await.map_err(|e| ServiceError::Internal(e.to_string()))?;
                while let Some(chunk) = field.chunk().await.map_err(|e| bad(&e))? {
                    out.write_all(&chunk).await.map_err(|e| ServiceError::Internal(e.to_string()))?;
                }
                out.flush().await.map_err(|e| ServiceError::Internal(e.to_string()))?;
                file = Some(spool);
            }
            Some("choices") => choices = Some(field.text().await.map_err(|e| bad(&e))?),
            _ => {}
        }
    }
    let file = file.filter(|f| f.as_file().metadata().is_ok_and(|m| m.len() > 0)).ok_or_else(no_file)?;
    Ok(Upload { file, choices })
}

/// The import form: the file, and for a create the person's choices as JSON.
#[derive(utoipa::ToSchema)]
#[allow(dead_code)]
pub struct ImportForm {
    /// The `.vz` or Vizierfile.
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
    /// `ImportChoices` as JSON; only for a create.
    choices: Option<String>,
}

#[utoipa::path(
    post,
    tag = "agents",
    operation_id = "agent_import_inspect",
    path = "/agents/import/inspect",
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "What importing the file would do. Nothing is written", body = APIResponse<ImportPlan>),
        (status = 403, description = "Needs agents:create"),
        (status = 422, description = "`file_unreadable`, with `reason`: not_vizier, damaged, newer_format or unsafe_path")
    )
)]
pub async fn import_inspect(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let s = svc(&state);
    // Refused before the upload is read.
    if let Err(e) = vizier_core::access::require(&user, vizier_core::access::perm::CREATE) {
        return refuse(e);
    }
    let upload = match read_upload(multipart).await {
        Ok(upload) => upload,
        Err(e) => return refuse(e),
    };
    match service::inspect(&s, &user, upload.file.path()).await {
        Ok(plan) => ok(StatusCode::OK, plan),
        Err(e) => refuse(e),
    }
}

#[utoipa::path(
    post,
    tag = "agents",
    operation_id = "agent_import",
    path = "/agents/import",
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "The new agent, as creating one answers", body = APIResponse<vizier_core::service::agents::AgentSaved>),
        (status = 403, description = "Needs agents:create"),
        (status = 409, description = "`id_taken`: an agent has the ID, or another import is using it"),
        (status = 422, description = "`requirement_unmet`, `not_allowed`, `file_unreadable` or a validation error, each with its `field`"),
        (status = 502, description = "`import_failed`: a step failed after writing began. Nothing of the import remains")
    )
)]
pub async fn import(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let s = svc(&state);
    if let Err(e) = vizier_core::access::require(&user, vizier_core::access::perm::CREATE) {
        return refuse(e);
    }
    let upload = match read_upload(multipart).await {
        Ok(upload) => upload,
        Err(e) => return refuse(e),
    };
    let choices = match service::import_choices(upload.choices.as_deref()) {
        Ok(choices) => choices,
        Err(e) => return refuse(e),
    };
    match service::import(&s, &user, upload.file.path(), choices).await {
        Ok(saved) => ok(StatusCode::OK, saved),
        Err(e) => refuse(e),
    }
}

/// The whole envelope: a refusal carries a `code` and what it is about, which the page reads.
fn refuse(e: ServiceError) -> Response {
    crate::error::ApiError(e).into_response()
}
