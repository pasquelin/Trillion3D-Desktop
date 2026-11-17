#!/usr/bin/env bash
# Checks that the repository follows the rules of the project.
#
#   1. Provenance: no C, C++ or Unreal-specific file in the repository.
#   2. Documentation: no C++ excerpt and no Unreal path in docs/; no local path of the
#      machine; no code block in docs/specs/.
#   3. Structure: the required sections of the specs and of the designs.
#   4. Validation gate: no crate holds code (Rust or shader) while its design is not
#      "Statut : VALIDÉ". Only the crates of the fixed list `gate_exempt` are exempt
#      (work package P0, DEC-013). The work package and the design of a crate are those
#      of tools/crates.tsv: a manifest that says otherwise, a crate listed twice, or a
#      crate moved to "P0" outside the fixed list are errors. A design whose header
#      reads AMENDÉ blocks the code of its crate until the maintainer has validated it
#      again (DEC-087).
#   5. Vocabulary: no Unreal name in the code of the repository, wherever it is (crates,
#      examples, benches, tools), nor in its file names or its manifests (DEC-018,
#      DEC-027).
#   6. Clean code: no `unsafe` outside the boundary crates listed in
#      tools/frontieres-autorisees.txt by the agent leading the work package, once the
#      case for it is made (DEC-083, DEC-086), and no escape hatch from the compiler, in
#      all the Rust of the repository (DEC-042).
#   7. Licences: cargo deny. When it is missing, it is skipped locally and refused in the
#      CI (variable CI).
#
# What the gate (4) does not cover: code placed outside `crates/` (examples, benches,
# tools) does not wait for a design; it remains subject to checks 1, 5 and 6. A bench
# written before a design holds no logic of the engine: the review checks that.
#
# Rules: docs/regles/01-lire-specifier-concevoir.md, 04-stack-imposee.md,
# 09-tout-pilotable.md.
#
# Usage: tools/check-conformite.sh          (exit status 0 when the repository conforms)
#
# This script catches the gross faults. It does not replace the review: a disguised
# translation is not detected by a pattern.

set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 2

errors=0
warnings=0

error()   { printf 'ERROR   %s\n' "$*"; errors=$((errors + 1)); }
warning() { printf 'WARNING %s\n' "$*"; warnings=$((warnings + 1)); }
title()   { printf '\n== %s\n' "$*"; }

# Files of the repository, outside the build, git and the local reference. Only the build
# folder of the root is left out: a folder named `target` elsewhere is checked like the
# rest. The working trees of the lots (DEC-062) are left out whole: each has its own
# build folder, which holds C files produced by dependencies, and each is checked from
# its own root.
list_files() {
    find . \
        \( -path ./target -o -path ./.git -o -path ./.ue-ref -o -path ./.cache \
           -o -path ./.claude/worktrees -o -path ./.worktrees \) -prune \
        -o -type f -print
}

# All the code of the repository, wherever it is: crates, examples, benches, tools. The
# results of the benches are data, not code.
repository_code() {
    list_files | grep -E '\.(rs|slang|toml)$' | grep -vE '^\./bench/.*/resultats/' || true
}

# ---------------------------------------------------------------------------
title "1. Provenance: forbidden files"

forbidden="$(list_files | grep -E '\.(c|cc|cpp|cxx|h|hh|hpp|hxx|inl|usf|ush|uplugin|uproject|uasset|umap)$|\.(Build|Target)\.cs$' || true)"
if [ -n "$forbidden" ]; then
    printf '%s\n' "$forbidden" | while IFS= read -r f; do
        printf 'ERROR   C, C++ or Unreal file in the repository: %s\n' "$f"
    done
    errors=$((errors + $(printf '%s\n' "$forbidden" | wc -l)))
else
    printf 'ok\n'
fi

# ---------------------------------------------------------------------------
title "2. Documentation: no C++, no Unreal path"

