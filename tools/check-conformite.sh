#!/usr/bin/env bash
# Checks that the repository follows the project's rules.
#
#   1. Provenance: no C, C++ or Unreal-specific file in the repository, in any case.
#   2. Languages: no source file in a language of the list below; `.rs` and `.slang` in
#      lower case.
#   3. Documentation: no C++ excerpt and no Unreal path in docs/; no local path of the
#      machine; no code block in docs/specs/.
#   4. Structure: the required sections of the specs and of the designs.
#   5. Validation gate: no crate contains code (Rust or shader) while its design is not
#      "Statut : VALIDÉ". Only the crates of the fixed list `gate_exempt` are exempt
#      (work package P0, DEC-013). The work package and the design of a crate are those
#      of tools/crates.tsv: a missing list, a manifest that says otherwise, a crate
#      listed twice, or a crate moved to "P0" outside the fixed list are errors. A design
#      whose header reads AMENDÉ blocks the code of its crate until the maintainer has
#      validated it again (DEC-087).
#   6. Vocabulary: no Unreal name in the code of the repository, wherever it is (crates,
#      examples, benches, tools), nor in its file names, its manifests or its list of
#      crates (DEC-018, DEC-027).
#   7. Clean code: no `unsafe` outside the boundary crates that the agent leading the
#      work package lists in tools/frontieres-autorisees.txt, and no escape hatch from
#      the compiler (`#[allow]` in any of its forms among them), in all the Rust of the
#      repository; no lint level lowered by a Cargo configuration; every member of the
#      workspace takes the workspace's lints and sets none of its own (DEC-042, DEC-083,
#      DEC-086).
#   8. Licences: cargo deny. When it is missing, it is skipped locally and is an error in
#      CI (when $CI is set).
#
# What the gate (5) does not cover: code placed outside `crates/` (examples, benches,
# tools) needs no design; it remains subject to checks 1, 2, 6 and 7. A bench written
# before a design contains no engine logic: the review checks that.
#
# Rules: docs/regles/01-lire-specifier-concevoir.md, 04-stack-imposee.md,
# 07-conventions-rust.md.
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

