#![allow(
    clippy::expect_used,
    reason = "testes com relógio determinístico e valores conhecidos"
)]
//! Relógio determinístico: `elapsed_ns` é a diferença entre as duas leituras da macro.
//!
//! Arquivo separado porque `set_clock` é um `OnceLock` por processo de teste.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use commons_auy::telemetry::{Clock, set_clock};
use router_auy::contract::OperationId;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber, subscriber};

const STEP_NS: u64 = 7;

struct StepClock;

static STEP_CLOCK: StepClock = StepClock;
static CALLS: AtomicU64 = AtomicU64::new(0);

impl Clock for StepClock {
    fn now_ns(&self) -> u64 {
        // Leitura 0 → 7, leitura 1 → 21: elapsed = 14 = 2 * passo.
        let call = CALLS.fetch_add(1, Ordering::SeqCst);
        call.saturating_mul(2)
            .saturating_add(1)
            .saturating_mul(STEP_NS)
    }
}

#[derive(Default)]
struct ElapsedVisitor {
    elapsed: Option<u64>,
}

impl Visit for ElapsedVisitor {
    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "elapsed_ns" {
            self.elapsed = Some(value);
        }
    }

    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}
}

struct ElapsedCapture {
    seen: Arc<Mutex<Option<u64>>>,
}

impl Subscriber for ElapsedCapture {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() == &Level::DEBUG
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut visitor = ElapsedVisitor::default();
        event.record(&mut visitor);
        if let (Some(value), Ok(mut seen)) = (visitor.elapsed, self.seen.lock()) {
            *seen = Some(value);
        }
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

#[test]
fn elapsed_ns_is_two_clock_steps() {
    set_clock(&STEP_CLOCK);
    let seen = Arc::new(Mutex::new(None));
    subscriber::with_default(
        Arc::new(ElapsedCapture {
            seen: Arc::clone(&seen),
        }),
        || {
            let _result = OperationId::from_static("route.check").validate();
        },
    );
    let elapsed = seen.lock().map_or(None, |guard| *guard);
    assert_eq!(elapsed, Some(STEP_NS.saturating_mul(2)));
}
