#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::{
    Arc, Body, Context, DeserializeOwned, Form, FromRequest, FromRequestParts, FromStr, HeaderMap,
    IntoResponse, IpAddr, Json, Method, Parts, Pin, Poll, Query, Request, Response, RouteError,
    RouteSpec, Routes, State, StatusCode, Uri, fmt,
};

/// IP derivado da cadeia confiável. Não é identidade.
#[derive(Clone, Copy, Debug)]
pub struct ClientIp(pub Option<IpAddr>);

impl<S> FromRequestParts<S> for ClientIp
where
    S: Send + Sync,
{
    type Rejection = RouteError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        std::future::ready(Ok(parts
            .extensions
            .get::<Self>()
            .copied()
            .unwrap_or(Self(None))))
    }
}

/// Nonce da CSP desta resposta.
///
/// Inserido nas extensões antes do handler, para que o markup emitido use
/// exatamente o nonce que o header `Content-Security-Policy` declara.
#[derive(Clone)]
pub struct CspNonce(pub Arc<str>);

impl CspNonce {
    /// Valor do nonce.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for CspNonce {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("CspNonce")
            .field(&"<redacted>")
            .finish()
    }
}

impl<S> FromRequestParts<S> for CspNonce
where
    S: Send + Sync,
{
    type Rejection = RouteError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        std::future::ready(parts.extensions.get::<Self>().cloned().ok_or(
            RouteError::InvalidRequest {
                reason: "nonce ausente na requisição",
            },
        ))
    }
}

/// Resultado de um handler com o erro do contrato.
pub type RouteResult<T = Response> = Result<T, RouteError>;

/// Middleware apagado: uma chamada por requisição, sem trait object na rota.
///
/// O wrapped devolve uma future emprestada da requisição; a caixa é o preço da
/// assinatura apagada, não um objeto de estado por rota.
pub type ErasedMiddleware =
    for<'a> fn(
        &'a mut Request,
    ) -> Pin<Box<dyn Future<Output = Result<(), RouteError>> + Send + 'a>>;

/// Identidade estática de uma rota, usada pelo contrato de macros.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteMeta {
    /// Método HTTP canônico da operação.
    pub method: &'static str,
    /// Path declarado da operação.
    pub path: &'static str,
    /// Identificador da operação.
    pub op: &'static str,
}