# One error per line of $2, each after the prefix $1; an empty $2 reports nothing.
errors_from() {
    local prefix="$1" line
    [ -n "$2" ] || return 0
    while IFS= read -r line; do
        error "$prefix$line"
    done <<< "$2"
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

# A pattern this script builds is checked before it is used: grep answers 2 to a pattern
# it cannot read, and a search that cannot run would pass for a search that finds
# nothing.
valid_pattern() {
    grep -E -- "$1" < /dev/null > /dev/null 2>&1
    [ "$?" -lt 2 ] && return 0
    error "a pattern of this script is not a valid extended regular expression: $1"
    return 1
}

# The extensions of the source files in a language that check 2 refuses, in any case (C
# and C++ are refused by check 1): Objective-C, Swift, Metal, WGSL, HLSL, GLSL, the
# stages of a shader written in GLSL, ray tracing stages included, and effect files. The
# mesh and task stages (`mesh`, `task`) are not covered: these extensions also name data
# files.
other_language_extensions='m|mm|swift|metal|wgsl|hlsl|hlsli|fx|glsl|vert|frag|comp|geom|tesc|tese|rgen|rint|rahit|rchit|rmiss|rcall'

# All the code of the repository, wherever it is: crates, examples, benches, tools. The
# results of the benches are data, not code. The source files of the languages that
# check 2 refuses count as code too.
code_files() {
    files_matching -E "\\.(rs|slang|toml|$other_language_extensions)\$" | grep -vE '^\./bench/.*/resultats/' || true
}

# ---------------------------------------------------------------------------
title "1. Provenance: forbidden files"

before=$errors
errors_from "C, C++ or Unreal file in the repository: " \
    "$(files_matching -iE '\.(c|cc|cpp|cxx|h|hh|hpp|hxx|inl|usf|ush|uplugin|uproject|uasset|umap)$|\.(Build|Target)\.cs$')"
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "2. Languages: Rust, and Slang for shaders"

# Everything is written in Rust; shaders in Slang or in Rust, and Slang is the only
# language allowed besides Rust (docs/regles/04-stack-imposee.md, "Langage"). C and C++
# are refused by check 1 already.
before=$errors
other_language_files="\\.($other_language_extensions)\$"
valid_pattern "$other_language_files" \
    && errors_from "source file in a language other than Rust or Slang (docs/regles/04-stack-imposee.md, \"Langage\"): " \
        "$(files_matching -iE "$other_language_files")"
# A Rust or Slang file is named in lower case: the other checks look for `.rs` and
# `.slang` only, and a disk that ignores case would compile `b.RS` all the same.
errors_from "extension of a Rust or Slang file not in lower case: " \
    "$(files_matching -iE '\.(rs|slang)$' | grep -vE '\.(rs|slang)$' || true)"
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "3. Documentation: no C++, no Unreal path"

before=$errors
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
    # A match reads "<file>:<line>:<one character or none><identifier>": only an
    # identifier that is exactly UObject or UObjects is let through.
    if [ -d docs/specs ] || [ -d docs/design ]; then
        r="$(grep -rnoE '(^|[^A-Za-z0-9_])[FUAETSI][A-Z][a-z]{2,}[A-Za-z0-9]*' docs/specs docs/design 2>/dev/null \
            | grep -vE ':[0-9]+:[^A-Za-z0-9_]?(UObject|UObjects)$' || true)"
        if [ -n "$r" ]; then
            printf '%s\n' "$r" | head -40
            warning "identifiers that look like Unreal's in the specs or designs: check by hand ($(printf '%s\n' "$r" | wc -l | tr -d ' ') occurrence(s))"
        fi
    fi
fi
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "4. Spec and design structure"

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
    errors_from "" "$(missing_structure no "## 4. Flux de bout en bout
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
    errors_from "" "$(missing_structure rows "## 7. Défauts évités
## 8. Techniques appliquées
### État de l'art
## 9. Surface de commande
### Dans l'éditeur
## 11. Alternatives rejetées
## 16. Validation" "$@")"
fi
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "5. Validation gate: no code without a validated design"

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
else
    # Without the list, no crate can be checked against it: one error, not one per crate.
    error "tools/crates.tsv: missing: the gate cannot tell the work package and the design of any crate"
fi

# The manifest key `chantier` is French for the work package. A value is what lies
# between the first and the last double quote of the line, followed by what comes after
# the last one.
work_package_line='^chantier *= *"(.*)"'
design_line='^design *= *"(.*)"'

if [ -d crates ] && [ -f tools/crates.tsv ]; then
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
title "6. Vocabulary: no Unreal name in the engine"

# Unreal is a subject of study and a point of comparison (DEC-018). It may be cited in
# docs/ and in the bench sheets and results, never in the engine: not in the code, not
# in a file name, not in a manifest, not in the list of crates, not in the user
# documentation (docs/manual/).
before=$errors
names='unreal([^i]|$)|(^|[^a-z0-9])ue[45]([^a-z0-9]|$)|uobject|uclass|ustruct|uproperty|ufunction|blueprint|kismet|nanite|niagara|megalights|taskgraph|iostore|uasset|epicgames'
# "lumen" is also a unit of light: in a text, it is refused only as the name of a system.
# "RHI" is Unreal's word for the GPU layer: it names nothing here (DEC-027).
case_sensitive_names='Lumen[A-Z]|lumen_(scene|gi|card|probe|trace|reflection)|Rhi([^a-z]|$)|(^|[^A-Za-z])RHI([^A-Za-z]|$)|(^|[^A-Za-z])rhi([^a-z]|$)'
# In a file or folder name, "lumen" is refused in any case, except as the unit, plural:
# an `s` that ends a word (`lumens.rs`, `lumens_per_watt.rs`) passes; `lumen.rs`,
# `lumen/`, `t3dd_lumen`, `LUMEN`, `lumenscene.rs` do not. The price of the plural:
# `lumens_gi` passes too.
path_names="$names|lumen([^s]|s[a-z0-9]|\$)"
valid_pattern "$names"
valid_pattern "$case_sensitive_names"
valid_pattern "$path_names"

# Checks a filter, `$1`, a function that prints the lines of its argument it keeps: it
# must keep every line of `$2`, and none of `$3`. `$4` says what the filter is. A filter
# edited into blindness, or into a pattern grep cannot read, fails here on every run.
filter_selftest() {
    local kept missed
    kept="$("$1" "$2")"
    missed="$(printf '%s\n' "$2" | grep -vxF -e "$kept")"
    [ -n "$missed" ] && { printf '%s\n' "$missed"; error "the $4 of this script no longer finds the lines above"; }
    kept="$("$1" "$3")"
    [ -n "$kept" ] && { printf '%s\n' "$kept"; error "the $4 of this script now finds the lines above, which it must let through"; }
    return 0
}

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

# Prints the paths of $1 (one per line) whose name holds a forbidden name, in the order
# of the list: the names of a path in any case, and the case-sensitive ones.
names_in_paths() {
    [ -n "$1" ] || return 0
    { printf '%s\n' "$1" | grep -niE "$path_names"; printf '%s\n' "$1" | grep -nE "$case_sensitive_names"; } \
        | sort -t: -k1,1n -u | cut -d: -f2-
}

filter_selftest names_in_paths './crates/t3dd_lumen/src/lib.rs
./crates/t3dd_ecs/src/lumen/mod.rs
./crates/t3dd_ecs/src/lumen.rs
./crates/t3dd_ecs/src/lumen_scene.rs
./crates/t3dd_ecs/src/lumenscene.rs
./crates/t3dd_lumensurface/Cargo.toml
./tools/LUMEN-notes.txt
./tools/RhiDevice.txt
./tools/nanite.txt
./tools/unreal' './crates/t3dd_ecs/src/lumens.rs
./crates/t3dd_ecs/src/lumens_per_watt.rs
./crates/t3dd_ecs/src/illuminance.rs
./crates/t3dd_ecs/src/unrealistic.rs
./tools/rhino.txt' "file-name check"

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
r="$(names_in_paths "$(files_matching -vE '^\./docs/|^\./bench/.*\.md$|^\./bench/.*/resultats/')")"
r2="$(names_in_paths "$(files_matching -E '^\./docs/manual/')")"
[ -n "$r$r2" ] && { printf '%s\n' "$r" "$r2" | grep -v '^$' | head -20; error "Unreal name in an engine file or folder name"; }

r="$(names_in_files -n tools/crates.tsv)"
[ -n "$r" ] && { printf '%s\n' "$r"; error "Unreal name in the crate list"; }

[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "7. Clean code: no unsafe, nothing that gets around the compiler"

# DEC-042, DEC-083, DEC-086. `unsafe` is allowed only in the boundary crates listed in
# tools/frontieres-autorisees.txt by the agent leading the work package, once the case
# for it is made. Everywhere else: neither unsafe nor an escape hatch.
before=$errors
allow_list=tools/frontieres-autorisees.txt
allowed=""
[ -f "$allow_list" ] && allowed="$(grep -vE '^[[:space:]]*(#|$)' "$allow_list" | awk '{print $1}' | tr '\n' ' ')"

for c in $allowed; do
    [ -d "crates/$c" ] || error "$allow_list: unknown crate \"$c\""
done

# The last branch finds the lint attribute `allow` (docs/regles/07-conventions-rust.md:
# no `#[allow]`; `#[expect(..., reason = "...")]` stays allowed, and is not looked for).
# It finds `allow(` or its raw form `r#allow(` at the start of a line or after `[` or
# `,`, blanks between: `#[allow(`, `#![allow (`, `#[ allow(`, `#[r#allow(`,
# `#[cfg_attr(test, allow(` and a `cfg_attr` cut over several lines, `allow(` alone at
# the start of its line. It lets through
# `x.allow(`, `path::allow(`, `fn allow(`, `disallow(`. It does not find an `allow` put
# after a block comment in an attribute, or an `allow` cut from its `(` by a line break
# (rustfmt joins them). It finds wrongly a function named `allow` called at the start of
# a line or after a comma (`f(a, allow(b))`), or the same text inside a string: the gate
# then fails on the safe side.
escape_hatches='(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)|transmute|static[[:space:]]+mut[[:space:]]|_unchecked[[:space:]]*\(|UnsafeCell|mem::forget|ManuallyDrop|\*(const|mut)[[:space:]]|(^|[[,])[[:space:]]*(r#)?allow[[:space:]]*\('
valid_pattern "$escape_hatches"

# The lines of $1 that hold an escape hatch.
escape_hatch_lines() {
    printf '%s\n' "$1" | grep -E "$escape_hatches"
}

filter_selftest escape_hatch_lines '#[allow(dead_code)]
#![allow(unused)]
#[ allow(dead_code)]
#[allow (dead_code)]
#[r#allow(dead_code)]
#[cfg_attr(all(), allow(dead_code, reason = "probe"))]
#[cfg_attr(test, r#allow(unused))]
#![cfg_attr(test, allow(unused))]
    allow(dead_code, reason = "probe"),
fn f() { unsafe { g() } }
let x: u32 = std::mem::transmute(y);
static mut COUNT: u32 = 0;
let p: *const u8 = q;' '#[expect(dead_code, reason = "probe")]
#[cfg_attr(test, expect(unused, reason = "probe"))]
registry.disallow(x);
policy.allow(x);
rules::allow(x);
fn allow(x: u8) {}
let allowance = 1;
fn not_unsafe_at_all() {}' "escape-hatch pattern"

# Prints the lines of the files of $3 (one per line) that match the pattern $1, as
# "<file>:<line number>:<text>", leaving out the comment lines: those whose text starts
# with $2 after blanks. One search for all the files, then one awk that reads the list,
# an empty line, and the lines found: the file of a line is the shortest prefix, up to a
# colon, that names a file of the list. Its cost follows the lines found. Its exit status
# is the awk's: a failure of grep is not seen.
lines_matching() {
    local pattern="$1" comment="$2" list="$3"
    [ -n "$list" ] || return 0
    { printf '%s\n\n' "$list"; printf '%s\n' "$list" | tr '\n' '\0' | xargs -0 grep -HnE "$pattern" 2>/dev/null; } \
        | COMMENT_MARK="$comment" LC_ALL=C awk '
            BEGIN { listing = 1; comment_line = "^[0-9]+:[ \t\r\f\v]*" ENVIRON["COMMENT_MARK"] }
            listing { if ($0 == "") listing = 0; else listed[$0] = 1; next }
            {
                rest = $0; path = ""; found = 0
                while ((i = index(rest, ":")) > 0) {
                    path = path substr(rest, 1, i - 1)
                    rest = substr(rest, i + 1)
                    if (path in listed) { found = 1; break }
                    path = path ":"
                }
                if (found && rest ~ comment_line) next
                print
            }'
    return "${PIPESTATUS[1]}"
}

# lines_matching is tried first on a file of two lines, one of code and one of comment:
# it must succeed and give back the line of code alone.
temporary_folder="${TMPDIR:-/tmp}"
if probe_file="$(mktemp "${temporary_folder%/}/t3dd-conformity.XXXXXX")"; then
    printf 'fn f() { unsafe { g() } }\n    // unsafe in a comment\n' > "$probe_file"
    if ! r="$(lines_matching "$escape_hatches" // "$probe_file")" \
        || [ "$r" != "$probe_file:1:fn f() { unsafe { g() } }" ]; then
        printf '%s\n' "$r"
        error "the search for escape hatches of this script (lines_matching) no longer works"
    fi
    rm -f "$probe_file"
else
    error "no temporary file to try the search for escape hatches of this script"
fi

if [ -d crates ]; then
    set --
    for d in crates/*/; do
        c="${d%/}"
        c="${c##*/}"
        case " $allowed " in *" $c "*) continue ;; esac
        set -- "$@" "$d"
    done
    hits=""
    if [ "$#" -gt 0 ] && ! hits="$(lines_matching "$escape_hatches" // "$(find "$@" -name '*.rs' 2>/dev/null)")"; then
        error "the search for escape hatches in crates/ could not run"
    fi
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
r="$(lines_matching "$escape_hatches" // "$(files_matching -E '\.rs$' | grep -vE '^\./crates/' || true)")" \
    || error "the search for escape hatches in Rust outside crates/ could not run"
[ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "unsafe or escape hatch in Rust outside crates/"; }

# A Cargo configuration, wherever Cargo would read it, lowers no lint level: no `-A`,
# `--allow` or `--cap-lints` among the flags it gives the compiler (`rustflags`, or an
# environment variable it sets). Comment lines are left out.
lowered_lints='(^|[^A-Za-z0-9_-])(-A|--allow|--cap-lints)'
valid_pattern "$lowered_lints"
r="$(lines_matching "$lowered_lints" '#' "$(files_matching -E '(^|/)\.cargo/config(\.toml)?$')")" \
    || error "the search for lowered lint levels in the Cargo configurations could not run"
[ -n "$r" ] && { printf '%s\n' "$r" | head -20; error "lint level lowered in a Cargo configuration (-A, --allow or --cap-lints)"; }

# Lints of the manifests. A member of the workspace takes the workspace's lints and sets
# none of its own: its `[lints]` table, written as a table, holds `workspace = true` and
# nothing else, and it has no `[lints.*]` table nor a `lints` key elsewhere. The boundary
# crates are left to their review (DEC-086): their `unsafe` needs a level of their own.
# A project with a `[workspace]` of its own (a bench outside the workspace) has lints of
# its own, on purpose: it declares them, and `unsafe_code` is "forbid" or "deny" for its
# code, in `[lints.rust]`, or in `[workspace.lints.rust]` with `[lints] workspace = true`;
# a virtual manifest (no `[package]`, so no code of its own) needs only
# `[workspace.lints.rust]`, and each of its members is checked on its own. The root
# manifest, which sets the workspace's lints, and the results of the benches are not
# read. A header in double brackets (`[[bench]]`) opens a table like any other.
# A header's name may hold quoted parts, read whole (`[target.'cfg(unix)'.dependencies]`).
# A name that counts written in quotes is refused, where it starts or right after
# `workspace.` or `lints.`, in a header or in a key at the root: in TOML, `["lints.rust"]`
# is one key whose name holds a dot, not the table `[lints.rust]`, and `['package']` or
# `["p\u0061ckage"]` is `[package]`; this reading does not decode them. A bare name
# holds only `A-Za-z0-9_-`.
# Limits of this line-by-line reading, left to a true TOML reader (tooling lot LT): a
# workspace declared only by a `[workspace.lints]` header or a root key `workspace…` is
# not taken for a workspace of the project's own; a header or key written inside a
# multi-line string is read as TOML; a byte order mark before `[package]` hides the
# package.
blank_or_comment='^[[:space:]]*(#.*)?$'
# A quoted part of a name, in double quotes (with escapes) or single quotes; and the
# bare `workspace.` or `lints.` before the name that counts.
quoted_part='"([^"\\]|\\.)*"|'\''[^'\'']*'\'''
counting_prefix='((workspace|lints)[[:space:]]*\.[[:space:]]*)*'
table_header='^[[:space:]]*\[\[?(([^]"'\'',]|'"$quoted_part"')*)\]\]?[[:space:]]*(#.*)?$'
quoted_header='^[[:space:]]*\[\[?[[:space:]]*'"$counting_prefix"'["'\'']'
quoted_root_key='^[[:space:]]*'"$counting_prefix"'('"$quoted_part"')[[:space:]]*[.=]'
workspace_true='^[[:space:]]*workspace[[:space:]]*=[[:space:]]*true[[:space:]]*(#.*)?$'
lints_key='^[[:space:]]*lints[[:space:]]*[.=]'
package_key='^[[:space:]]*(package|project)[[:space:]]*[.=]'
unsafe_code_kept='^[[:space:]]*(rust\.)?unsafe_code[[:space:]]*=[[:space:]]*("(forbid|deny)"|\{.*level[[:space:]]*=[[:space:]]*"(forbid|deny)")'

