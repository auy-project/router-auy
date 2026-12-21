#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "instrumento de medição: relógio, casts, setup e saída"
)]

//! Instala um subscriber local em DEBUG e agrega `elapsed_ns` por nome de span.
//! O número inclui a emissão do par de eventos: serve para priorizar trabalho,
//! não para publicar latência de produção. O bench de `overhead` mede o custo
//! agregado sem subscriber.

use std::collections::BTreeMap;
use std::fmt;
use std::hint::black_box;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::body::Body;
use axum::response::Response;
use http::{Request, Uri};
use router_auy::adapter::{App, Ctx, RouteResult, Routes};
use router_auy::asset::{Asset, decode_path};
use router_auy::contract::OperationId;
use router_auy::policy::{
    ResponsePolicy, apply_range, evaluate_conditional, parse_range, validate_response_cookie,
};
use router_auy::redirect::Redirect;
use router_auy::{Deserialize, route};
use tower::Service as _;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber, subscriber};

#[route(GET, "/probe", "route.probe", handler = handler, auth = public)]
#[derive(Deserialize)]
struct Probe;

#[derive(Clone, Copy, Default)]
struct Stats {
    calls: u64,
    ns: u64,
}

#[derive(Default)]
struct Visitor {
    op: Option<String>,
    phase: Option<String>,
    elapsed: Option<u64>,
}

impl Visit for Visitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "op" => self.op = Some(value.to_owned()),
            "phase" => self.phase = Some(value.to_owned()),
            _ => {}
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "elapsed_ns" {
            self.elapsed = Some(value);
        }
    }

    fn record_debug(&mut self, _field: &Field, _value: &dyn fmt::Debug) {}
}

#[derive(Default)]
struct Capture {
    stats: Arc<Mutex<BTreeMap<String, Stats>>>,
}

