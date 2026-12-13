//! `Messaging` over NATS core.
//!
//! The envelope's payload is the NATS message body, as raw bytes; its other fields travel as one
//! JSON header, `Vizier-Envelope`. JSON of the payload itself would be an array of numbers, up to
//! four times its size, and a 1 MiB payload would no longer fit the server's message limit.
//! `Vizier-V`, `Vizier-Kind`, `traceparent` and `tracestate` are copied into headers of their own
//! for operators' tooling; the receiving side reads only `Vizier-Envelope`.

use std::time::Duration;

use async_nats::connection::State;
use async_nats::{Client, HeaderMap, HeaderValue, Message, Request, RequestErrorKind};
use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use serde_json::{Value, json};
use vizier_schema::{
    BusError, Envelope, Headers, Messaging, SUBSCRIPTION_DEPTH, Subject, SubjectPattern,
    Subscription, Delivery,
};

use crate::kv::closed;

const ENVELOPE_HEADER: &str = "Vizier-Envelope";

/// The messaging half of the NATS bus.
#[derive(Clone)]
pub struct NatsMessaging {
    client: Client,
}

impl NatsMessaging {
    pub(crate) fn new(client: Client) -> Self {
        Self { client }
    }

    /// While disconnected the client would buffer a publish and send it later, or never; the
    /// contract wants the caller told.
    fn ensure_connected(&self) -> Result<(), BusError> {
        match self.client.connection_state() {
            State::Connected => Ok(()),
            _ => Err(BusError::Closed),
        }
    }
}

fn encode(envelope: &Envelope) -> Result<(HeaderMap, Bytes), BusError> {
    let meta = json!({
        "v": envelope.v,
        "kind": envelope.kind,
        "headers": envelope.headers,
        "queued_at_ms": envelope.queued_at_ms,
    });
    let mut headers = HeaderMap::new();
    // JSON escapes line breaks, so this value is always a valid header.
    let meta: HeaderValue = meta.to_string().parse().map_err(|e| BusError::Decode(format!("{e}")))?;
    headers.insert(ENVELOPE_HEADER, meta);
    headers.insert("Vizier-V", envelope.v.to_string().as_str());
    let mirrored = [
        ("Vizier-Kind", Some(envelope.kind.as_str())),
        ("traceparent", envelope.header("traceparent")),
        ("tracestate", envelope.header("tracestate")),
    ];
    for (name, value) in mirrored {
        // Only a copy: a value no header can hold is still in `Vizier-Envelope`.
        if let Some(Ok(value)) = value.map(str::parse::<HeaderValue>) {
            headers.insert(name, value);
        }
    }
    Ok((headers, Bytes::from(envelope.payload.clone())))
}

fn decode(message: &Message) -> Result<(Subject, Envelope), BusError> {
    let subject = Subject::parse(message.subject.as_str())?;
    let meta = message
        .headers
        .as_ref()
        .and_then(|h| h.get(ENVELOPE_HEADER))
        .ok_or_else(|| BusError::Decode(format!("no {ENVELOPE_HEADER} header")))?;
    let meta: Value = serde_json::from_str(meta.as_str()).map_err(|e| BusError::Decode(e.to_string()))?;
    let v = meta.get("v").and_then(Value::as_u64).and_then(|v| u8::try_from(v).ok());
    let kind = meta.get("kind").and_then(Value::as_str);
    let (Some(v), Some(kind)) = (v, kind) else {
        return Err(BusError::Decode(format!("{ENVELOPE_HEADER} lacks v or kind")));
    };
    let headers: Headers = match meta.get("headers") {
        Some(h) => serde_json::from_value(h.clone()).map_err(|e| BusError::Decode(e.to_string()))?,
        None => Headers::new(),
    };
    // The NATS reply subject is the one place a reply address lives, for a `request` and for a
    // `publish` that named one alike.
    let reply_to = message.reply.as_ref().and_then(|r| Subject::parse(r.as_str()).ok());
    Ok((
        subject,
        Envelope {
            v,
            kind: kind.to_string(),
            reply_to,
            headers,
            queued_at_ms: meta.get("queued_at_ms").and_then(Value::as_u64),
            payload: message.payload.to_vec(),
        },
    ))
}

#[async_trait]
impl Messaging for NatsMessaging {
    async fn publish(&self, subject: &Subject, envelope: Envelope) -> Result<(), BusError> {
        envelope.check_size()?;
        self.ensure_connected()?;
        let (headers, body) = encode(&envelope)?;
        let sent = match &envelope.reply_to {
            Some(reply) => {
                self.client
                    .publish_with_reply_and_headers(subject.to_string(), reply.to_string(), headers, body)
                    .await
            }
            None => self.client.publish_with_headers(subject.to_string(), headers, body).await,
        };
        sent.map_err(|e| closed("publish", e))
    }

    async fn request(
        &self,
        subject: &Subject,
        envelope: Envelope,
        timeout: Duration,
    ) -> Result<Envelope, BusError> {
        envelope.check_size()?;
        self.ensure_connected()?;
        let (headers, body) = encode(&envelope)?;
        let request = Request::new().headers(headers).payload(body).timeout(Some(timeout));
        let reply = match self.client.send_request(subject.to_string(), request).await {
            Ok(reply) => reply,
            Err(e) => {
                return Err(match e.kind() {
                    RequestErrorKind::NoResponders => BusError::NoResponders,
                    RequestErrorKind::TimedOut => BusError::Timeout,
                    _ => closed("request", e),
                });
            }
        };
        decode(&reply).map(|(_, envelope)| envelope)
    }

    async fn subscribe(&self, pattern: SubjectPattern) -> Result<Subscription, BusError> {
        let mut subscriber =
            self.client.subscribe(pattern.to_string()).await.map_err(|e| closed("subscribe", e))?;
        let (tx, rx) = Subscription::channel(SUBSCRIPTION_DEPTH);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                let message = tokio::select! {
                    message = subscriber.next() => message,
                    _ = tick.tick() => {
                        if tx.is_closed() { break }
                        continue;
                    }
                };
                let Some(message) = message else { break };
                match decode(&message) {
                    Ok((subject, envelope)) => {
                        if tx.deliver(&subject, &envelope) == Delivery::Closed {
                            break;
                        }
                    }
                    Err(e) => {
                        tracing::warn!(subject = %message.subject, error = %e, "nats: dropped a message that is not a Vizier envelope");
                    }
                }
            }
            let _ = subscriber.unsubscribe().await;
        });
        Ok(rx)
    }
}
