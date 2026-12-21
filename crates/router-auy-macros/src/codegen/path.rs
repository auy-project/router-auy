//! Normalização de paths e nomes derivados da operação.

use syn::Result;

/// Troca capturas `:nome` por `{nome}`, preservando o resto do literal.
pub(crate) fn normalize_path(path: &str) -> String {
    let mut normalized = String::with_capacity(path.len());
    let mut rest = path;

    while let Some((before, after)) = rest.split_once("/:") {
        normalized.push_str(before);
        normalized.push('/');
        let (name, tail) = split_identifier(after);
        if name.starts_with(|character: char| character.is_ascii_alphabetic()) {
            normalized.push('{');
            normalized.push_str(name);
            normalized.push('}');
            rest = tail;
        } else {
            normalized.push(':');
            rest = after;
        }
    }
    normalized.push_str(rest);
    normalized
}

/// Rejeita sintaxe fora do subconjunto fechado de paths declarados.
pub(crate) fn validate_path(path: &str) -> Result<()> {
    if path
        .chars()
        .any(|character| character == '?' || character == '#')
    {
        return Err(invalid_path(
            path,
            "query string e fragmento não são permitidos",
        ));
    }
    if path.split('/').any(|segment| segment == "*") {
        return Err(invalid_path(path, "segmento `*` não é permitido"));
    }

    let normalized = normalize_path(path);
    if normalized.contains(':') {
        return Err(invalid_path(path, "captura `:` inválida"));
    }

    let mut rest = normalized.as_str();
    let mut names: Vec<&str> = Vec::new();
    while let Some((before, after)) = rest.split_once('{') {
        if before.contains('}') {
            return Err(invalid_path(path, "chave `}` sem abertura"));
        }
        let Some((name, tail)) = after.split_once('}') else {
            return Err(invalid_path(path, "chave `{` sem fechamento"));
        };
        if !valid_capture_name(name) {
            return Err(invalid_path(path, "captura inválida"));
        }
        if names.contains(&name) {
            return Err(invalid_path(path, "captura duplicada"));
        }
        if names.len() == 26 {
            return Err(invalid_path(path, "mais de 26 capturas"));
        }
        names.push(name);
        rest = tail;
    }
    if rest.contains('}') {
        return Err(invalid_path(path, "chave `}` sem abertura"));
    }
    Ok(())
}

fn valid_capture_name(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|character| character.is_ascii_alphabetic() || character == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn invalid_path(path: &str, reason: &str) -> syn::Error {
    syn::Error::new(
        proc_macro2::Span::call_site(),
        format!(
            "path inválido `{path}`; apenas capturas `:name` e `{{name}}` são suportadas ({reason})"
        ),
    )
}

fn split_identifier(value: &str) -> (&str, &str) {
    let end = value
        .char_indices()
        .find(|(_, character)| !(character.is_ascii_alphanumeric() || *character == '_'))
        .map_or(value.len(), |(index, _)| index);
    value.split_at(end)
}

/// Nomes de captura de um path já normalizado, na ordem de aparição.
pub(crate) fn captures(path: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = path;
    while let Some((_, after)) = rest.split_once('{') {
        if let Some((name, tail)) = after.split_once('}') {
            if !name.is_empty() && !name.contains('/') {
                names.push(name);
            }
            rest = tail;
        } else {
            break;
        }
    }
    names
}

/// Converte `commentId` em `comment_id` para casar com o campo Rust.
pub(crate) fn camel_to_snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut characters = name.chars().peekable();
    let mut previous: Option<char> = None;

    while let Some(character) = characters.next() {
        if character.is_ascii_uppercase() {
            let previous_lower = previous.is_some_and(|value| value.is_ascii_lowercase());
            let next_lower = characters.peek().is_some_and(char::is_ascii_lowercase);
            if (previous_lower || next_lower) && !out.ends_with('_') {
                out.push('_');
            }
            out.extend(character.to_lowercase());
        } else {
            out.push(character);
        }
        previous = Some(character);
    }
    out
}

/// Nome do handler derivado do último segmento da operação: `site.search` -> `search`.
pub(crate) fn handler_name(op: &str) -> String {
    let last = op.rsplit('.').next().unwrap_or(op);
    camel_to_snake(last)
}

#[cfg(test)]
mod tests {
    use super::{camel_to_snake, captures, handler_name, normalize_path, validate_path};

    #[test]
    fn normalizes_colon_captures() {
        assert_eq!(
            normalize_path("/entry/:id/comment/:commentId"),
            "/entry/{id}/comment/{commentId}"
        );
        assert_eq!(normalize_path("/a/:b"), "/a/{b}");
        assert_eq!(normalize_path("/a/{b}/:c"), "/a/{b}/{c}");
    }

    #[test]
    fn keeps_literals_and_braced_paths_untouched() {
        assert_eq!(normalize_path("/busca"), "/busca");
        assert_eq!(normalize_path("/a/{id}?tab=:x"), "/a/{id}?tab=:x");
        assert_eq!(normalize_path("/a/:"), "/a/:");
        assert_eq!(normalize_path("/a/:1id"), "/a/:1id");
    }

    #[test]
    fn extracts_capture_names_in_order() {
        assert_eq!(
            captures("/entry/{id}/comment/{commentId}"),
            ["id", "commentId"]
        );
        assert!(captures("/busca").is_empty());
    }

    #[test]
    fn derives_handler_from_last_operation_segment() {
        assert_eq!(handler_name("site.search"), "search");
        assert_eq!(handler_name("site.createEntry"), "create_entry");
        assert_eq!(handler_name("create"), "create");
        assert_eq!(camel_to_snake("commentID"), "comment_id");
    }

    #[test]
    fn accepts_only_named_captures() {
        for path in [
            "/busca",
            "/entry/:id/comment/:commentId",
            "/entry/{id}/comment/{commentId}",
            "/a/{_id}",
        ] {
            assert!(validate_path(path).is_ok(), "{path}");
        }
    }

    #[test]
    fn rejects_paths_outside_the_closed_syntax() {
        for path in [
            "/item/:id?",
            "/item/:date{[0-9]+}",
            "/item/*",
            "/item/{*rest}",
            "/item?id=1",
            "/item#fragment",
            "/item/{id",
            "/item/id}",
            "/item/{id}/{id}",
            "/a/:1id",
            "/a/{1id}",
        ] {
            let error = validate_path(path).err().map(|error| error.to_string());
            assert!(error.is_some(), "{path}");
            let message = error.unwrap_or_default();
            assert!(message.contains(":name"), "{message}");
            assert!(message.contains("{name}"), "{message}");
        }
    }

    #[test]
    fn rejects_more_than_twenty_six_captures() {
        let mut path = String::from("/many");
        for index in 0..27 {
            path.push_str("/:c");
            path.push_str(&index.to_string());
        }
        assert!(validate_path(&path).is_err());
    }
}
