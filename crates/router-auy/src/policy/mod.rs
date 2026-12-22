//! Política de resposta: headers canônicos, cache, `Vary`, cookie e condicional.
//!
//! O handler não escolhe header. A política é construída no `finish` a partir do
//! `RouteSpec` e aplicada pelo adaptador.
//!
//! Validador: `ETag` de rota só existe para resposta `Public` e sem
//! `HANDLER_CACHE`. Ele incorpora o URI da requisição (path e query), para que
//! duas URLs da mesma operação nunca compartilhem validador; a versão declarada
//! em `CachePlan` é o que muda quando a representação muda. Resposta
//! `Private`/`NoStore` não recebe `ETag`: um validador de rota não prova que o
//! dado privado mudou, e devolver `304` obsoleto é pior que não revalidar.
//!
//! Uma ideia, um lugar: headers, cache e aplicação da política em `headers`,
//! cookies em `cookies`, pré-condições em `conditional` e origens em
//! `origins`.
pub(crate) mod conditional;
pub(crate) mod cookies;
pub(crate) mod headers;
pub(crate) mod origins;

pub use conditional::{
    ByteRange, RangeDecision, RangeSpec, apply_range, evaluate_conditional,
    evaluate_conditional_representation, evaluate_range, parse_range, unsatisfiable_content_range,
};
pub use cookies::{cookie_value, validate_response_cookie};
pub use headers::{ResponsePolicy, SecurityHeaders, SecurityValues, cache_control};
pub use origins::origin_allowed;
