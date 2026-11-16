#!/usr/bin/env bash
# Crée les crates listées dans tools/crates.tsv qui n'existent pas encore.
# Ne modifie jamais une crate existante : sans danger à relancer.
#
# Usage : tools/gen-squelette.sh

set -euo pipefail

racine="$(cd "$(dirname "$0")/.." && pwd)"
liste="$racine/tools/crates.tsv"
crees=0

while IFS=$'\t' read -r nom chantier couche design type description; do
    case "$nom" in ''|'#'*) continue ;; esac

    dossier="$racine/crates/$nom"
    if [ -e "$dossier/Cargo.toml" ]; then
        continue
    fi
    mkdir -p "$dossier/src"

    {
        printf '[package]\n'
        printf 'name = "%s"\n' "$nom"
        printf 'description = "%s"\n' "$description"
        printf 'version.workspace = true\n'
        printf 'edition.workspace = true\n'
        printf 'rust-version.workspace = true\n'
        printf 'publish.workspace = true\n'
        if [ "$type" = "macro" ]; then
            printf '\n[lib]\nproc-macro = true\n'
        fi
        printf '\n# Porte de validation : tools/check-conformite.sh refuse tout code dans cette\n'
        printf '# crate tant que son design ne porte pas « Statut : VALIDÉ ».\n'
        printf '[package.metadata.t3dd]\n'
        printf 'chantier = "%s"\n' "$chantier"
        printf 'couche = %s\n' "$couche"
        printf 'design = "%s"\n' "$design"
        printf '\n[lints]\nworkspace = true\n'
    } > "$dossier/Cargo.toml"

    {
        printf '//! %s\n' "$description"
        printf '//!\n'
        if [ "$design" = "-" ]; then
            printf '//! No work package assigned yet: see open question O-3 in `docs/plan/decisions.md`.\n'
        else
            printf '//! Work package %s. Design: `%s`.\n' "$chantier" "$design"
        fi
        printf '//! Intentionally empty until that design is validated\n'
        printf '//! (`docs/regles/01-lire-specifier-concevoir.md`).\n'
    } > "$dossier/src/lib.rs"

    crees=$((crees + 1))
    printf 'créée : %s\n' "$nom"
done < "$liste"

printf '%d crate(s) créée(s).\n' "$crees"
