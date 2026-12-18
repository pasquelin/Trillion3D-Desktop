# Découpage en crates

> **Provisoire** (DEC-015). Ce découpage a été posé avant les designs pour que le
> squelette existe. Chaque design peut l'amender : ajouter, fusionner, scinder ou
> renommer une crate, dans sa section « Architecture ».
>
> Fichier produit par la commande `dev.crate_map.generate` à partir de `tools/crates.tsv` :
> ne pas le modifier à la main ; son texte vit dans `tools/conformity/templates/crate-map.md`.

## Principes

Ils répondent à D14 (temps de compilation) et à la spec `modules-et-build`.

- **Petites crates**, une responsabilité chacune, préfixe `t3dd_`.
- **En couches.** Une crate ne dépend que de crates de sa couche ou d'une couche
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
- **Nos noms.** Aucune crate ne porte un nom venu de l'app de référence (DEC-018). La couche GPU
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

@@layers@@
Les rôles sont les descriptions des manifestes, en anglais comme le code.

## Par chantier

@@crate-count@@

| Chantier | Crates |
|:---:|--------|
@@work-packages@@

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
   `cargo xtask call dev.crate_skeleton.create`, qui crée la crate sans toucher aux existantes, et
   `cargo xtask call dev.crate_map.generate`, qui régénère ce fichier.

Renommer ou supprimer une crate se fait à la main, dans le même commit que la mise à jour
de `tools/crates.tsv`.

## Vérification

P0 livre un test qui échoue si une crate dépend d'une couche supérieure ou si un cycle
apparaît (`docs/specs/P0-squelette-du-projet/000-presentation-du-chantier/001-chantier-squelette.md`, tâche 7).
