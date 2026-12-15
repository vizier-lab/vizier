//! Tracing context the engine carries across its own channels. Exporting it (OTLP) is the
//! host's job: the server binary sets it up in `cli::telemetry_init`.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// The trace a request belongs to, carried across the bus so the turn it starts joins its
/// sender's trace. It is plain strings and a timestamp, so it survives a hop between processes
/// (the W3C `traceparent` / `tracestate` headers travel in the envelope).
///
/// Without the `telemetry` feature there is no trace to carry; only the queue wait is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestTrace {
    /// W3C `traceparent` of the span that was current where the request was sent, if traced.
    pub traceparent: Option<String>,
    /// W3C `tracestate`, when the sender had one.
    pub tracestate: Option<String>,
    /// Unix milliseconds when the request first entered an agent's queue; a re-queued request
    /// keeps it.
    pub enqueued_at_ms: Option<u64>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl RequestTrace {
    /// Called by `VizierTransport::send_request`: fills whatever is not set yet.
    pub fn capture(&mut self) {
        #[cfg(feature = "telemetry")]
        if self.traceparent.is_none() {
            use opentelemetry::trace::TraceContextExt;
            use tracing_opentelemetry::OpenTelemetrySpanExt;

            let cx = tracing::Span::current().context();
            let span_context = cx.span().span_context().clone();
            if span_context.is_valid() {
                self.traceparent = Some(format!(
                    "00-{}-{}-{:02x}",
                    span_context.trace_id(),
                    span_context.span_id(),
                    span_context.trace_flags().to_u8()
                ));
                let state = span_context.trace_state().header();
                if !state.is_empty() {
                    self.tracestate = Some(state);
                }
            }
        }
        self.enqueued_at_ms.get_or_insert_with(now_ms);
    }

    /// Make `span` a child of the request's sender, when there was one.
    pub fn adopt(&self, span: &tracing::Span) {
        #[cfg(feature = "telemetry")]
        if let Some(parent) = self.span_context() {
            use opentelemetry::trace::TraceContextExt;
            use tracing_opentelemetry::OpenTelemetrySpanExt;

            let _ = span.set_parent(opentelemetry::Context::new().with_remote_span_context(parent));
        }
        #[cfg(not(feature = "telemetry"))]
        let _ = span;
    }

    /// The sender's span context, parsed back from the headers; `None` when absent or malformed.
    #[cfg(feature = "telemetry")]
    fn span_context(&self) -> Option<opentelemetry::trace::SpanContext> {
        use opentelemetry::trace::{SpanContext, SpanId, TraceFlags, TraceId, TraceState};

        let mut parts = self.traceparent.as_deref()?.split('-');
        let (version, trace_id, span_id, flags) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if version != "00" || parts.next().is_some() {
            return None;
        }
        let trace_id = TraceId::from_hex(trace_id).ok()?;
        let span_id = SpanId::from_hex(span_id).ok()?;
        let flags = TraceFlags::new(u8::from_str_radix(flags, 16).ok()?);
        let state = self
            .tracestate
            .as_deref()
            .and_then(|s| s.parse::<TraceState>().ok())
            .unwrap_or_default();
        let context = SpanContext::new(trace_id, span_id, flags, true, state);
        context.is_valid().then_some(context)
    }

    pub fn queue_wait_ms(&self) -> Option<u64> {
        self.enqueued_at_ms.map(|at| now_ms().saturating_sub(at))
    }
}

impl RequestTrace {
    /// The trace of the span current here, for a bus message that is not a turn request.
    pub fn current() -> Self {
        let mut trace = Self::default();
        trace.capture();
        trace.enqueued_at_ms = None;
        trace
    }

    /// Put the trace on an envelope's W3C headers.
    pub fn stamp(&self, mut envelope: vizier_schema::Envelope) -> vizier_schema::Envelope {
        if let Some(parent) = &self.traceparent {
            envelope.headers.insert("traceparent".into(), parent.clone());
        }
        if let Some(state) = &self.tracestate {
            envelope.headers.insert("tracestate".into(), state.clone());
        }
        envelope
    }

