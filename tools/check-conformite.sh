#!/usr/bin/env bash
# Checks that the repository follows the project's rules.
#
#   1. Provenance: no C, C++ or Unreal-specific file in the repository.
#   2. Documentation: no C++ excerpt and no Unreal path in docs/; no local path of the
#      machine; no code block in docs/specs/.
#   3. Structure: the required sections of the specs and of the designs.
#   4. Validation gate: no crate contains code (Rust or shader) while its design is not
#      "Statut : VALIDÉ". Only the crates of the fixed list `gate_exempt` are exempt
#      (work package P0, DEC-013). The work package and the design of a crate are those
#      of tools/crates.tsv: a manifest that says otherwise, a crate listed twice, or a
#      crate moved to "P0" outside the fixed list are errors. A design whose header
#      reads AMENDÉ blocks the code of its crate until the maintainer has validated it
#      again (DEC-087).
#   5. Vocabulary: no Unreal name in the code of the repository, wherever it is (crates,
#      examples, benches, tools), nor in its file names or its manifests (DEC-018,
#      DEC-027).
#   6. Clean code: no `unsafe` outside the boundary crates that the agent leading the
#      work package lists in tools/frontieres-autorisees.txt (DEC-083, DEC-086), and no
#      escape hatch from the compiler, in all the Rust of the repository (DEC-042).
#   7. Licences: cargo deny. When it is missing, it is skipped locally and is an error in
#      CI (when $CI is set).
#
# What the gate (4) does not cover: code placed outside `crates/` (examples, benches,
# tools) needs no design; it remains subject to checks 1, 5 and 6. A bench written
# before a design contains no engine logic: the review checks that.
#
# Rules: docs/regles/01-lire-specifier-concevoir.md, 04-stack-imposee.md,
# 09-tout-pilotable.md.
#
# Usage: tools/check-conformite.sh          (exit status 0 when the repository conforms)
#
# This script catches blatant mistakes. It does not replace review: a disguised
# translation cannot be caught by a pattern.

set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 2

errors=0
warnings=0

error()   { printf 'ERROR   %s\n' "$*"; errors=$((errors + 1)); }
warning() { printf 'WARNING %s\n' "$*"; warnings=$((warnings + 1)); }
title()   { printf '\n== %s\n' "$*"; }

nl='
'
tab='	'

# One error per line of its argument; an empty argument reports nothing.
errors_from() {
    local line
    [ -n "$1" ] || return 0
    while IFS= read -r line; do
        error "$line"
    done <<< "$1"
}

# Files of the repository, outside the build, git and the local reference. Only the build
# folder of the root is left out: a folder named `target` elsewhere is checked like the
# rest. The working trees of the lots (DEC-062) are left out whole: each has its own
# build folder, which holds C files produced by dependencies, and each is checked from
# its own root. Listed once; every check reads this list.
all_files="$(find . \
    \( -path ./target -o -path ./.git -o -path ./.ue-ref -o -path ./.cache \
       -o -path ./.claude/worktrees -o -path ./.worktrees \) -prune \
    -o -type f -print)"

# The lines of the file list that match `grep "$@"`.
files_matching() {
    printf '%s\n' "$all_files" | grep "$@" || true
}

# All the code of the repository, wherever it is: crates, examples, benches, tools. The
# results of the benches are data, not code.
code_files() {
    files_matching -E '\.(rs|slang|toml)$' | grep -vE '^\./bench/.*/resultats/' || true
}

# ---------------------------------------------------------------------------
title "1. Provenance: forbidden files"

forbidden="$(files_matching -E '\.(c|cc|cpp|cxx|h|hh|hpp|hxx|inl|usf|ush|uplugin|uproject|uasset|umap)$|\.(Build|Target)\.cs$')"
if [ -n "$forbidden" ]; then
    while IFS= read -r f; do
        error "C, C++ or Unreal file in the repository: $f"
    done <<< "$forbidden"
else
    printf 'ok\n'
fi

# ---------------------------------------------------------------------------
title "2. Documentation: no C++, no Unreal path"

