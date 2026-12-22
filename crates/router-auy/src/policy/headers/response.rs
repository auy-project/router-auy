//! Aplicação da política validada: validador, headers e decisão de CSP.

use std::time::{Duration, UNIX_EPOCH};

use commons_auy::{auy_trace, auy_trace_result};

use http::header::{
    CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, ETAG, LAST_MODIFIED, REFERRER_POLICY, SET_COOKIE,
    VARY, X_CONTENT_TYPE_OPTIONS,
};
use http::uri::PathAndQuery;
use http::{HeaderMap, HeaderName, HeaderValue, Response, StatusCode, Uri, header};

use super::{ResponsePolicy, build_vary, cache_control, fnv1a, header_value};
use crate::contract::{
    CachePlan, CookiePolicy, Csp, ETag, OperationId, OriginPolicy, RouteSpec, Visibility,
};
use crate::error::RouteError;
use crate::policy::cookies::{validate_cookie_policies, validate_set_cookie};
use crate::policy::origins::{ancestors, valid_nonce, validate_csp, validate_origins};

type HeaderList = Box<[(HeaderName, HeaderValue)]>;

impl ResponsePolicy {
    /// Constrói e valida a política de uma operação.
    pub fn from_spec<R: RouteSpec>() -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.policy.from_spec", {
            Self::from_spec_inner::<R>()
        })
    }

    fn from_spec_inner<R: RouteSpec>() -> Result<Self, RouteError> {
        validate_cookie_policies(R::OP, R::COOKIE, R::COOKIES)?;
        validate_origins(R::OP, R::ORIGINS)?;
        validate_csp(R::OP, R::CSP)?;
        let vary = build_vary(R::OP, R::VARY)?;
        let csp = R::CSP;
        let op = R::OP;
        let vary_value = if vary.is_empty() {
            None
        } else {
            let joined = vary
                .iter()
                .map(HeaderName::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            Some(header_value(op, &joined)?)
        };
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
            extra_cookies: R::COOKIES,
            vary_value,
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
            referrer_policy: R::REFERRER_POLICY,
            corp: R::CROSS_ORIGIN_RESOURCE_POLICY,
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

    /// Cookie de sessão principal (compatibilidade).
    #[must_use]
    pub const fn cookie(&self) -> CookiePolicy {
        self.cookie
    }

    /// Se a operação declara ao menos um cookie permitido.
    #[must_use]
    pub const fn has_cookies(&self) -> bool {
        !self.cookie.is_none() || !self.extra_cookies.is_empty()
    }

    /// Todos os cookies permitidos: `COOKIE` (se presente) seguido de `COOKIES`.
    pub fn allowed_cookies(&self) -> impl Iterator<Item = CookiePolicy> + '_ {
        core::iter::once(self.cookie)
            .filter(|cookie| !cookie.is_none())
            .chain(self.extra_cookies.iter().copied())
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

    /// `Referrer-Policy` declarada pela operação.
    #[must_use]
    pub const fn referrer_policy(&self) -> crate::contract::ReferrerPolicy {
        self.referrer_policy
    }

    /// CORP específico da operação, quando sobrescreve o default do app.
    #[must_use]
    pub const fn cross_origin_resource_policy(
        &self,
    ) -> Option<crate::contract::CrossOriginResourcePolicy> {
        self.corp
    }

    /// Validador da representação para este URI, quando a rota tem um.
    ///
    /// Sem headers, usa apenas o URI. É a forma compatível com chamadas que
    /// não conhecem a requisição; o caminho HTTP usa [`Self::validator_for`].
    pub fn validator(&self, uri: &Uri) -> Option<ETag> {
        self.validator_for(uri, &HeaderMap::new())
    }

    /// Validador da representação para URI e variações declaradas.
    ///
    /// O hash fecha o par (operação, versão, URI) e os valores atuais dos
    /// headers declarados em [`RouteSpec::VARY`]. Nomes e valores são
    /// ordenados, para que a ordem de chegada não troque o validador.
    pub fn validator_for(&self, uri: &Uri, headers: &HeaderMap) -> Option<ETag> {
        auy_trace!(internal, "route", "route.policy.validator", {
            let prefix = self.etag_prefix.as_deref()?;
            let key = uri
                .path_and_query()
                .map_or_else(|| uri.path(), PathAndQuery::as_str);
            let mut material = Vec::with_capacity(key.len().saturating_add(64));
            material.extend_from_slice(key.as_bytes());
            for name in &*self.vary {
                material.push(b'\0');
                material.extend_from_slice(name.as_str().as_bytes());
                material.push(b'\0');
                let mut values = headers
                    .get_all(name)
                    .iter()
                    .map(HeaderValue::as_bytes)
                    .collect::<Vec<_>>();
                values.sort_unstable();
                values.dedup();
                for value in values {
                    material.extend_from_slice(value);
                    material.push(b'\0');
                }
            }
            ETag::weak_from_parts(prefix, fnv1a(&material)).ok()
        })
    }

    fn build_baseline(&self) -> HeaderList {
        let mut headers: Vec<(HeaderName, HeaderValue)> = vec![
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
            (
                REFERRER_POLICY,
                HeaderValue::from_static(self.referrer_policy.as_str()),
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
            if let Some(value) = &self.vary_value {
                headers.push((VARY, value.clone()));
            }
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
        if let Some(value) = &self.vary_value {
            headers.push((VARY, value.clone()));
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
        auy_trace_result!(public, "route", "route.policy.apply", {
            let status = response.status();
            for (name, value) in &*self.baseline {
                response.headers_mut().insert(name.clone(), value.clone());
            }
            if self.handler_cache {
                // Erro ou redirect não herda cache do handler; `304` de
                // revalidação é decisão da representação, não redirect.
                if !status.is_success() && status != StatusCode::NOT_MODIFIED {
                    response
                        .headers_mut()
                        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
                }
                if let Some(value) = &self.vary_value {
                    response.headers_mut().insert(VARY, value.clone());
                }
            } else {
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
            validate_set_cookie(response.headers(), self.cookie, self.extra_cookies, self.op)
        })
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
        for (name, value) in &*self.representation {
            if *name == LAST_MODIFIED || *name == VARY {
                headers.insert(name.clone(), value.clone());
            }
        }
        Ok(())
    }
}
