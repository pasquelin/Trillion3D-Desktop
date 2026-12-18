# Spec — Cœur (chapeau de P1)

<!-- Fichier produit par la commande dev.spec_index.generate : modifier son gabarit, dans tools/conformity/templates/, pas ce fichier. -->

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Rôle de ce fichier** | Point d'entrée des specs de P1. Le brief demande `docs/specs/000-etudes/001-core/etude-reference.md` ; le périmètre étant trop large pour une seule lecture, il est réparti en plusieurs specs, listées ci-dessous. |
| **Design associé** | `docs/specs/P1/001-core/001-core-sommaire-et-validation.md` et ses six compagnons (`docs/specs/P1/000-chantier/01-chantier-coeur.md`) |

## Les specs de P1

| Spec | Ce qu'elle couvre | Design qui s'en nourrit |
|------|-------------------|--------------------------|
| [`core-memoire-conteneurs`](../003-core-memoire-conteneurs/etude-reference.md) | allocateurs, mémoire plateforme, suivi mémoire, conteneurs | `core.md` |
| [`core-taches-threads`](../005-core-taches-threads/etude-reference.md) | TaskGraph, système de tâches, threads nommés, affinité, synchronisation | `ordonnanceur.md` |
| [`core-boucle-de-frame`](../002-core-boucle-de-frame/etude-reference.md) | phases d'une frame, tick, pas de temps, couplage jeu ↔ rendu, cadence | `frame.md` |
| [`core-modele-objet`](../004-core-modele-objet/etude-reference.md) | objets, ramasse-miettes, réflexion, acteurs et composants, Mass | `ecs.md`, `scene.md` |
| [`pilotage-et-automatisation`](../007-pilotage-et-automatisation/etude-reference.md) | console, ligne de commande, scripts, API distantes, MCP dans l'app de référence | `commandes.md`, `reglages.md` |

Ce fichier ne remplace aucune d'elles : il les rassemble. Tout constat se lit dans la
spec d'origine, avec son mécanisme et sa conséquence.

## Ce que le cœur de l'app de référence rend comme services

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

Rassemblés mécaniquement depuis les tables « Défauts identifiés » des specs de P1
(gravité haute). Le design correspondant répond à chacun.

| Id | Défaut | Réf. | Spec |
|----|--------|:---:|------|
@@serious-defects@@

Les défauts de gravité moyenne et basse restent dans chaque spec.

## Ce que l'app de référence fait bien dans ce périmètre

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
aucune lecture : il n'affirme rien qui ne soit dans les specs de P1.
