# 0012 — Limite de 500 linhas por arquivo

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

O gate `size.file_length` estava `not_run` em `tools/verify.sh` porque `adapter.rs` tinha 5546
linhas e vários outros arquivos de `src/` passavam de 300. Além disso, o limite antigo só cobria
`src/`; testes em `tests/`, exemplos, documentação e config poderiam crescer sem sinal. A
organização do repo passou a exigir um teto único e observável.

## Pedido

Nenhum arquivo editável do crate deve dificultar a leitura por tamanho. O limite precisa valer para
código de produção, testes, exemplos, documentação e configuração, com a mesma contagem para todos.

## População afetada

Todo colaborador que escreve ou revisa `router-auy`, e todo crate que adota a norma global em
`project-guidelines`. Arquivos gerados não são editados à mão: `Cargo.lock`, saídas com
`@generated` nas cinco primeiras linhas e dados binários ficam fora da população do gate.

## Oráculo

**Derivado** do oráculo MAIA de módulo pequeno e verificável: um arquivo que não cabe numa leitura
não pode ser conferido por uma pessoa nem contrastado por diff. O número 500 é linha de base
declarada no `project-guidelines`, não resultado medido de legibilidade.

## Contraexemplo

Medir só linhas "de produção" dentro de um arquivo: `#[cfg(test)] mod tests` infla `adapter.rs` e o
gate continua verde. Outro contraexemplo é isentar `tests/` e `docs/`: o crescimento migra para onde
o gate não olha.

## Alternativa real

Manter 300 linhas apenas em `src/` e aceitar o `not_run`. Rejeitada: o gate não observa a dívida e
o repositório já tem arquivos bem acima do limite. Também foi rejeitado contar linhas não vazias:
o número verificável precisa ser o mesmo de `wc -l`, sem interpretação.

## Escolha

- Teto de **500 linhas por arquivo**, contado por `wc -l`, para `.rs`, `.md`, `.sh`, `.toml`,
  `.yml`, `.yaml` e `.txt` editáveis, inclusive `src/`, `tests/`, `examples/`, `docs/` e `.agents/`.
- `tools/check-file-length.sh` percorre os arquivos versionados e falha com caminho, contagem e
  limite. A norma e o script canônico vivem em `project-guidelines/templates/check_file_length.sh`.
- `size.file_length` sai de `not_run` e entra no catálogo de `tools/verify.sh`, na ordem forma →
  lints. A linha de base é zero arquivos acima do limite após a reorganização.
- Arquivos grandes foram fatiados por responsabilidade: `adapter`, `policy`, `contract`,
  `authority`, `registry`, `asset`, testes e documentação de skills. API pública e comportamento
  permanecem os mesmos; submódulos são reexportados de `mod.rs`.

## Consequência

- `MODULE.md`, `AGENTS.md`, `CHANGELOG.md`, `docs/README.md` e `SKILL.md` registram o limite e
  apontam para esta ADR e para a norma global.
- Qualquer arquivo novo acima de 500 linhas é falha observável de `verify`, não dívida silenciosa.
- Exceção exige ADR com dono, motivo e gatilho de reavaliação; nenhuma exceção é admitida neste
  diff.

## Não provado

Que 500 linhas é o tamanho ótimo para leitura humana: o número é orçamento, não resultado de
estudo. O gate não mede complexidade, acoplamento nem cobertura.

## Gatilho de reavaliação

Falha recorrente que exija exceção justificada, mudança da norma global ou evidência de que o teto
não reduz o custo de revisão.