    /// The trace an envelope's W3C headers carry.
    pub fn of(envelope: &vizier_schema::Envelope) -> Self {
        Self {
            traceparent: envelope.header("traceparent").map(str::to_string),
            tracestate: envelope.header("tracestate").map(str::to_string),
            enqueued_at_ms: None,
        }
    }
}

/// The cluster's metrics, recorded through the global meter the host installs. Without the
/// `telemetry` feature every call is a no-op.
pub mod metrics {
    /// How a bus request ended.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Outcome {
        Ok,
        NoResponders,
        Timeout,
        Error,
    }

    impl Outcome {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Ok => "ok",
                Self::NoResponders => "no_responders",
                Self::Timeout => "timeout",
                Self::Error => "error",
            }
        }

        pub fn of<T>(result: &Result<T, vizier_schema::BusError>) -> Self {
            match result {
                Ok(_) => Self::Ok,
                Err(vizier_schema::BusError::NoResponders) => Self::NoResponders,
                Err(vizier_schema::BusError::Timeout) => Self::Timeout,
                Err(_) => Self::Error,
            }
        }
    }

    /// The lease family of a lease name (`agent`, `reader`, `leader`), never the id in it, so
    /// the metric's cardinality stays bounded.
    pub fn lease_family(name: &str) -> &str {
        let name = name.strip_prefix("lease.").unwrap_or(name);
        name.split('.').next().unwrap_or(name)
    }

    #[cfg(feature = "telemetry")]
    mod otel {
        use std::sync::LazyLock;

        use opentelemetry::KeyValue;
        use opentelemetry::metrics::{Counter, Gauge, Histogram};

        fn meter() -> opentelemetry::metrics::Meter {
            opentelemetry::global::meter("vizier")
        }

        pub static BUS_REQUEST: LazyLock<Histogram<f64>> = LazyLock::new(|| {
            meter()
                .f64_histogram("vizier.bus.request.duration")
                .with_unit("s")
                .with_description("Time a bus request took to be answered")
                .with_boundaries(vec![0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0])
                .build()
        });
        pub static RENEWALS: LazyLock<Counter<u64>> = LazyLock::new(|| {
            meter().u64_counter("vizier.lease.renewals").with_description("Lease renewals that succeeded").build()
        });
        pub static LOSSES: LazyLock<Counter<u64>> = LazyLock::new(|| {
            meter().u64_counter("vizier.lease.losses").with_description("Leases lost while held").build()
        });
        pub static QUEUE_DEPTH: LazyLock<Gauge<u64>> = LazyLock::new(|| {
            meter()
                .u64_gauge("vizier.agent.queue_depth")
                .with_description("Turns waiting for an agent held by this worker")
                .build()
        });
        pub static LOAD: LazyLock<Gauge<u64>> = LazyLock::new(|| {
            meter().u64_gauge("vizier.worker.load").with_description("A worker's running turns and held agents").build()
        });
        pub static PLACEMENTS: LazyLock<Counter<u64>> = LazyLock::new(|| {
            meter()
                .u64_counter("vizier.placement.decisions")
                .with_description("Placements the control leader wrote")
                .build()
        });

        pub static DRAINS: LazyLock<Counter<u64>> = LazyLock::new(|| {
            meter()
                .u64_counter("vizier.drain.outcomes")
                .with_description("How agents a worker let go of ended their drain")
                .build()
        });

        pub fn kv(key: &'static str, value: impl Into<opentelemetry::Value>) -> KeyValue {
            KeyValue::new(key, value)
        }
    }

    /// One bus request: its subject family (the first token) and how it ended.
    pub fn bus_request(family: &str, elapsed: std::time::Duration, outcome: Outcome) {
        #[cfg(feature = "telemetry")]
        otel::BUS_REQUEST.record(
            elapsed.as_secs_f64(),
            &[otel::kv("vizier.bus.subject", family.to_string()), otel::kv("vizier.bus.outcome", outcome.as_str())],
        );
        #[cfg(not(feature = "telemetry"))]
        let _ = (family, elapsed, outcome);
    }

    pub fn lease_renewed(name: &str) {
        #[cfg(feature = "telemetry")]
        otel::RENEWALS.add(1, &[otel::kv("vizier.lease", lease_family(name).to_string())]);
        #[cfg(not(feature = "telemetry"))]
        let _ = name;
    }

    pub fn lease_lost(name: &str) {
        #[cfg(feature = "telemetry")]
        otel::LOSSES.add(1, &[otel::kv("vizier.lease", lease_family(name).to_string())]);
        #[cfg(not(feature = "telemetry"))]
        let _ = name;
    }

    /// A worker's load as its heartbeat reports it, and the turns queued behind its agents.
    pub fn worker_load(node: &str, running_turns: u64, held_agents: u64, queued_turns: u64) {
        #[cfg(feature = "telemetry")]
        {
            let node = otel::kv("vizier.node", node.to_string());
            otel::LOAD.record(running_turns, &[node.clone(), otel::kv("vizier.load", "running_turns")]);
            otel::LOAD.record(held_agents, &[node.clone(), otel::kv("vizier.load", "held_agents")]);
            otel::QUEUE_DEPTH.record(queued_turns, &[node]);
        }
        #[cfg(not(feature = "telemetry"))]
        let _ = (node, running_turns, held_agents, queued_turns);
    }

    /// A placement the leader wrote: `placed` or `unplaceable`.
    pub fn placement(decision: &'static str) {
        #[cfg(feature = "telemetry")]
        otel::PLACEMENTS.add(1, &[otel::kv("vizier.placement", decision)]);
        #[cfg(not(feature = "telemetry"))]
        let _ = decision;
    }

    /// How a worker let an agent go: `finished`, `deadline`, `lease_lost`, `gone` or `disabled`.
    pub fn drain(outcome: &'static str) {
        #[cfg(feature = "telemetry")]
        otel::DRAINS.add(1, &[otel::kv("vizier.drain.outcome", outcome)]);
        #[cfg(not(feature = "telemetry"))]
        let _ = outcome;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lease_is_counted_by_its_family() {
        assert_eq!(metrics::lease_family("lease.agent.a1"), "agent");
        assert_eq!(metrics::lease_family("reader.discord-1"), "reader");
        assert_eq!(metrics::lease_family("leader"), "leader");
    }

    #[test]
    fn a_trace_survives_the_envelope_headers() {
        let trace = RequestTrace {
            traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".into()),
            tracestate: Some("k=v".into()),
            enqueued_at_ms: None,
        };
        let envelope = trace.stamp(vizier_schema::Envelope::new("k", Vec::new()).unwrap());
        assert_eq!(RequestTrace::of(&envelope), trace);
    }

    #[test]
    fn capture_stamps_the_queue_time_once() {
        let mut trace = RequestTrace::default();
        trace.capture();
        let first = trace.enqueued_at_ms.expect("stamped");
        trace.capture();
        assert_eq!(trace.enqueued_at_ms, Some(first));
        assert!(trace.queue_wait_ms().is_some());
    }

    #[test]
    fn the_queue_wait_counts_from_the_stamp() {
        let trace = RequestTrace { enqueued_at_ms: Some(now_ms().saturating_sub(1_500)), ..Default::default() };
        let waited = trace.queue_wait_ms().expect("a wait");
        assert!((1_500..10_000).contains(&waited), "{waited}");
        assert_eq!(RequestTrace::default().queue_wait_ms(), None);
    }

    #[test]
    fn a_trace_survives_json() {
        let trace = RequestTrace {
            traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".into()),
            tracestate: Some("vendor=1".into()),
            enqueued_at_ms: Some(42),
        };
        let back: RequestTrace = serde_json::from_str(&serde_json::to_string(&trace).unwrap()).unwrap();
        assert_eq!(back, trace);
    }

    #[cfg(feature = "telemetry")]
    #[test]
    fn traceparent_headers_round_trip_into_a_span_context() {
        let trace = RequestTrace {
            traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".into()),
            ..Default::default()
        };
        let context = trace.span_context().expect("parsed");
        assert_eq!(context.trace_id().to_string(), "0af7651916cd43dd8448eb211c80319c");
        assert_eq!(context.span_id().to_string(), "b7ad6b7169203331");
        assert!(context.is_sampled());
        assert!(context.is_remote());
        assert!(RequestTrace { traceparent: Some("garbage".into()), ..Default::default() }.span_context().is_none());
    }
}