/// Comparação de strings sem alocação nem dependência de runtime, usable em const.
#[expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "índices limitados por len igual em comparação const de strings"
)]
pub const fn eq_str(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// Conflito de method/path entre duas rotas, incluindo o par `GET`/`HEAD`.
#[must_use]
pub const fn route_meta_conflict(a: RouteMeta, b: RouteMeta) -> bool {
    if !eq_str(a.path, b.path) {
        return false;
    }
    eq_str(a.method, b.method)
        || (eq_str(a.method, "GET") && eq_str(b.method, "HEAD"))
        || (eq_str(a.method, "HEAD") && eq_str(b.method, "GET"))
}

/// Conflito de identificador de operação entre duas rotas.
#[must_use]
pub const fn route_op_conflict(a: RouteMeta, b: RouteMeta) -> bool {
    eq_str(a.op, b.op)
}

/// Operação tipada gerada por `#[route]`: metadados e montagem no builder.
pub trait TypedRoute {
    /// Metadados estáticos da rota.
    const META: RouteMeta;

    /// Monta a operação no builder, preservando o estado.
    fn mount<S: Clone + Send + Sync + 'static>(routes: Routes<S>) -> Routes<S>;
}

/// Contexto tipado de uma operação.
///
/// O estado do app entra nas extensões da requisição como `State<S>`; um
/// handler com `Ctx<R>` lê o estado com [`Ctx::state`].
pub struct Ctx<R>
where
    R: RouteSpec,
{
    params: R::Params,
    parts: Parts,
    body: Body,
}

impl<R> Ctx<R>
where
    R: RouteSpec,
{
    /// Parâmetros de path já extraídos.
    #[must_use]
    pub fn params(&self) -> &R::Params {
        &self.params
    }

    /// Headers da requisição.
    #[must_use]
    pub fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }

    /// Método da requisição.
    #[must_use]
    pub fn method(&self) -> &Method {
        &self.parts.method
    }

    /// URI da requisição.
    #[must_use]
    pub fn uri(&self) -> &Uri {
        &self.parts.uri
    }

    /// Valor de um cookie do request, sem decodificação.
    #[must_use]
    pub fn cookie(&self, name: &str) -> Option<&str> {
        crate::policy::cookie_value(&self.parts.headers, name)
    }

    /// Estado do app montado em `scope!`/`Routes::new`, quando o tipo confere.
    #[must_use]
    pub fn state<S>(&self) -> Option<&S>
    where
        S: Clone + Send + Sync + 'static,
    {
        self.parts
            .extensions
            .get::<State<S>>()
            .map(|State(state)| state)
    }

    /// Valor textual de um header da requisição.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.parts
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
    }

    /// Prova de autorização verificada nesta requisição.
    #[must_use]
    pub fn authorization(&self) -> Option<&crate::authority::Grant> {
        self.parts.extensions.get::<crate::authority::Grant>()
    }

    /// Contexto opaco devolvido pelo `Authorizer`, quando o tipo confere.
    #[must_use]
    pub fn authorization_context<T>(&self) -> Option<&T>
    where
        T: Send + Sync + 'static,
    {
        self.authorization()?.context::<T>()
    }

    /// Valor das extensões da requisição, quando presente.
    ///
    /// Para o estado do app, prefira [`Ctx::state`].
    #[must_use]
    pub fn extension<T>(&self) -> Option<&T>
    where
        T: Clone + Send + Sync + 'static,
    {
        self.parts.extensions.get::<T>()
    }

    /// Query tipada decodificada uma vez pelo adaptador.
    ///
    /// Handler com `DECLARED_QUERY` deve usar este acessor em vez de chamar
    /// `query` de novo: a query já foi validada e nenhuma segunda leitura é feita.
    #[must_use]
    pub fn decoded_query(&self) -> Option<&R::Query> {
        self.parts
            .extensions
            .get::<Arc<R::Query>>()
            .map(Arc::as_ref)
    }

    /// Corpo tipado decodificado uma vez pelo adaptador.
    ///
    /// Handler com `DECLARED_BODY` deve usar este acessor em vez de chamar
    /// `json`/`form` de novo: o corpo já foi lido dentro do orçamento.
    #[must_use]
    pub fn decoded_body(&self) -> Option<&R::Body> {
        self.parts.extensions.get::<Arc<R::Body>>().map(Arc::as_ref)
    }

    /// Query string tipada.
    pub async fn query<T>(&mut self) -> Result<T, RouteError>
    where
        T: DeserializeOwned,
    {
        let Query(query) = Query::<T>::from_request_parts(&mut self.parts, &())
            .await
            .map_err(|_| RouteError::InvalidRequest {
                reason: "query inválida",
            })?;
        Ok(query)
    }

    /// Valores repetidos de uma chave de query, decodificados e tipados.
    ///
    /// A chave ausente devolve um vetor vazio. Cada valor é percent-decodificado
    /// e convertido por `FromStr`; um valor inválido é `InvalidRequest`. O mapa
    /// completo da query nunca é alocado — só a lista de valores pedidos.
    pub fn queries<T>(&self, name: &str) -> Result<Vec<T>, RouteError>
    where
        T: FromStr,
    {
        let Some(query) = self.parts.uri.query() else {
            return Ok(Vec::new());
        };
        let mut values = Vec::new();
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            if key.as_ref() == name {
                let parsed = value.parse::<T>().map_err(|_| RouteError::InvalidRequest {
                    reason: "valor de query repetida inválido",
                })?;
                values.push(parsed);
            }
        }
        Ok(values)
    }

    /// Corpo JSON tipado.
    pub async fn json<T>(self) -> Result<T, RouteError>
    where
        T: DeserializeOwned,
    {
        let request = Request::from_parts(self.parts, self.body);
        let Json(value) = Json::<T>::from_request(request, &())
            .await
            .map_err(|rejection| extraction_error("json inválido", rejection))?;
        Ok(value)
    }

    /// Corpo de formulário tipado.
    pub async fn form<T>(self) -> Result<T, RouteError>
    where
        T: DeserializeOwned,
    {
        let request = Request::from_parts(self.parts, self.body);
        let Form(value) = Form::<T>::from_request(request, &())
            .await
            .map_err(|rejection| extraction_error("formulário inválido", rejection))?;
        Ok(value)
    }

    /// Corpo cru.
    pub async fn bytes(self) -> Result<bytes::Bytes, RouteError> {
        let request = Request::from_parts(self.parts, self.body);
        axum::body::Bytes::from_request(request, &())
            .await
            .map_err(|rejection| extraction_error("corpo inválido", rejection))
    }

    /// Stream de frames do corpo, sem bufferizar a representação inteira.
    ///
    /// Consome o `Ctx`. O limite de bytes vem de `RouteSpec::BUDGET` e é
    /// imposto enquanto os frames são lidos: o total dos bytes é descontado de
    /// `body_bytes` e ultrapassá-lo devolve [`RouteError::BodyTooLarge`],
    /// encerrando o stream. O permit de concorrência permanece retido até o
    /// último frame da resposta; `max_events` limita os frames do stream de
    /// resposta.
    #[must_use]
    pub fn body_stream(self) -> BodyStream {
        BodyStream {
            inner: self.body.into_data_stream(),
            remaining: R::BUDGET.body_bytes,
            failed: false,
        }
    }

    /// Nonce da CSP desta resposta.
    pub async fn nonce(&mut self) -> Result<Arc<str>, RouteError> {
        let CspNonce(nonce) = CspNonce::from_request_parts(&mut self.parts, &()).await?;
        Ok(nonce)
    }

    /// IP derivado da cadeia confiável.
    pub async fn client_ip(&mut self) -> Result<Option<IpAddr>, RouteError> {
        let ClientIp(ip) = ClientIp::from_request_parts(&mut self.parts, &()).await?;
        Ok(ip)
    }
}

