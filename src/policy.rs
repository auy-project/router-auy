//! Política de resposta: headers canônicos, cache, `Vary`, cookie e condicional.
//!
//! O handler não escolhe header. A política é construída no `finish` a partir do
//! `RouteSpec` e aplicada pelo adaptador.
//!
//! Validador: `ETag` de rota só existe para resposta `Public` e sem
//! `HANDLER_CACHE`. Ele incorpora o URI da requisição (path e query), para que
//! duas URLs da mesma operação nunca compartilhem validador; a versão declarada
//! em [`CachePlan::version`] é o que muda quando a representação muda. Resposta
//! `Private`/`NoStore` não recebe `ETag`: um validador de rota não prova que o
//! dado privado mudou, e devolver `304` obsoleto é pior que não revalidar.

use std::fmt::Write as _;
use std::time::{Duration, UNIX_EPOCH};

use http::header::{
    ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, ETAG, IF_MATCH,
    IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_UNMODIFIED_SINCE, LAST_MODIFIED, ORIGIN, REFERRER_POLICY,
    SET_COOKIE, VARY, X_CONTENT_TYPE_OPTIONS,
};
use http::uri::PathAndQuery;
use http::{
    HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode, Uri, header,
};

use crate::contract::{
    CachePlan, Conditional, CookiePolicy, Csp, ETag, OperationId, OriginPolicy, RouteSpec,
    SameSite, Visibility,
};
use crate::error::RouteError;

/// Headers de segurança aplicados às respostas do app.
///
/// São política do app, não da operação: valem também para 404 e 405.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "configuração com opções independentes, não estado"
)]
pub struct SecurityHeaders {
    cross_origin: bool,
    permissions: bool,
    hsts: bool,
    include_subdomains: bool,
}

impl SecurityHeaders {
    /// Nenhum header extra.
    pub const NONE: Self = Self {
        cross_origin: false,
        permissions: false,
        hsts: false,
        include_subdomains: false,
    };

    /// Preset moderno.
    ///
    /// - `Cross-Origin-Resource-Policy` `same-origin` em toda resposta;
    /// - `Cross-Origin-Opener-Policy` `same-origin` e `Permissions-Policy`
    ///   fechada só em documentos `text/html`, porque são headers de documento;
    /// - `Strict-Transport-Security` de dois anos quando a origem canônica é
    ///   `https`, sem `includeSubDomains` por default.
    pub const MODERN: Self = Self {
        cross_origin: true,
        permissions: true,
        hsts: true,
        include_subdomains: false,
    };

    /// Liga ou desliga os headers cross-origin.
    #[must_use]
    pub const fn cross_origin(mut self, on: bool) -> Self {
        self.cross_origin = on;
        self
    }

    /// Liga ou desliga a `Permissions-Policy`.
    #[must_use]
    pub const fn permissions_policy(mut self, on: bool) -> Self {
        self.permissions = on;
        self
    }

    /// Liga ou desliga o HSTS (só é emitido em origem `https`).
    #[must_use]
    pub const fn hsts(mut self, on: bool) -> Self {
        self.hsts = on;
        self
    }

    /// Inclui subdomínios no HSTS.
    ///
    /// É um compromisso de dois anos sobre todos os subdomínios do host: só
    /// ligue em domínio próprio.
    #[must_use]
    pub const fn include_subdomains(mut self, on: bool) -> Self {
        self.include_subdomains = on;
        self
    }

    /// Headers prontos, dada a origem canônica do app.
    #[must_use]
    pub fn to_headers(self, canonical_origin: Option<&str>) -> SecurityValues {
        let mut always = Vec::new();
        let mut documents = Vec::new();
        if self.cross_origin {
            always.push((
                HeaderName::from_static("cross-origin-resource-policy"),
                HeaderValue::from_static("same-origin"),
            ));
            documents.push((
                HeaderName::from_static("cross-origin-opener-policy"),
                HeaderValue::from_static("same-origin"),
            ));
        }
        if self.permissions {
            documents.push((
                HeaderName::from_static("permissions-policy"),
                HeaderValue::from_static(PERMISSIONS_POLICY),
            ));
        }
        if self.hsts && canonical_origin.is_some_and(|origin| origin.starts_with("https://")) {
            let value = if self.include_subdomains {
                "max-age=63072000; includeSubDomains"
            } else {
                "max-age=63072000"
            };
            always.push((
                header::STRICT_TRANSPORT_SECURITY,
                HeaderValue::from_static(value),
            ));
        }
        SecurityValues {
            always: always.into_boxed_slice(),
            documents: documents.into_boxed_slice(),
        }
    }
}

