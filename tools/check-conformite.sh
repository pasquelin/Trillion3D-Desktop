#!/usr/bin/env bash
# Contrôle de conformité du dépôt aux règles du projet.
#
#   1. Provenance : aucun fichier C, C++ ou propre à Unreal dans le dépôt.
#   2. Documentation : aucun extrait C++ ni chemin Unreal dans docs/ ; aucun chemin
#      local de la machine ; aucun bloc de code dans docs/specs/.
#   3. Structure : sections obligatoires des specs et des designs.
#   4. Porte de validation : aucune crate ne contient de code (Rust ou shader) tant que
#      son design n'est pas « Statut : VALIDÉ ». Seules les crates de la liste figée
#      `sans_porte` en sont dispensées (chantier P0, DEC-013). Le chantier et le design
#      d'une crate sont ceux de tools/crates.tsv : un manifeste qui dit autre chose, une
#      crate inscrite deux fois ou une crate passée à « P0 » hors de la liste figée sont
#      des erreurs. Un design à l'en-tête AMENDÉ bloque le code de sa crate tant que
#      le mainteneur ne l'a pas revalidé (DEC-087).
#   5. Vocabulaire : aucun nom d'Unreal dans le code du dépôt, où qu'il soit (crates,
#      exemples, bancs, outils), ni dans ses noms de fichiers ou ses manifestes
#      (DEC-018, DEC-027).
#   6. Code propre : aucun `unsafe` hors des crates-frontière autorisées par le
#      mainteneur, aucune échappatoire au compilateur, dans tout le Rust du dépôt
#      (DEC-042).
#   7. Licences : cargo deny. Absent, il est sauté en local et refusé en CI (variable CI).
#
# Ce que la porte (4) ne couvre pas : le code placé hors de `crates/` (exemples, bancs,
# outils) n'attend pas de design ; il reste soumis aux contrôles 1, 5 et 6. Un banc
# écrit avant un design ne contient aucune logique du moteur : c'est la relecture qui
# le vérifie.
#
# Règles : docs/regles/01-lire-specifier-concevoir.md, 04-stack-imposee.md,
# 09-tout-pilotable.md.
#
# Usage : tools/check-conformite.sh          (code de sortie 0 si conforme)
#
# Ce script attrape les fautes grossières. Il ne remplace pas la relecture :
# une traduction déguisée ne se détecte pas par motif.

set -uo pipefail

racine="$(cd "$(dirname "$0")/.." && pwd)"
cd "$racine" || exit 2

erreurs=0
avertissements=0

erreur() { printf 'ERREUR  %s\n' "$*"; erreurs=$((erreurs + 1)); }
avert()  { printf 'AVERT.  %s\n' "$*"; avertissements=$((avertissements + 1)); }
titre()  { printf '\n== %s\n' "$*"; }

# Fichiers du dépôt, hors build, git et référence locale. Seul le dossier de build de la
# racine est écarté : un dossier nommé `target` ailleurs est contrôlé comme le reste. Les
# arbres de travail des lots (DEC-062) sont écartés en entier : chacun a son propre
# dossier de build, qui contient des fichiers C produits par des dépendances, et chacun
# se contrôle depuis sa propre racine.
lister() {
    find . \
        \( -path ./target -o -path ./.git -o -path ./.ue-ref -o -path ./.cache \
           -o -path ./.claude/worktrees -o -path ./.worktrees \) -prune \
        -o -type f -print
}

# Tout le code du dépôt, où qu'il soit : crates, exemples, bancs, outils. Les résultats
# des bancs sont des données, pas du code.
code_du_depot() {
    lister | grep -E '\.(rs|slang|toml)$' | grep -vE '^\./bench/.*/resultats/' || true
}

# ---------------------------------------------------------------------------
titre "1. Provenance : fichiers interdits"

interdits="$(lister | grep -E '\.(c|cc|cpp|cxx|h|hh|hpp|hxx|inl|usf|ush|uplugin|uproject|uasset|umap)$|\.(Build|Target)\.cs$' || true)"
if [ -n "$interdits" ]; then
    printf '%s\n' "$interdits" | while IFS= read -r f; do
        printf 'ERREUR  fichier C, C++ ou Unreal dans le dépôt : %s\n' "$f"
    done
    erreurs=$((erreurs + $(printf '%s\n' "$interdits" | wc -l)))
else
    printf 'ok\n'
fi

# ---------------------------------------------------------------------------
titre "2. Documentation : pas de C++, pas de chemin Unreal"

