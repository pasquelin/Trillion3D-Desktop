#!/usr/bin/env bash
# Remet en forme l'en-tête des études de Trillion3D (docs/references/) après leur
# rédaction par un agent : retire les chemins locaux, corrige les renvois vers la règle,
# et pose la note « notions, pas plafond » (DEC-057).
#
# Usage : tools/normaliser-etudes.sh [fichier...]   (sans argument : toutes les études)

set -euo pipefail

racine="$(cd "$(dirname "$0")/.." && pwd)"
cd "$racine"

note='> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'"'"'export web. Le moteur natif n'"'"'est pas tenu par elle : il vise plus haut, et on ne bride qu'"'"'à l'"'"'export. Les exigences `EX-#` sont des propositions de l'"'"'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).'

if [ "$#" -gt 0 ]; then fichiers=("$@"); else fichiers=(docs/references/trillion3d-*.md); fi

for f in "${fichiers[@]}"; do
    [ -f "$f" ] || { echo "absent : $f" >&2; exit 1; }
    # Chemins locaux et ancien nom de la règle.
    sed -i '' -E \
        -e 's#`/Users/[A-Za-z0-9._-]+/Applications/Trillion3D/?`#la racine de Trillion3D (chemin local dans `.ue-ref/chemins.md`)#g' \
        -e 's#/Users/[A-Za-z0-9._-]+/Applications/Trillion3D/##g' \
        -e "s#$racine/##g" \
        -e 's#11-heritage-trillion3d\.md#11-trillion3d.md#g' \
        "$f"
    # Dans l'en-tête, l'obligation de relecture s'appelle T3D-11.
    sed -i '' -E '1,14 s#T3D-14#T3D-11#g' "$f"
    # Note DEC-057, juste après le titre, une seule fois.
    if ! grep -q 'Notions, pas plafond (DEC-057)' "$f"; then
        awk -v note="$note" 'NR == 1 { print; print ""; print note; next } { print }' "$f" > "$f.tmp" && mv "$f.tmp" "$f"
    fi
    printf 'normalisée : %s\n' "$f"
done