/// Headers de segurança preparados no boot e aplicados por resposta.
#[derive(Clone, Debug)]
pub struct SecurityValues {
    always: Box<[(HeaderName, HeaderValue)]>,
    documents: Box<[(HeaderName, HeaderValue)]>,
}

impl SecurityValues {
    /// Headers válidos em qualquer resposta.
    #[must_use]
    pub fn always(&self) -> &[(HeaderName, HeaderValue)] {
        &self.always
    }

    /// Headers válidos só em documentos `text/html`.
    #[must_use]
    pub fn documents(&self) -> &[(HeaderName, HeaderValue)] {
        &self.documents
    }
}

/// `Permissions-Policy` fechada: nenhuma API sensível liberada por default.
const PERMISSIONS_POLICY: &str = "camera=(), geolocation=(), microphone=(), payment=(), usb=()";

/// Política já validada de uma operação.
#[derive(Clone, Debug)]
pub struct ResponsePolicy {
    op: OperationId,
    cache: CachePlan,
    vary: Box<[HeaderName]>,
    cookie: CookiePolicy,
    content_type: &'static str,
    content_length: Option<u64>,
    handler_cache: bool,
    etag_prefix: Option<Box<str>>,
    origins: OriginPolicy,
    ancestors: Box<str>,
    cache_control_value: HeaderValue,
    baseline: Box<[(HeaderName, HeaderValue)]>,
    representation: Box<[(HeaderName, HeaderValue)]>,
    csp: Csp,
}

type HeaderList = Box<[(HeaderName, HeaderValue)]>;

impl ResponsePolicy {
    /// Constrói e valida a política de uma operação.
    pub fn from_spec<R: RouteSpec>() -> Result<Self, RouteError> {
        validate_cookie(R::OP, R::COOKIE)?;
        validate_origins(R::OP, R::ORIGINS)?;
        validate_csp(R::OP, R::CSP)?;
        let vary = build_vary(R::OP, R::VARY)?;
        let csp = R::CSP;
        let op = R::OP;
        let cache = R::CACHE;
        let etag_prefix = if R::HANDLER_CACHE || !matches!(cache.visibility, Visibility::Public) {
            None
        } else {
            let prefix = format!("{}-{}", op.as_str(), cache.version);
            // Valida agora: o prefixo vira opaque-tag literal em cada resposta.
            ETag::weak(prefix.as_str()).map_err(|_| RouteError::PolicyMismatch {
                op,
                reason: "versão de cache inválida para ETag",
            })?;
            Some(prefix.into_boxed_str())
        };
        let mut policy = Self {
            op,
            cache,
            vary,
            cookie: R::COOKIE,
            content_type: R::CONTENT_TYPE,
            content_length: R::CONTENT_LENGTH,
            handler_cache: R::HANDLER_CACHE,
            etag_prefix,
            origins: R::ORIGINS,
            ancestors: ancestors(R::ORIGINS).into_boxed_str(),
            cache_control_value: header_value(op, &cache_control(cache))?,
            baseline: Box::default(),
            representation: Box::default(),
            csp,
        };
        policy.baseline = policy.build_baseline();
        policy.representation = policy.build_representation()?;
        Ok(policy)
    }

    /// Operação dona da política.
    #[must_use]
    pub const fn op(&self) -> OperationId {
        self.op
    }

    /// Plano de cache declarado.
    #[must_use]
    pub const fn cache(&self) -> CachePlan {
        self.cache
    }

    /// `Vary` canônico.
    #[must_use]
    pub fn vary(&self) -> &[HeaderName] {
        &self.vary
    }

    /// Cookie de sessão.
    #[must_use]
    pub const fn cookie(&self) -> CookiePolicy {
        self.cookie
    }