if [ -d docs ]; then
    # Blocks of C, C++ or shader code anywhere in the documentation.
    r="$(grep -rnE '^[[:space:]]*```[[:space:]]*(c|cc|cpp|c\+\+|cxx|h|hpp|hlsl|usf|ush|glsl)[[:space:]]*$' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; error "C, C++ or shader code block in docs/"; }

    # Markers of Unreal code.
    r="$(grep -rnE '#[[:space:]]*include[[:space:]]*[<"]|UCLASS\(|USTRUCT\(|UPROPERTY\(|UFUNCTION\(|GENERATED_BODY|TEXT\("' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; error "Unreal code marker in docs/"; }

    # Paths and file names of the Unreal source. A line is reported as a whole: one
    # character before the extension finds the same lines as a whole name, faster.
    r="$(grep -rnE 'Engine/Source|Source/(Runtime|Editor|Developer|Programs)/|[A-Za-z0-9_]\.(cpp|hpp|inl|usf|ush)([^A-Za-z0-9_]|$)|[A-Za-z0-9_]{3}\.h([^A-Za-z0-9_]|$)' docs || true)"
    [ -n "$r" ] && { printf '%s\n' "$r"; error "Unreal path or file name in docs/"; }

    # Local paths of the machine: they live in .ue-ref/, never in the repository.
    r="$(grep -rnE '/Users/[A-Za-z0-9._-]+/|/home/[A-Za-z0-9._-]+/|[A-Za-z]:\\Users' docs AGENTS.md CLAUDE.md README.md 2>/dev/null || true)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "local machine path in a versioned document"; }

    # A spec describes behaviours: no code block.
    if [ -d docs/specs ]; then
        r="$(grep -rnE '^[[:space:]]*```' docs/specs || true)"
        [ -n "$r" ] && { printf '%s\n' "$r"; error "code block in docs/specs/"; }
    fi

    # Identifiers in the Unreal format (a one-letter prefix, then a name with a capital
    # initial). Warning only: check by hand. The public names of systems are allowed.
    if [ -d docs/specs ] || [ -d docs/design ]; then
        r="$(grep -rnoE '(^|[^A-Za-z0-9_])[FUAETSI][A-Z][a-z]{2,}[A-Za-z0-9]*' docs/specs docs/design 2>/dev/null \
            | grep -vE '[^A-Za-z0-9_]?(UObject|UObjects|ASTC|ETC2)$' || true)"
        if [ -n "$r" ]; then
            printf '%s\n' "$r" | head -40
            warning "identifiers that look like Unreal's in the specs or designs: check by hand ($(printf '%s\n' "$r" | wc -l | tr -d ' ') occurrence(s))"
        fi
    fi
fi
[ "$errors" -eq 0 ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "3. Spec and design structure"

# Prints what the files named after its two first arguments lack: each required section
# (a line of $2), then, when $1 is `rows`, each row D1 to D16 of "Défauts évités". One
# pass over all the files; the text is compared as bytes.
missing_structure() {
    local rows="$1" sections="$2"
    shift 2
    [ "$#" -gt 0 ] || return 0
    REQUIRED_SECTIONS="$sections" CHECK_ROWS="$rows" LC_ALL=C awk '
        BEGIN { n = split(ENVIRON["REQUIRED_SECTIONS"], section, "\n") }
        {
            for (i = 1; i <= n; i++) if (index($0, section[i]) > 0) seen[FILENAME, i] = 1
            if (ENVIRON["CHECK_ROWS"] == "rows" && $0 ~ /^[|] *D[0-9]+ *[|]/) {
                d = $0
                sub(/^[|] *D/, "", d)
                sub(/[^0-9].*$/, "", d)
                row[FILENAME, d] = 1
            }
        }
        END {
            for (a = 1; a < ARGC; a++) {
                f = ARGV[a]
                for (i = 1; i <= n; i++)
                    if (!((f, i) in seen)) printf "%s: missing section \"%s\"\n", f, section[i]
                if (ENVIRON["CHECK_ROWS"] == "rows")
                    for (d = 1; d <= 16; d++)
                        if (!((f, d) in row)) printf "%s: row D%d missing from \"Défauts évités\"\n", f, d
            }
        }' "$@"
}

before=$errors
if [ -d docs/specs ]; then
    set --
    for f in docs/specs/*.md; do
        [ -e "$f" ] || continue
        case "${f##*/}" in README.md|core.md) continue ;; esac
        set -- "$@" "$f"
    done
    errors_from "$(missing_structure no "## 4. Flux de bout en bout
## 11. Défauts identifiés
## 13. Ce qu
## 14. Exigences et questions
## 16. Actions et états pilotables" "$@")"
fi
if [ -d docs/design ]; then
    set --
    for f in docs/design/*.md; do
        [ -e "$f" ] || continue
        case "${f##*/}" in README.md) continue ;; esac
        set -- "$@" "$f"
    done
    errors_from "$(missing_structure rows "## 7. Défauts évités
## 8. Techniques appliquées
### État de l'art
## 9. Surface de commande
### Dans l'éditeur
## 11. Alternatives rejetées
## 16. Validation" "$@")"
fi
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "4. Validation gate: no code without a validated design"

before=$errors

# Crates exempt from the gate: those of work package P0, which has no design to validate
# (DEC-013). The list is fixed here and only the maintainer extends it: moving a crate
# to "P0" in its manifest or in tools/crates.tsv does not add it.
gate_exempt="t3dd_profiling"

# tools/crates.tsv, read once: the crates listed twice, the crates declared in P0, and
# for each crate the work package and the design of its first row ("<name>\t<work
# package>\t<design>", one per line, after a leading newline).
duplicates=""
p0_crates=""
listed_rows="$nl"
if [ -f tools/crates.tsv ]; then
    while IFS= read -r line; do
        case "$line" in
            "R$tab"*) listed_rows="$listed_rows${line#R"$tab"}$nl" ;;
            "P$tab"*) p0_crates="$p0_crates${line#P"$tab"}$nl" ;;
            "D$tab"*) duplicates="$duplicates${line#D"$tab"}$nl" ;;
        esac
    done <<< "$(awk -F'\t' '
        !seen[$1]++ { printf "R\t%s\t%s\t%s\n", $1, $2, $4 }
        !/^#/ && NF > 1 { n[$1]++ }
        !/^#/ && $2 == "P0" { printf "P\t%s\n", $1 }
        END { for (c in n) if (n[c] > 1) printf "D\t%s\n", c }' tools/crates.tsv)"

    for c in $duplicates; do
        error "tools/crates.tsv: crate \"$c\" is listed more than once"
    done
    for c in $p0_crates; do
        case " $gate_exempt " in
            *" $c "*) ;;
            *) error "tools/crates.tsv: crate \"$c\" is declared in P0 but is not in the list of crates exempt from the gate" ;;
        esac
    done
