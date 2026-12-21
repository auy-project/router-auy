#![allow(
    clippy::expect_used,
    reason = "testes com relógio determinístico e valores conhecidos"
)]
//! DEBUG desligado não mede: nenhum dispatcher, nenhuma leitura de relógio.
//!
//! O `PanicClock` é uma armadilha — se a macro ler o tempo fora de um subscriber
//! DEBUG, o teste falha. Arquivo separado para isolar o `OnceLock` do relógio.

use commons_auy::telemetry::{Clock, set_clock};
use router_auy::contract::OperationId;

struct PanicClock;

static PANIC_CLOCK: PanicClock = PanicClock;

impl Clock for PanicClock {
    #[allow(
        clippy::panic,
        reason = "a costura falha de propósito se o relógio for lido sem DEBUG"
    )]
    fn now_ns(&self) -> u64 {
        panic!("relógio lido com DEBUG desligado")
    }
}

#[test]
fn debug_off_never_reads_the_clock() {
    set_clock(&PANIC_CLOCK);
    let result = OperationId::from_static("route.check").validate();
    assert!(result.is_ok());
}
