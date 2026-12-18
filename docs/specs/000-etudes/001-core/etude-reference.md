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
| `MEM-F1` | Allocateur général par défaut, y compris pour les données de frame hors rendu | D4 | `core-memoire-conteneurs` |
| `MEM-F11` | Grandes allocations sans cache sur Mac | D4 | `core-memoire-conteneurs` |
| `TSK-F1` | Une allocation par tâche (bloc de 256 octets en pool à cache par thread, sinon allocateur général), plus allocations pour listes au-delà d'un élément | D4 | `core-taches-threads` |
| `TSK-F3` | Threads nommés hors ordonnanceur avec files et boucles propres | D2 | `core-taches-threads` |
| `TSK-F4` | Attente depuis un thread nommé sans pompage par défaut | hors liste | `core-taches-threads` |
| `TSK-F5` | Compensation par threads supplémentaires (sur-souscription) au lieu de continuations | D2 | `core-taches-threads` |
| `TSK-F6` | Aucune topologie CPU hétérogène sur Apple Silicon (constat sur tout Core, Launch et programmes) | hors liste | `core-taches-threads` |
| `TSK-F7` | Nombre de workers plafonné à 4 en jeu sur macOS | D2 | `core-taches-threads` |
| `FRM-F1` | Frame séquentielle sur un thread de jeu principal | D2 | `core-boucle-de-frame` |
| `FRM-F2` | Parallélisme opt-in par fonction, une tâche par fonction | D2, D4 | `core-boucle-de-frame` |
| `FRM-F4` | Travail identique refait à chaque frame quand rien ne change | D16 | `core-boucle-de-frame` |
| `OBJ-F1` | Graphe de pointeurs avec libération par atteignabilité | D1 | `core-modele-objet` |
| `OBJ-F2` | Le GC refait tout à chaque cycle | D16 | `core-modele-objet` |
| `OBJ-F3` | Pause du thread de jeu pendant le marquage | D1, D15 | `core-modele-objet` |
| `OBJ-F5` | Création d'objet lourde | D4 | `core-modele-objet` |
| `OBJ-F6` | Une allocation de tas par objet | D4, D1 | `core-modele-objet` |
| `OBJ-F7` | Hiérarchie de scène en pointeurs | D1 | `core-modele-objet` |
| `OBJ-F9` | Réflexion lourde au runtime pour des usages variés | D5 | `core-modele-objet` |
| `OBJ-F11` | Références non déclarées invisibles au GC | D1 | `core-modele-objet` |
| `OBJ-F19` | Mass : aucune détection de changement | D16 | `core-modele-objet` |
| `OBJ-F25` | Une propriété non écrite suit le défaut courant | hors liste (voisin de D10) | `core-modele-objet` |
| `OBJ-F28` | La donnée que le code ne connaît plus disparaît en silence | hors liste (D10) | `core-modele-objet` |
| `OBJ-F29` | Les liens entre documents sont des chemins de noms | D10 | `core-modele-objet` |
| `OBJ-F32` | Quatre mécanismes de composition qui se recouvrent, aux garanties inégales | hors liste | `core-modele-objet` |
| `OBJ-F34` | Chaque instance de niveau charge sa propre copie de la source | D4, D1 | `core-modele-objet` |
| `AUT-F1` | Aucun modèle unifié entre canaux | hors liste | `pilotage-et-automatisation` |
| `AUT-F2` | Console en texte libre sans schéma | hors liste | `pilotage-et-automatisation` |
| `AUT-F4` | Tout s'exécute sur le thread de jeu, hors frontière de frame | D2 | `pilotage-et-automatisation` |
| `AUT-F6` | Sécurité optionnelle et laxiste par défaut | hors liste | `pilotage-et-automatisation` |
| `AUT-F7` | Pas de transaction ni d'essai à blanc par défaut | hors liste | `pilotage-et-automatisation` |
| `AUT-F8` | Commandes d'interface non pilotables | hors liste | `pilotage-et-automatisation` |
| `AUT-F9` | Codes d'erreur non stables | hors liste | `pilotage-et-automatisation` |
| `AUT-F19` | Ordre des sources qui contredit l'intuition | hors liste | `pilotage-et-automatisation` |
| `AUT-F20` | Un réglage inconnu au chargement est ignoré en silence | hors liste | `pilotage-et-automatisation` |
| `AUT-F21` | Écriture non typée, non validée | hors liste | `pilotage-et-automatisation` |
| `AUT-F22` | Pas de bornes, d'unité ni de description structurée sur un réglage | hors liste | `pilotage-et-automatisation` |
| `AUT-F24` | La valeur déclarée peut n'être pas la valeur effective | hors liste | `pilotage-et-automatisation` |
| `AUT-F27` | L'intention de l'utilisateur est perdue à l'enregistrement | hors liste | `pilotage-et-automatisation` |
| `AUT-F34` | Le code de sortie d'une cuisson vient du comptage d'erreurs du journal | hors liste | `pilotage-et-automatisation` |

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
