# P1 — Cœur

| | |
|---|---|
| **But** | Mémoire, ordonnanceur conscient de la topologie, ECS en SoA, pipelining de frames, pas fixe, et le socle de commande. Tout le reste du moteur s'appuie dessus. |
| **Specs d'entrée** | `core.md` (chapeau), `core-memoire-conteneurs.md`, `core-taches-threads.md`, `core-boucle-de-frame.md`, `core-modele-objet.md`, `pilotage-et-automatisation.md` |
| **Références Trillion3D** | `trillion3d-actions-et-mcp.md` (pour `commandes.md`), `trillion3d-niveaux-de-rendu.md` (pour `reglages.md`) |
| **Designs à produire** | `core.md`, `ordonnanceur.md`, `ecs.md`, `frame.md`, `commandes.md`, `reglages.md` |
| **Porte** | **STOP-design** après chaque design. Aucun code avant `Statut : VALIDÉ`. Le brief demande explicitement de soumettre le design de P1 avant toute implémentation. |
| **Dépend de** | P0 validé |

## Designs et crates

| Design | Contenu | Crates | Specs principales |
|--------|---------|--------|-------------------|
| `core.md` | Vue d'ensemble de P1, mémoire (allocateur global, arènas de frame, pools, allocateur de test), types de base (handles générationnels, identifiants, temps, maths), façade du moteur | `t3dd_base`, `t3dd_alloc`, `t3dd_engine` | `core-memoire-conteneurs` |
| `ordonnanceur.md` | Détection de la topologie, placement des threads, workers, vol de travail, graphe de dépendances par frame, attente sans blocage | `t3dd_topology`, `t3dd_tasks` | `core-taches-threads` |
| `ecs.md` | Archétypes, stockage SoA, requêtes, détection de changement, command buffers différés, réflexion à la compilation, prévision de la réplication et des coordonnées `f64` | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | `core-modele-objet` |
| `frame.md` | Pipelining simulation N+1 ‖ préparation du rendu N ‖ GPU N-1, pas fixe, interpolation des transformations, scène immobile | `t3dd_frame` | `core-boucle-de-frame` |
| `commandes.md` | Registre de commandes, schémas, terminal, serveur MCP, manuel UTCP, événements, test de parité, mode sans fenêtre | `t3dd_command`, `t3dd_command_macros`, `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` | `pilotage-et-automatisation` |
| `reglages.md` | Registre de réglages (règle n°4) : déclaration unique, défauts et bornes, portées et priorité, prise d'effet à chaud, lecture sans coût dans les systèmes, profils nommés, schéma dont l'éditeur tire ses formulaires, contrôle des valeurs en dur | `t3dd_settings` | `pilotage-et-automatisation` ; `docs/regles/10-tout-reglable.md` |

Ordre conseillé : `core.md` et `commandes.md` d'abord (les autres en dépendent), puis
`ordonnanceur.md`, `ecs.md`, `frame.md`. Les designs peuvent être rédigés en parallèle ;
ils sont validés un par un.

## Commandes et réglages : partir de Trillion3D

L'éditeur de Trillion3D a déjà un registre d'actions dont dérivent les boutons, les menus
et les outils MCP (`docs/references/trillion3d-actions-et-mcp.md`). `commandes.md` en
reprend les idées qui ont fait leurs preuves, et corrige ses manques relevés par l'étude :

- à reprendre : une porte d'exécution unique qui ne lève jamais et rend soit un résultat,
  soit une erreur ; une raison lisible quand une action est indisponible ; un pas
  d'annulation par action ; le document comme vérité, la scène comme projection ;
- à corriger : pas de schéma de sortie, pas de code d'erreur stable, pas d'événements
  poussés, pas d'essai à blanc général, niveaux de risque incohérents, aucun test global
  de parité entre interface et actions, catalogue très lourd.

Les deux éditeurs doivent pouvoir être pilotés par le même agent (T3D-7) : la convention
de nommage et les noms des actions communes sont à aligner (DEC-054).

`reglages.md` conçoit le registre de réglages avec celui des commandes : chaque réglage
se lit et s'écrit par commande. Il prévoit les profils nommés dont les niveaux de rendu
de P3 se serviront.

## Du Rust propre dès le socle (DEC-042)

Mémoire, ECS, ordonnanceur et files sans verrou sont les endroits où un moteur écrit
d'ordinaire du `unsafe`. Ici, non : ces designs tiennent en Rust sûr, et s'appuient pour
le reste sur des bibliothèques éprouvées qui offrent une interface sûre. Chaque design
cite ces bibliothèques, et **mesure** ce que ce choix coûte ou non sur les bancs de P1.
Aucune crate-frontière n'est attendue en P1.

## Défauts visés

