//! Políticas de cabeçalhos de segurança declaradas por operação.

/// Política de `Referrer-Policy` permitida na superfície.
///
/// O default preserva o baseline do adaptador. `NoReferrer` é a escolha
/// explícita para rotas com token ou URL assinada em path; a política é fechada
/// para que o consumidor não escreva um valor arbitrário no header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReferrerPolicy {
    /// `strict-origin-when-cross-origin` (default do baseline).
    #[default]
    StrictOriginWhenCrossOrigin,
    /// `no-referrer`.
    NoReferrer,
    /// `same-origin`.
    SameOrigin,
}

impl ReferrerPolicy {
    /// Valor canônico do header.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StrictOriginWhenCrossOrigin => "strict-origin-when-cross-origin",
            Self::NoReferrer => "no-referrer",
            Self::SameOrigin => "same-origin",
        }
    }
}

/// Política de `Cross-Origin-Resource-Policy`.
///
/// O app declara o default em [`crate::policy::SecurityHeaders`]; a operação
/// pode sobrescrever o valor quando serve conteúdo de usuário em outra origem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CrossOriginResourcePolicy {
    /// `same-origin`.
    SameOrigin,
    /// `same-site`.
    SameSite,
    /// `cross-origin`.
    CrossOrigin,
}

impl CrossOriginResourcePolicy {
    /// Valor canônico do header.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SameOrigin => "same-origin",
            Self::SameSite => "same-site",
            Self::CrossOrigin => "cross-origin",
        }
    }
}
