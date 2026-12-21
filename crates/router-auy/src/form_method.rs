//! Campo `_method` de formulário: override opt-in, nunca global.
//!
//! A rota é registrada pelo método de fio (`POST`). Origem, IP, CSRF e limites
//! são checados antes de o corpo ser lido; o override troca o método semântico
//! antes da autoridade e da confirmação de efeitos, apenas para os métodos que
//! a `RouteSpec` declara em `FORM_METHOD`. Como a allowlist não inclui métodos
//! seguros, a decisão de origem/CSRF não depende da leitura do corpo.
//! `GET`, `HEAD` e `OPTIONS` nunca são alcançáveis. Corpo maior que o
//! orçamento é `413`, não leitura parcial.

use axum::extract::Request;
use http::{Method, header};

use crate::contract::FormMethod;
use crate::error::RouteError;
use commons_auy::auy_trace_result;

/// Troca o método da requisição pelo `_method` declarado, quando aplicável.
///
/// Só lê o corpo em `POST` de formulário (`urlencoded` ou `multipart`) e só
/// quando a rota declara ao menos um método. O corpo é devolvido intacto ao
/// handler.
#[expect(
    clippy::redundant_pub_crate,
    reason = "módulo privado: a visibilidade real é a do crate"
)]
pub(crate) async fn apply(
    request: &mut Request,
    policy: FormMethod,
    limit: usize,
) -> Result<(), RouteError> {
    auy_trace_result!(internal, "route", "route.form_method.apply", {
        if policy.is_ignore() || request.method() != Method::POST {
            return Ok(());
        }
        let Some(content_type) = request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
        else {
            return Ok(());
        };
        let media = content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if media != "application/x-www-form-urlencoded" && media != "multipart/form-data" {
            return Ok(());
        }

        let body = std::mem::replace(request.body_mut(), axum::body::Body::empty());
        let bytes = axum::body::to_bytes(body, limit)
            .await
            .map_err(|_| RouteError::BodyTooLarge)?;
        let effective = if media == "application/x-www-form-urlencoded" {
            urlencoded_method(&bytes, policy)
        } else {
            multipart_method(&content_type, &bytes, policy)
        };
        *request.body_mut() = axum::body::Body::from(bytes);
        if let Some(method) = effective? {
            *request.method_mut() = method;
        }
        Ok(())
    })
}

fn invalid(reason: &'static str) -> RouteError {
    RouteError::InvalidRequest { reason }
}

#[expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "índices derivados de posições do próprio slice; todo acesso fica dentro do len"
)]
/// Primeiro `_method` do corpo urlencoded; duplicado é erro, não escolha.
fn urlencoded_method(body: &[u8], policy: FormMethod) -> Result<Option<Method>, RouteError> {
    let mut found: Option<&[u8]> = None;
    for pair in body.split(|byte| *byte == b'&') {
        let (key, value) = pair.iter().position(|byte| *byte == b'=').map_or_else(
            || (pair, &[][..]),
            |index| (&pair[..index], &pair[index + 1..]),
        );
        if !form_key_is(key, "_method") {
            continue;
        }
        if found.replace(value).is_some() {
            return Err(invalid("campo _method duplicado"));
        }
    }
    let Some(value) = found else {
        return Ok(None);
    };
    let decoded = percent_decode(value).ok_or_else(|| invalid("_method inválido"))?;
    let text = std::str::from_utf8(&decoded).map_err(|_| invalid("_method inválido"))?;
    parse_declared(text, policy)
}

fn form_key_is(key: &[u8], name: &str) -> bool {
    if key == name.as_bytes() {
        return true;
    }
    matches!(percent_decode(key).as_deref(), Some(decoded) if decoded == name.as_bytes())
}

#[expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "índices derivados de posições do próprio slice; todo acesso fica dentro do len"
)]
/// Decodifica `%XX` e `+`; sem escape não aloca.
fn percent_decode(input: &[u8]) -> Option<std::borrow::Cow<'_, [u8]>> {
    if !input.contains(&b'%') && !input.contains(&b'+') {
        return Some(std::borrow::Cow::Borrowed(input));
    }
    let mut out = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        match input[index] {
            b'%' => {
                let hex = input.get(index + 1..index + 3)?;
                let text = std::str::from_utf8(hex).ok()?;
                out.push(u8::from_str_radix(text, 16).ok()?);
                index += 3;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    Some(std::borrow::Cow::Owned(out))
}

fn parse_declared(text: &str, policy: FormMethod) -> Result<Option<Method>, RouteError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    policy
        .parse(text)
        .map(Some)
        .ok_or_else(|| invalid("_method fora da allowlist da rota"))
}