# Reports what is wrong with the lints of the manifest $1, if anything.
manifest_lints_fault() {
    local line table="" own_workspace="" package="" lints_table="" inherits="" own_keys="" kept="" kept_by_workspace=""
    while IFS= read -r line || [ -n "$line" ]; do
        if [[ $line =~ $table_header ]]; then
            # The name without blanks: `[ package ]` is `[package]`.
            table="${BASH_REMATCH[1]//[[:space:]]/}"
            # Tried on a header only. An element of an array that holds a comma outside
            # quotes is not taken for a header (a name never does); an element alone, such
            # as `[1]`, still is, until a true TOML reader replaces this one, so a quoted
            # element alone on its line of a multi-line array (`["a"]`) is refused.
            if [[ $line =~ $quoted_header ]]; then
                error "$1: a table name in quotes: write the table or key name without quotes"
                return 0
            fi
            case "$table" in
                workspace) own_workspace=yes ;;
                # `project` is the former name of `package`.
                package|package.*|project|project.*) package=yes ;;
                lints|workspace.lints) lints_table=yes ;;
                lints.*|workspace.lints.*) lints_table=yes; own_keys=yes ;;
            esac
            continue
        fi
        [[ $line =~ $blank_or_comment ]] && continue
        if [ "$table" = lints ]; then
            if [[ $line =~ $workspace_true ]]; then inherits=yes; else own_keys=yes; fi
        elif [ -z "$table" ]; then
            if [[ $line =~ $quoted_root_key ]]; then
                error "$1: a key at the root in quotes: write the table or key name without quotes"
                return 0
            fi
            [[ $line =~ $lints_key ]] && own_keys=yes
            # A package written as a key at the root: `package = { ... }`, `package.name = ...`.
            [[ $line =~ $package_key ]] && package=yes
        fi
        if [[ $line =~ $unsafe_code_kept ]]; then
            case "$table:${BASH_REMATCH[1]}" in
                lints.rust:|lints:rust.) kept=yes ;;
                workspace.lints.rust:|workspace.lints:rust.) kept_by_workspace=yes ;;
            esac
        fi
    done < "$1"
    # The workspace's lints apply to the project's own code only through the inheritance;
    # a virtual manifest has no code of its own.
    [ -n "$kept_by_workspace" ] && { [ -n "$inherits" ] || [ -z "$package" ]; } && kept=yes
    if [ -n "$own_workspace" ]; then
        [ -n "$lints_table" ] && [ -n "$kept" ] && return 0
        error "$1: a project outside the workspace declares its lints, with unsafe_code at \"forbid\" or \"deny\""
    elif [ -z "$lints_table" ]; then
        error "$1: no [lints] table: the crate does not take the workspace's lints (workspace = true)"
    elif [ -z "$inherits" ] || [ -n "$own_keys" ]; then
        error "$1: the crate sets lints of its own: its [lints] table holds workspace = true and nothing else"
    fi
}

