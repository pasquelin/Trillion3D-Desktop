#!/usr/bin/env bash
# Régénère docs/specs/README.md (index des specs) et docs/specs/core.md (chapeau de P1)
# à partir des specs elles-mêmes : nombre de défauts, gravité, références D1–D16.
#
# À relancer après toute modification d'une spec.
# Le texte de ces deux fichiers vit ici : modifier ce script, pas les fichiers produits.
#
# Usage : tools/gen-index-specs.sh

set -euo pipefail

racine="$(cd "$(dirname "$0")/.." && pwd)"
cd "$racine"

# Ordre de présentation : par chantier.
ordre=(
    modules-et-build
    core-memoire-conteneurs core-taches-threads core-boucle-de-frame core-modele-objet
    pilotage-et-automatisation
    rhi render-graph shaders-et-pipelines presentation-et-latence
    renderer-scene-et-culling renderer-shading-et-eclairage upscaling-temporel
    interface-en-jeu editeur
    assets-registre-et-cook assets-chargement-et-streaming
    physique
    monde
    animation audio
    script-et-code-de-jeu
    reseau
    geometrie-virtualisee ombres-virtuelles illumination-globale texturing-virtuel
)
p1=(core-memoire-conteneurs core-taches-threads core-boucle-de-frame core-modele-objet
    pilotage-et-automatisation)

# Une ligne de défaut commence par « | `XXX-F1` » ou « | XXX-F1 ».
# Le même motif est écrit en dur dans les programmes awk plus bas : le passer par
# variable ferait interpréter ses barres obliques inverses.
motif='^\| *`?[A-Z][A-Z][A-Z]-F[0-9]+'

for b in "${ordre[@]}"; do
    [ -f "docs/specs/$b.md" ] || { echo "spec absente : docs/specs/$b.md" >&2; exit 1; }
done

chantier_de() {
    grep -m1 -E '^\| \*\*Chantier\*\*' "$1" \
        | awk -F'|' '{gsub(/^ +| +$/,"",$3); sub(/ \(transverse\)/,"",$3); print $3}'
}
prefixe_de() { grep -m1 -oE "$motif" "$1" | grep -oE '[A-Z]{3}' | head -1; }
compter()    { grep -cE "$motif" "$1" || true; }
graves_de() {
    awk -F'|' '/^\| *`?[A-Z][A-Z][A-Z]-F[0-9]+/ { if (tolower($(NF-1)) ~ /haute/) n++ } END { print n+0 }' "$1"
}
uniques() { { grep -oE "$1" "$2" || true; } | sort -u | wc -l | tr -d ' '; }