fi

# The manifest's keys are named in French: `chantier` is the work package. A value is
# what lies between the first and the last double quote of the line, followed by what
# comes after the last one.
work_package_line='^chantier *= *"(.*)"'
design_line='^design *= *"(.*)"'

if [ -d crates ]; then
    # The files of the crates that hold code: a line of Rust or shader that is neither
    # empty nor a comment. One search for all the crates.
    files_with_code="$nl$(find crates \( -name '*.rs' -o -name '*.slang' \) -exec grep -lvE '^[[:space:]]*(//.*)?$' {} + 2>/dev/null || true)"

    for manifest in crates/*/Cargo.toml; do
        [ -e "$manifest" ] || continue
        folder="${manifest%/Cargo.toml}"
        name="${folder##*/}"

        work_package=""
        design=""
        work_package_found=""
        design_found=""
        while IFS= read -r line || [ -n "$line" ]; do
            if [ -z "$work_package_found" ] && [[ $line =~ $work_package_line ]]; then
                work_package="${BASH_REMATCH[1]}${line:${#BASH_REMATCH[0]}}"
                work_package_found=yes
            fi
            if [ -z "$design_found" ] && [[ $line =~ $design_line ]]; then
                design="${BASH_REMATCH[1]}${line:${#BASH_REMATCH[0]}}"
                design_found=yes
            fi
        done < "$manifest"

        # The list of crates is authoritative: changing the work package or the design in
        # a manifest does not move the gate (a crate declared "P0" would escape it).
        listed_work_package=""
        listed_design=""
        row="${listed_rows#*"$nl$name$tab"}"
        if [ "$row" != "$listed_rows" ]; then
            row="${row%%"$nl"*}"
            listed_work_package="${row%%"$tab"*}"
            listed_design="${row#*"$tab"}"
        fi
        if [ -z "$listed_work_package" ]; then
            error "$name: crate missing from tools/crates.tsv"
            continue
        fi
        if [ "$work_package" != "$listed_work_package" ] || [ "$design" != "$listed_design" ]; then
            error "$name: the manifest says ($work_package, $design), tools/crates.tsv says ($listed_work_package, $listed_design)"
            continue
        fi

        case " $gate_exempt " in *" $name "*) continue ;; esac
        case "$files_with_code" in *"${nl}crates/$name/"*) ;; *) continue ;; esac

        if [ "$design" = "-" ] || [ ! -f "$design" ]; then
            error "$name: contains code, but its design is missing ($design)"
        elif ! grep -qE '^- Statut : VALIDÉ' "$design"; then
            error "$name: contains code, but $design is not \"Statut : VALIDÉ\""
        elif grep -qE '^\| \*\*Statut\*\* \| *AMENDÉ *\|' "$design"; then
            # Blocking (DEC-087): no code proceeds on an amendment the maintainer has not
            # validated.
            error "$name: $design is marked \"AMENDÉ\": the amendment awaits the maintainer's validation"
        fi
    done
fi
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "5. Vocabulary: no Unreal name in the engine"