    /// Tipo de conteúdo declarado.
    #[must_use]
    pub const fn content_type(&self) -> &'static str {
        self.content_type
    }

    /// Tamanho declarado, quando conhecido.
    #[must_use]
    pub const fn content_length(&self) -> Option<u64> {
        self.content_length
    }

    /// Se o handler projeta a representação.
    #[must_use]
    pub const fn handler_cache(&self) -> bool {
        self.handler_cache
    }

    /// Se a operação tem validador próprio (`ETag` derivado ou `Last-Modified`).
    #[must_use]
    pub const fn has_validator(&self) -> bool {
        self.etag_prefix.is_some() || self.cache.last_modified.is_some()
    }

    /// Origens da operação.
    #[must_use]
    pub const fn origins(&self) -> OriginPolicy {
        self.origins
    }

    /// CSP declarada.
    #[must_use]
    pub const fn csp(&self) -> Csp {
        self.csp
    }

    /// Validador da representação para este URI, quando a rota tem um.
    ///
    /// O hash fecha o par (operação, versão, URI): `/items/1` e
    /// `/items/1?page=2` não compartilham validador, e `/items/1` e
    /// `/items/2` tampouco.
    #[must_use]
    pub fn validator(&self, uri: &Uri) -> Option<ETag> {
        let prefix = self.etag_prefix.as_deref()?;
        let key = uri
            .path_and_query()
            .map_or_else(|| uri.path(), PathAndQuery::as_str);
        let hash = fnv1a(key.as_bytes());
        ETag::weak(format!("{prefix}-{hash:016x}")).ok()
    }

    fn build_baseline(&self) -> HeaderList {
        let mut headers: Vec<(HeaderName, HeaderValue)> = vec![
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
            (
                REFERRER_POLICY,
                HeaderValue::from_static("strict-origin-when-cross-origin"),
            ),
        ];
        // X-Frame-Options não sabe expressar allowlist; com origens expostas ele
        // contradiria `frame-ancestors` e é omitido.
        if self.origins.exposed().is_empty() {
            headers.push((header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")));
        }
        headers.into_boxed_slice()
    }

    fn build_representation(&self) -> Result<HeaderList, RouteError> {
        let mut headers: Vec<(HeaderName, HeaderValue)> = Vec::new();
        if self.handler_cache {
            return Ok(headers.into_boxed_slice());
        }
        headers.push((CACHE_CONTROL, self.cache_control_value.clone()));
        headers.push((CONTENT_TYPE, header_value(self.op, self.content_type)?));
        if let Some(length) = self.content_length {
            headers.push((CONTENT_LENGTH, header_value(self.op, &length.to_string())?));
        }
        if let Some(seconds) = self
            .cache
            .last_modified
            .filter(|_| self.etag_prefix.is_some())
        {
            let date = UNIX_EPOCH
                .checked_add(Duration::from_secs(seconds))
                .map(httpdate::fmt_http_date)
                .ok_or(RouteError::PolicyMismatch {
                    op: self.op,
                    reason: "Last-Modified fora da faixa",
                })?;
            headers.push((LAST_MODIFIED, header_value(self.op, &date)?));
        }
        if !self.vary.is_empty() {
            let joined = self
                .vary
                .iter()
                .map(HeaderName::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            headers.push((VARY, header_value(self.op, &joined)?));
        }
        Ok(headers.into_boxed_slice())
    }

    /// Aplica headers de base, de representação e o CSP da resposta.
    ///
    /// `validator` é o mesmo valor usado na decisão condicional: o `ETag`
    /// emitido nunca diverge do `ETag` comparado. O CSP é decidido pelo
    /// `Content-Type` real da resposta, não pelo tipo declarado: um handler com
    /// `HANDLER_CACHE` pode servir HTML declarando outro tipo. Com
    /// `HANDLER_CACHE`, um CSP já definido pelo handler é preservado.
    pub fn apply<B>(
        &self,
        response: &mut Response<B>,
        nonce: Option<&str>,
        validator: Option<&ETag>,
    ) -> Result<(), RouteError> {
        let status = response.status();
        for (name, value) in &*self.baseline {
            response.headers_mut().insert(name.clone(), value.clone());
        }
        if !self.handler_cache {
            self.apply_representation(response.headers_mut(), status, validator)?;
        }
        if matches!(self.cache.visibility, Visibility::Public)
            && response.headers().contains_key(SET_COOKIE)
        {
            return Err(RouteError::PolicyMismatch {
                op: self.op,
                reason: "Set-Cookie em resposta pública",
            });
        }
        let document = response
            .headers()
            .get(CONTENT_TYPE)
            .is_some_and(|value| value.as_bytes().starts_with(b"text/html"));
        if document {
            if let Some(nonce) = nonce
                && !valid_nonce(nonce)
            {
                return Err(RouteError::PolicyMismatch {
                    op: self.op,
                    reason: "nonce de CSP inválido",
                });
            }
            if !self.handler_cache && nonce.is_none() {
                return Err(RouteError::PolicyMismatch {
                    op: self.op,
                    reason: "resposta HTML exige nonce de CSP",
                });
            }
            let csp = self.csp.header(nonce, &self.ancestors);
            let value = header_value(self.op, &csp)?;
            if self.handler_cache {
                response
                    .headers_mut()
                    .entry(header::CONTENT_SECURITY_POLICY)
                    .or_insert(value);
            } else {
                response
                    .headers_mut()
                    .insert(header::CONTENT_SECURITY_POLICY, value);
            }
        }
        validate_set_cookie(response.headers(), self.cookie, self.op)
    }

    /// Aplica os headers de representação, ou `no-store` quando a resposta é erro.
    fn apply_representation(
        &self,
        headers: &mut HeaderMap,
        status: StatusCode,
        validator: Option<&ETag>,
    ) -> Result<(), RouteError> {
        if status.is_success() || status.is_redirection() {
            for (name, value) in &*self.representation {
                headers.insert(name.clone(), value.clone());
            }
            if let Some(etag) = validator {
                headers.insert(ETAG, etag.to_header_value()?);
            }
        } else {
            // Erro não herda validade nem validador da rota.
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        }
        Ok(())
    }

    /// Preenche os metadados de `304`.
    ///
    /// Carrega os headers de base e o validador da representação; sem eles o
    /// `304` sairia sem `nosniff` e sem o `ETag` que o cliente acabou de enviar.
    pub fn apply_not_modified<B>(
        &self,
        response: &mut Response<B>,
        validator: Option<&ETag>,
    ) -> Result<(), RouteError> {
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        let headers = response.headers_mut();
        for (name, value) in &*self.baseline {
            headers.insert(name.clone(), value.clone());
        }
        headers.insert(CACHE_CONTROL, self.cache_control_value.clone());
        if let Some(etag) = validator {
            headers.insert(ETAG, etag.to_header_value()?);
        }
        if let Some((_, value)) = self
            .representation
            .iter()
            .find(|(name, _)| *name == LAST_MODIFIED)
        {
            headers.insert(LAST_MODIFIED, value.clone());
        }
        if !self.vary.is_empty() {
            let joined = self
                .vary
                .iter()
                .map(HeaderName::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            headers.insert(VARY, header_value(self.op, &joined)?);
        }
        Ok(())
    }
}

/// Hash estável (FNV-1a 64) do URI; não é criptográfico e não precisa ser.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn header_value(op: OperationId, value: &str) -> Result<HeaderValue, RouteError> {
    HeaderValue::from_str(value).map_err(|_| RouteError::PolicyMismatch {
        op,
        reason: "valor de header inválido",
    })
}

/// `Cache-Control` derivado do plano.
#[must_use]
pub fn cache_control(plan: CachePlan) -> String {
    let mut value = match plan.visibility {
        Visibility::NoStore => return "no-store".to_owned(),
        Visibility::Private => "private".to_owned(),
        Visibility::Public => "public".to_owned(),
    };
    if let Some(max_age) = plan.max_age {
        write!(value, ", max-age={}", max_age.as_secs()).unwrap_or(());
    }
    if let Some(s_maxage) = plan.s_maxage {
        write!(value, ", s-maxage={}", s_maxage.as_secs()).unwrap_or(());
    }
    let revalidates = plan.max_age.is_none() && plan.s_maxage.is_none();
    if revalidates {
        value.push_str(", no-cache");
    }
    if plan.immutable {
        value.push_str(", immutable");
    }
    value
}

fn build_vary(
    op: OperationId,
    declared: &'static [&'static str],
) -> Result<Box<[HeaderName]>, RouteError> {
    let mut names = declared
        .iter()
        .map(|name| {
            HeaderName::from_bytes(name.as_bytes()).map_err(|_| RouteError::PolicyMismatch {
                op,
                reason: "Vary com header inválido",
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    names.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    names.dedup();
    Ok(names.into_boxed_slice())
}

fn validate_cookie(op: OperationId, policy: CookiePolicy) -> Result<(), RouteError> {
    if policy.is_none() {
        return Ok(());
    }
    let reason = if !policy.name.starts_with("__Host-") {
        Some("cookie de sessão exige prefixo __Host-")
    } else if !policy.secure || !policy.http_only {
        Some("cookie de sessão exige Secure e HttpOnly")
    } else if policy.path != "/" {
        Some("cookie __Host- exige Path=/")
    } else if matches!(policy.same_site, SameSite::None) && !policy.secure {
        Some("SameSite=None exige Secure")
    } else {
        None
    };
    reason.map_or(Ok(()), |reason| {
        Err(RouteError::PolicyMismatch { op, reason })
    })
}

/// Fiscaliza todo `Set-Cookie` da resposta contra a política declarada.
///
/// Sem política de cookie, nenhum `Set-Cookie` é aceito: cookie escolhido pelo
/// handler é exatamente o que o invariante `route.cookie.scoped` proíbe.
fn validate_set_cookie(
    headers: &HeaderMap,
    policy: CookiePolicy,
    op: OperationId,
) -> Result<(), RouteError> {
    if policy.is_none() {
        if headers.contains_key(SET_COOKIE) {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "Set-Cookie sem cookie declarado",
            });
        }
        return Ok(());
    }
    for value in headers.get_all(SET_COOKIE) {
        let Ok(text) = value.to_str() else {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "Set-Cookie não é ASCII",
            });
        };
        let Some((name, rest)) = text.split_once('=') else {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "Set-Cookie malformado",
            });
        };
        if name.trim() != policy.name {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie fora da política declarada",
            });
        }
        let mut path: Option<&str> = None;
        let mut domain = false;
        let mut same_site: Option<&str> = None;
        let mut secure = false;
        let mut http_only = false;
        let mut persistent = false;
        for attribute in rest.split(';').map(str::trim) {
            let (key, value) = attribute
                .split_once('=')
                .map_or((attribute, None), |(key, value)| {
                    (key.trim(), Some(value.trim()))
                });
            match key.to_ascii_lowercase().as_str() {
                "path" => path = value,
                "domain" => domain = true,
                "samesite" => same_site = value,
                "secure" => secure = true,
                "httponly" => http_only = true,
                "expires" | "max-age" => persistent = true,
                _ => {}
            }
        }
        if domain || path != Some("/") {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie com Domain ou sem Path=/",
            });
        }
        if persistent {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie de sessão com Expires/Max-Age",
            });
        }
        if policy.secure && !secure {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie sem Secure",
            });
        }
        if policy.http_only && !http_only {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie sem HttpOnly",
            });
        }
        let expected = match policy.same_site {
            SameSite::Lax => "lax",
            SameSite::Strict => "strict",
            SameSite::None => "none",
        };
        if same_site.map(str::to_ascii_lowercase).as_deref() != Some(expected) {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie com SameSite divergente",
            });
        }
    }
    Ok(())
}

