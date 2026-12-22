#!/usr/bin/env bash
# Gate único do router-auy: catálogo em ordem fixa, falhas acumuladas.
# stdout é dado; stderr é log. Uso: ./tools/verify.sh [--json] [--strict]
#
# Sobrescrita local, nunca usada por default: ROUTER_VERIFY_ALLOW_DIRTY=1 acrescenta
# --allow-dirty a `cargo package` e `cargo publish --dry-run` e define
# CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow apenas dentro desses gates. Serve
# para árvore suja e dependência publicada há menos de 3 dias; CI roda sem ela.
set -uo pipefail
cd "$(dirname "$0")/.."

json=0
strict=0
for arg in "$@"; do
    case "$arg" in
        --json) json=1 ;;
        --strict) strict=1 ;;
        --help|-h)
            printf 'uso: ./tools/verify.sh [--json] [--strict]\n'
            printf 'ROUTER_VERIFY_ALLOW_DIRTY=1 habilita --allow-dirty no empacotamento\n'
            exit 0
            ;;
        *)
            printf 'flag desconhecida: %s\n' "$arg" >&2
            exit 2
            ;;
    esac
done

# Um catálogo, uma ordem: gate | estado inicial | required_at | dono | por que não roda | comando.
# pass/fail saem da execução; not_run é dívida declarada, nunca verde.
declare -A STATUS=() COMMAND=() REQUIRED_AT=() OWNER=() REASON=()
order=()

catalog() {
    local gate=$1 state=$2 required_at=$3 owner=$4 reason=$5
    shift 5
    order+=("$gate")
    STATUS[$gate]=$state
    REQUIRED_AT[$gate]=$required_at
    OWNER[$gate]=$owner
    REASON[$gate]=$reason
    COMMAND[$gate]=$*
}

not_run() {
    catalog "$1" not_run "$2" "$3" "$4"
}

cargo_hack=0
cargo_deny=0
cargo_machete=0
cargo hack --version >/dev/null 2>&1 && cargo_hack=1
command -v cargo-deny >/dev/null 2>&1 && cargo_deny=1
command -v cargo-machete >/dev/null 2>&1 && cargo_machete=1

# forma → lints → sincronia → documentação → compilação → testes → dependências → API → pacote → prova/qualidade → observabilidade
catalog fmt.check not_measured '' '' '' 'cargo fmt --all --check'
catalog size.file_length not_measured '' '' '' 'tools/check-file-length.sh'
not_run lint.sync v0.2 auy-router 'Divergência adaptada dos lints canônicos registrada em ADR 0003; não é falha silenciosa'
not_run toolchain.sync v0.2 auy-router 'Divergência adaptada do pin canônico registrada em ADR 0003; não é falha silenciosa'
catalog lint.clippy not_measured '' '' '' 'cargo clippy --all-targets --all-features --locked -- -D warnings'
catalog lint.clippy.min not_measured '' '' '' 'cargo clippy --all-targets --no-default-features --locked -- -D warnings'
catalog manifest.identity not_measured '' '' '' 'cargo metadata --no-deps: description/license/repository/readme/keywords/categories/rust-version/publish'
catalog doc.build.all not_measured '' '' '' 'RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --locked'
catalog doc.build.min not_measured '' '' '' 'RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --no-default-features --locked'
catalog doc.structure not_measured '' '' '' 'docs/README.md + docs/{design,adr,ref,usage,ops,evidence}/'
catalog doc.links not_measured '' '' '' 'links relativos em README.md, MODULE.md e docs/**/*.md'
not_run doc.typos v0.2 docs 'typos marca termos pt-BR como erros; vocabulário do crate ainda não configurado'
catalog example.build not_measured '' '' '' 'cargo build --all-features --locked --examples'

catalog test.unit not_measured '' '' '' 'cargo test --all-features --locked'
catalog test.integration not_measured '' '' '' 'cargo test --all-features --locked (incluído em test.unit)'
catalog test.compile_fail not_measured '' '' '' 'cargo test --all-features --locked --test ui'
not_run test.e2e v0.2 e2e 'harness ponta a ponta do adaptador ainda não existe'
catalog test.no_default not_measured '' '' '' 'cargo test --no-default-features --locked'
catalog test.doc not_measured '' '' '' 'cargo test --all-features --locked --doc'
catalog adoption.declared not_measured '' '' '' 'MODULE.md front matter: adoption: critical'

if [ "$cargo_hack" -eq 1 ]; then
    catalog feature.matrix not_measured '' '' '' 'cargo hack check --each-feature --locked'
