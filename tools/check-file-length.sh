#!/usr/bin/env bash
# Gate `size.file_length` (docs/16 da norma global): arquivo editável de texto <= 500 linhas.
# Cópia adaptada de `project-guidelines/templates/check_file_length.sh`.
#
# Isenções: marcador de gerado nas cinco primeiras linhas, lockfiles e diretórios
# target/, .git/, _ref/, draft/. Testes, exemplos, docs e config contam.
#
# Uso: tools/check-file-length.sh [raiz...]
set -euo pipefail
cd "$(dirname "$0")/.."

limit=500
status=0
roots=("$@")
marker='@''generated'
if ((${#roots[@]} == 0)); then
    roots=(.)
fi

for root in "${roots[@]}"; do
    if [[ ! -d "$root" ]]; then
        printf 'ERRO: raiz inexistente: %s\n' "$root" >&2
        exit 1
    fi
done

while IFS= read -r -d '' file; do
    if head -n 5 "$file" | grep -q "$marker"; then
        continue
    fi
    lines=$(wc -l <"$file")
    if ((lines > limit)); then
        printf 'ERRO: %s tem %d linhas (limite %d). Separe por responsabilidade; se for gerado, marque %s nas 5 primeiras linhas.\n' \
            "$file" "$lines" "$limit" "$marker" >&2
        status=1
    fi
done < <(find "${roots[@]}" \
    -type d \( -name target -o -name .git -o -name _ref -o -name draft \) -prune -o \
    -type f ! -name '*.lock' \
        \( -name '*.rs' -o -name '*.md' -o -name '*.sh' -o -name '*.toml' \
           -o -name '*.yml' -o -name '*.yaml' -o -name '*.txt' \) -print0)

if ((status == 0)); then
    printf 'file-length: ok (limite %d)\n' "$limit"
fi
exit "$status"