/// Valida `Set-Cookie` de uma resposta.
pub fn validate_response_cookie<B>(
    response: &Response<B>,
    policy: CookiePolicy,
    op: OperationId,
) -> Result<(), RouteError> {
    validate_set_cookie(response.headers(), policy, op)
}

/// Lê um cookie do request, sem aceitar valor fora do conjunto.
#[must_use]
pub fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|text| text.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// Avalia pré-condições antes do caso de uso.
///
/// Sem validador não há decisão condicional: `If-Match`, `If-None-Match` e
/// `If-Modified-Since` são ignorados, porque não existe representação corrente
/// para comparar. `If-None-Match: *` também segue adiante: a existência do
/// recurso só o caso de uso conhece, e um `304` inventado esconderia o `404`.
#[must_use]
pub fn evaluate_conditional<B>(
    request: &Request<B>,
    policy: &ResponsePolicy,
    validator: Option<&ETag>,
) -> Conditional {
    let Some(etag) = validator else {
        return Conditional::Proceed;
    };
    let headers = request.headers();
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);

    if let Some(value) = headers.get(IF_MATCH) {
        // Validador fraco não decide `If-Match`; seguir é melhor que `412` falso.
        if !etag.is_weak() && !strong_match(value, etag) {
            return Conditional::PreconditionFailed;
        }
    } else if let Some(value) = headers.get(IF_UNMODIFIED_SINCE)
        && !modified_since(value, policy.cache.last_modified)
    {
        return Conditional::PreconditionFailed;
    }
    if let Some(value) = headers.get(IF_NONE_MATCH) {
        if value.to_str().is_ok_and(|text| text.trim() == "*") {
            return Conditional::Proceed;
        }
        if weak_match(value, etag) {
            return if safe {
                Conditional::NotModified
            } else {
                Conditional::PreconditionFailed
            };
        }
        return Conditional::Proceed;
    }
    if safe
        && let Some(value) = headers.get(IF_MODIFIED_SINCE)
        && !modified_since(value, policy.cache.last_modified)
    {
        return Conditional::NotModified;
    }
    Conditional::Proceed
}