# Unreal is a subject of study and a point of comparison (DEC-018). It may be cited in
# docs/ and in the bench sheets and results, never in the engine: not in the
# code, not in a file name, not in a manifest, not in the user documentation
# (docs/manual/).
before=$errors
names='unreal([^i]|$)|(^|[^a-z0-9])ue[45]([^a-z0-9]|$)|uobject|uclass|ustruct|uproperty|ufunction|blueprint|kismet|nanite|niagara|megalights|taskgraph|iostore|uasset|epicgames'
# "lumen" is also a unit of light: it is refused only as the name of a system.
# "RHI" is Unreal's word for the GPU layer: it names nothing here (DEC-027).
case_sensitive_names='Lumen[A-Z]|lumen_(scene|gi|card|probe|trace|reflection)|Rhi([^a-z]|$)|(^|[^A-Za-z])RHI([^A-Za-z]|$)|(^|[^A-Za-z])rhi([^a-z]|$)'

# Prints the lines that hold a forbidden name in the files or folders of $2 (one per
# line), searched with the grep options of $1: the names in any case, then the
# case-sensitive ones.
names_in_files() {
    local options="$1" list="$2"
    [ -n "$list" ] || return 0
    printf '%s\n' "$list" | tr '\n' '\0' | xargs -0 grep $options -iE "$names" 2>/dev/null
    printf '%s\n' "$list" | tr '\n' '\0' | xargs -0 grep $options -E "$case_sensitive_names" 2>/dev/null
    return 0
}

# Prints the paths read on its input whose name holds a forbidden name.
names_in_paths() {
    grep -iE "$names|lumen" || true
}

# The code, wherever it is: crates, examples, benches, tools, manifests. The sheets of
# the benches (.md) and their results may cite Unreal, since that is where we compare.
r="$(names_in_files -Hn "$(code_files)")"
[ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "Unreal name in the repository's code"; }

# The user documentation belongs to the engine.
if [ -d docs/manual ]; then
    r="$(names_in_files -rn docs/manual)"
    [ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "Unreal name in the user documentation"; }
fi

# Names of files and folders: the whole repository, except the development
# documentation, where Unreal is studied and compared.
r="$(files_matching -vE '^\./docs/|^\./bench/.*\.md$|^\./bench/.*/resultats/' | names_in_paths)"
r2="$(files_matching -E '^\./docs/manual/' | names_in_paths)"
[ -n "$r$r2" ] && { printf '%s\n' "$r" "$r2" | grep -v '^$' | head -20; error "Unreal name in an engine file or folder name"; }

r="$(grep -niE "$names" tools/crates.tsv 2>/dev/null || true)"
[ -n "$r" ] && { printf '%s\n' "$r"; error "Unreal name in the crate list"; }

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
comment_line='^[0-9]+:[[:space:]]*//'

# Prints the offending lines of the files of $1 (one per line), as
# "<file>:<line number>:<text>", comment lines left out. One search for all the files.
escape_hatches_in() {
    local list="$1" matches line path rest
    [ -n "$list" ] || return 0
    matches="$(printf '%s\n' "$list" | tr '\n' '\0' | xargs -0 grep -HnE "$escape_hatches" 2>/dev/null)"
    [ -n "$matches" ] || return 0
    while IFS= read -r line; do
        # The file is the shortest prefix, up to a colon, that names a file of the list.
        path=""
        rest="$line"
        while :; do
            case "$rest" in *:*) ;; *) path=""; break ;; esac
            path="$path${rest%%:*}"
            rest="${rest#*:}"
            case "$nl$list$nl" in *"$nl$path$nl"*) break ;; esac
            path="$path:"
        done
        if [ -n "$path" ] && [[ $rest =~ $comment_line ]]; then
            continue
        fi
        printf '%s\n' "$line"
    done <<< "$matches"
}

if [ -d crates ]; then
    set --
    for d in crates/*/; do
        c="${d%/}"
        c="${c##*/}"
        case " $allowed " in *" $c "*) continue ;; esac
        set -- "$@" "$d"
    done
    hits=""
    [ "$#" -gt 0 ] && hits="$(escape_hatches_in "$(find "$@" -name '*.rs' 2>/dev/null)")"
    if [ -n "$hits" ]; then
        for d in "$@"; do
            c="${d%/}"
            c="${c##*/}"
            r=""
            while IFS= read -r line; do
                case "$line" in "$d"*) r="$r$line$nl" ;; esac
            done <<< "$hits"
            r="${r%"$nl"}"
            [ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "$c: unsafe or escape hatch outside an allowed boundary crate"; }
        done
    fi
fi
# Rust placed outside `crates/` (examples, benches, tools) never has a boundary.
r="$(escape_hatches_in "$(files_matching -E '\.rs$' | grep -vE '^\./crates/' || true)")"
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
    # In CI, a skipped check must not pass for a successful one.
    error "cargo-deny is missing while \$CI is set: $(tools/check.sh --cargo-deny-install)"
else
    printf 'not run: cargo-deny is missing (%s). The CI runs it.\n' \
        "$(tools/check.sh --cargo-deny-install)"
fi

# ---------------------------------------------------------------------------
printf '\n%d error(s), %d warning(s).\n' "$errors" "$warnings"
[ "$errors" -eq 0 ]