impl Subscriber for Capture {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() == &Level::DEBUG
            && (metadata.target() == "auy-route" || metadata.target() == "auy-route.internal")
    }

    fn new_span(&self, _attributes: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut visitor = Visitor::default();
        event.record(&mut visitor);
        if visitor.phase.as_deref() != Some("exit") {
            return;
        }
        if let (Some(op), Some(elapsed)) = (visitor.op, visitor.elapsed)
            && let Ok(mut stats) = self.stats.lock()
        {
            let entry = stats.entry(op).or_default();
            entry.calls = entry.calls.saturating_add(1);
            entry.ns = entry.ns.saturating_add(elapsed);
        }
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

async fn handler(_ctx: Ctx<Probe>) -> RouteResult {
    Ok(Response::new(Body::empty()))
}

fn build_app() -> App {
    Routes::new(()).mount(handler).finish().expect("app")
}

fn direct_calls() {
    drop(OperationId::from_static("route.probe").validate());
    drop(decode_path("a%2Fb"));
    let policy = ResponsePolicy::from_spec::<Probe>().expect("policy");
    let uri: Uri = "/probe?x=1".parse().expect("uri");
    let validator = policy.validator(&uri);
    let mut response = Response::new(Body::empty());
    drop(policy.apply(&mut response, None, validator.as_ref()));
    let request = Request::builder()
        .uri("/probe?x=1")
        .body(())
        .expect("request");
    let _conditional = black_box(evaluate_conditional(&request, &policy, validator.as_ref()));
    drop(validate_response_cookie(
        &response,
        policy.cookie(),
        policy.op(),
    ));
    if let Some(Ok(spec)) = parse_range("bytes=1-2", 8) {
        drop(apply_range(&bytes::Bytes::from_static(b"abcdefgh"), spec));
    }
    drop(Asset::new(
        bytes::Bytes::from_static(b"asset"),
        "text/plain",
        None,
    ));
    drop(Redirect::permanent::<Probe>(&Probe));
}

fn time_ns<F: FnMut()>(n: usize, mut f: F) -> f64 {
    let start = Instant::now();
    for _ in 0..n {
        f();
    }
    start.elapsed().as_nanos() as f64 / n as f64
}

fn micro(n: usize) {
    let policy = ResponsePolicy::from_spec::<Probe>().expect("policy");
    let uri: Uri = "/probe?x=1".parse().expect("uri");
    let request = Request::builder()
        .uri("/probe?x=1")
        .body(())
        .expect("request");
    let bytes = bytes::Bytes::from_static(b"abcdefgh");
    let spec = parse_range("bytes=1-2", 8)
        .and_then(Result::ok)
        .expect("range");
    let rows = [
        (
            "operation_id.validate",
            time_ns(n, || {
                drop(black_box(
                    OperationId::from_static("route.probe").validate(),
                ));
            }),
        ),
        (
            "asset.decode_path",
            time_ns(n, || {
                drop(black_box(decode_path("a%2Fb")));
            }),
        ),
        (
            "policy.validator",
            time_ns(n, || {
                drop(black_box(policy.validator(&uri)));
            }),
        ),
        (
            "policy.apply",
            time_ns(n, || {
                let mut response = Response::new(Body::empty());
                drop(black_box(policy.apply(&mut response, None, None)));
            }),
        ),
        (
            "policy.conditional",
            time_ns(n, || {
                black_box(evaluate_conditional(&request, &policy, None));
            }),
        ),
        (
            "policy.validate_cookie",
            time_ns(n, || {
                let response = Response::new(Body::empty());
                drop(black_box(validate_response_cookie(
                    &response,
                    policy.cookie(),
                    policy.op(),
                )));
            }),
        ),
        (
            "policy.parse_range",
            time_ns(n, || {
                let _parsed = black_box(parse_range("bytes=1-2", 8));
            }),
        ),
        (
            "policy.apply_range",
            time_ns(n, || {
                drop(black_box(apply_range(&bytes, spec)));
            }),
        ),
        (
            "asset.new",
            time_ns(n, || {
                drop(black_box(Asset::new(bytes.clone(), "text/plain", None)));
            }),
        ),
        (
            "redirect.permanent",
            time_ns(n, || {
                drop(black_box(Redirect::permanent::<Probe>(&Probe)));
            }),
        ),
    ];
    println!("micro sem subscriber (ns/op):");
    for (name, ns) in rows {
        println!("{name:<28} {ns:>9.0}");
    }
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(2_000);
    let capture = Capture::default();
    let stats = Arc::clone(&capture.stats);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let mut router = build_app();

    let start = Instant::now();
    subscriber::with_default(Arc::new(capture), || {
        for _ in 0..n {
            direct_calls();
        }
        runtime.block_on(async {
            for _ in 0..n {
                let request = Request::builder()
                    .uri("/probe?x=1")
                    .body(Body::empty())
                    .expect("request");
                let _response = router.call(request).await.expect("response");
            }
        });
    });
    let wall = start.elapsed();

    let plain_start = Instant::now();
    for _ in 0..n {
        direct_calls();
    }
    runtime.block_on(async {
        for _ in 0..n {
            let request = Request::builder()
                .uri("/probe?x=1")
                .body(Body::empty())
                .expect("request");
            let _response = router.call(request).await.expect("response");
        }
    });
    let plain_wall = plain_start.elapsed();
    let request_only = time_ns(n, || {
        runtime.block_on(async {
            let request = Request::builder()
                .uri("/probe?x=1")
                .body(Body::empty())
                .expect("request");
            let _response = router.call(request).await.expect("response");
        });
    });
    println!("router.call sem subscriber: {request_only:>9.0} ns/req");
    micro(n);

    println!(
        "sem subscriber: {:>8.0} ns/iteração; com DEBUG local: {:>8.0} ns/iteração",
        plain_wall.as_nanos() as f64 / n as f64,
        wall.as_nanos() as f64 / n as f64
    );

    let snapshot = stats.lock().expect("stats").clone();
    let total: u64 = snapshot.values().map(|entry| entry.ns).sum();
    let mut rows: Vec<_> = snapshot.iter().collect();
    rows.sort_by_key(|entry| std::cmp::Reverse(entry.1.ns));
    println!("profile_ops: {n} iterações, {wall:?} com subscriber DEBUG local");
    println!(
        "{:<38} {:>8} {:>12} {:>10} {:>7}",
        "op", "calls", "total_ns", "mean_ns", "share"
    );
    for (op, entry) in rows {
        let divisor = if entry.calls == 0 { 1 } else { entry.calls };
        let mean = entry.ns.checked_div(divisor).unwrap_or(0);
        let share = if total == 0 {
            0.0
        } else {
            entry.ns as f64 / total as f64 * 100.0
        };
        println!(
            "{op:<38} {:>8} {:>12} {:>10} {:>6.1}%",
            entry.calls, entry.ns, mean, share
        );
    }
}