#[expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "índices derivados de posições do próprio slice; todo acesso fica dentro do len"
)]
/// `_method` de um corpo multipart, com boundary validado.
fn multipart_method(
    content_type: &str,
    body: &[u8],
    policy: FormMethod,
) -> Result<Option<Method>, RouteError> {
    let boundary =
        parameter(content_type, "boundary").ok_or_else(|| invalid("multipart sem boundary"))?;
    if !valid_boundary(boundary) {
        return Err(invalid("boundary multipart inválido"));
    }
    let delimiter = format!("--{boundary}");
    let delimiter = delimiter.as_bytes();
    let Some(start) = find(body, delimiter) else {
        return Ok(None);
    };
    let mut rest = &body[start + delimiter.len()..];
    let mut effective: Option<Method> = None;
    loop {
        if rest.starts_with(b"--") {
            return Ok(effective);
        }
        if !rest.starts_with(b"\r\n") {
            return Err(invalid("multipart malformado"));
        }
        rest = &rest[2..];
        let Some(header_end) = find(rest, b"\r\n\r\n") else {
            return Err(invalid("multipart malformado"));
        };
        let headers = &rest[..header_end];
        let after = &rest[header_end + 4..];
        let Some(marker) = find(after, b"\r\n--") else {
            return Err(invalid("multipart malformado"));
        };
        let part_body = &after[..marker];
        rest = &after[marker + 2..];
        if !rest.starts_with(delimiter) {
            return Err(invalid("multipart malformado"));
        }
        rest = &rest[delimiter.len()..];
        if part_field_name(headers) != Some("_method") {
            continue;
        }
        if effective.is_some() {
            return Err(invalid("campo _method duplicado"));
        }
        let text = std::str::from_utf8(part_body).map_err(|_| invalid("_method inválido"))?;
        effective = parse_declared(text, policy)?;
    }
}

/// Nome do campo do part, lido só do `Content-Disposition`.
fn part_field_name(headers: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(headers).ok()?;
    for line in text.split("\r\n") {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("content-disposition") {
            return parameter(value, "name");
        }
    }
    None
}

/// Valor de um parâmetro `k=v` (com ou sem aspas) de um header.
fn parameter<'a>(header_value: &'a str, name: &str) -> Option<&'a str> {
    header_value.split(';').skip(1).find_map(|part| {
        let (key, value) = part.split_once('=')?;
        if !key.trim().eq_ignore_ascii_case(name) {
            return None;
        }
        Some(value.trim().trim_matches('"'))
    })
}

/// RFC 2046: 1–70 caracteres `bchars`, sem terminar em espaço.
fn valid_boundary(boundary: &str) -> bool {
    let bytes = boundary.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 70
        && bytes.last() != Some(&b' ')
        && bytes.iter().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'\x27'
                        | b'('
                        | b')'
                        | b'+'
                        | b'_'
                        | b','
                        | b'-'
                        | b'.'
                        | b'/'
                        | b':'
                        | b'='
                        | b'?'
                        | b' '
                )
        })
}

/// Busca de sub-slice com filtro no primeiro byte: linear no caso comum.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "offset, position e needle.len() são limitados ao haystack; a soma só indexa com get"
)]
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let first = *needle.first()?;
    let mut offset = 0;
    while let Some(position) = haystack
        .get(offset..)?
        .iter()
        .position(|byte| *byte == first)
    {
        let start = offset + position;
        if haystack.get(start..start + needle.len()) == Some(needle) {
            return Some(start);
        }
        offset = start + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urlencoded_first_value_wins_only_once() {
        let method =
            urlencoded_method(b"name=x&_method=put", FormMethod::PUT_PATCH_DELETE).expect("ok");
        assert_eq!(method, Some(Method::PUT));
        assert!(
            urlencoded_method(b"_method=put&_method=patch", FormMethod::PUT_PATCH_DELETE).is_err()
        );
        assert!(urlencoded_method(b"_method=get", FormMethod::PUT_PATCH_DELETE).is_err());
        assert!(urlencoded_method(b"_method=delete", FormMethod::PUT).is_err());
        assert_eq!(
            urlencoded_method(b"x=1", FormMethod::PUT).expect("ok"),
            None
        );
    }

    #[test]
    fn multipart_reads_named_part() {
        let body = b"--b\r\nContent-Disposition: form-data; name=\"x\"\r\n\r\n1\r\n--b\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\ndelete\r\n--b--\r\n";
        let method = multipart_method(
            "multipart/form-data; boundary=b",
            body,
            FormMethod::PUT_PATCH_DELETE,
        )
        .expect("ok");
        assert_eq!(method, Some(Method::DELETE));
    }

    #[test]
    fn multipart_rejects_duplicate_and_bad_boundary() {
        let body = b"--b\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\nput\r\n--b\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\ndelete\r\n--b--\r\n";
        assert!(
            multipart_method(
                "multipart/form-data; boundary=b",
                body,
                FormMethod::PUT_PATCH_DELETE
            )
            .is_err()
        );
        assert!(
            multipart_method("multipart/form-data; boundary=\"\"", b"", FormMethod::PUT).is_err()
        );
    }
}
