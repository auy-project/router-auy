#!/usr/bin/env bash
# Cobertura mínima de instrumentação do router-auy.
#
# Este gate é estrutural: ele prova que as decisões do crate passam pelas macros de
# telemetria. Ele NÃO prova comportamento — para isso existem os testes de
# observabilidade, que Capturam spans/events reais. stdout é dado; stderr é log.
set -uo pipefail
cd "$(dirname "$0")/.."

# Módulos em src/ e submódulos em src/<modulo>/. `lib.rs` só declara módulos;
# `error.rs` e `teapot.rs` não têm decisão/caminho quente; testes não contam.
required=(
    adapter
    authority
    asset
    contract
    link
    policy
    projection
    redirect
    registry
    special
    untrusted
)

# Cobertura por operação: cada decisão/I/O nomeada tem target próprio.
required_ops=(
    'route.asset.decode_path|public'
    'route.asset.serve|internal'
    'route.assets|public'
    'route.authority.authorize|internal'
    'route.authority.ip_policy.parse|public'
    'route.authority.nonce|internal'
    'route.authority.trusted_proxies.parse|public'
    'route.conditional.evaluate|internal'
    'route.csrf.validate|public'
    'route.effect.confirm|internal'
    'route.entry.from_spec|public'
    'route.finish|public'
    'route.form_method.apply|internal'
    'route.link|public'
    'route.mount|public'
    'route.middleware.apply|internal'
    'route.operation_id.try_new|public'
    'route.operation_id.validate|public'
    'route.policy.apply|public'
    'route.policy.evaluate_conditional|public'
    'route.policy.from_spec|public'
    'route.policy.parse_range|public'
    'route.policy.validate_response_cookie|public'
    'route.policy.validator|internal'
    'route.projection.from_registry|public'
    'route.projection.tools|public'
    'route.redirect.canonical|public'
    'route.redirect.new|internal'
    'route.redirect.permanent|public'
    'route.redirect.see_other|public'
    'route.redirect.temporary|public'
    'route.redirect.to_uri|internal'
    'route.registry.build|public'
    'route.registry.validate_entry|internal'
    'route.request.check|internal'
    'route.request.origin_gate|internal'
    'route.service_worker|public'
    'route.special.compile|public'
    'route.special.serve|internal'
    'route.untrusted.detect_type|public'
    'route.untrusted.safe_filename|internal'
)

mapfile -d '' src_files < <(find crates/router-auy/src -type f -name '*.rs' -print0)
all_sources=$(printf '%s\0' "${src_files[@]}" | xargs -0 cat | tr '\n' ' ')
missing_ops=()
for pair in "${required_ops[@]}"; do
    op=${pair%%|*}
    target=${pair##*|}
    pattern="auy_trace(_result)?![[:space:]]*\\([[:space:]]*$target[[:space:]]*,[[:space:]]*\"route\"[[:space:]]*,[[:space:]]*\"$op\""
    if ! printf '%s' "$all_sources" | grep -Eq "$pattern"; then
        missing_ops+=("$op ($target)")
    fi
done

missing=()
has_public=0
has_internal=0
seen=0

# `tr` achata chamadas multi-linha; o padrão exige o módulo "route" na macro.
call='auy_trace(_result)?![[:space:]]*\([[:space:]]*(public|internal)[[:space:]]*,[[:space:]]*"route"'

for file in "${src_files[@]}"; do
    [ -f "$file" ] || continue
    flat=$(tr '\n' ' ' < "$file")
    if printf '%s' "$flat" | grep -Eq "$call"; then
        seen=$((seen + 1))
    fi
    if printf '%s' "$flat" | grep -Eq 'auy_trace(_result)?![[:space:]]*\([[:space:]]*public[[:space:]]*,[[:space:]]*"route"'; then
        has_public=1
    fi
    if printf '%s' "$flat" | grep -Eq 'auy_trace(_result)?![[:space:]]*\([[:space:]]*internal[[:space:]]*,[[:space:]]*"route"'; then
        has_internal=1
    fi
done

for name in "${required[@]}"; do
    files=()
    if [ -f "crates/router-auy/src/$name.rs" ]; then
        files=("crates/router-auy/src/$name.rs")
    else
        mapfile -d '' files < <(find "crates/router-auy/src/$name" -type f -name '*.rs' -print0 2>/dev/null)
    fi
    found=0
    for file in "${files[@]}"; do
        flat=$(tr '\n' ' ' < "$file")
        if printf '%s' "$flat" | grep -Eq 'auy_trace(_result)?!'; then
            found=1
            break
        fi
    done
    if [ "$found" -eq 0 ]; then
        missing+=("$name (sem macro)")
    fi
done

fail=0
if [ "${#missing[@]}" -gt 0 ]; then
    printf 'check_instrumentation: FAIL — sem macro em:\n' >&2
    for file in "${missing[@]}"; do
        printf '  - %s\n' "$file" >&2
    done >&2
    fail=1
fi
if [ "${#missing_ops[@]}" -gt 0 ]; then
    printf 'check_instrumentation: FAIL — operações ausentes ou com target errado:\n' >&2
    for op in "${missing_ops[@]}"; do
        printf '  - %s\n' "$op" >&2
    done >&2
    fail=1
fi

targets_missing=''
if [ "$has_public" -eq 0 ]; then
    targets_missing="$targets_missing route"
fi
if [ "$has_internal" -eq 0 ]; then
    targets_missing="$targets_missing route.internal"
fi
if [ -n "$targets_missing" ]; then
    printf 'check_instrumentation: FAIL — alvos ausentes:%s\n' "$targets_missing" >&2
    fail=1
fi

if [ "$fail" -ne 0 ]; then
    printf >&2 '%s\n' \
        'correção: envolva a decisão com auy_trace!(public, "route", "route.<op>", { ... })' \
        'ou auy_trace_result!(internal, "route", "route.<op>", { ... });' \
        'o alvo é derivado do módulo "route" pelo segundo argumento da macro.'
    printf 'check_instrumentation: false (%d arquivos com chamada route)\n' "$seen"
    exit 1
fi

printf 'check_instrumentation: true (%d arquivos com chamada route, %d obrigatórios instrumentados, %d operações verificadas)\n' \
    "$seen" "${#required[@]}" "${#required_ops[@]}"