fn weak_match(header: &HeaderValue, etag: &ETag) -> bool {
    let Ok(text) = header.to_str() else {
        return false;
    };
    text.split(',').any(|candidate| {
        let candidate = candidate.trim().trim_start_matches("W/");
        candidate.trim_matches('"') == etag.opaque()
    })
}

fn strong_match(header: &HeaderValue, etag: &ETag) -> bool {
    let Ok(text) = header.to_str() else {
        return false;
    };
    if text.trim() == "*" {
        return true;
    }
    if etag.is_weak() {
        return false;
    }
    text.split(',').any(|candidate| {
        let candidate = candidate.trim();
        !candidate.starts_with("W/") && candidate.trim_matches('"') == etag.opaque()
    })
}

fn modified_since(header: &HeaderValue, last_modified: Option<u64>) -> bool {
    let (Some(last_modified), Ok(text)) = (last_modified, header.to_str()) else {
        return true;
    };
    let Ok(date) = httpdate::parse_http_date(text) else {
        return true;
    };
    let Ok(since_epoch) = date.duration_since(UNIX_EPOCH) else {
        return true;
    };
    since_epoch.as_secs() < last_modified
}

/// Range HTTP simples para assets em memória.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeSpec {
    /// `start-end` inclusivo.
    FromTo(u64, u64),
    /// `start-` até o fim.
    From(u64),
    /// `-suffix` últimos bytes.
    Suffix(u64),
}