else
    not_run feature.matrix v0.2 release 'cargo-hack não instalado neste ambiente'
fi
if [ "$cargo_deny" -eq 1 ]; then
    catalog deps.policy not_measured '' '' '' 'cargo deny check'
else
    not_run deps.policy v0.2 supply-chain 'cargo-deny não instalado neste ambiente'
fi
if [ "$cargo_machete" -eq 1 ]; then
    catalog deps.unused not_measured '' '' '' 'cargo machete'
else
    not_run deps.unused v0.2 supply-chain 'cargo-machete não instalado neste ambiente'
fi
not_run api.snapshot v0.2 api 'cargo public-api ausente; sem baseline revisado'
not_run surface.exports v0.2 api 'cargo public-api ausente; public.contracts reconciliado manualmente nesta revisão'
not_run api.semver v0.2 api 'cargo-semver-checks ausente; sem baseline'
not_run pkg.check v0.2 release 'router-auy-macros 0.5.0 ainda não publicado: publicar companion antes de router-auy'
not_run pkg.dry_run v0.2 release 'depende de router-auy-macros 0.5.0 no registry; sem publicação não há ensaio de upload'
not_run version.baseline v1.0 release 'baseline de release ainda não fechado para 0.5.0; 0.4.0 publicado'
not_run quality.sonar.token v0.2 quality 'SONAR_TOKEN ausente no ambiente'
not_run quality.sonar v1.0 quality 'job de CI; exige servidor Sonar'
not_run proof.verus v1.0 core 'crate não declarou Verus como prova extra'
not_run proof.no_cheating v1.0 core 'depende de proof.verus'
not_run proof.fmt v1.0 core 'verusfmt ausente'
not_run miri.smoke v1.0 core 'miri fora do verify; sem unsafe no núcleo'
not_run mutants.contract v1.0 quality 'cargo-mutants ausente'
not_run fuzz.continuous v1.0 security 'fuzz contínuo, fora do verify'
not_run golden.cli v0.2 qa 'crate é biblioteca, sem CLI/golden de saída'

catalog obs.instrument.coverage not_measured '' '' '' 'tools/check_instrumentation.sh'
catalog obs.instrument.skip_all not_measured '' '' '' 'cargo test --all-features --test observability --test telemetry_timing --test telemetry_zero_cost --locked'
catalog obs.instrument.targets not_measured '' '' '' 'cargo test --all-features --test observability --test telemetry_timing --test telemetry_zero_cost --locked'
catalog obs.instrument.elapsed_ns not_measured '' '' '' 'cargo test --all-features --test observability --test telemetry_timing --test telemetry_zero_cost --locked'

run() {
    local gate=$1
    shift
    printf '[%s] %s\n' "$gate" "$*" >&2
    if [ "$json" -eq 1 ]; then
        if "$@" 1>&2; then
            STATUS[$gate]=pass
        else
            STATUS[$gate]=fail
        fi
    elif "$@"; then
        STATUS[$gate]=pass
    else
        STATUS[$gate]=fail
    fi
}

# Os três gates de telemetria compartilham uma compilação: um comando, três provas.
run_observability() {
    local cmd=(cargo test --all-features --test observability --test telemetry_timing --test telemetry_zero_cost --locked)
    local state=pass
    local gate
    printf '[obs.instrument.skip_all,obs.instrument.targets,obs.instrument.elapsed_ns] %s\n' "${cmd[*]}" >&2
    if [ "$json" -eq 1 ]; then
        "${cmd[@]}" 1>&2 || state=fail
    else
        "${cmd[@]}" || state=fail
    fi
    for gate in obs.instrument.skip_all obs.instrument.targets obs.instrument.elapsed_ns; do
        STATUS[$gate]=$state
    done
}