# manifest_lints_fault is tried first on six manifests, each read in a subshell so that
# its verdict, what it prints, does not count. Refused: a package with the workspace's
# lints it does not inherit; a quoted table name, a quoted name after `workspace.`, and a
# quoted key at the root, each of which only its own pattern refuses. Accepted: a virtual
# manifest with the workspace's lints; a member with target tables, whose names need
# quotes, one of them holding a `]` that must not end the header (else its line would
# fall into the `[lints]` before it), another a comma.
if probe_folder="$(mktemp -d "${temporary_folder%/}/t3dd-conformity.XXXXXX")"; then
    printf '%s\n' 'package.name = "probe"' '[workspace]' '[workspace.lints.rust]' 'unsafe_code = "forbid"' \
        > "$probe_folder/not-inherited.toml"
    printf '%s\n' '[package]' 'name = "probe"' '["workspace"]' '[lints]' 'workspace = true' \
        > "$probe_folder/quoted-table.toml"
    printf '%s\n' '[package]' 'name = "probe"' '[lints]' 'workspace = true' "[workspace.'lints'.rust]" \
        'unsafe_code = "allow"' > "$probe_folder/quoted-after-prefix.toml"
    printf '%s\n' '"package".name = "probe"' '[workspace]' '[workspace.lints.rust]' 'unsafe_code = "forbid"' \
        > "$probe_folder/quoted-key.toml"
    printf '%s\n' '[workspace]' '[workspace.lints.rust]' 'unsafe_code = "forbid"' \
        > "$probe_folder/virtual.toml"
    printf '%s\n' '[package]' 'name = "probe"' '[lints]' 'workspace = true' \
        "[target.'cfg(feature = \"]\")'.dependencies]" "[target.'cfg(any(unix, windows))'.dependencies]" \
        > "$probe_folder/target-table.toml"
    for probe in not-inherited:refused quoted-table:refused quoted-after-prefix:refused quoted-key:refused \
        virtual:accepted target-table:accepted; do
        probe_file="$probe_folder/${probe%%:*}.toml"
        expected="${probe#*:}"
        r="$(manifest_lints_fault "$probe_file")"
        if [ -n "$r" ]; then verdict=refused; else verdict=accepted; fi
        if [ "$verdict" != "$expected" ]; then
            sed 's/^/    /' "$probe_file"
            [ -n "$r" ] && printf '%s\n' "$r"
            error "the reading of the manifests' lints of this script (manifest_lints_fault) no longer works: the manifest above is $verdict, it should be $expected"
        fi
    done
    rm -rf "$probe_folder"
else
    error "no temporary folder to try the reading of the manifests' lints of this script"
fi

while IFS= read -r manifest; do
    [ -n "$manifest" ] || continue
    case "$manifest" in
        ./crates/*/Cargo.toml)
            c="${manifest#./crates/}"
            c="${c%%/*}"
            case " $allowed " in *" $c "*) continue ;; esac ;;
    esac
    manifest_lints_fault "$manifest"
done <<< "$(files_matching -E '(^|/)Cargo\.toml$' | grep -vE '^\./Cargo\.toml$|^\./bench/.*/resultats/' || true)"
[ "$errors" -eq "$before" ] && printf 'ok\n'

# ---------------------------------------------------------------------------
title "8. Licences"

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