# ---------------------------------------------------------------------------
# docs/specs/README.md
# ---------------------------------------------------------------------------
{
cat <<'EOF'
# Specs — ce que fait Unreal

<!-- Fichier produit par tools/gen-index-specs.sh : modifier le script, pas ce fichier. -->

> Une spec décrit, en mots propres, ce que fait un système d'Unreal Engine 5.8, ce qu'il
> coûte et ce qu'il fait mal. Elle ne contient ni code, ni nom de fichier, ni nom de
> symbole Unreal. Elle ne conçoit rien : la conception est dans `docs/design/`.
> Règles : `docs/regles/01-lire-specifier-concevoir.md`. Gabarit : `docs/gabarits/spec.md`.

## D'où viennent ces specs

Elles ont été rédigées le 2026-11-16, pendant la préparation du dépôt (DEC-003), par des
agents lecteurs sur le modèle Sonnet (DEC-006), un agent par spec, à partir du source
d'Unreal 5.8. Les huit specs de P1 et P2 ont reçu une seconde passe de lecture pour lever
les lacunes de la première. Les specs de l'animation, de l'audio et de l'interface ont été
ajoutées après la décision DEC-022.

Une relecture du 2026-11-16 a contrôlé un peu plus de deux cents de leurs affirmations
dans le source : six étaient fausses, une quinzaine imprécises. Elles sont corrigées,
avec les défauts et les exigences qui s'appuyaient dessus, et les termes internes
d'Unreal qui s'y étaient glissés ont été remplacés par des descriptions neutres. C'est un
contrôle par échantillon : cinq à huit affirmations par spec, les défauts graves et les
chiffres d'abord.

Une relecture indépendante, le même jour, en a contrôlé 96 autres : une fausse, neuf
imprécises, et des manques que la section 15 de chaque spec annonce depuis. Une relecture
de conformité des corrections a ensuite fait reformuler les passages qui suivaient le
source de trop près, et dire pour chaque valeur par défaut si elle vient du code ou de la
configuration livrée.

Toutes restent au statut **BROUILLON** : elles ont passé le contrôle automatique
(`tools/check-conformite.sh`) et cette relecture par agents, mais aucune relecture
humaine. Chaque chantier commence par relire les siennes.

Les specs `interface-en-jeu` et `editeur` servent le chantier P3b (DEC-063) ; `editeur`
sert aussi P8. Le chantier P3c n'a pas encore de spec : `ombres-ciel-et-image` est à
écrire à son début (DEC-065).

## Index

| Spec | Chantier | Préfixe | Défauts | dont graves | Exigences | Questions | `[à vérifier]` | Mots |
|------|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
EOF
total_d=0; total_g=0; total_m=0
for b in "${ordre[@]}"; do
    f="docs/specs/$b.md"
    d=$(compter "$f"); g=$(graves_de "$f")
    ex=$(uniques 'EX-[0-9]+' "$f"); q=$(uniques 'Q-[0-9]+' "$f")
    av=$({ grep -o 'à vérifier' "$f" || true; } | wc -l | tr -d ' ')
    m=$(wc -w < "$f" | tr -d ' ')
    total_d=$((total_d + d)); total_g=$((total_g + g)); total_m=$((total_m + m))
    printf '| [`%s`](%s.md) | %s | `%s-F#` | %s | %s | %s | %s | %s | %s |\n' \
        "$b" "$b" "$(chantier_de "$f")" "$(prefixe_de "$f")" "$d" "$g" "$ex" "$q" "$av" "$m"
done
printf '| **Total : %s specs** | | | **%s** | **%s** | | | | **%s** |\n' \
    "${#ordre[@]}" "$total_d" "$total_g" "$total_m"

cat <<'EOF'

`core.md` est le chapeau des specs de P1 : le brief impose ce nom. Il renvoie aux cinq
specs du chantier et en rassemble les défauts graves.

## Défauts constatés, par référence D1–D16

Nombre de défauts de spec qui citent chaque défaut du brief, et nombre de specs
concernées. Un défaut de spec peut citer plusieurs références.

| Référence | Défauts de spec | Specs concernées |
|:---:|:---:|:---:|
EOF
for n in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do
    c=0; s=0
    for b in "${ordre[@]}"; do
        k=$(awk -F'|' -v n="$n" \
            '/^\| *`?[A-Z][A-Z][A-Z]-F[0-9]+/ { if ($(NF-2) ~ ("D" n "([^0-9]|$)")) c++ } END { print c+0 }' "docs/specs/$b.md")
        c=$((c + k)); [ "$k" -gt 0 ] && s=$((s + 1))
    done
    printf '| D%s | %s | %s |\n' "$n" "$c" "$s"
done
hors=0
for b in "${ordre[@]}"; do
    k=$(awk -F'|' \
        '/^\| *`?[A-Z][A-Z][A-Z]-F[0-9]+/ { if (tolower($(NF-2)) ~ /hors liste/) c++ } END { print c+0 }' "docs/specs/$b.md")
    hors=$((hors + k))
done
printf '| hors liste | %s | |\n' "$hors"

cat <<'EOF'

Les défauts « hors liste » sont des constats de lecture qui ne relèvent d'aucun des seize
points du brief. Ils sont légitimes : le design de leur système doit y répondre aussi.

## Comment lire une spec

| Si tu cherches… | Section |
|-----------------|:---:|
| le contrat que le moteur Rust devra offrir | 5 et 14 |
| un cas concret suivi de bout en bout | 4 |
| ce qui coûte, et pourquoi | 6, 7, 10 |
| ce qu'il ne faut pas reproduire | 11 et 12 |
| ce qu'Unreal fait bien | 13 |
| ce qui reste incertain | 15 |
| les actions à exposer comme commandes | 16 |

## Ce que valent ces specs

- **Ce sont des constats de lecture, pas des mesures.** Aucun chiffre de performance n'y
  est mesuré. Les valeurs citées sont des valeurs par défaut ou des seuils lus dans le
  source.
- **Elles sont incomplètes là où elles le disent.** La section 15 de chaque spec liste ce
  qui n'a pas été lu. Un `[à vérifier]` signale une affirmation non confirmée. Chaque
  passe a corrigé des affirmations de la précédente : il en reste probablement, et une
  affirmation non contrôlée n'est pas une affirmation confirmée.
- **Les specs de l'interface et de l'éditeur sont les plus incomplètes.** Leur section 15
  liste ce qui reste à lire avant les designs de P3b : saisie de texte, menus,
  glisser-déposer, arbres, panneaux ancrables, arbre de scène, gizmos, vues multiples.
- **Une décision de design ne repose jamais sur un `[à vérifier]`.** L'architecte fait
  lever le doute d'abord (`docs/plan/carte-lecture-ue.md`, « Compléter une lecture »).
- **Les specs des chantiers lointains vieilliront** si Unreal ou le brief changent d'ici
  là : elles se relisent au début de leur chantier.
- **La plateforme lue en priorité est le Mac**, où le backend d'Unreal est moins complet
  qu'ailleurs. Plusieurs constats (file GPU unique, absence d'allocateur transitoire,
  plafond de workers) sont propres à cette plateforme.

