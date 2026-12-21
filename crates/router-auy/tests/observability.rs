#![allow(
    clippy::expect_used,
    reason = "testes com fixtures deterministas e valores conhecidos"
)]
//! Observabilidade do contrato: a prova é o span/evento real, não texto de código.
//!
//! Nenhum subscriber global é instalado: `with_default` vale só para a thread e só
//! dentro da closure. O `enabled` explícito é a válvula que separa `auy-route`
//! de `auy-route.internal`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use router_auy::contract::OperationId;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber, subscriber};

const OP: &str = "route.operation_id.validate";
const PUBLIC: &str = "auy-route";
const INTERNAL: &str = "auy-route.internal";

#[cfg(feature = "axum-adapter")]
#[router_auy::route(GET, "/probe", "route.probe", handler = probe_handler, auth = public)]
#[derive(router_auy::Deserialize)]
struct Probe;

#[cfg(feature = "axum-adapter")]
async fn probe_handler(_: router_auy::adapter::Ctx<Probe>) -> router_auy::adapter::RouteResult {
    Ok(axum::response::Response::new(axum::body::Body::empty()))
}

fn public_only(target: &str) -> bool {
    target == PUBLIC
}

fn public_and_internal(target: &str) -> bool {
    target == PUBLIC || target == INTERNAL
}

#[derive(Clone, Default)]
struct Fields {
    names: BTreeSet<&'static str>,
    values: BTreeMap<&'static str, String>,
}

impl Fields {
    fn insert(&mut self, field: &Field, value: String) {
        // `message` é o texto humano do evento ("auy_trace"), não um campo de telemetria.
        if field.name() == "message" {
            return;
        }
        self.names.insert(field.name());
        self.values.insert(field.name(), value);
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.insert(field, value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.insert(field, format!("{value:?}"));
    }
}

#[derive(Clone)]
struct SeenEvent {
    target: String,
    level: Level,
    fields: Fields,
}

#[derive(Clone)]
struct SeenSpan {
    target: String,
    name: String,
    fields: Fields,
}

struct Capture {
    accepts: fn(&str) -> bool,
    next_id: AtomicU64,
    events: Mutex<Vec<SeenEvent>>,
    spans: Mutex<Vec<SeenSpan>>,
    enters: AtomicU64,
    exits: AtomicU64,
}

impl Capture {
    fn new(accepts: fn(&str) -> bool) -> Self {
        Self {
            accepts,
            next_id: AtomicU64::new(0),
            events: Mutex::new(Vec::new()),
            spans: Mutex::new(Vec::new()),
            enters: AtomicU64::new(0),
            exits: AtomicU64::new(0),
        }
    }

    fn events(&self) -> Vec<SeenEvent> {
        self.events
            .lock()
            .map_or_else(|_| Vec::new(), |events| events.clone())
    }

    fn spans(&self) -> Vec<SeenSpan> {
        self.spans
            .lock()
            .map_or_else(|_| Vec::new(), |spans| spans.clone())
    }
}

impl Subscriber for Capture {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        (self.accepts)(metadata.target())
    }

    fn new_span(&self, attributes: &Attributes<'_>) -> Id {
        let mut fields = Fields::default();
        attributes.record(&mut fields);
        if let Ok(mut spans) = self.spans.lock() {
            spans.push(SeenSpan {
                target: attributes.metadata().target().to_owned(),
                name: attributes.metadata().name().to_owned(),
                fields,
            });
        }
        let next = self
            .next_id
            .fetch_add(1, Ordering::SeqCst)
            .saturating_add(1);
        Id::from_u64(next)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        if let Ok(mut events) = self.events.lock() {
            events.push(SeenEvent {
                target: event.metadata().target().to_owned(),
                level: *event.metadata().level(),
                fields,
            });
        }
    }

    fn enter(&self, _: &Id) {
        self.enters.fetch_add(1, Ordering::SeqCst);
    }

