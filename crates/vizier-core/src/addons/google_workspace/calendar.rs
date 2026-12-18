//! Calendar read operations: list events in a bounded window and free/busy over up to five
//! calendars. No event body, no attachments, no writes.

use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::Value;

use crate::addons::google_workspace::{
    self,
    client::{GoogleClient, GoogleError},
};

pub const MAX_RANGE_DAYS: i64 = 31;
pub const MAX_EVENTS: usize = 50;
pub const DEFAULT_CALENDAR_ID: &str = "primary";
pub const MAX_FREE_BUSY_CALENDARS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CalendarAttendee {
    pub email: String,
    pub response: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CalendarEvent {
    pub id: String,
    pub summary: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: String,
    pub attendees: Vec<CalendarAttendee>,
    pub organizer: String,
    pub html_link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BusyBlock {
    pub calendar_id: String,
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTime {
    #[serde(default)]
    date_time: Option<String>,
    #[serde(default)]
    date: Option<String>,
}

impl RawTime {
    fn text(&self) -> String {
        self.date_time
            .clone()
            .or_else(|| self.date.clone())
            .unwrap_or_default()
    }

    fn is_date_only(&self) -> bool {
        self.date.is_some() && self.date_time.is_none()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAttendee {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    response_status: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOrganizer {
    #[serde(default)]
    email: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEvent {
    #[serde(default)]
    id: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    start: Option<RawTime>,
    #[serde(default)]
    end: Option<RawTime>,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    attendees: Vec<RawAttendee>,
    #[serde(default)]
    organizer: Option<RawOrganizer>,
    #[serde(default)]
    html_link: Option<String>,
}

fn parse_instant(value: &str) -> Option<DateTime<FixedOffset>> {
    let trimmed = value.trim();
    if let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(parsed);
    }
    let date = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()?;
    let naive = date.and_hms_opt(0, 0, 0)?;
    Some(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc).fixed_offset())
}

/// Clamp a requested window to `MAX_RANGE_DAYS`; unparseable bounds pass through so the API
/// answers the validation error itself.
fn normalize_range(time_min: &str, time_max: &str) -> Result<(String, String), GoogleError> {
    let (Some(start), Some(end)) = (parse_instant(time_min), parse_instant(time_max)) else {
        return Ok((time_min.trim().to_string(), time_max.trim().to_string()));
    };
    if end <= start {
        return Err(GoogleError::Unsupported);
    }
    let max_end = start + Duration::days(MAX_RANGE_DAYS);
    let end = if end > max_end { max_end } else { end };
    Ok((start.to_rfc3339(), end.to_rfc3339()))
}

/// Events in `[time_min, time_max]`, recurring events expanded, at most `MAX_EVENTS`.
pub async fn list_events(
    client: &GoogleClient,
    time_min: &str,
    time_max: &str,
    calendar_id: Option<&str>,
    max_results: Option<usize>,
) -> Result<Vec<CalendarEvent>, GoogleError> {
    let (time_min, time_max) = normalize_range(time_min, time_max)?;
    let calendar_id = calendar_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or(DEFAULT_CALENDAR_ID);
    let limit = max_results.unwrap_or(MAX_EVENTS).clamp(1, MAX_EVENTS);
    let max_results = limit.to_string();
    let path = format!(
        "/calendars/{}/events",
        google_workspace::encode_path_segment(calendar_id)
    );
    let value = client
        .get_json_at(
            &google_workspace::calendar_base(),
            &path,
            &[
                ("timeMin", time_min.as_str()),
                ("timeMax", time_max.as_str()),
                ("singleEvents", "true"),
                ("orderBy", "startTime"),
                ("maxResults", max_results.as_str()),
            ],
        )
        .await?;
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut events = Vec::with_capacity(items.len().min(limit));
    for item in items.into_iter().take(limit) {
        let Ok(raw) = serde_json::from_value::<RawEvent>(item) else {
            continue;
        };
        let start = raw.start.clone().unwrap_or_default();
        let end = raw.end.clone().unwrap_or_default();
        let all_day = start.is_date_only() || end.is_date_only();
        let attendees = raw
            .attendees
            .iter()
            .map(|attendee| CalendarAttendee {
                email: attendee.email.clone().unwrap_or_default(),
                response: attendee.response_status.clone().unwrap_or_default(),
            })
            .collect();
        events.push(CalendarEvent {
            id: raw.id,
            summary: raw.summary.unwrap_or_default(),
            start: start.text(),
            end: end.text(),
            all_day,
            location: raw.location.unwrap_or_default(),
            attendees,
            organizer: raw
                .organizer
                .and_then(|organizer| organizer.email)
                .unwrap_or_default(),
            html_link: raw.html_link.unwrap_or_default(),
        });
    }
    Ok(events)
}

/// Busy blocks for up to five calendars. The answer carries intervals only, never event details.
pub async fn free_busy(
    client: &GoogleClient,
    time_min: &str,
    time_max: &str,
    calendar_ids: &[String],
) -> Result<Vec<BusyBlock>, GoogleError> {
    let (time_min, time_max) = normalize_range(time_min, time_max)?;
    let mut ids: Vec<String> = Vec::new();
    for id in calendar_ids {
        let trimmed = id.trim();
        if trimmed.is_empty() || ids.iter().any(|existing| existing == trimmed) {
            continue;
        }
        ids.push(trimmed.to_string());
        if ids.len() >= MAX_FREE_BUSY_CALENDARS {
            break;
        }
    }
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let items: Vec<Value> = ids.iter().map(|id| serde_json::json!({ "id": id })).collect();
    let body = serde_json::json!({
        "timeMin": time_min,
        "timeMax": time_max,
        "items": items,
    });
    let value = client
        .post_json_at(&google_workspace::calendar_base(), "/freeBusy", &body)
        .await?;
    let calendars = value.get("calendars").and_then(Value::as_object);
    let mut blocks = Vec::new();
    for id in &ids {
        let Some(entry) = calendars.and_then(|map| map.get(id)) else {
            continue;
        };
        let Some(busy) = entry.get("busy").and_then(Value::as_array) else {
            continue;
        };
        for interval in busy {
            let start = interval
                .get("start")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let end = interval
                .get("end")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if start.is_empty() || end.is_empty() {
                continue;
            }
            blocks.push(BusyBlock {
                calendar_id: id.clone(),
                start: start.to_string(),
                end: end.to_string(),
            });
        }
    }
    Ok(blocks)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::{
        Json, Router,
        extract::{Path, Query, State},
        http::StatusCode,
        response::IntoResponse,
        routing::{get, post},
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
        event_queries: QueryLog,
        free_busy_bodies: Arc<Mutex<Vec<Value>>>,
        forbidden: Arc<Mutex<bool>>,
    }

    async fn events(
        State(stub): State<Stub>,
        Path(calendar_id): Path<String>,
        Query(query): Query<std::collections::HashMap<String, String>>,
    ) -> impl IntoResponse {
        if *stub.forbidden.lock().unwrap() {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"error": {"message": "Forbidden"}})),
            )
                .into_response();
        }
        let mut pairs: Vec<(String, String)> = query.into_iter().collect();
        pairs.sort();
        stub.event_queries.lock().unwrap().push(pairs);
        let mut items = vec![
            json!({
                "id": "ev-day",
                "summary": "Company holiday",
                "start": {"date": "2026-12-25"},
                "end": {"date": "2026-12-26"},
                "location": "Everywhere",
                "attendees": [
                    {"email": "a@example.com", "responseStatus": "accepted"},
                    {"email": "b@example.com", "responseStatus": "tentative"}
                ],
                "organizer": {"email": "owner@example.com"},
                "htmlLink": "https://calendar.google.com/event?eid=day"
            }),
            json!({
                "id": "ev-meet",
                "summary": "Design review",
                "start": {"dateTime": "2026-12-18T09:00:00+07:00"},
                "end": {"dateTime": "2026-12-18T10:00:00+07:00"},
                "attendees": [],
                "organizer": {"email": "owner@example.com"},
                "htmlLink": "https://calendar.google.com/event?eid=meet"
            }),
        ];
        if calendar_id == "many" {
            items = (0..80)
                .map(|i| {
                    json!({
                        "id": format!("e{i}"),
                        "summary": format!("Event {i}"),
                        "start": {"dateTime": "2026-12-18T09:00:00Z"},
                        "end": {"dateTime": "2026-12-18T10:00:00Z"}
                    })
                })
                .collect();
        }
        Json(json!({"items": items})).into_response()
    }

    async fn free_busy_handler(
        State(stub): State<Stub>,
        Json(body): Json<Value>,
    ) -> impl IntoResponse {
        stub.free_busy_bodies.lock().unwrap().push(body.clone());
        let items = body["items"].as_array().cloned().unwrap_or_default();
        let mut calendars = serde_json::Map::new();
        for item in items {
            let id = item["id"].as_str().unwrap_or_default().to_string();
            calendars.insert(
                id,
                json!({
                    "busy": [{"start": "2026-12-18T09:00:00Z", "end": "2026-12-18T10:00:00Z"}],
                    "events": [{"summary": "Secret meeting", "location": "Room 1"}]
                }),
            );
        }
        Json(json!({"calendars": calendars}))
    }

    async fn stub() -> (String, Stub) {
        let stub = Stub::default();
        let app = Router::new()
            .route("/calendar/v3/calendars/{id}/events", get(events))
            .route("/calendar/v3/freeBusy", post(free_busy_handler))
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
                "calendar": true,
                "drive": false,
                "granted_scopes": ["https://www.googleapis.com/auth/calendar.readonly"]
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
    async fn list_events_maps_all_day_and_attendees_and_expands_series() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, stub) = stub().await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);
        let events = list_events(
            &client,
            "2026-12-18T00:00:00+07:00",
            "2026-12-20T00:00:00+07:00",
            None,
            None,
        )
        .await
        .unwrap();
        assert_eq!(events.len(), 2);
        let all_day = events.iter().find(|e| e.id == "ev-day").unwrap();
        assert!(all_day.all_day);
        assert_eq!(all_day.start, "2026-12-25");
        assert_eq!(all_day.end, "2026-12-26");
        assert_eq!(all_day.attendees.len(), 2);
        assert_eq!(all_day.attendees[0].email, "a@example.com");
        assert_eq!(all_day.attendees[0].response, "accepted");
        assert_eq!(all_day.attendees[1].response, "tentative");
        assert_eq!(all_day.organizer, "owner@example.com");
        let timed = events.iter().find(|e| e.id == "ev-meet").unwrap();
        assert!(!timed.all_day);
        assert_eq!(timed.start, "2026-12-18T09:00:00+07:00");
        let queries = stub.event_queries.lock().unwrap().clone();
        let query: std::collections::HashMap<_, _> = queries[0].iter().cloned().collect();
        assert_eq!(query.get("singleEvents").map(String::as_str), Some("true"));
        assert_eq!(query.get("calendarId").map(String::as_str), None);
        assert_eq!(query.get("orderBy").map(String::as_str), Some("startTime"));
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn events_are_capped_at_fifty_and_the_range_at_thirty_one_days() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, stub) = stub().await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);
        let events = list_events(
            &client,
            "2026-01-01T00:00:00Z",
            "2026-06-01T00:00:00Z",
            Some("many"),
            Some(500),
        )
        .await
        .unwrap();
        assert_eq!(events.len(), 50);
        let queries = stub.event_queries.lock().unwrap().clone();
        let query: std::collections::HashMap<_, _> = queries[0].iter().cloned().collect();
        assert_eq!(query.get("maxResults").map(String::as_str), Some("50"));
        let time_min = query.get("timeMin").unwrap();
        let time_max = query.get("timeMax").unwrap();
        let start = DateTime::parse_from_rfc3339(time_min).unwrap();
        let end = DateTime::parse_from_rfc3339(time_max).unwrap();
        assert_eq!((end - start).num_days(), MAX_RANGE_DAYS);
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn free_busy_returns_intervals_only_and_caps_at_five_calendars() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, stub) = stub().await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);
        let ids: Vec<String> = (0..7).map(|i| format!("cal{i}@example.com")).collect();
        let blocks = free_busy(
            &client,
            "2026-12-18T00:00:00Z",
            "2026-12-19T00:00:00Z",
            &ids,
        )
        .await
        .unwrap();
        assert_eq!(blocks.len(), 5);
        assert_eq!(blocks[0].calendar_id, "cal0@example.com");
        assert_eq!(blocks[4].calendar_id, "cal4@example.com");
        let serialized = serde_json::to_string(&blocks).unwrap();
        assert!(!serialized.contains("Secret meeting"), "{serialized}");
        assert!(!serialized.contains("Room 1"), "{serialized}");
        let bodies = stub.free_busy_bodies.lock().unwrap().clone();
        assert_eq!(bodies[0]["items"].as_array().unwrap().len(), 5);
        assert!(bodies[0]["timeMin"].is_string());
        let _ = base;
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_forbidden_calendar_maps_to_no_permission() {
        let _guard = crate::tests_support::env_lock().await;
        let (base, stub) = stub().await;
        *stub.forbidden.lock().unwrap() = true;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup().await;
        let client = GoogleClient::new(deps, integration);
        let result = list_events(
            &client,
            "2026-12-18T00:00:00Z",
            "2026-12-19T00:00:00Z",
            None,
            None,
        )
        .await;
        assert_eq!(result, Err(GoogleError::NoPermission));
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }
}