## Trace de lecture

Chaque spec a une trace locale dans `.ue-ref/lecture/<systeme>.md` : fichiers lus,
symboles, ce qui reste à lire. Ce dossier n'est pas versionné et ne doit jamais l'être.
Il sert à reprendre une lecture sans tout relire.
EOF
} > docs/specs/README.md

# ---------------------------------------------------------------------------
# docs/specs/core.md
# ---------------------------------------------------------------------------
{
cat <<'EOF'
# Spec — Cœur (chapeau de P1)

<!-- Fichier produit par tools/gen-index-specs.sh : modifier le script, pas ce fichier. -->

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Rôle de ce fichier** | Point d'entrée des specs de P1. Le brief demande `docs/specs/core.md` ; le périmètre étant trop large pour une seule lecture, il est réparti en cinq specs. |
| **Design associé** | `docs/design/core.md` et ses six compagnons (`docs/plan/P1-coeur.md`) |

## Les cinq specs de P1

| Spec | Ce qu'elle couvre | Design qui s'en nourrit |
|------|-------------------|--------------------------|
| [`core-memoire-conteneurs`](core-memoire-conteneurs.md) | allocateurs, mémoire plateforme, suivi mémoire, conteneurs | `core.md` |
| [`core-taches-threads`](core-taches-threads.md) | TaskGraph, système de tâches, threads nommés, affinité, synchronisation | `ordonnanceur.md` |
| [`core-boucle-de-frame`](core-boucle-de-frame.md) | phases d'une frame, tick, pas de temps, couplage jeu ↔ rendu, cadence | `frame.md` |
| [`core-modele-objet`](core-modele-objet.md) | objets, ramasse-miettes, réflexion, acteurs et composants, Mass | `ecs.md`, `scene.md` |
| [`pilotage-et-automatisation`](pilotage-et-automatisation.md) | console, ligne de commande, scripts, API distantes, MCP dans Unreal | `commandes.md`, `reglages.md` |

Ce fichier ne remplace aucune d'elles : il les rassemble. Tout constat se lit dans la
spec d'origine, avec son mécanisme et sa conséquence.

## Ce que le cœur d'Unreal rend comme services

Le moteur Rust doit offrir ces services, sous une autre forme :

- **Mémoire** : allouer vite depuis n'importe quel thread, offrir une mémoire temporaire
  bornée à la frame, savoir ce qui consomme quoi.
- **Tâches** : exécuter du travail en parallèle avec des dépendances, placer certains
  travaux sur des threads précis, attendre un résultat sans bloquer un cœur.
- **Frame** : enchaîner entrées, simulation, préparation du rendu et présentation ;
  fournir un temps cohérent ; tenir une cadence.
- **Objets de jeu** : identifier, créer, détruire, référencer, composer et décrire les
  objets du jeu ; les exposer aux outils, à la sauvegarde, au réseau.
- **Pilotage** : déclencher une action et lire un état sans passer par l'interface.

## Défauts graves relevés par les specs de P1

Rassemblés mécaniquement depuis les tables « Défauts identifiés » des cinq specs
(gravité haute). Le design correspondant répond à chacun.

| Id | Défaut | Réf. | Spec |
|----|--------|:---:|------|
EOF
for b in "${p1[@]}"; do
    awk -F'|' -v b="$b" '
        /^\| *`?[A-Z][A-Z][A-Z]-F[0-9]+/ && tolower($(NF-1)) ~ /haute/ {
            id = $2; d = $3; r = $(NF-2)
            gsub(/^ +| +$/, "", id); gsub(/^ +| +$/, "", d); gsub(/^ +| +$/, "", r)
            gsub(/`/, "", id)
            printf "| `%s` | %s | %s | `%s` |\n", id, d, r, b
        }' "docs/specs/$b.md"
