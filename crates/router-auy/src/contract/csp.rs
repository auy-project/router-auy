//! Política de `Content-Security-Policy` declarada por operação.

/// Política de `Content-Security-Policy` declarada por operação.
///
/// O adaptador deriva o header; o handler não escolhe valor. `frame-ancestors`
/// não pertence a esta lista: vem de [`crate::contract::OriginPolicy::exposed`],
/// para que uma única fonte responda quem pode embutir a página.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Csp {
    directives: &'static [(&'static str, &'static [&'static str])],
}

impl Csp {
    /// Marcador substituído pelo nonce da requisição.
    pub const NONCE: &'static str = "{nonce}";

    /// Política fechada para HTML servido por este adaptador.
    ///
    /// Cobre script com nonce e `strict-dynamic` (sem `'self'`), estilo próprio
    /// com nonce, imagem própria e `data:`, upgrades de URL insegura e
    /// `connect-src 'self'`; o resto herda `default-src 'none'`. É o mínimo que
    /// deixa `html-auy` + `css-auy` + `template-auy` funcionarem sem abrir a
    /// política a esmo.
    pub const STRICT: Self = Self {
        directives: &[
            ("default-src", &["'none'"]),
            ("upgrade-insecure-requests", &[]),
            ("script-src", &["'nonce-{nonce}'", "'strict-dynamic'"]),
            ("style-src", &["'self'", "'nonce-{nonce}'"]),
            ("img-src", &["'self'", "data:"]),
            ("font-src", &["'self'"]),
            ("connect-src", &["'self'"]),
            ("manifest-src", &["'self'"]),
            ("object-src", &["'none'"]),
            ("base-uri", &["'none'"]),
            ("form-action", &["'self'"]),
        ],
    };

    /// Política para HTML estático com scripts externos locais e SRI.
    ///
    /// Diferente de [`Self::STRICT`], não usa `strict-dynamic`: ele ignora
    /// `'self'`, e scripts servidos do manifesto não carregam nonce por requisição.
    /// `style-src` aceita atributos `style` de scripts legados; use `Csp::new`
    /// se a página não precisar deles.
    pub const STATIC: Self = Self {
        directives: &[
            ("default-src", &["'none'"]),
            ("upgrade-insecure-requests", &[]),
            ("script-src", &["'self'", "'nonce-{nonce}'"]),
            ("style-src", &["'self'", "'unsafe-inline'"]),
            ("img-src", &["'self'", "data:"]),
            ("font-src", &["'self'"]),
            ("connect-src", &["'self'"]),
            ("manifest-src", &["'self'"]),
            ("object-src", &["'none'"]),
            ("base-uri", &["'none'"]),
            ("form-action", &["'self'"]),
        ],
    };

    /// Política de escape para HTML com script inline cujo conteúdo muda frequentemente.
    ///
    /// `'unsafe-inline'` só tem efeito em `script-src` quando a diretiva não
    /// contém nonce nem hash: o CSP3 ignora a palavra-chave se houver qualquer
    /// uma das duas. Por isso este preset **não** emite nonce para script e
    /// abre mão da proteção que `STRICT` e `STATIC` dão ao código inline. Use
    /// somente por operação explicitamente declarada, com `csp = inline` ou
    /// caminho para um `Csp` customizado.
    pub const INLINE: Self = Self {
        directives: &[
            ("default-src", &["'none'"]),
            ("upgrade-insecure-requests", &[]),
            ("script-src", &["'self'", "'unsafe-inline'"]),
            ("style-src", &["'self'", "'unsafe-inline'"]),
            ("img-src", &["'self'", "data:"]),
            ("font-src", &["'self'"]),
            ("connect-src", &["'self'"]),
            ("manifest-src", &["'self'"]),
            ("object-src", &["'none'"]),
            ("base-uri", &["'none'"]),
            ("form-action", &["'self'"]),
        ],
    };

    /// Política declarada pelo consumidor.
    #[must_use]
    pub const fn new(directives: &'static [(&'static str, &'static [&'static str])]) -> Self {
        Self { directives }
    }

    /// Diretivas declaradas, na ordem canônica de emissão.
    #[must_use]
    pub const fn directives(self) -> &'static [(&'static str, &'static [&'static str])] {
        self.directives
    }

    /// Serializa o header com o nonce e as origens que podem embutir.
    ///
    /// Fonte já validada no boot; o nonce é validado pelo adaptador. Fonte com
    /// `{nonce}` é omitida quando não há nonce. Diretiva sem fonte emitida vira
    /// `'none'`, como no resto do stack.
    #[must_use]
    pub fn header(self, nonce: Option<&str>, ancestors: &str) -> String {
        let mut out = String::with_capacity(256);
        for (index, (name, sources)) in self.directives.iter().enumerate() {
            if index > 0 {
                out.push_str("; ");
            }
            out.push_str(name);
            let mut emitted = false;
            for source in *sources {
                let pushed = push_csp_source(&mut out, source, nonce);
                emitted |= pushed;
            }
            if !emitted && !sources.is_empty() {
                out.push_str(" 'none'");
            }
        }
        out.push_str("; frame-ancestors ");
        out.push_str(ancestors);
        out
    }
}

/// Acrescenta uma fonte à diretiva; devolve se algo foi emitido.
fn push_csp_source(out: &mut String, source: &str, nonce: Option<&str>) -> bool {
    if let Some((before, after)) = source.split_once(Csp::NONCE) {
        let Some(nonce) = nonce else {
            return false;
        };
        out.push(' ');
        out.push_str(before);
        out.push_str(nonce);
        out.push_str(after);
        return true;
    }
    out.push(' ');
    out.push_str(source);
    true
}