if [ -d docs ]; then
    # Blocs de code C, C++ ou shader dans toute la documentation.
    r="$(grep -rnE '^[[:space:]]*```[[:space:]]*(c|cc|cpp|c\+\+|cxx|h|hpp|hlsl|usf|ush|glsl)[[:space:]]*$' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; erreur "bloc de code C, C++ ou shader dans docs/"; }

    # Marqueurs de code Unreal.
    r="$(grep -rnE '#[[:space:]]*include[[:space:]]*[<"]|UCLASS\(|USTRUCT\(|UPROPERTY\(|UFUNCTION\(|GENERATED_BODY|TEXT\("' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; erreur "marqueur de code Unreal dans docs/"; }

    # Chemins et noms de fichiers du source Unreal.
    r="$(grep -rnE 'Engine/Source|Source/(Runtime|Editor|Developer|Programs)/|[A-Za-z0-9_]+\.(cpp|hpp|inl|usf|ush)([^A-Za-z0-9_]|$)|[A-Za-z0-9_]{3,}\.h([^A-Za-z0-9_]|$)' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; erreur "chemin ou nom de fichier Unreal dans docs/"; }

    # Chemins locaux de la machine : ils vivent dans .ue-ref/, jamais dans le dépôt.
    r="$(grep -rnE '/Users/[A-Za-z0-9._-]+/|/home/[A-Za-z0-9._-]+/|[A-Za-z]:\\Users' docs AGENTS.md CLAUDE.md README.md 2>/dev/null || true)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; erreur "chemin local de la machine dans un document versionné"; }

    # Une spec décrit des comportements : aucun bloc de code.
    if [ -d docs/specs ]; then
        r="$(grep -rnE '^[[:space:]]*```' docs/specs || true)"
        [ -n "$r" ] && { printf '%s\n' "$r"; erreur "bloc de code dans docs/specs/"; }
    fi

    # Identifiants au format Unreal (préfixe d'une lettre + nom en majuscule initiale).
    # Non bloquant : à relire. Les noms publics de systèmes sont permis.
    if [ -d docs/specs ] || [ -d docs/design ]; then
        r="$(grep -rnoE '(^|[^A-Za-z0-9_])[FUAETSI][A-Z][a-z]{2,}[A-Za-z0-9]*' docs/specs docs/design 2>/dev/null \
            | grep -vE '[^A-Za-z0-9_]?(UObject|UObjects|ASTC|ETC2)$' || true)"
        if [ -n "$r" ]; then
            printf '%s\n' "$r" | head -40
            avert "identifiants d'allure Unreal dans les specs ou designs : à relire ($(printf '%s\n' "$r" | wc -l | tr -d ' ') occurrence(s))"
        fi
    fi
fi
[ "$erreurs" -eq 0 ] && printf 'ok\n'

# ---------------------------------------------------------------------------
titre "3. Structure des specs et des designs"

avant=$erreurs
if [ -d docs/specs ]; then
    for f in docs/specs/*.md; do
        [ -e "$f" ] || continue
        case "$(basename "$f")" in README.md|core.md) continue ;; esac
        for section in '## 4. Flux de bout en bout' '## 11. Défauts identifiés' \
                       '## 13. Ce qu' '## 14. Exigences et questions' \
                       '## 16. Actions et états pilotables'; do
            grep -qF "$section" "$f" || erreur "$f : section manquante « $section »"
        done
    done
fi
if [ -d docs/design ]; then
    for f in docs/design/*.md; do
        [ -e "$f" ] || continue
        case "$(basename "$f")" in README.md) continue ;; esac
        for section in '## 7. Défauts évités' '## 8. Techniques appliquées' \
                       "### État de l'art" '## 9. Surface de commande' \
                       "### Dans l'éditeur" '## 11. Alternatives rejetées' \
                       '## 16. Validation'; do
            grep -qF "$section" "$f" || erreur "$f : section manquante « $section »"
        done
        n=1
        while [ "$n" -le 16 ]; do
            grep -qE "^\| *D$n *\|" "$f" || erreur "$f : ligne D$n absente de « Défauts évités »"
            n=$((n + 1))
        done
    done
fi
[ "$erreurs" -eq "$avant" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
titre "4. Porte de validation : pas de code sans design validé"

avant=$erreurs

# Crates dispensées de la porte : celles du chantier P0, qui n'a pas de design à valider
# (DEC-013). La liste est figée ici et seul le mainteneur l'allonge : passer une crate à
# « P0 » dans son manifeste ou dans tools/crates.tsv ne l'y ajoute pas.
sans_porte="t3dd_profiling"

if [ -f tools/crates.tsv ]; then
    doublons="$(awk -F'\t' '!/^#/ && NF > 1 { n[$1]++ } END { for (c in n) if (n[c] > 1) print c }' tools/crates.tsv)"
    for c in $doublons; do
        erreur "tools/crates.tsv : la crate « $c » est inscrite plusieurs fois"
    done
    for c in $(awk -F'\t' '!/^#/ && $2 == "P0" { print $1 }' tools/crates.tsv); do
        case " $sans_porte " in
            *" $c "*) ;;
            *) erreur "tools/crates.tsv : « $c » est déclarée en P0 sans être dans la liste des crates dispensées de la porte" ;;
        esac
    done
fi

if [ -d crates ]; then
    for manifeste in crates/*/Cargo.toml; do
        [ -e "$manifeste" ] || continue
        dossier="$(dirname "$manifeste")"
        nom="$(basename "$dossier")"

        chantier="$(sed -n 's/^chantier *= *"\(.*\)"/\1/p' "$manifeste" | head -1)"
        design="$(sed -n 's/^design *= *"\(.*\)"/\1/p' "$manifeste" | head -1)"

        # La liste des crates fait foi : changer le chantier ou le design dans un
        # manifeste ne déplace pas la porte (une crate déclarée « P0 » y échapperait).
        chantier_liste="$(awk -F'\t' -v n="$nom" '$1 == n { print $2 }' tools/crates.tsv 2>/dev/null | head -1)"
        design_liste="$(awk -F'\t' -v n="$nom" '$1 == n { print $4 }' tools/crates.tsv 2>/dev/null | head -1)"
        if [ -z "$chantier_liste" ]; then
            erreur "$nom : crate absente de tools/crates.tsv"
            continue
        fi
        if [ "$chantier" != "$chantier_liste" ] || [ "$design" != "$design_liste" ]; then
            erreur "$nom : le manifeste ($chantier, $design) ne dit pas ce que dit tools/crates.tsv ($chantier_liste, $design_liste)"
            continue
        fi

        # Du code = une ligne de Rust ou de shader qui n'est ni vide ni un commentaire.
        code="$(find "$dossier" \( -name '*.rs' -o -name '*.slang' \) -exec grep -lvE '^[[:space:]]*(//.*)?$' {} + 2>/dev/null || true)"
        [ -z "$code" ] && continue

        case " $sans_porte " in *" $nom "*) continue ;; esac

        if [ "$design" = "-" ] || [ ! -f "$design" ]; then
            erreur "$nom : contient du code, mais son design est absent ($design)"
        elif ! grep -qE '^- Statut : VALIDÉ' "$design"; then
            erreur "$nom : contient du code, mais $design n'est pas « Statut : VALIDÉ »"
        elif grep -qE '^\| \*\*Statut\*\* \| *AMENDÉ *\|' "$design"; then
            # Bloquant (DEC-087) : du code ne continue pas sur un amendement non validé.
            erreur "$nom : $design porte « AMENDÉ » : un amendement attend la validation du mainteneur"
        fi
    done
fi
[ "$erreurs" -eq "$avant" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
titre "5. Vocabulaire : aucun nom d'Unreal dans le moteur"

# Unreal est une base d'étude et un point de comparaison (DEC-018). Il peut être cité
# dans docs/ et dans les fiches et résultats de bancs, jamais dans le moteur : ni dans le
# code, ni dans un nom de fichier, ni dans un manifeste, ni dans la documentation
# d'utilisation (docs/manual/).
avant=$erreurs
noms='unreal([^i]|$)|(^|[^a-z0-9])ue[45]([^a-z0-9]|$)|uobject|uclass|ustruct|uproperty|ufunction|blueprint|kismet|nanite|niagara|megalights|taskgraph|iostore|uasset|epicgames'
# « lumen » est aussi une unité de lumière : on ne le refuse qu'en nom de système.
# « RHI » est le mot d'Unreal pour la couche GPU : il ne désigne rien ici (DEC-027).
noms_composes='Lumen[A-Z]|lumen_(scene|gi|card|probe|trace|reflection)|Rhi([^a-z]|$)|(^|[^A-Za-z])RHI([^A-Za-z]|$)|(^|[^A-Za-z])rhi([^a-z]|$)'

# Le code, où qu'il soit : crates, exemples, bancs, outils, manifestes. Les fiches des
# bancs (.md) et leurs résultats peuvent citer Unreal, puisque c'est là qu'on compare.
fichiers="$(code_du_depot)"
if [ -n "$fichiers" ]; then
    r="$( { printf '%s\n' "$fichiers" | tr '\n' '\0' | xargs -0 grep -HniE "$noms" 2>/dev/null; \
            printf '%s\n' "$fichiers" | tr '\n' '\0' | xargs -0 grep -HnE "$noms_composes" 2>/dev/null; } || true)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; erreur "nom d'Unreal dans le code du dépôt"; }
fi

# La documentation d'utilisation appartient au moteur.
if [ -d docs/manual ]; then
    r="$( { grep -rniE "$noms" docs/manual 2>/dev/null; grep -rnE "$noms_composes" docs/manual 2>/dev/null; } || true)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; erreur "nom d'Unreal dans la documentation d'utilisation"; }
fi

# Noms de fichiers et de dossiers : tout le dépôt, sauf la documentation de
# développement, où Unreal est étudié et comparé.
r="$(lister | grep -vE '^\./docs/|^\./bench/.*\.md$|^\./bench/.*/resultats/' | grep -iE "$noms|lumen" || true)"
r2="$(lister | grep -E '^\./docs/manual/' | grep -iE "$noms|lumen" || true)"
[ -n "$r$r2" ] && { printf '%s\n' "$r" "$r2" | grep -v '^$' | head -20; erreur "nom d'Unreal dans un nom de fichier ou de dossier du moteur"; }

r="$(grep -niE "$noms" tools/crates.tsv 2>/dev/null || true)"
[ -n "$r" ] && { printf '%s\n' "$r"; erreur "nom d'Unreal dans la liste des crates"; }

[ "$erreurs" -eq "$avant" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
titre "6. Code propre : pas d'unsafe, rien qui contourne le compilateur"

# DEC-042, DEC-086. `unsafe` n'est admis que dans les crates-frontière inscrites dans
# tools/frontieres-autorisees.txt par l'agent qui conduit le chantier, dossier fait.
# Partout ailleurs : ni unsafe, ni échappatoire.
avant=$erreurs
liste=tools/frontieres-autorisees.txt
autorisees=""
[ -f "$liste" ] && autorisees="$(grep -vE '^[[:space:]]*(#|$)' "$liste" | awk '{print $1}' | tr '\n' ' ')"

for c in $autorisees; do
    [ -d "crates/$c" ] || erreur "$liste : crate inconnue « $c »"
done

echappatoires='(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)|transmute|static[[:space:]]+mut[[:space:]]|_unchecked[[:space:]]*\(|UnsafeCell|mem::forget|ManuallyDrop|\*(const|mut)[[:space:]]|#!?\[allow\('

# Affiche les lignes fautives d'un dossier, hors lignes de commentaire.
# Lit une liste de fichiers sur son entrée.
echappatoires_de() {
    while IFS= read -r f; do
        grep -nE "$echappatoires" "$f" 2>/dev/null | grep -vE '^[0-9]+:[[:space:]]*//' | sed "s|^|$f:|"
    done
}

if [ -d crates ]; then
    for d in crates/*/; do
        c="$(basename "$d")"
        case " $autorisees " in *" $c "*) continue ;; esac
        r="$(find "$d" -name '*.rs' 2>/dev/null | echappatoires_de)"
        [ -n "$r" ] && { printf '%s\n' "$r" | head -20; erreur "$c : unsafe ou échappatoire hors d'une crate-frontière autorisée"; }
    done
fi
# Le Rust placé hors de `crates/` (exemples, bancs, outils) n'a jamais de frontière.
r="$(lister | grep -E '\.rs$' | grep -vE '^\./crates/' | echappatoires_de)"
[ -n "$r" ] && { printf '%s\n' "$r" | head -20; erreur "unsafe ou échappatoire dans du Rust hors de crates/"; }
[ "$erreurs" -eq "$avant" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
titre "7. Licences"

# La version de cargo-deny est épinglée à un seul endroit : le workflow de la CI.
version_deny="$(sed -n 's/^[[:space:]]*CARGO_DENY_VERSION:[[:space:]]*\([0-9][0-9.]*\).*/\1/p' \
    .github/workflows/ci.yml 2>/dev/null | head -1)"
installer_deny="cargo install cargo-deny --version ${version_deny:-<voir .github/workflows/ci.yml>} --locked"

if command -v cargo-deny >/dev/null 2>&1; then
    if sortie_deny="$(cargo deny check licenses sources 2>&1)"; then
        printf 'ok\n'
    else
        printf '%s\n' "$sortie_deny"
        erreur "cargo deny check licenses sources a échoué (sortie ci-dessus)"
    fi
elif [ -n "${CI:-}" ]; then
    # En CI, un contrôle sauté ne doit pas passer pour un contrôle réussi.
    erreur "cargo-deny absent alors que CI est posée : $installer_deny"
else
    printf 'non exécuté : cargo-deny absent (%s). La CI le lance.\n' "$installer_deny"
fi

# ---------------------------------------------------------------------------
printf '\n%d erreur(s), %d avertissement(s).\n' "$erreurs" "$avertissements"
[ "$erreurs" -eq 0 ]