    fn exit(&self, _: &Id) {
        self.exits.fetch_add(1, Ordering::SeqCst);
    }
}

fn assert_allowlisted(fields: &Fields) {
    for name in &fields.names {
        assert!(
            matches!(
                *name,
                "phase" | "op" | "outcome" | "variant" | "elapsed_ns" | "error.type" | "error_type"
            ),
            "campo fora da allowlist: {name}"
        );
    }
}

#[test]
fn public_operation_emits_exact_enter_exit_pair() {
    let capture = Arc::new(Capture::new(public_and_internal));
    subscriber::with_default(Arc::clone(&capture), || {
        let result = OperationId::from_static("route.check").validate();
        assert!(result.is_ok());
    });

    let events = capture.events();
    assert_eq!(events.len(), 2, "esperados exatamente enter e exit");
    let phases: Vec<&str> = events
        .iter()
        .map(|event| event.fields.get("phase").unwrap_or(""))
        .collect();
    assert_eq!(phases, ["enter", "exit"]);

    for event in &events {
        assert_eq!(event.target, PUBLIC);
        assert_eq!(event.level, Level::DEBUG);
        assert_eq!(event.fields.get("op"), Some(OP));
        assert!(event.fields.get("variant").is_some());
        assert_allowlisted(&event.fields);
    }
    assert!(events.iter().any(|event| {
        event.fields.get("phase") == Some("enter") && event.fields.get("elapsed_ns").is_none()
    }));
    assert!(events.iter().any(|event| {
        event.fields.get("phase") == Some("exit")
            && event.fields.get("elapsed_ns").is_some()
            && event.fields.get("outcome") == Some("ok")
    }));

    let spans = capture.spans();
    assert_eq!(spans.len(), 1);
    for span in &spans {
        assert_eq!(span.target, PUBLIC);
        assert_eq!(span.name, OP);
        assert_allowlisted(&span.fields);
    }
    assert_eq!(capture.enters.load(Ordering::SeqCst), 1);
    assert_eq!(capture.exits.load(Ordering::SeqCst), 1);
}

#[test]
fn internal_target_is_valved_by_enabled() {
    let public = Arc::new(Capture::new(public_only));
    #[cfg(feature = "axum-adapter")]
    let mut expected = 4;
    #[cfg(not(feature = "axum-adapter"))]
    let expected = 4;
    subscriber::with_default(Arc::clone(&public), || {
        let result = OperationId::from_static("route.check").validate();
        assert!(result.is_ok());
        // Caminho com `%` evita o retorno antecipado de `decode_path`.
        let _unused = router_auy::asset::decode_path("a%2Fb");
        #[cfg(feature = "axum-adapter")]
        {
            let _redirect = router_auy::redirect::Redirect::permanent::<Probe>(&Probe);
            expected = 6;
        }
    });
    let public_events = public.events();
    assert_eq!(
        public_events.len(),
        expected,
        "enabled deve recusar auy-route.internal"
    );
    for event in &public_events {
        assert_eq!(event.target, PUBLIC);
    }

    #[cfg(feature = "axum-adapter")]
    {
        let both = Arc::new(Capture::new(public_and_internal));
        subscriber::with_default(Arc::clone(&both), || {
            let _redirect = router_auy::redirect::Redirect::permanent::<Probe>(&Probe);
        });
        let internal_events: Vec<_> = both
            .events()
            .into_iter()
            .filter(|event| event.target == INTERNAL)
            .collect();
        assert_eq!(internal_events.len(), 4);
        for event in &internal_events {
            assert_eq!(event.target, INTERNAL);
            assert_eq!(event.level, Level::DEBUG);
            assert_allowlisted(&event.fields);
        }
        assert_eq!(
            internal_events
                .iter()
                .filter(|event| event.fields.get("phase") == Some("enter"))
                .count(),
            2
        );
        assert_eq!(
            internal_events
                .iter()
                .filter(|event| event.fields.get("phase") == Some("exit"))
                .count(),
            2
        );
    }
}