if [ -d docs ]; then
    # Blocks of C, C++ or shader code anywhere in the documentation.
    r="$(grep -rnE '^[[:space:]]*```[[:space:]]*(c|cc|cpp|c\+\+|cxx|h|hpp|hlsl|usf|ush|glsl)[[:space:]]*$' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; error "block of C, C++ or shader code in docs/"; }

    # Markers of Unreal code.
    r="$(grep -rnE '#[[:space:]]*include[[:space:]]*[<"]|UCLASS\(|USTRUCT\(|UPROPERTY\(|UFUNCTION\(|GENERATED_BODY|TEXT\("' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; error "marker of Unreal code in docs/"; }

    # Paths and file names of the Unreal source.
    r="$(grep -rnE 'Engine/Source|Source/(Runtime|Editor|Developer|Programs)/|[A-Za-z0-9_]+\.(cpp|hpp|inl|usf|ush)([^A-Za-z0-9_]|$)|[A-Za-z0-9_]{3,}\.h([^A-Za-z0-9_]|$)' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; error "Unreal path or file name in docs/"; }

    # Local paths of the machine: they live in .ue-ref/, never in the repository.
    r="$(grep -rnE '/Users/[A-Za-z0-9._-]+/|/home/[A-Za-z0-9._-]+/|[A-Za-z]:\\Users' docs AGENTS.md CLAUDE.md README.md 2>/dev/null || true)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "local path of the machine in a versioned document"; }

    # A spec describes behaviours: no code block.
    if [ -d docs/specs ]; then
        r="$(grep -rnE '^[[:space:]]*```' docs/specs || true)"
        [ -n "$r" ] && { printf '%s\n' "$r"; error "code block in docs/specs/"; }
    fi

    # Identifiers in the Unreal format (a one-letter prefix, then a name with a capital
    # initial). Not blocking: to re-read. The public names of systems are allowed.
    if [ -d docs/specs ] || [ -d docs/design ]; then
        r="$(grep -rnoE '(^|[^A-Za-z0-9_])[FUAETSI][A-Z][a-z]{2,}[A-Za-z0-9]*' docs/specs docs/design 2>/dev/null \
            | grep -vE '[^A-Za-z0-9_]?(UObject|UObjects|ASTC|ETC2)$' || true)"
        if [ -n "$r" ]; then
            printf '%s\n' "$r" | head -40
            warning "identifiers that look like Unreal's in the specs or designs: to re-read ($(printf '%s\n' "$r" | wc -l | tr -d ' ') occurrence(s))"
        fi
    fi
fi
[ "$errors" -eq 0 ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "3. Structure of the specs and of the designs"

before=$errors
if [ -d docs/specs ]; then
    for f in docs/specs/*.md; do
        [ -e "$f" ] || continue
        case "$(basename "$f")" in README.md|core.md) continue ;; esac
        for section in '## 4. Flux de bout en bout' '## 11. Défauts identifiés' \
                       '## 13. Ce qu' '## 14. Exigences et questions' \
                       '## 16. Actions et états pilotables'; do
            grep -qF "$section" "$f" || error "$f: missing section \"$section\""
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
            grep -qF "$section" "$f" || error "$f: missing section \"$section\""
        done
        n=1
        while [ "$n" -le 16 ]; do
            grep -qE "^\| *D$n *\|" "$f" || error "$f: row D$n missing from \"Défauts évités\""
            n=$((n + 1))
        done
    done
fi
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "4. Validation gate: no code without a validated design"

before=$errors

# Crates exempt from the gate: those of work package P0, which has no design to validate
# (DEC-013). The list is fixed here and only the maintainer lengthens it: moving a crate
# to "P0" in its manifest or in tools/crates.tsv does not add it.
gate_exempt="t3dd_profiling"

if [ -f tools/crates.tsv ]; then
    duplicates="$(awk -F'\t' '!/^#/ && NF > 1 { n[$1]++ } END { for (c in n) if (n[c] > 1) print c }' tools/crates.tsv)"
    for c in $duplicates; do
        error "tools/crates.tsv: the crate \"$c\" is listed more than once"
    done
    for c in $(awk -F'\t' '!/^#/ && $2 == "P0" { print $1 }' tools/crates.tsv); do
        case " $gate_exempt " in
            *" $c "*) ;;
            *) error "tools/crates.tsv: \"$c\" is declared in P0 without being in the list of crates exempt from the gate" ;;
        esac
    done
fi

if [ -d crates ]; then
    for manifest in crates/*/Cargo.toml; do
        [ -e "$manifest" ] || continue
        folder="$(dirname "$manifest")"
        name="$(basename "$folder")"

        # The manifest's keys are named in French: `chantier` is the work package.
        work_package="$(sed -n 's/^chantier *= *"\(.*\)"/\1/p' "$manifest" | head -1)"
        design="$(sed -n 's/^design *= *"\(.*\)"/\1/p' "$manifest" | head -1)"

        # The list of crates is authoritative: changing the work package or the design in
        # a manifest does not move the gate (a crate declared "P0" would escape it).
        listed_work_package="$(awk -F'\t' -v n="$name" '$1 == n { print $2 }' tools/crates.tsv 2>/dev/null | head -1)"
        listed_design="$(awk -F'\t' -v n="$name" '$1 == n { print $4 }' tools/crates.tsv 2>/dev/null | head -1)"
        if [ -z "$listed_work_package" ]; then
            error "$name: crate missing from tools/crates.tsv"
            continue
        fi
        if [ "$work_package" != "$listed_work_package" ] || [ "$design" != "$listed_design" ]; then
            error "$name: the manifest ($work_package, $design) does not say what tools/crates.tsv says ($listed_work_package, $listed_design)"
            continue
        fi

        # Code = a line of Rust or shader that is neither empty nor a comment.
        code="$(find "$folder" \( -name '*.rs' -o -name '*.slang' \) -exec grep -lvE '^[[:space:]]*(//.*)?$' {} + 2>/dev/null || true)"
        [ -z "$code" ] && continue

        case " $gate_exempt " in *" $name "*) continue ;; esac

        if [ "$design" = "-" ] || [ ! -f "$design" ]; then
            error "$name: holds code, but its design is missing ($design)"
        elif ! grep -qE '^- Statut : VALIDÉ' "$design"; then
            error "$name: holds code, but $design is not \"Statut : VALIDÉ\""
        elif grep -qE '^\| \*\*Statut\*\* \| *AMENDÉ *\|' "$design"; then
            # Blocking (DEC-087): code does not go on over an amendment not yet validated.
            error "$name: $design reads \"AMENDÉ\": an amendment waits for the maintainer's validation"
        fi
    done
fi
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "5. Vocabulary: no Unreal name in the engine"

# Unreal is a basis of study and a point of comparison (DEC-018). It may be cited in
# docs/ and in the sheets and results of the benches, never in the engine: not in the
# code, not in a file name, not in a manifest, not in the user documentation
# (docs/manual/).
before=$errors
names='unreal([^i]|$)|(^|[^a-z0-9])ue[45]([^a-z0-9]|$)|uobject|uclass|ustruct|uproperty|ufunction|blueprint|kismet|nanite|niagara|megalights|taskgraph|iostore|uasset|epicgames'
# "lumen" is also a unit of light: it is refused only as the name of a system.
# "RHI" is Unreal's word for the GPU layer: it names nothing here (DEC-027).
compound_names='Lumen[A-Z]|lumen_(scene|gi|card|probe|trace|reflection)|Rhi([^a-z]|$)|(^|[^A-Za-z])RHI([^A-Za-z]|$)|(^|[^A-Za-z])rhi([^a-z]|$)'

# The code, wherever it is: crates, examples, benches, tools, manifests. The sheets of
# the benches (.md) and their results may cite Unreal, since that is where we compare.
files="$(repository_code)"
if [ -n "$files" ]; then
    r="$( { printf '%s\n' "$files" | tr '\n' '\0' | xargs -0 grep -HniE "$names" 2>/dev/null; \
            printf '%s\n' "$files" | tr '\n' '\0' | xargs -0 grep -HnE "$compound_names" 2>/dev/null; } || true)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "Unreal name in the code of the repository"; }
fi

# The user documentation belongs to the engine.
if [ -d docs/manual ]; then
    r="$( { grep -rniE "$names" docs/manual 2>/dev/null; grep -rnE "$compound_names" docs/manual 2>/dev/null; } || true)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "Unreal name in the user documentation"; }
fi

# Names of files and folders: the whole repository, except the development
# documentation, where Unreal is studied and compared.
r="$(list_files | grep -vE '^\./docs/|^\./bench/.*\.md$|^\./bench/.*/resultats/' | grep -iE "$names|lumen" || true)"
r2="$(list_files | grep -E '^\./docs/manual/' | grep -iE "$names|lumen" || true)"
[ -n "$r$r2" ] && { printf '%s\n' "$r" "$r2" | grep -v '^$' | head -20; error "Unreal name in the name of a file or folder of the engine"; }

r="$(grep -niE "$names" tools/crates.tsv 2>/dev/null || true)"
[ -n "$r" ] && { printf '%s\n' "$r"; error "Unreal name in the list of crates"; }

[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "6. Clean code: no unsafe, nothing that gets around the compiler"

# DEC-042, DEC-086. `unsafe` is allowed only in the boundary crates listed in
# tools/frontieres-autorisees.txt by the agent leading the work package, once the case
# for it is made. Everywhere else: neither unsafe nor an escape hatch.
before=$errors
allow_list=tools/frontieres-autorisees.txt
allowed=""
[ -f "$allow_list" ] && allowed="$(grep -vE '^[[:space:]]*(#|$)' "$allow_list" | awk '{print $1}' | tr '\n' ' ')"

for c in $allowed; do
    [ -d "crates/$c" ] || error "$allow_list: unknown crate \"$c\""
done

escape_hatches='(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)|transmute|static[[:space:]]+mut[[:space:]]|_unchecked[[:space:]]*\(|UnsafeCell|mem::forget|ManuallyDrop|\*(const|mut)[[:space:]]|#!?\[allow\('

# Prints the offending lines of the files read on its input, comment lines left out.
escape_hatches_in() {
    while IFS= read -r f; do
        grep -nE "$escape_hatches" "$f" 2>/dev/null | grep -vE '^[0-9]+:[[:space:]]*//' | sed "s|^|$f:|"
    done
}

if [ -d crates ]; then
    for d in crates/*/; do
        c="$(basename "$d")"
        case " $allowed " in *" $c "*) continue ;; esac
        r="$(find "$d" -name '*.rs' 2>/dev/null | escape_hatches_in)"
        [ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "$c: unsafe or escape hatch outside an allowed boundary crate"; }
    done
fi
# Rust placed outside `crates/` (examples, benches, tools) never has a boundary.
r="$(list_files | grep -E '\.rs$' | grep -vE '^\./crates/' | escape_hatches_in)"
[ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "unsafe or escape hatch in Rust outside crates/"; }
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "7. Licences"

# The version of cargo-deny is pinned in one place, the CI workflow, and read in one
# place, tools/check.sh: the install command comes from it, asked for only when
# cargo-deny is missing.
if command -v cargo-deny >/dev/null 2>&1; then
    if deny_output="$(cargo deny check licenses sources 2>&1)"; then
        printf 'ok\n'
    else
        printf '%s\n' "$deny_output"
        error "cargo deny check licenses sources failed (output above)"
    fi
elif [ -n "${CI:-}" ]; then
    # In the CI, a skipped check must not pass for a passed check.
    error "cargo-deny is missing while CI is set: $(tools/check.sh --cargo-deny-install)"
else
    printf 'not run: cargo-deny is missing (%s). The CI runs it.\n' \
        "$(tools/check.sh --cargo-deny-install)"
fi

# ---------------------------------------------------------------------------
printf '\n%d error(s), %d warning(s).\n' "$errors" "$warnings"
[ "$errors" -eq 0 ]