| Défaut | Ce que P1 doit montrer |
|--------|------------------------|
| D1 | ECS par archétypes, handles générationnels, aucune référence comptée dans les données de jeu, aucun ramasse-miettes. |
| D2 | Systèmes parallèles par défaut ; le parallélisme se déduit des accès déclarés, pas d'un choix par système. |
| D3 | Le pipelining à trois étages est conçu ici, même si le rendu n'arrive qu'en P2. |
| D4 | Zéro allocation dans les systèmes chauds, prouvé par l'allocateur de test. |
| D5 | Réflexion par macros dérivées ; métadonnées émises seulement pour les outils. |
| D12 | L'ECS prévoit dès maintenant la réplication et les positions en `f64`. |
| D15 | Pas fixe et interpolation ; aucune attente bloquante sur le chemin d'une frame. |
| D16 | Détection de changement native : un système sans entrée modifiée ne tourne pas. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-CPU-1, T-CPU-2, T-CPU-3, T-CPU-4, T-CPU-5, T-CPU-6, T-LAT-6, T-PIL-1, T-PIL-2, T-PIL-3 | T-CPU-7, T-CPU-8 |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-1 build incrémental | outillage de P0 | première mesure avec du vrai code |
| C-2 zéro allocation | `bench/alloc-frame` | test bloquant, pas seulement banc |
| C-4 scaling 1→8 cœurs | `bench/ecs-scaling` | sur les 8 cœurs performance |
| C-5 scène immobile, côté CPU | `bench/scene-immobile-cpu` | seuil proposé dans `frame.md` |
| C-8 couverture de commande | test de parité | 100 % |
| C-9 couverture des réglages | test dédié | 100 % : chaque réglage a un défaut, des bornes, une description, et se lit et s'écrit par les trois surfaces |

Exemple : `examples/p1-simulation` — une simulation ECS sans fenêtre, lancée, pilotée et
interrogée entièrement par commandes.

## Surface de commande minimale

À préciser dans chaque design. Au minimum :

- monde : créer, détruire, lister des entités ; lire et écrire un composant ; interroger
  par requête ;
- systèmes : lister, activer, désactiver, lire le graphe d'ordonnancement ;
- frame : avancer d'un pas, mettre en pause, régler le pas fixe ;
- mémoire et tâches : lire les compteurs d'allocation, l'occupation des arènas, l'état des
  workers ;
- commandes : lister les commandes, obtenir leur schéma, s'abonner aux événements.

## Machine de référence

- 8 cœurs performance et 4 cœurs efficacité : décider ce que font les cœurs efficacité.
- macOS n'expose pas d'épinglage strict des threads sur Apple Silicon : le placement
  passe par les classes de qualité de service `[à vérifier]`.
- Ligne de cache de 128 octets ; pages de 16 Kio ; grandes pages probablement
  indisponibles.

## Points d'attention tirés des specs

Constats de lecture d'Unreal que le design doit dépasser, pas contourner.

**Mémoire**
- Hors du rendu, l'allocateur global sert toutes les durées de vie, y compris les données
  qui ne vivent qu'une frame. Le rendu, lui, utilise déjà un allocateur linéaire de frame :
  c'est la barre à dépasser.
- Les tableaux rétrécissent par défaut : un tableau réutilisé à chaque frame peut être
  libéré puis réalloué.
- Sur Mac, une grande allocation est un couple d'appels système, sans cache.
- Le suivi mémoire par étiquette est absent des versions finales.

**Tâches**
- Les threads nommés ont leurs propres files, en dehors de l'ordonnanceur : deux mondes
  de planification.
- Une attente bloquante d'un worker fait apparaître un thread de réserve.
- Sur macOS, un jeu est plafonné à quatre workers par défaut (l'éditeur ne l'est pas) :
  la machine de référence a huit cœurs performance.
- Aucune lecture des niveaux de cœurs performance et efficacité, aucune classe de qualité
  de service sur macOS.
- Bien fait chez Unreal, donc barre à dépasser : les files locales avec vol de travail, et les tâches prises dans un pool
  à cache par thread.

**Boucle de frame**
- La frame est séquentielle sur le thread de jeu ; le parallélisme est une option par
  fonction de tick.
- Le jeu attend le rendu de la frame précédente : ce n'est pas un pipeline à trois étages.
- Scène immobile : tout est quand même simulé, dessiné et synchronisé.
- Bien fait chez Unreal, donc barre à dépasser : les mises à jour de fin de frame ne traitent déjà que les composants
  modifiés.

**Modèle objet**
- Le ramasse-miettes refait tout le marquage à chaque cycle ; la création d'un objet
  traverse plusieurs verrous globaux.
- La hiérarchie de scène est un graphe de pointeurs.
- Bien fait chez Unreal, donc barre à dépasser : les références faibles par index et numéro de série sont déjà des
  identifiants générationnels.
- Unreal contourne son propre modèle objet avec Mass pour le volume : c'est un aveu utile.

## Déroulé

1. **Relire les specs.** Lever les `[à vérifier]` qui touchent une décision de design
   (un agent lecteur-spec amende la spec).
2. **Rédiger les designs** selon le gabarit, y compris les seize lignes « Défauts
   évités », les techniques, la surface de commande, les alternatives rejetées, le
   découpage en lots.
3. **Relecture de conformité** de chaque design.
4. **STOP-design.** Statut `SOUMIS`, mise à jour de `ETAT.md`, arrêt.
5. Après validation : **implémenter par lots**, un agent par lot, sans fichier partagé.
6. **Mesurer** : bancs, tests d'allocation, test de parité.
7. **Rapport** `docs/rapports/RAPPORT-P1.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les six designs portent `Statut : VALIDÉ`.
- [ ] C-2 et C-8 sont tenus par des tests bloquants ; C-4 et C-5 sont mesurés.
- [ ] L'exemple tourne sans fenêtre et se pilote par commandes.
- [ ] `tools/check-conformite.sh` et la CI passent ; le rapport est déposé.