check_manifest_identity() {
    local meta fields name description license repository readme keywords categories rust_version publish manifest dir status=0
    if ! meta=$(cargo metadata --no-deps --format-version 1); then
        printf 'manifest.identity: cargo metadata falhou\n' >&2
        return 1
    fi
    fields=$(printf '%s\n' "$meta" | jq -r '
        .packages[] | select(.name == "router-auy") |
        [ (.name // ""), (.description // ""), (.license // ""), (.repository // ""),
          (.readme // ""), ((.keywords | length) | tostring), ((.categories | length) | tostring),
          (.rust_version // ""), ((.publish // []) | index("crates-io") != null | tostring),
          .manifest_path ] | @tsv')
    if [ -z "$fields" ]; then
        printf 'manifest.identity: pacote router-auy ausente\n' >&2
        return 1
    fi
    IFS=$'\t' read -r name description license repository readme keywords categories rust_version publish manifest <<<"$fields"
    [ -n "$description" ] || { printf 'manifest.identity: description vazia\n' >&2; status=1; }
    [ -n "$license" ] || { printf 'manifest.identity: license vazia\n' >&2; status=1; }
    [ -n "$repository" ] || { printf 'manifest.identity: repository vazio\n' >&2; status=1; }
    [ -n "$readme" ] || { printf 'manifest.identity: readme vazio\n' >&2; status=1; }
    [ -n "$rust_version" ] || { printf 'manifest.identity: rust-version vazio\n' >&2; status=1; }
    { [ "$keywords" -ge 1 ] && [ "$keywords" -le 5 ]; } || { printf 'manifest.identity: keywords fora de 1..5\n' >&2; status=1; }
    { [ "$categories" -ge 1 ] && [ "$categories" -le 5 ]; } || { printf 'manifest.identity: categories fora de 1..5\n' >&2; status=1; }
    [ "$publish" = true ] || { printf 'manifest.identity: publish não contém crates-io\n' >&2; status=1; }
    if [ -n "$readme" ]; then
        dir=$(dirname "$manifest")
        case "$readme" in
            /*) ;;
            *) readme="$dir/$readme" ;;
        esac
        [ -f "$readme" ] || { printf 'manifest.identity: readme inexistente: %s\n' "$readme" >&2; status=1; }
    fi
    return "$status"
}

check_doc_structure() {
    local status=0 path file lines
    if [ ! -f README.md ]; then
        printf 'doc.structure: falta README.md\n' >&2
        return 1
    fi
    lines=$(wc -l < README.md)
    if [ "$lines" -gt 60 ]; then
        printf 'doc.structure: README.md tem %s linhas (limite 60)\n' "$lines" >&2
        status=1
    fi
    for path in docs/README.md docs/design docs/adr docs/ref docs/usage docs/ops docs/evidence; do
        if [ ! -e "$path" ]; then
            printf 'doc.structure: falta %s\n' "$path" >&2
            status=1
            continue
        fi
        if [ -d "$path" ]; then
            file=$(find "$path" -maxdepth 1 -type f -name '*.md' -print -quit)
            if [ -z "$file" ]; then
                printf 'doc.structure: %s sem .md\n' "$path" >&2
                status=1
            fi
        fi
    done
    return "$status"
}

check_doc_links() {
    local status=0 file dir link target resolved
    while IFS= read -r file; do
        dir=$(dirname "$file")
        while IFS= read -r link; do
            case "$link" in
                http://*|https://*|mailto:*|'#'*|'//'*) continue ;;
            esac
            target=${link%%#*}
            target=${target%%\?*}
            [ -n "$target" ] || continue
            case "$target" in
                *' '*|*'<'*|*'>'*|*'{'*|*'}'*|*'$'*) continue ;;
            esac
            case "$target" in
                /*) resolved=".$target" ;;
                *) resolved="$dir/$target" ;;
            esac
            if [ ! -e "$resolved" ]; then
                printf 'doc.links: %s -> %s (inexistente)\n' "$file" "$link" >&2
                status=1
            fi
        done < <(grep -oE '\]\([^)]+\)' "$file" | sed -e 's/^\](//' -e 's/)$//')
    done < <(printf '%s\n' README.md MODULE.md; find docs -type f -name '*.md' -print | LC_ALL=C sort)
    return "$status"
}

check_adoption_declared() {
    if ! awk '
        NR == 1 && $0 == "---" { front=1; next }
        front && $0 == "---" { exit }
        front && /^adoption:[[:space:]]*critical[[:space:]]*$/ { found=1 }
        END { exit(found ? 0 : 1) }
    ' MODULE.md; then
        printf 'adoption.declared: MODULE.md deve declarar adoption: critical\n' >&2
        return 1
    fi
}

# As overrides só existem aqui: nunca exportadas no ambiente do verify.
gate_pkg_check() {
    local -a allow_dirty=() publish_env=()
    if [ "${ROUTER_VERIFY_ALLOW_DIRTY:-0}" = 1 ]; then
        allow_dirty=(--allow-dirty)
        publish_env=(env CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow)
    fi
    "${publish_env[@]}" cargo package -p router-auy --list --locked "${allow_dirty[@]}" || return 1
    "${publish_env[@]}" cargo package -p router-auy --locked "${allow_dirty[@]}"
}

gate_pkg_dry_run() {
    local -a allow_dirty=() publish_env=()
    if [ "${ROUTER_VERIFY_ALLOW_DIRTY:-0}" = 1 ]; then
        allow_dirty=(--allow-dirty)
        publish_env=(env CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow)
    fi
    "${publish_env[@]}" cargo publish -p router-auy --dry-run --locked "${allow_dirty[@]}"
}

run fmt.check cargo fmt --all --check
run size.file_length tools/check-file-length.sh
run lint.clippy cargo clippy --all-targets --all-features --locked -- -D warnings
run lint.clippy.min cargo clippy --all-targets --no-default-features --locked -- -D warnings
run manifest.identity check_manifest_identity
run doc.build.all env 'RUSTDOCFLAGS=-D warnings' cargo doc --no-deps --all-features --locked
run doc.build.min env 'RUSTDOCFLAGS=-D warnings' cargo doc --no-deps --no-default-features --locked
run doc.structure check_doc_structure
run doc.links check_doc_links
run example.build cargo build --all-features --locked --examples
run test.unit cargo test --all-features --locked
STATUS[test.integration]=${STATUS[test.unit]}
run test.compile_fail cargo test --all-features --locked --test ui
run test.no_default cargo test --no-default-features --locked
run test.doc cargo test --all-features --locked --doc
run adoption.declared check_adoption_declared
if [ "$cargo_hack" -eq 1 ]; then
    run feature.matrix cargo hack check --each-feature --locked
fi
if [ "$cargo_deny" -eq 1 ]; then
    run deps.policy cargo deny check
fi
if [ "$cargo_machete" -eq 1 ] && [ "${STATUS[deps.unused]}" != not_run ]; then
    run deps.unused cargo machete
fi
if [ "${STATUS[pkg.check]}" != not_run ]; then
    run pkg.check gate_pkg_check
fi
if [ "${STATUS[pkg.dry_run]}" != not_run ]; then
    run pkg.dry_run gate_pkg_dry_run
fi
run obs.instrument.coverage tools/check_instrumentation.sh
run_observability

success=true
failed=0
not_run_count=0
passed=0
for gate in "${order[@]}"; do
    case "${STATUS[$gate]}" in
        pass) passed=$((passed + 1)) ;;
        fail) failed=$((failed + 1)) ;;
        not_run|not_measured) not_run_count=$((not_run_count + 1)) ;;
    esac
done
if [ "$failed" -gt 0 ]; then
    success=false
fi
if [ "$strict" -eq 1 ] && [ "$not_run_count" -gt 0 ]; then
    success=false
fi

gates_json() {
    local gate
    local first=1
    printf '['
    for gate in "${order[@]}"; do
        if [ "$first" -eq 0 ]; then
            printf ','
        fi
        first=0
        jq -cn \
            --arg id "$gate" \
            --arg status "${STATUS[$gate]}" \
            --arg required_at "${REQUIRED_AT[$gate]}" \
            --arg owner "${OWNER[$gate]}" \
            --arg reason "${REASON[$gate]}" \
            --arg command "${COMMAND[$gate]}" \
            '{id: $id, status: $status, required_at: $required_at, owner: $owner, reason: $reason, command: $command}'
    done
    printf ']'
}

if [ "$json" -eq 1 ]; then
    jq -n \
        --argjson success "$success" \
        --arg command './tools/verify.sh' \
        --arg catalog_version 'router-verify/1' \
        --argjson gates "$(gates_json)" \
        --argjson failures "$failed" \
        --argjson not_run "$not_run_count" \
        '{success: $success, command: $command, catalog_version: $catalog_version, data: {gates: $gates, failures: $failures, not_run: $not_run}}'
else
    for gate in "${order[@]}"; do
        printf '%-32s %s\n' "$gate" "${STATUS[$gate]}"
        if [ "${STATUS[$gate]}" = not_run ]; then
            printf '  required_at=%s owner=%s (%s)\n' "${REQUIRED_AT[$gate]}" "${OWNER[$gate]}" "${REASON[$gate]}" >&2
        fi
    done
fi

if [ "$json" -eq 1 ]; then
    printf 'verify: %s (%d gates, %d pass, %d falhas, %d not_run)\n' "$success" "${#order[@]}" "$passed" "$failed" "$not_run_count" >&2
else
    printf 'verify: %s (%d gates, %d pass, %d falhas, %d not_run)\n' "$success" "${#order[@]}" "$passed" "$failed" "$not_run_count"
fi

[ "$success" = true ]