/// `None` significa ignorar o header; `Err(())` significa `416`.
pub fn parse_range(value: &str, len: u64) -> Option<Result<RangeSpec, ()>> {
    let value = value.trim();
    let rest = value.strip_prefix("bytes=")?;
    if rest.contains(',') {
        return Some(Err(()));
    }
    let (start, end) = rest.split_once('-')?;
    if start.is_empty() {
        let suffix: u64 = end.parse().ok()?;
        if suffix == 0 {
            return Some(Err(()));
        }
        return Some(Ok(RangeSpec::Suffix(suffix.min(len))));
    }
    let start: u64 = start.parse().ok()?;
    if start >= len {
        return Some(Err(()));
    }
    if end.is_empty() {
        return Some(Ok(RangeSpec::From(start)));
    }
    let end: u64 = end.parse().ok()?;
    if end < start {
        return Some(Err(()));
    }
    Some(Ok(RangeSpec::FromTo(start, end.min(len.saturating_sub(1)))))
}

/// Aplica um range a bytes, sem cópia quando possível.
#[must_use]
pub fn apply_range(bytes: &bytes::Bytes, spec: RangeSpec) -> Option<bytes::Bytes> {
    let len = u64::try_from(bytes.len()).ok()?;
    if len == 0 {
        return None;
    }
    let last = len.saturating_sub(1);
    let (start, end) = match spec {
        RangeSpec::FromTo(start, end) => (start, end.min(last)),
        RangeSpec::From(start) => (start, last),
        RangeSpec::Suffix(suffix) => (len.saturating_sub(suffix), last),
    };
    if start > end || end > last {
        return None;
    }
    let start = usize::try_from(start).ok()?;
    let end = usize::try_from(end).ok()?;
    Some(bytes.slice(start..=end))
}

/// Header `Accept-Encoding` como dado, nunca como decisão de compressão.
#[must_use]
pub fn accepts_encoding(headers: &HeaderMap, encoding: &str) -> bool {
    headers
        .get(ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value.split(',').any(|part| {
                let mut pieces = part.trim().split(';');
                let name = pieces.next().unwrap_or_default();
                let q = pieces
                    .find_map(|parameter| parameter.trim().strip_prefix("q="))
                    .and_then(|q| q.parse::<f32>().ok())
                    .unwrap_or(1.0);
                (name == encoding || name == "*") && q > 0.0
            })
        })
}

/// `Origin` permitida para a operação.
#[must_use]
pub fn origin_allowed(
    headers: &HeaderMap,
    origins: OriginPolicy,
    canonical_origin: Option<&str>,
) -> bool {
    let Some(origin) = headers.get(ORIGIN).and_then(|value| value.to_str().ok()) else {
        return true;
    };
    if origin == "null" {
        return false;
    }
    if origins.allowed().is_empty() {
        return canonical_origin.is_some_and(|canonical| canonical == origin);
    }
    origins.allows(origin)
}

