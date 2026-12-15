//! Gmail API operations: search, read a message or thread, create and reply drafts, download an
//! attachment. All caps live here; fencing happens in the tool layer.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    agents::tools::untrusted,
    addons::google_workspace::{
        client::{GoogleClient, GoogleError},
        convert::{
            self, DEFAULT_BODY_CAP, Headers, MessagePart, PartBody, body_markdown, decode_data,
            headers, internal_date,
        },
    },
};

pub const MAX_SEARCH_RESULTS: usize = 25;
pub const MAX_THREAD_MESSAGES: usize = 20;
pub const MAX_SAVED_ATTACHMENTS: usize = 3;
pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
const MAX_SEARCH_PAGES: usize = 5;
const DEFAULT_SEARCH_RESULTS: usize = 10;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub label_ids: Vec<String>,
    #[serde(default)]
    pub snippet: Option<String>,
    #[serde(default)]
    pub internal_date: Option<String>,
    #[serde(default)]
    pub payload: Option<MessagePart>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageRef {
    #[serde(default)]
    id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListResponse {
    #[serde(default)]
    messages: Vec<MessageRef>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadResponse {
    #[serde(default)]
    messages: Vec<RawMessage>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftMessage {
    #[serde(default)]
    id: String,
    #[serde(default)]
    thread_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftResponse {
    #[serde(default)]
    id: String,
    #[serde(default)]
    message: Option<DraftMessage>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentResponse {
    #[serde(default)]
    data: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GmailSearchHit {
    pub id: String,
    pub thread_id: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub labels: Vec<String>,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GmailAttachment {
    pub name: String,
    pub size: u64,
    pub attachment_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GmailMessage {
    pub id: String,
    pub thread_id: String,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub date: String,
    pub labels: Vec<String>,
    pub body_markdown: String,
    pub body_truncated: bool,
    pub attachments: Vec<GmailAttachment>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GmailThread {
    pub thread_id: String,
    pub subject: String,
    pub messages: Vec<GmailMessage>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GmailDraft {
    pub draft_id: String,
    pub message_id: String,
    pub thread_id: String,
}

fn collect_attachments(part: &MessagePart, out: &mut Vec<GmailAttachment>) {
    let attachment_id = part.body.as_ref().and_then(|b| b.attachment_id.clone());
    let filename = part.filename.as_deref().unwrap_or("").trim();
    if !filename.is_empty() || attachment_id.is_some() {
        out.push(GmailAttachment {
            name: if filename.is_empty() { "attachment".into() } else { filename.to_string() },
            size: part.body.as_ref().and_then(|b| b.size).unwrap_or(0),
            attachment_id,
        });
    }
    for child in &part.parts {
        collect_attachments(child, out);
    }
}

fn message_from_raw(raw: RawMessage, max_body_bytes: usize) -> GmailMessage {
    let payload = raw.payload.unwrap_or_default();
    let header_set = headers(&payload);
    let converted = body_markdown(&payload, max_body_bytes);
    let mut attachments = Vec::new();
    collect_attachments(&payload, &mut attachments);
    GmailMessage {
        id: raw.id,
        thread_id: raw.thread_id,
        from: header_set.from,
        to: header_set.to,
        cc: header_set.cc,
        subject: header_set.subject,
        date: raw
            .internal_date
            .as_deref()
            .map(internal_date)
            .unwrap_or_default(),
        labels: raw.label_ids,
        body_markdown: converted.markdown,
        body_truncated: converted.truncated,
        attachments,
    }
}

/// Search the mailbox with Gmail's own query syntax. Results are capped at `MAX_SEARCH_RESULTS`.
pub async fn search(
    client: &GoogleClient,
    query: &str,
    max_results: Option<usize>,
    include_spam_trash: bool,
) -> Result<Vec<GmailSearchHit>, GoogleError> {
    let limit = max_results
        .unwrap_or(DEFAULT_SEARCH_RESULTS)
        .clamp(1, MAX_SEARCH_RESULTS);
    let mut hits = Vec::new();
    let mut page_token: Option<String> = None;
    for _ in 0..MAX_SEARCH_PAGES {
        let remaining = limit.saturating_sub(hits.len());
        if remaining == 0 {
            break;
        }
        let mut query_params: Vec<(&str, String)> = vec![
            ("maxResults", remaining.to_string()),
            ("includeSpamTrash", include_spam_trash.to_string()),
        ];
        if !query.trim().is_empty() {
            query_params.push(("q", query.to_string()));
        }
        if let Some(token) = &page_token {
            query_params.push(("pageToken", token.clone()));
        }
        let borrowed: Vec<(&str, &str)> = query_params
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect();
        let page: ListResponse = serde_json::from_value(
            client
                .get_json("/users/me/messages", &borrowed)
                .await?,
        )
        .map_err(|_| GoogleError::Transient)?;
        if page.messages.is_empty() {
            break;
        }
        for reference in page.messages {
            if hits.len() >= limit {
                break;
            }
            let raw_value = client
                .get_json(
                    &format!("/users/me/messages/{}", reference.id),
                    &[
                        ("format", "metadata"),
                        ("metadataHeaders", "From"),
                        ("metadataHeaders", "Subject"),
                        ("metadataHeaders", "Date"),
                    ],
                )
                .await?;
            let raw: RawMessage =
                serde_json::from_value(raw_value).map_err(|_| GoogleError::Transient)?;
            let payload = raw.payload.clone().unwrap_or_default();
            let header_set = headers(&payload);
            hits.push(GmailSearchHit {
                id: raw.id,
                thread_id: raw.thread_id,
                from: header_set.from,
                subject: header_set.subject,
                date: raw
                    .internal_date
                    .as_deref()
                    .map(internal_date)
                    .unwrap_or_default(),
                labels: raw.label_ids,
                snippet: raw.snippet.unwrap_or_default(),
            });
        }
        page_token = page.next_page_token;
        if page_token.is_none() {
            break;
        }
    }
    Ok(hits)
}

fn clamp_body(max_body_bytes: Option<usize>) -> usize {
    max_body_bytes.unwrap_or(DEFAULT_BODY_CAP).clamp(0, DEFAULT_BODY_CAP)
}

/// Read one message with `format=full` requested once.
pub async fn message(
    client: &GoogleClient,
    message_id: &str,
    max_body_bytes: Option<usize>,
) -> Result<GmailMessage, GoogleError> {
    let value = client
        .get_json(
            &format!("/users/me/messages/{message_id}"),
            &[("format", "full")],
        )
        .await?;
    let raw: RawMessage = serde_json::from_value(value).map_err(|_| GoogleError::Transient)?;
    Ok(message_from_raw(raw, clamp_body(max_body_bytes)))
}

/// Read a thread as its messages in order, capped at `MAX_THREAD_MESSAGES`.
pub async fn thread(
    client: &GoogleClient,
    thread_id: &str,
    max_messages: Option<usize>,
    max_body_bytes: Option<usize>,
) -> Result<GmailThread, GoogleError> {
    let value = client
        .get_json(
            &format!("/users/me/threads/{thread_id}"),
            &[("format", "full")],
        )
        .await?;
    let response: ThreadResponse =
        serde_json::from_value(value).map_err(|_| GoogleError::Transient)?;
    let limit = max_messages.unwrap_or(20).clamp(1, MAX_THREAD_MESSAGES);
    let cap = clamp_body(max_body_bytes);
    let messages: Vec<GmailMessage> = response
        .messages
        .into_iter()
        .take(limit)
        .map(|raw| message_from_raw(raw, cap))
        .collect();
    let subject = messages
        .first()
        .map(|m| m.subject.clone())
        .unwrap_or_default();
    Ok(GmailThread {
        thread_id: thread_id.to_string(),
        subject,
        messages,
    })
}

/// Download one attachment's bytes.
pub async fn download_attachment(
    client: &GoogleClient,
    message_id: &str,
    attachment_id: &str,
) -> Result<Vec<u8>, GoogleError> {
    let value = client
        .get_json(
            &format!("/users/me/messages/{message_id}/attachments/{attachment_id}"),
            &[],
        )
        .await?;
    let response: AttachmentResponse =
        serde_json::from_value(value).map_err(|_| GoogleError::Transient)?;
    let data = response.data.as_deref().ok_or(GoogleError::Unsupported)?;
    decode_data(data).ok_or(GoogleError::Unsupported)
}

fn sanitize_header(value: &str) -> String {
    value
        .chars()
        .filter(|c| *c != '\r' && *c != '\n')
        .collect::<String>()
        .trim()
        .to_string()
}

/// Build RFC 2822 text with a plain text body.
fn rfc2822(header_lines: &[(&str, String)], body: &str) -> String {
    let mut out = String::new();
    for (name, value) in header_lines {
        let clean = sanitize_header(value);
        if !clean.is_empty() {
            out.push_str(&format!("{name}: {clean}\r\n"));
        }
    }
    out.push_str("MIME-Version: 1.0\r\n");
    out.push_str("Content-Type: text/plain; charset=\"UTF-8\"\r\n");
    out.push_str("Content-Transfer-Encoding: 8bit\r\n\r\n");
    out.push_str(body);
    out
}

fn encode_raw(raw: &str) -> String {
    URL_SAFE_NO_PAD.encode(raw.as_bytes())
}

/// Whether one address (with an optional display name) contains a usable address.
pub fn valid_address(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let address = match (trimmed.find('<'), trimmed.rfind('>')) {
        (Some(start), Some(end)) if end > start => trimmed[start + 1..end].trim(),
        (None, None) => trimmed,
        _ => return false,
    };
    let mut parts = address.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains(char::is_whitespace)
        && !local.contains(char::is_whitespace)
        && domain.contains('.')
}

fn join_recipients(list: &[String]) -> String {
    list.iter()
        .map(|r| r.trim())
        .filter(|r| !r.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Debug, Clone)]
pub struct NewDraft {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body_markdown: String,
}

/// Create a draft in no thread. Never sends.
pub async fn create_draft(
    client: &GoogleClient,
    draft: NewDraft,
) -> Result<GmailDraft, GoogleError> {
    for address in draft.to.iter().chain(&draft.cc).chain(&draft.bcc) {
        if !valid_address(address) {
            return Err(GoogleError::Unsupported);
        }
    }
    let raw = rfc2822(
        &[
            ("To", join_recipients(&draft.to)),
            ("Cc", join_recipients(&draft.cc)),
            ("Bcc", join_recipients(&draft.bcc)),
            ("Subject", draft.subject),
        ],
        &draft.body_markdown,
    );
    post_draft(client, &raw, None).await
}

async fn post_draft(
    client: &GoogleClient,
    raw: &str,
    thread_id: Option<&str>,
) -> Result<GmailDraft, GoogleError> {
    let mut message = serde_json::Map::new();
    message.insert("raw".into(), Value::String(encode_raw(raw)));
    if let Some(thread_id) = thread_id {
        message.insert("threadId".into(), Value::String(thread_id.to_string()));
    }
    let body = json!({ "message": Value::Object(message) });
    let response = client.post_json("/users/me/drafts", &body).await?;
    let parsed: DraftResponse =
        serde_json::from_value(response).map_err(|_| GoogleError::Transient)?;
    let draft_message = parsed.message.unwrap_or(DraftMessage { id: String::new(), thread_id: String::new() });
    Ok(GmailDraft {
        draft_id: parsed.id,
        message_id: draft_message.id,
        thread_id: draft_message.thread_id,
    })
}

fn split_addresses(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn reply_subject(subject: &str) -> String {
    let trimmed = subject.trim();
    if trimmed.to_ascii_lowercase().starts_with("re:") {
        trimmed.to_string()
    } else if trimmed.is_empty() {
        "Re:".to_string()
    } else {
        format!("Re: {trimmed}")
    }
}

/// Create a draft in the original message's thread. The quoted original is fenced.
pub async fn reply_draft(
    client: &GoogleClient,
    message_id: &str,
    body_markdown: &str,
    reply_all: bool,
    account: Option<&str>,
) -> Result<GmailDraft, GoogleError> {
    let value = client
        .get_json(
            &format!("/users/me/messages/{message_id}"),
            &[("format", "full")],
        )
        .await?;
    let raw: RawMessage = serde_json::from_value(value).map_err(|_| GoogleError::Transient)?;
    let payload = raw.payload.clone().unwrap_or_default();
    let original = headers(&payload);
    let original_body = convert::body_markdown(&payload, DEFAULT_BODY_CAP);
    let fenced_original = untrusted::fence(&original_body.markdown);

    let mut to = vec![original.from.clone()];
    let mut cc = Vec::new();
    if reply_all {
        let own = account.unwrap_or("").trim().to_ascii_lowercase();
        for address in split_addresses(&original.to).into_iter().chain(split_addresses(&original.cc)) {
            if own.is_empty() || !address.to_ascii_lowercase().contains(&own) {
                if !to.iter().any(|existing| existing.eq_ignore_ascii_case(&address)) {
                    if original.cc.to_lowercase().contains(&address.to_lowercase()) {
                        if !cc.iter().any(|existing: &String| existing.eq_ignore_ascii_case(&address)) {
                            cc.push(address);
                        }
                    } else {
                        to.push(address);
                    }
                }
            }
        }
    }
    let mut headers: Vec<(&str, String)> = vec![
        ("To", join_recipients(&to)),
        ("Cc", join_recipients(&cc)),
        ("Subject", reply_subject(&original.subject)),
    ];
    if let Some(id) = original.message_id.as_deref() {
        headers.push(("In-Reply-To", id.to_string()));
        let references = match original.references.as_deref() {
            Some(previous) => format!("{previous} {id}"),
            None => id.to_string(),
        };
        headers.push(("References", references));
    }
    let body = format!(
        "{body_markdown}\n\nOn {}, {} wrote:\n{fenced_original}\n",
        original.date, original.from
    );
    let raw_message = rfc2822(&headers, &body);
    post_draft(client, &raw_message, Some(&raw.thread_id)).await
}

/// The headers of an original message, for tools and tests.
pub fn original_headers(part: &MessagePart) -> Headers {
    convert::headers(part)
}

/// A part's decoded text, for tests and tools that inspect a raw payload.
pub fn part_text(part: &MessagePart) -> Option<String> {
    part.body.as_ref().and_then(|b: &PartBody| b.data.as_deref()).and_then(convert::decode_text)
}