done

cat <<'EOF'

Les défauts de gravité moyenne et basse restent dans chaque spec.

## Ce qu'Unreal fait bien dans ce périmètre

La section 13 de chaque spec le détaille. C'est la barre à dépasser, pas un modèle à
reproduire :

- les références faibles par index et numéro de série, qui sont déjà des identifiants
  générationnels ;
- les mises à jour de fin de frame, qui ne traitent que ce qui a été modifié ;
- des files locales avec vol de travail dans le système de tâches récent ;
- un allocateur linéaire de frame déjà en usage côté rendu ;
- un limiteur de cadence placé avant le pompage des entrées ;
- un registre d'outils à schémas générés depuis la réflexion, dans les greffons récents
  de pilotage.

## Ce que P1 doit trancher

Chaque spec pose ses questions en section 14. Les plus structurantes :

- le rôle des cœurs d'efficacité, et le placement des threads sur une plateforme sans
  épinglage strict ;
- la limite entre mémoire de frame, mémoire de pool et mémoire durable ;
- le seuil chiffré d'une « scène immobile » côté CPU ;
- l'avance tolérée entre simulation, préparation du rendu et GPU ;
- la forme de la déclaration d'une commande, et le lien entre commandes, command buffers
  de l'ECS et transactions ;
- ce que l'ECS prévoit dès maintenant pour la réplication et les positions en grande
  précision ;
- le document de scène : ce que l'éditeur ouvre et enregistre, ce que le jeu charge, et
  son lien avec l'ECS, les commandes et l'annulation (DEC-066, design `scene.md`).

## Limites

Les limites de lecture sont celles de chaque spec (section 15). Ce chapeau n'ajoute
aucune lecture : il n'affirme rien qui ne soit dans les cinq specs.
EOF
} > docs/specs/core.md

printf 'docs/specs/README.md et docs/specs/core.md régénérés (%s specs, %s défauts).\n' \
    "${#ordre[@]}" "$total_d"
