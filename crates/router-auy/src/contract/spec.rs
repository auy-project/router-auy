//! Especificação de uma operação e selo convencional do contrato.

use std::time::Duration;

use http::Method;
use serde::de::DeserializeOwned;

use super::{
    AuthRequirement, BodyDecoder, Budget, CachePlan, CookiePolicy, CrossOriginResourcePolicy, Csp,
    EffectClass, FormMethod, OperationId, OriginPolicy, PathParams, Project, ReferrerPolicy,
};

/// Selo convencional do contrato.
///
/// É público para que o derive do consumidor possa implementá-lo; não é uma
/// superfície para uso direto.
#[doc(hidden)]
pub mod sealed {
    /// Marca um tipo como parte do contrato.
    pub trait Sealed {}
}

/// Especificação de uma operação.
///
/// É implementada pelo consumidor. `Params` carrega o path; não há `const PATH` duplicado.
pub trait RouteSpec: sealed::Sealed + Sized {
    /// Identidade fechada.
    const OP: OperationId;
    /// Método HTTP.
    const METHOD: Method;
    /// Requisito de autenticação.
    const AUTH: AuthRequirement;
    /// Classe de efeito.
    const EFFECT: EffectClass;
    /// Plano de cache.
    const CACHE: CachePlan = CachePlan::PRIVATE;
    /// Política de origem.
    const ORIGINS: OriginPolicy = OriginPolicy::SAME_ORIGIN;
    /// Orçamento.
    const BUDGET: Budget = Budget::DEFAULT;
    /// Prazo máximo do handler, quando declarado.
    ///
    /// `None` (default) não registra timer: o custo por requisição é pago por
    /// todas as rotas quando o timeout é sempre ligado.
    const TIMEOUT: Option<Duration> = None;
    /// Se `HEAD` pode ser respondido sem executar o handler.
    ///
    /// `false` (default) executa e descarta o corpo, para que status, `ETag` e
    /// `Content-Length` sejam idênticos aos de `GET`. `true` só para assets
    /// estáticos cujo status não depende do caso de uso.
    const HEAD_STATIC: bool = false;
    /// Política de CSP derivada no adaptador.
    const CSP: Csp = Csp::STRICT;
    /// `Referrer-Policy` da resposta desta operação.
    const REFERRER_POLICY: ReferrerPolicy = ReferrerPolicy::StrictOriginWhenCrossOrigin;
    /// Sobrescreve o CORP do app para esta operação.
    const CROSS_ORIGIN_RESOURCE_POLICY: Option<CrossOriginResourcePolicy> = None;
    /// Headers que variam a resposta.
    const VARY: &'static [&'static str] = &[];
    /// Cookie de sessão.
    const COOKIE: CookiePolicy = CookiePolicy::NONE;
    /// Cookies adicionais declarados (CSRF, estado OAuth/PKCE, etc.).
    ///
    /// A política fiscaliza todo `Set-Cookie` contra a união de `COOKIE` e
    /// `COOKIES`; nomes duplicados são recusados no boot.
    const COOKIES: &'static [CookiePolicy] = &[];
    /// Tipo de conteúdo da resposta.
    const CONTENT_TYPE: &'static str = "application/json";
    /// Tamanho declarado da representação, quando conhecido.
    const CONTENT_LENGTH: Option<u64> = None;
    /// Se o handler é dono de `ETag`, `Cache-Control`, `Content-Type` e `Content-Length`.
    ///
    /// Use quando a identidade da representação vem de um manifesto (asset) e não da rota.
    const HANDLER_CACHE: bool = false;
    /// Isenção de CSRF declarada pela operação.
    ///
    /// O default valida CSRF em toda mutação com sessão. `Exempt` exige motivo
    /// não vazio e allowlist de origem; ver [`super::CsrfRoute`].
    const CSRF: super::CsrfRoute = super::CsrfRoute::Inherit;

    /// Métodos aceitos via campo `_method` de formulário.
    ///
    /// O default ignora o campo. Quando declarado, o adaptador lê o corpo do
    /// formulário antes das checagens e troca o método semântico; a rota
    /// continua registrada pelo método de fio.
    const FORM_METHOD: FormMethod = FormMethod::IGNORE;
    /// Recursos públicos e estáticos a pré-carregar com `Link: rel=preload`.
    ///
    /// Cada path precisa resolver para asset servido pelo app; URL de sessão é
    /// recusada no boot.
    const PRELOAD: &'static [&'static str] = &[];
    /// Caminho interno do JSON de Speculation Rules.
    ///
    /// Só é aceito em operação pública: regra em página autenticada pré-renderiza
    /// conteúdo de sessão.
    const SPECULATION_RULES: Option<&'static str> = None;
    /// Se a operação pode aparecer em `sitemap.xml`.
    ///
    /// O default é não indexável: entrar no sitemap é declaração explícita. Com
    /// captura no path a operação nunca entra (não há URL única a enumerar).
    const INDEXABLE: bool = false;

    /// Se a operação declara query tipada, decodificada pelo adaptador.
    const DECLARED_QUERY: bool = false;

    /// Se a operação declara corpo tipado, decodificado pelo adaptador.
    const DECLARED_BODY: bool = false;
    /// Decodificador de corpo fornecido pelo consumidor; `None` mantém JSON/urlencoded.
    const BODY_DECODER: Option<BodyDecoder<Self::Body>> = None;
    /// Parâmetros tipados.
    type Params: PathParams;
    /// Query decodificada pelo adaptador quando [`Self::DECLARED_QUERY`].
    type Query: DeserializeOwned + Send + Sync + 'static;
    /// Corpo aceito.
    type Body: DeserializeOwned + Send + Sync + 'static;
    /// Saída projetável.
    type Output: Project;
}