fn ancestors(origins: OriginPolicy) -> String {
    if origins.exposed().is_empty() {
        "'none'".to_owned()
    } else {
        origins.exposed().join(" ")
    }
}

fn validate_csp(op: OperationId, csp: Csp) -> Result<(), RouteError> {
    for (name, sources) in csp.directives() {
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "diretiva CSP inválida",
            });
        }
        if *name == "frame-ancestors" {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "frame-ancestors vem de OriginPolicy::exposed",
            });
        }
        for source in *sources {
            if source.is_empty()
                || source
                    .bytes()
                    .any(|byte| byte < 0x20 || byte == 0x7f || byte == b';')
            {
                return Err(RouteError::PolicyMismatch {
                    op,
                    reason: "fonte CSP inválida",
                });
            }
        }
    }
    Ok(())
}

fn validate_origins(op: OperationId, origins: OriginPolicy) -> Result<(), RouteError> {
    for origin in origins.allowed().iter().chain(origins.exposed()) {
        validate_origin(op, origin)?;
    }
    Ok(())
}

fn validate_origin(op: OperationId, origin: &str) -> Result<(), RouteError> {
    let parsed: Uri = origin.parse().map_err(|_| RouteError::PolicyMismatch {
        op,
        reason: "origem inválida",
    })?;
    let Some(scheme) = parsed.scheme_str() else {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "origem sem esquema",
        });
    };
    let Some(authority) = parsed.authority() else {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "origem sem autoridade",
        });
    };
    let local = matches!(authority.host(), "localhost" | "127.0.0.1");
    let secure = scheme == "https" || (scheme == "http" && local);
    let clean =
        !origin.contains('*') && !origin.chars().any(char::is_whitespace) && parsed.path() == "/";
    if secure && clean {
        Ok(())
    } else {
        Err(RouteError::PolicyMismatch {
            op,
            reason: "origem precisa ser absoluta, sem curinga e https",
        })
    }
}