impl<S, R> FromRequest<S> for Ctx<R>
where
    S: Clone + Send + Sync + 'static,
    R: RouteSpec,
    R::Params: FromRequestParts<S>,
    <R::Params as FromRequestParts<S>>::Rejection: Into<RouteError>,
{
    type Rejection = RouteError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (mut parts, body) = request.into_parts();
        parts.extensions.insert(State::<S>(state.clone()));
        let params = R::Params::from_request_parts(&mut parts, state)
            .await
            .map_err(Into::into)?;
        Ok(Self {
            params,
            parts,
            body,
        })
    }
}

/// Stream de frames do corpo, consumido pelo handler.
pub struct BodyStream {
    inner: axum::body::BodyDataStream,
    remaining: usize,
    failed: bool,
}

impl BodyStream {
    /// Próximo frame do corpo, sob o orçamento da operação.
    pub async fn next(&mut self) -> Option<Result<bytes::Bytes, RouteError>> {
        std::future::poll_fn(|cx| futures_core::Stream::poll_next(Pin::new(&mut *self), cx)).await
    }
}

impl futures_core::Stream for BodyStream {
    type Item = Result<bytes::Bytes, RouteError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.failed {
            return Poll::Ready(None);
        }
        let polled = futures_core::Stream::poll_next(Pin::new(&mut self.inner), cx);
        match polled {
            Poll::Ready(Some(Ok(chunk))) => {
                if let Some(remaining) = self.remaining.checked_sub(chunk.len()) {
                    self.remaining = remaining;
                    Poll::Ready(Some(Ok(chunk)))
                } else {
                    self.remaining = 0;
                    self.failed = true;
                    Poll::Ready(Some(Err(RouteError::BodyTooLarge)))
                }
            }
            Poll::Ready(Some(Err(_))) => Poll::Ready(Some(Err(RouteError::InvalidRequest {
                reason: "stream do corpo inválido",
            }))),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

/// Converte a rejeição de um extractor no erro canônico.
///
/// `413` e `415` têm variantes próprias; sintaxe e dados malformados continuam
/// sendo `InvalidRequest`, sem ecoar o corpo do request.
pub fn extraction_error(reason: &'static str, rejection: impl IntoResponse) -> RouteError {
    match rejection.into_response().status() {
        StatusCode::PAYLOAD_TOO_LARGE => RouteError::BodyTooLarge,
        StatusCode::UNSUPPORTED_MEDIA_TYPE => RouteError::UnsupportedMediaType,
        _ => RouteError::InvalidRequest { reason },
    }
}
