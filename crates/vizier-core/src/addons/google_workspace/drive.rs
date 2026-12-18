//! Drive, Docs and Sheets read operations: search, export documents as markdown/CSV/text,
//! and download other binaries for the session file area. Nothing is written back to Drive.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::addons::google_workspace::{
    self,
    client::{GoogleClient, GoogleError},
};

pub const MAX_SEARCH_RESULTS: usize = 25;
pub const DEFAULT_SEARCH_RESULTS: usize = 10;
pub const MAX_READ_BYTES: usize = 65536;
pub const DEFAULT_READ_BYTES: usize = 65536;
pub const MAX_SHEET_ROWS: usize = 200;
pub const MAX_SHEET_COLS: usize = 26;
pub const MAX_FILE_BYTES: usize = 20 * 1024 * 1024;
const MAX_TEXT_FETCH_BYTES: usize = 8 * 1024 * 1024;

pub const DOC_MIME: &str = "application/vnd.google-apps.document";
pub const SHEET_MIME: &str = "application/vnd.google-apps.spreadsheet";
pub const SLIDES_MIME: &str = "application/vnd.google-apps.presentation";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub modified_time: String,
    pub owner: String,
    pub web_link: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Doc,
    Sheet,
    Slides,
    File,
}

impl DriveKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Doc => "doc",
            Self::Sheet => "sheet",
            Self::Slides => "slides",
            Self::File => "file",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveRead {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub kind: DriveKind,
    pub content: String,
    pub truncated: bool,
    pub range: Option<String>,
    pub bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOwner {
    #[serde(default)]
    email_address: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDriveFile {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mime_type: Option<String>,
    #[serde(default)]
    modified_time: Option<String>,
    #[serde(default)]
    owners: Vec<RawOwner>,
    #[serde(default)]
    web_view_link: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMetadata {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mime_type: Option<String>,
    #[serde(default)]
    size: Option<Value>,
}

fn escape_query_text(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn has_drive_operator(query: &str) -> bool {
    query.contains(" contains ") || query.contains(" = ") || query.contains(" and ") || query.contains(" or ")
}

fn build_drive_query(query: &str, mime_type: Option<&str>) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let trimmed = query.trim();
    if !trimmed.is_empty() {
        if has_drive_operator(trimmed) {
            parts.push(format!("({trimmed})"));
        } else {
            let escaped = escape_query_text(trimmed);
            parts.push(format!(
                "(name contains '{escaped}' or fullText contains '{escaped}')"
            ));
        }
    }
    if let Some(mime_type) = mime_type.map(str::trim).filter(|m| !m.is_empty()) {
        let escaped = escape_query_text(mime_type);
        parts.push(format!("mimeType = '{escaped}'"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" and "))
    }
}

/// Search Drive by name or full text, capped at `MAX_SEARCH_RESULTS`.
pub async fn search(
    client: &GoogleClient,
    query: &str,
    max_results: Option<usize>,
    mime_type: Option<&str>,
) -> Result<Vec<DriveFile>, GoogleError> {
    let limit = max_results
        .unwrap_or(DEFAULT_SEARCH_RESULTS)
        .clamp(1, MAX_SEARCH_RESULTS);
    let page_size = limit.to_string();
    let q = build_drive_query(query, mime_type);
    let mut params: Vec<(&str, &str)> = vec![
        ("pageSize", page_size.as_str()),
        (
            "fields",
            "files(id,name,mimeType,modifiedTime,owners(emailAddress),webViewLink)",
        ),
        ("orderBy", "modifiedTime desc"),
    ];
    if let Some(q) = &q {
        params.push(("q", q.as_str()));
    }
    let value = client
        .get_json_at(&google_workspace::drive_base(), "/files", &params)
        .await?;
    let files = value
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::with_capacity(files.len().min(limit));
    for item in files.into_iter().take(limit) {
        let Ok(raw) = serde_json::from_value::<RawDriveFile>(item) else {
            continue;
        };
        out.push(DriveFile {
            id: raw.id,
            name: raw.name.unwrap_or_default(),
            mime_type: raw.mime_type.unwrap_or_default(),
            modified_time: raw.modified_time.unwrap_or_default(),
            owner: raw
                .owners
                .into_iter()
                .find_map(|owner| owner.email_address)
                .unwrap_or_default(),
            web_link: raw.web_view_link.unwrap_or_default(),
        });
    }
    Ok(out)
}

fn parse_size(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::String(text) => text.trim().parse::<u64>().ok(),
        Value::Number(number) => number.as_u64(),
        _ => None,
    }
}

fn truncate_text(mut text: String, max_bytes: usize) -> (String, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text, true)
}

fn decode_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => {
            if *flag {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

fn csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn to_csv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| row.iter().map(|cell| csv_field(cell)).collect::<Vec<_>>().join(","))
        .collect::<Vec<_>>()
        .join("\n")
}

fn column_letter(count: usize) -> String {
    if count == 0 {
        return "A".to_string();
    }
    let count = count.min(MAX_SHEET_COLS);
    let mut letter = String::new();
    let mut n = count;
    while n > 0 {
        let rem = (n - 1) % 26;
        letter.insert(0, char::from(b'A' + rem as u8));
        n = (n - 1) / 26;
    }
    letter
}

fn range_read(
    response_range: Option<&str>,
    requested: &str,
    rows: usize,
    cols: usize,
    clipped: bool,
) -> String {
    if !clipped {
        return response_range
            .map(str::to_string)
            .unwrap_or_else(|| requested.to_string());
    }
    let prefix = response_range
        .and_then(|range| range.split_once('!').map(|(sheet, _)| format!("{sheet}!")))
        .unwrap_or_default();
    let last_row = rows.max(1);
    format!("{prefix}A1:{}{last_row}", column_letter(cols))
}

async fn read_sheet(
    client: &GoogleClient,
    file_id: &str,
    range: Option<&str>,
    max_bytes: usize,
) -> Result<(String, bool, String), GoogleError> {
    let requested = range
        .map(str::trim)
        .filter(|range| !range.is_empty())
        .unwrap_or("A1:Z200");
    let path = format!(
        "/spreadsheets/{}/values/{}",
        google_workspace::encode_path_segment(file_id),
        google_workspace::encode_path_segment(requested)
    );
    let value = client
        .get_json_at(
            &google_workspace::sheets_base(),
            &path,
            &[("majorDimension", "ROWS")],
        )
        .await?;
    let response_range = value.get("range").and_then(Value::as_str);
    let raw_rows = value
        .get("values")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut clipped = raw_rows.len() > MAX_SHEET_ROWS;
    let rows: Vec<Vec<String>> = raw_rows
        .into_iter()
        .take(MAX_SHEET_ROWS)
        .map(|row| {
            let cells = row.as_array().cloned().unwrap_or_default();
            if cells.len() > MAX_SHEET_COLS {
                clipped = true;
            }
            cells
                .into_iter()
                .take(MAX_SHEET_COLS)
                .map(|cell| cell_text(&cell))
                .collect()
        })
        .collect();
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let range = range_read(response_range, requested, rows.len(), cols, clipped);
    let csv = to_csv(&rows);
    let (content, cut) = truncate_text(csv, max_bytes);
    Ok((content, clipped || cut, range))
}

/// Read one Drive file. Google Docs become markdown, Sheets CSV, Slides text; any other file's
/// bytes are returned for the session file area instead of being inlined.
pub async fn read(
    client: &GoogleClient,
    file_id: &str,
    range: Option<&str>,
    max_bytes: Option<usize>,
) -> Result<DriveRead, GoogleError> {
    let file_id = file_id.trim();
    if file_id.is_empty() {
        return Err(GoogleError::Unsupported);
    }
    let max_bytes = max_bytes
        .unwrap_or(DEFAULT_READ_BYTES)
        .clamp(0, MAX_READ_BYTES);
    let encoded_id = google_workspace::encode_path_segment(file_id);
    let meta_value = client
        .get_json_at(
            &google_workspace::drive_base(),
            &format!("/files/{encoded_id}"),
            &[("fields", "id,name,mimeType,size")],
        )
        .await?;
    let meta: RawMetadata =
        serde_json::from_value(meta_value).map_err(|_| GoogleError::Transient)?;
    let id = meta.id.unwrap_or_else(|| file_id.to_string());
    let name = meta.name.unwrap_or_else(|| "file".to_string());
    let mime_type = meta.mime_type.unwrap_or_default();
    let size = parse_size(meta.size.as_ref());
    let base = google_workspace::drive_base();
    match mime_type.as_str() {
        DOC_MIME => {
            let bytes = client
                .get_bytes_at(
                    &base,
                    &format!("/files/{encoded_id}/export"),
                    &[("mimeType", "text/markdown")],
                    MAX_TEXT_FETCH_BYTES,
                )
                .await?;
            let (content, truncated) = truncate_text(decode_text(&bytes), max_bytes);
            Ok(DriveRead {
                id,
                name,
                mime_type,
                kind: DriveKind::Doc,
                content,
                truncated,
                range: None,
                bytes: None,
            })
        }
        SHEET_MIME => {
            let (content, truncated, range) =
                read_sheet(client, file_id, range, max_bytes).await?;
            Ok(DriveRead {
                id,
                name,
                mime_type,
                kind: DriveKind::Sheet,
                content,
                truncated,
                range: Some(range),
                bytes: None,
            })
        }
        SLIDES_MIME => {
            let bytes = client
                .get_bytes_at(
                    &base,
                    &format!("/files/{encoded_id}/export"),
                    &[("mimeType", "text/plain")],
                    MAX_TEXT_FETCH_BYTES,
                )
                .await?;
            let (content, truncated) = truncate_text(decode_text(&bytes), max_bytes);
            Ok(DriveRead {
                id,
                name,
                mime_type,
                kind: DriveKind::Slides,
                content,
                truncated,
                range: None,
                bytes: None,
            })
        }
        other if other.starts_with("application/vnd.google-apps.") => Err(GoogleError::Unsupported),
        _ => {
            if size.is_some_and(|size| size > MAX_FILE_BYTES as u64) {
                return Err(GoogleError::TooLarge);
            }
            let bytes = client
                .get_bytes_at(
                    &base,
                    &format!("/files/{encoded_id}"),
                    &[("alt", "media")],
                    MAX_FILE_BYTES,
                )
                .await?;
            Ok(DriveRead {
                id,
                name,
                mime_type,
                kind: DriveKind::File,
                content: String::new(),
                truncated: false,
                range: None,
                bytes: Some(bytes),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::{
        Json, Router,
        extract::{Path, Query, State},
        http::StatusCode,
        response::IntoResponse,
        routing::get,
    };
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        config::VizierConfig,
        schema::{EventAction, EventDraft, Integration, IntegrationFamily, Requester},
        storage::integration::IntegrationStorage,
    };

    type QueryLog = Arc<Mutex<Vec<Vec<(String, String)>>>>;

    #[derive(Clone, Default)]
    struct Stub {
        queries: QueryLog,
        sheet_ranges: Arc<Mutex<Vec<String>>>,
    }

    async fn files(
        State(stub): State<Stub>,
        Query(query): Query<std::collections::HashMap<String, String>>,
    ) -> impl IntoResponse {
        let mut pairs: Vec<(String, String)> = query.into_iter().collect();
        pairs.sort();
        stub.queries.lock().unwrap().push(pairs);
        let files: Vec<Value> = (0..30)
            .map(|i| {
                json!({
                    "id": format!("f{i}"),
                    "name": format!("File {i}.pdf"),
                    "mimeType": "application/pdf",
                    "modifiedTime": "2026-12-12T08:31:00Z",
                    "owners": [{"emailAddress": "owner@example.com"}],
                    "webViewLink": format!("https://drive.google.com/file/d/f{i}")
                })
            })
            .collect();
        Json(json!({"files": files}))
    }

    async fn metadata(
        State(_stub): State<Stub>,
        Path(id): Path<String>,
        Query(query): Query<std::collections::HashMap<String, String>>,
    ) -> impl IntoResponse {
        if query.get("alt").map(String::as_str) == Some("media") {
            if id == "forbidden" {
                return (StatusCode::FORBIDDEN, "{}").into_response();
            }
            return (
                StatusCode::OK,
                [("content-type", "application/pdf")],
                b"%PDF-1.4 fake bytes".to_vec(),
            )
                .into_response();
        }
        match id.as_str() {
            "forbidden" => (StatusCode::FORBIDDEN, "{}").into_response(),
            "missing" => (StatusCode::NOT_FOUND, "{}").into_response(),
            "doc1" => Json(json!({
                "id": "doc1", "name": "Plan", "mimeType": DOC_MIME
            }))
            .into_response(),
            "sheet1" => Json(json!({
                "id": "sheet1", "name": "Budget", "mimeType": SHEET_MIME
            }))
            .into_response(),
            "bigsheet" => Json(json!({
                "id": "bigsheet", "name": "Big", "mimeType": SHEET_MIME
            }))
            .into_response(),
            "slides1" => Json(json!({
                "id": "slides1", "name": "Deck", "mimeType": SLIDES_MIME
            }))
            .into_response(),
            "pdf1" => Json(json!({
                "id": "pdf1", "name": "report.pdf", "mimeType": "application/pdf", "size": "24"
            }))
            .into_response(),
            "big1" => Json(json!({
                "id": "big1", "name": "huge.pdf", "mimeType": "application/pdf", "size": (MAX_FILE_BYTES + 1).to_string()
            }))
            .into_response(),
            "form1" => Json(json!({
                "id": "form1", "name": "Form", "mimeType": "application/vnd.google-apps.form"
            }))
            .into_response(),
            _ => (StatusCode::NOT_FOUND, "{}").into_response(),
        }
    }

    async fn export_file(
        Path(id): Path<String>,
        Query(query): Query<std::collections::HashMap<String, String>>,
    ) -> impl IntoResponse {
        if id == "forbidden" {
            return (StatusCode::FORBIDDEN, "{}").into_response();
        }
        match query.get("mimeType").map(String::as_str) {
            Some("text/markdown") => "# Plan\n\nBody".into_response(),
            Some("text/plain") => "Slide 1\nHello".into_response(),
            _ => (StatusCode::BAD_REQUEST, "{}").into_response(),
        }
    }

    async fn sheet_values(
        State(stub): State<Stub>,
        Path((id, range)): Path<(String, String)>,
    ) -> impl IntoResponse {
        stub.sheet_ranges.lock().unwrap().push(range);
        if id == "bigsheet" {
            let rows: Vec<Vec<Value>> = (0..205)
                .map(|row| {
                    (0..27)
                        .map(|col| json!(format!("r{row}c{col}")))
                        .collect()
                })
                .collect();
            return Json(json!({
                "range": "Sheet1!A1:AA205",
                "values": rows
            }))
            .into_response();
        }
        Json(json!({
            "range": "Sheet1!A1:C2",
            "values": [["A", "B", "C"], [1, true, null]]
        }))
        .into_response()
    }

    async fn stub() -> (String, Stub) {
        let stub = Stub::default();
        let app = Router::new()
            .route("/drive/v3/files", get(files))
            .route("/drive/v3/files/{id}", get(metadata))
            .route("/drive/v3/files/{id}/export", get(export_file))
            .route("/sheets/v4/spreadsheets/{id}/values/{range}", get(sheet_values))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, stub)
    }

    async fn setup() -> (crate::dependencies::VizierDependencies, Integration, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = crate::dependencies::VizierDependencies::new(config).await.unwrap();
        let integration = Integration {
            id: "g1".into(),
            kind: "google_workspace".into(),
            family: IntegrationFamily::Addon,
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid",
                "client_secret": "sec",
                "refresh_token": "refresh",
                "account": "owner@example.com",
                "gmail": false,
                "calendar": false,
                "drive": true,
                "granted_scopes": [
                    "https://www.googleapis.com/auth/drive.readonly",
                    "https://www.googleapis.com/auth/documents.readonly",
                    "https://www.googleapis.com/auth/spreadsheets.readonly"
                ]
            }),
            enabled: true,
            attention: None,
            creator: None,
            agents: vec![],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        deps.storage
            .save_integration(
                &integration,
                Some("a1"),
                &[EventDraft::new(Requester::User("p".into()), EventAction::Created)],
            )
            .await
            .unwrap();
        deps.token_cache.put(
            "g1",
            "access-token",
            crate::time::now() + chrono::Duration::seconds(3600),
        );
        (deps, integration, dir)
    }

    #[tokio::test]
    async fn search_caps_at_twenty_five_and_builds_the_query() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, stub) = stub().await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);
        let hits = search(&client, "invoice", Some(100), None).await.unwrap();
        assert_eq!(hits.len(), 25);
        assert_eq!(hits[0].name, "File 0.pdf");
        assert_eq!(hits[0].owner, "owner@example.com");
        let queries = stub.queries.lock().unwrap().clone();
        let query: std::collections::HashMap<_, _> = queries[0].iter().cloned().collect();
        let q = query.get("q").unwrap();
        assert!(q.contains("name contains 'invoice'"), "{q}");
        assert!(q.contains("fullText contains 'invoice'"), "{q}");
        assert_eq!(query.get("pageSize").map(String::as_str), Some("25"));

        let hits = search(&client, "invoice", None, Some("application/pdf")).await.unwrap();
        assert!(!hits.is_empty());
        let queries = stub.queries.lock().unwrap().clone();
        let query: std::collections::HashMap<_, _> = queries[1].iter().cloned().collect();
        let q = query.get("q").unwrap();
        assert!(q.contains("mimeType = 'application/pdf'"), "{q}");
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn every_mime_path_has_its_own_kind_and_a_403_is_no_permission() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, stub) = stub().await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);

        let doc = read(&client, "doc1", None, None).await.unwrap();
        assert_eq!(doc.kind, DriveKind::Doc);
        assert_eq!(doc.content, "# Plan\n\nBody");
        assert!(!doc.truncated);

        let sheet = read(&client, "sheet1", Some("A1:C2"), None).await.unwrap();
        assert_eq!(sheet.kind, DriveKind::Sheet);
        assert_eq!(sheet.content, "A,B,C\n1,TRUE,");
        assert_eq!(sheet.range.as_deref(), Some("Sheet1!A1:C2"));
        assert!(!sheet.truncated);

        let slides = read(&client, "slides1", None, None).await.unwrap();
        assert_eq!(slides.kind, DriveKind::Slides);
        assert_eq!(slides.content, "Slide 1\nHello");

        let pdf = read(&client, "pdf1", None, None).await.unwrap();
        assert_eq!(pdf.kind, DriveKind::File);
        assert!(pdf.content.is_empty());
        assert_eq!(pdf.name, "report.pdf");
        assert!(pdf.bytes.as_deref().unwrap().starts_with(b"%PDF"));

        assert_eq!(read(&client, "big1", None, None).await, Err(GoogleError::TooLarge));
        assert_eq!(read(&client, "form1", None, None).await, Err(GoogleError::Unsupported));
        assert_eq!(
            read(&client, "forbidden", None, None).await,
            Err(GoogleError::NoPermission)
        );
        assert_eq!(read(&client, "missing", None, None).await, Err(GoogleError::NotFound));
        let _ = stub;
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_sheet_is_capped_at_200_rows_and_26_columns_and_says_it_was_cut() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, stub) = stub().await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);
        let sheet = read(&client, "bigsheet", Some("A1:AA205"), None).await.unwrap();
        assert!(sheet.truncated);
        assert_eq!(sheet.range.as_deref(), Some("Sheet1!A1:Z200"));
        let lines: Vec<&str> = sheet.content.split('\n').collect();
        assert_eq!(lines.len(), MAX_SHEET_ROWS);
        assert_eq!(lines[0].split(',').count(), MAX_SHEET_COLS);
        assert_eq!(lines[0].split(',').next(), Some("r0c0"));
        assert_eq!(lines[0].split(',').next_back(), Some("r0c25"));
        assert_eq!(stub.sheet_ranges.lock().unwrap()[0], "A1:AA205");
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_truncated_read_says_so_and_stays_within_max_bytes() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, _stub) = stub().await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);
        let doc = read(&client, "doc1", None, Some(5)).await.unwrap();
        assert!(doc.truncated);
        assert_eq!(doc.content, "# Pla");
        assert_eq!(doc.content.len(), 5);
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }
}