fn valid_nonce(nonce: &str) -> bool {
    !nonce.is_empty()
        && nonce.len() <= 128
        && nonce.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'-' | b'_' | b'=')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::sealed::Sealed;
    use crate::contract::{AuthRequirement, EffectClass, PathParams};

    #[derive(serde::Deserialize)]
    struct Params;

    impl PathParams for Params {
        const PATH: &'static str = "/items/{id}";

        fn to_uri(&self) -> Uri {
            Uri::from_static("/items/1")
        }
    }

    impl Sealed for Params {}

    struct Spec;

    impl Sealed for Spec {}

    impl RouteSpec for Spec {
        const OP: OperationId = OperationId::from_static("show_item");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const CACHE: CachePlan = CachePlan::public(Duration::from_secs(60), "v1");
        type Params = Params;
        type Body = ();
        type Output = Response<http_body_util::Empty<bytes::Bytes>>;
    }

    fn policy() -> ResponsePolicy {
        ResponsePolicy::from_spec::<Spec>().expect("policy")
    }

    #[test]
    fn weak_comparison_ignores_prefix() {
        let policy = policy();
        let uri: Uri = "/items/1".parse().expect("uri");
        let etag = policy.validator(&uri).expect("etag");
        let request = Request::builder()
            .header(IF_NONE_MATCH, format!("W/\"{}\"", etag.opaque()))
            .body(())
            .expect("request");
        assert_eq!(
            evaluate_conditional(&request, &policy, Some(&etag)),
            Conditional::NotModified
        );
    }

    #[test]
    fn if_match_is_ignored_for_weak_validator() {
        let policy = policy();
        let uri: Uri = "/items/1".parse().expect("uri");
        let etag = policy.validator(&uri).expect("etag");
        let request = Request::builder()
            .method(Method::POST)
            .header(IF_MATCH, "W/\"other\"")
            .body(())
            .expect("request");
        assert_eq!(
            evaluate_conditional(&request, &policy, Some(&etag)),
            Conditional::Proceed
        );
    }

    #[test]
    fn validator_is_per_url() {
        let policy = policy();
        let first = policy
            .validator(&"/items/1".parse().expect("uri"))
            .expect("etag");
        let second = policy
            .validator(&"/items/2".parse().expect("uri"))
            .expect("etag");
        let query = policy
            .validator(&"/items/1?page=2".parse().expect("uri"))
            .expect("etag");
        assert_ne!(first, second);
        assert_ne!(first, query);
    }

    #[test]
    fn private_route_has_no_validator() {
        let mut policy = policy();
        policy.etag_prefix = None;
        let policy = policy;
        assert!(
            policy
                .validator(&"/items/1".parse().expect("uri"))
                .is_none()
        );
    }

    #[test]
    fn if_none_match_star_does_not_invent_304() {
        let policy = policy();
        let uri: Uri = "/items/1".parse().expect("uri");
        let etag = policy.validator(&uri).expect("etag");
        let request = Request::builder()
            .header(IF_NONE_MATCH, "*")
            .body(())
            .expect("request");
        assert_eq!(
            evaluate_conditional(&request, &policy, Some(&etag)),
            Conditional::Proceed
        );
    }

    use proptest::collection::vec as prop_vec;
    use proptest::num::u8::ANY;

    proptest::proptest! {
        #[test]
        fn suffix_range_is_the_tail(
            data in prop_vec(ANY, 1..64),
            suffix in 1usize..64,
        ) {
            let bytes = bytes::Bytes::from(data.clone());
            let applied = apply_range(&bytes, RangeSpec::Suffix(u64::try_from(suffix).expect("suffix"))).expect("range");
            let expected = &data[data.len().saturating_sub(suffix)..];
            proptest::prop_assert_eq!(&applied[..], expected);
        }
    }

    #[test]
    fn range_rejects_multiple() {
        assert_eq!(parse_range("bytes=0-1,3-4", 10), Some(Err(())));
    }

    #[test]
    fn range_applies_suffix() {
        let bytes = bytes::Bytes::from_static(b"0123456789");
        assert_eq!(
            apply_range(&bytes, RangeSpec::Suffix(3)),
            Some(bytes::Bytes::from_static(b"789"))
        );
    }

    #[test]
    fn same_origin_compares_canonical_origin() {
        let request = Request::builder()
            .header(ORIGIN, "https://example.com")
            .body(())
            .expect("request");
        assert!(origin_allowed(
            request.headers(),
            OriginPolicy::SAME_ORIGIN,
            Some("https://example.com")
        ));
        assert!(!origin_allowed(
            request.headers(),
            OriginPolicy::SAME_ORIGIN,
            Some("https://other.example")
        ));
    }

    #[test]
    fn csp_header_has_nonce_and_ancestors() {
        let header = Csp::STRICT.header(Some("abc123"), "https://app.example");
        assert!(header.contains("script-src 'self' 'nonce-abc123' 'strict-dynamic'"));
        assert!(header.contains("style-src 'self' 'nonce-abc123'"));
        assert!(header.contains("img-src 'self' data:"));
        assert!(header.ends_with("frame-ancestors https://app.example"));
    }

    #[test]
    fn cache_control_no_store_has_no_max_age() {
        let plan = CachePlan {
            max_age: Some(Duration::from_secs(60)),
            ..CachePlan::NO_STORE
        };
        assert_eq!(cache_control(plan), "no-store");
    }

    #[test]
    fn modern_security_headers_split_by_response_kind() {
        let values = SecurityHeaders::MODERN.to_headers(Some("https://example.com"));
        let names = |list: &[(HeaderName, HeaderValue)]| {
            list.iter()
                .map(|(name, _)| name.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(values.always()),
            vec!["cross-origin-resource-policy", "strict-transport-security"]
        );
        assert_eq!(
            names(values.documents()),
            vec!["cross-origin-opener-policy", "permissions-policy"]
        );
    }

    #[test]
    fn hsts_omits_subdomains_by_default() {
        let hsts = |values: SecurityValues| {
            values
                .always()
                .iter()
                .find(|(name, _)| name == header::STRICT_TRANSPORT_SECURITY)
                .map(|(_, value)| value.to_str().expect("ascii").to_owned())
        };
        assert_eq!(
            hsts(SecurityHeaders::MODERN.to_headers(Some("https://example.com"))),
            Some("max-age=63072000".to_owned())
        );
        assert_eq!(
            hsts(
                SecurityHeaders::MODERN
                    .include_subdomains(true)
                    .to_headers(Some("https://example.com"))
            ),
            Some("max-age=63072000; includeSubDomains".to_owned())
        );
        assert_eq!(
            hsts(SecurityHeaders::MODERN.to_headers(Some("http://localhost:3000"))),
            None
        );
    }
}
