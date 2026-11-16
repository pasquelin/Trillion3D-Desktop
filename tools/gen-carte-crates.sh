#!/usr/bin/env bash
# Régénère docs/architecture/crates.md à partir de tools/crates.tsv.
#
# À relancer après toute modification de tools/crates.tsv.
# Le texte du fichier produit vit ici : modifier ce script, pas le fichier.
#
# Usage : tools/gen-carte-crates.sh

set -euo pipefail

racine="$(cd "$(dirname "$0")/.." && pwd)"
cd "$racine"

src=tools/crates.tsv
sortie=docs/architecture/crates.md

# Ordre des chantiers. Un chantier absent de cette liste est une erreur.
chantiers=(P0 P1 P2 P3 P3b P3c P4 P5 P6 P6b P7 P8 P8b P9 P10)
couches=("Socle" "Cœur" "Plateforme et GPU" "Contenu et rendu" "Simulation et monde" "Applications et outils")

lignes() { grep -v '^#' "$src" | grep -v '^[[:space:]]*$'; }

connus=" ${chantiers[*]} "
while IFS=$'\t' read -r nom chantier couche _reste; do
    case "$connus" in *" $chantier "*) ;; *) echo "chantier inconnu pour $nom : $chantier" >&2; exit 1 ;; esac
    case "$couche" in [0-5]) ;; *) echo "couche invalide pour $nom : $couche" >&2; exit 1 ;; esac
done < <(lignes)

total="$(lignes | wc -l | tr -d ' ')"

{
cat <<'EOF'
# Découpage en crates

> **Provisoire** (DEC-015). Ce découpage a été posé avant les designs pour que le
> squelette existe. Chaque design peut l'amender : ajouter, fusionner, scinder ou
> renommer une crate, dans sa section « Architecture ».
>
> Fichier produit par `tools/gen-carte-crates.sh` à partir de `tools/crates.tsv` :
> ne pas le modifier à la main.

## Principes

Ils répondent à D14 (temps de compilation) et à la spec `modules-et-build`.

- **Petites crates**, une responsabilité chacune, préfixe `t3dd_`.
- **Six couches.** Une crate ne dépend que de crates de sa couche ou d'une couche
  inférieure. Aucun cycle, aucune exception tolérée.
- **Pas de générique dans une API publique entre crates**, sauf justification dans un
  design : c'est ce qui garde les recompilations locales.
- **Macros procédurales à part**, dans des crates `*_macros` légères.
- **Les crates vides ne déclarent aucune dépendance.** Les dépendances entre crates sont
  fixées par les designs, pas par le squelette.
- **La couche dit de qui on dépend, pas quand on est livré.** `t3dd_ui` est en couche 4
  et livrée en P3b, avant les assets de la couche 3 : elle ne dépend alors que de ce qui
  existe (DEC-063).
- **Chaque crate déclare son chantier, sa couche et son design** dans
  `[package.metadata.t3dd]`. Le contrôle de conformité refuse tout code dans une crate dont
  le design n'est pas validé.
- **Nos noms.** Aucune crate ne porte un nom venu d'Unreal (DEC-018). La couche GPU
  s'appelle `gpu` (DEC-027).

## Les couches

| Couche | Nom | Contenu |
|:---:|-----|---------|
| 0 | Socle | mémoire, types de base, maths communes, profilage, topologie : ne dépend de rien d'autre dans le moteur |
| 1 | Cœur | tâches, ECS, réflexion, document de scène, frame, registre de commandes, registre de réglages |
| 2 | Plateforme et GPU | fenêtre, entrées, I/O, couche GPU et ses backends, shaders, render graph, présentation |
| 3 | Contenu et rendu | assets, streaming, géométrie, matériaux, renderer, niveaux de rendu, ombres, ciel, image finale, rendu avancé |
| 4 | Simulation et monde | physique, monde, animation, audio, interface des jeux et de l'éditeur, code de jeu, réseau |
| 5 | Applications et outils | façade du moteur, terminal, MCP, UTCP, cook, import, build d'application, premier éditeur et ses outils spécialisés, process de jeu, export web |

EOF

for c in 0 1 2 3 4 5; do
    printf '### Couche %s — %s\n\n' "$c" "${couches[$c]}"
    printf '| Crate | Chantier | Design | Rôle |\n|-------|:---:|--------|------|\n'
    for ch in "${chantiers[@]}"; do
        lignes | awk -F'\t' -v c="$c" -v ch="$ch" '
            $3 == c && $2 == ch {
                d = $4; sub(/^docs\/design\//, "", d)
                printf "| `%s` | %s | `%s` | %s |\n", $1, $2, d, $6
            }'
    done
    printf '\n'
done

printf 'Les rôles sont les descriptions des manifestes, en anglais comme le code.\n\n'
printf '## Par chantier\n\n'
printf '%s crates.\n\n' "$total"
printf '| Chantier | Crates |\n|:---:|--------|\n'
for ch in "${chantiers[@]}"; do
    liste="$(lignes | awk -F'\t' -v ch="$ch" '$2 == ch { printf "%s`%s`", (n++ ? ", " : ""), $1 }')"
    [ -n "$liste" ] && printf '| %s | %s |\n' "$ch" "$liste"
done

cat <<'EOF'

P0 crée en plus une crate d'outillage `xtask` (mesure du temps de build), hors de
`crates/`.

## Ce qui n'est pas dans le squelette

- **Bancs** : `bench/`, un dossier par banc, créés par les chantiers.
- **Exemples** : `examples/`, un par chantier.
- **Jeux** : un jeu créé avec le moteur est un projet Rust séparé qui dépend de
  `t3dd_game` (DEC-053).

## Ajouter ou modifier une crate

1. Le besoin est écrit dans un design, section « Architecture », avec la couche visée.
2. Après validation du design : ajouter la ligne dans `tools/crates.tsv`, puis lancer
   `tools/gen-squelette.sh`, qui crée la crate sans toucher aux existantes, et
   `tools/gen-carte-crates.sh`, qui régénère ce fichier.

Renommer ou supprimer une crate se fait à la main, dans le même commit que la mise à jour
de `tools/crates.tsv`.

## Vérification

P0 livre un test qui échoue si une crate dépend d'une couche supérieure ou si un cycle
apparaît (`docs/plan/P0-squelette.md`, tâche 7).
EOF
} > "$sortie"

printf '%s crates décrites dans %s\n' "$total" "$sortie"
