# PNJ, navigation et foules — 3. Architecture : modules, place dans le pas, niveaux et budget (partie 1/6)
Index : [Sommaire et validation](003-pnj-navigation-et-foules-sommaire-et-validation.md)

### 3.1 Vue d'ensemble

Un PNJ passe par cinq étages à chaque pas. Chaque étage est une **famille** de systèmes de P1
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16), avec sa cadence, sa phase par graine et son budget. Les familles tournent par
blocs sur tous les workers.

```
monde (cellules, géométrie, liens)        perception (vue, ouïe, contact, équipe)
        │                                          │
        ▼                                          ▼
 maillage par tuiles ──► chemins ──► suivi ──► décision (programme, utilité, plan)
        ▲                   ▲          │              │
        │                   │          ▼              ▼
  corrections en fond   requêtes   évitement ──► MoveIntent ──► personnage (027), animation (019)
```

- La **navigation** (`t3dd_nav`) tient les tuiles, répond aux requêtes, tient les liens et le graphe
  de zones et de portails.
- La **foule** (`t3dd_crowd`) suit les chemins, évite, tient les voies, les champs de flux, la
  population semée, les niveaux d'IA et le marché du budget.
- La **décision** (`t3dd_ai`) choisit l'action : programme de comportement, utilité, emploi du
  temps, plan ; elle perçoit et réserve les objets intelligents.
- Le **modèle de langage** (`t3dd_npc_language`) propose ; il ne décide jamais (§3.37).

Un PNJ du niveau « lointain » ne passe que par la population semée et l'emploi du temps : il n'a ni
perception, ni évitement, ni pose.

### 3.2 Ce qui existe et que ce design réutilise

| Existant | Où | Usage ici |
|----------|----|-----------|
| familles à cadence, phase et budget ; quota relevé | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, §9 | une famille par étage (§3.5) |
| index de cases unique du monde | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 ; type et taille à 372 | voisins de l'évitement, candidats de la perception, bruits rangés par case |
| `WorldSeed`, `Random` sans état, `WakeAt` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1, P1 | graines par PNJ, réveil sur échéance |
| porte de requêtes groupées `QueryGate`, `QueryBatch`, `HitColumns` | 027 §3.8 | rayons de la vue, sondes des liens générés |
| personnage rapide, forme allégée pour la foule | 027 §3.13 | corps d'un PNJ aux niveaux 0 et 1 |
| `nav_geometry(cell)` : hauteurs, trous, `walkable` | 030 `R-TV-13` | entrée de la génération des tuiles sur le terrain |
| niveaux d'animation, `AnimRole`, `CrowdClipTable` | 019 §3.7, §3.35.6 | le niveau d'IA borne le niveau d'animation ; l'intention choisit le clip |
| conditions de jeu compilées (`ConditionProgram`) | 029 §3.13 | gardes des transitions et des considérations |
| commandes, réglages, modules, catalogue des vues | P1, 365 §3.5 | §9 |
| cuisson par empreinte de contenu, rkyv | P4 | tuiles cuites |

### 3.3 Qui possède quoi

| Donnée | Propriétaire | Lecteurs |
|--------|--------------|----------|
| tuiles de navigation, graphe des portails de tuiles, liens, zones et portails | `t3dd_nav` | foule, décision, audio (zones), éditeur |
| chemins, couloirs, champs de flux, voies, état des carrefours | `t3dd_crowd` | décision, débogage |
| niveaux d'IA, marché, population semée | `t3dd_crowd` | décision, animation (019), réseau (028) |
| `MoveIntent` | `t3dd_crowd` (écrit) | personnage (027), animation (019) |
| programme, état, mémoire, trace d'un PNJ | `t3dd_ai` | éditeur, débogage, réseau |
| perception, souvenirs | `t3dd_ai` | décision |
| objets intelligents, places, réservations | `t3dd_ai` | décision, jeu (029) |
| index de cases | monde (372, P1) | tous |
| géométrie de collision, personnage | 027 | navigation (lecture) |

**Chaque donnée a un seul écrivain par pas.** Une séquence de 367 qui prend un PNJ écrit avant l'IA
à son point déclaré (DEC-357) : elle pose `NpcScripted`, et la décision de ce PNJ dort.

### 3.4 Crates et modules (DEC-101)

| Module | Crate | Contenu | Activé par défaut dans un nouveau projet | Coût s'il est éteint |
|--------|-------|---------|:---:|----------------------|
| `nav` | `t3dd_nav` | profils, tuiles, génération, cuisson, requêtes, chemins, liens, zones et portails | oui | aucun système, aucune réserve |
| `crowd` | `t3dd_crowd` | niveaux d'IA, marché, suivi, `MoveIntent`, évitement ORCA, simulation lointaine | oui | les PNJ ne bougent que par le jeu |
| `crowd_lanes` | `t3dd_crowd` | voies, carrefours, population semée, circulation | non | — |
| `crowd_flow` | `t3dd_crowd` | champs de flux | non | — |
| `crowd_dense` | `t3dd_crowd` | évitement par positions pour la foule dense | non | — |
| `crowd_gpu` | `t3dd_crowd` | évitement sur la carte graphique | non ; déclenchement interdit avant la relecture des brevets (T-NON-13) | — |
| `npc` | `t3dd_ai` | programme de comportement, utilité, emplois du temps, mémoire, trace | oui | — |
| `npc_perception` | `t3dd_ai` | vue, ouïe, contact, équipe, dommage, souvenirs | oui | — |
| `npc_smart_objects` | `t3dd_ai` | objets intelligents, places, réservations, requêtes de lieux | non | — |
| `npc_plan` | `t3dd_ai` | planificateur hiérarchique | non | — |
| `npc_basics` | `t3dd_ai` | comportements de base (patrouille, garde, fuite, flâner, s'asseoir) en exemples (DEC-190) | non | — |
| `npc_learned` | `t3dd_ai` | politique apprise : tâche, observations, inférence en lot (§3.39) ; enregistrement de démonstrations | non | — |
| `nav_volume` | `t3dd_nav` | navigation en volume par octree de voxels creux (§3.40) | non | — |
| `npc_language` | `t3dd_npc_language` | interface du modèle de langage (§3.37) ; mise en œuvre après P8 | non | — |

Couches : `t3dd_nav` dépend du socle, de l'ECS, de `t3dd_math`, de 027 (requêtes) et de 030
(lecture) ; `t3dd_crowd` dépend de `t3dd_nav` ; `t3dd_ai` dépend de `t3dd_crowd` et de `t3dd_nav` ;
`t3dd_npc_language` dépend de `t3dd_ai`. Aucun cycle. Aucun générique public entre crates (D14).

Un serveur dédié garde `nav`, `crowd`, `npc`, `npc_perception` (l'IA est un système d'autorité) ;
il n'a ni `crowd_gpu` ni vues de débogage.

### 3.5 La place dans le pas

Les familles se rangent dans les phases de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 par leurs accès. Ordre et cadences par
défaut (réglables par la famille, P1) :

| Ordre | Famille | Phase | Cadence par défaut | Lit | Écrit |
|------:|---------|-------|--------------------|-----|-------|
| 1 | `npc_levels` (marché) | `simulate` | `OneIn(4)` (30 Hz), phase par graine | importance, quota mesuré | `NpcLevel` |
| 2 | `npc_perceive` | `simulate` | par niveau : 20 Hz (0), 10 Hz (1), 0 (2, 3) | index de cases, résultats des rayons du pas précédent, bruits | `Percepts`, demandes de rayons groupées |
| 3 | `npc_decide` | `simulate` | par niveau : 20 Hz (0), 10 Hz (1), 2 Hz (2), à l'événement (3) | `Percepts`, mémoire, événements, conditions | état du programme, `MoveGoal`, actions |
| 4 | `nav_paths` | `simulate` | à chaque pas, sous quota | demandes de chemin | chemins et couloirs (rendus au pas suivant au plus tard) |
| 5 | `crowd_follow` | `simulate` | à chaque pas (0, 1) ; `OneIn(4)` (2) | couloir, position | vitesse voulue |
| 6 | `crowd_avoid` | `simulate` | à chaque pas (0, 1) ; `OneIn(2)` (2) | voisins par case | `MoveIntent` |
| 7 | mouvement de personnage | `simulate` | 027 | `MoveIntent` | `Placement` |
| 8 | `crowd_far` | `simulate` | `Rate` 1 Hz, phase par graine | emploi du temps, voies | position sur voie (niveau 3) |
| — | `nav_tiles` (fond) | hors du pas | tâches de fond, publiées à la frontière | tuiles sales | tuiles publiées |

Les cadences sont celles de T-IA-2 (décision à 5-20 Hz, mouvement à chaque pas). Le mouvement d'un
niveau 0 ou 1 suit le pas (120 Hz), même si la décision est plus lente.

**Lecture du passé, écriture du présent.** La perception lit les résultats des rayons demandés au
pas précédent (fenêtre W2 de 027) : un pas de retard, plus le délai de réaction (§3.33). Les chemins
demandés au pas N sont rendus au plus tard au pas N + `nav.paths.max_wait_steps` ; entre-temps, le
PNJ suit un chemin provisoire (§3.13).

### 3.6 Les niveaux d'IA et le marché du budget (DEC-171, T-IA-1)

**Quatre niveaux**, alignés sur ceux de l'animation (019 §3.7) : le niveau d'IA **borne** le niveau
d'animation.

| Niveau | Nom | Décision | Perception | Chemin et évitement | Corps (027) | Animation (019) |
|-------:|-----|----------|------------|---------------------|-------------|-----------------|
| 0 | héros | programme complet, utilité, plan si module | tous les sens | chemin, couloir, ORCA à formes réelles | personnage rapide complet | niveau 0 |
| 1 | proche | programme, utilité légère | vue et ouïe réduites | chemin, couloir, ORCA à disques | personnage rapide, forme allégée | niveau 1 |
| 2 | foule | emploi du temps, réactions simples | aucune (événements de groupe seulement) | voie ou champ de flux ; évitement par positions ou ORCA léger | aucun corps : position projetée sur le maillage | niveau 2 (carte) |
| 3 | lointain | emploi du temps à l'événement | aucune | position sur voie, à 1 Hz | aucun | niveau 3 (rien) |

**Le score d'importance** (`npc_levels`) : par PNJ, une somme pondérée de termes normalisés entre 0
et 1, chacun un réglage `npc.levels.weight.*` : taille à l'écran dans la vue la plus proche (lue de
`AnimViewers` de 019, sans relecture de la carte) ; rôle (`NpcRole` : compagnon, ennemi engagé,
marchand, figurant) ; menace (distance au joueur pondérée par l'hostilité) ; interaction récente (pas
depuis le dernier contact avec un joueur) ; audibilité (le PNJ parle ou fait du bruit). Un terme
« épinglé » (`NpcLevelPin`) force un plancher, pour un témoin de quête.

**Le marché** (inspiré de Sunshine-Hill, étude de base §3.7) : on connaît le coût moyen d'un PNJ par
niveau (mesuré par les familles, P1). Les PNJ sont triés par importance. Le marché remplit le budget
de chaque famille du haut vers le bas : un PNJ prend le niveau le plus fin dont le coût tient encore.
Hystérésis : un PNJ ne change de niveau que si son rang bouge de plus de `npc.levels.hysteresis_permille`.
Le tri est partiel (sélection des k premiers par seaux d'importance), en `O(n)`.

**Au-delà du budget**, rien ne ralentit : les PNJ du bas descendent d'un niveau au pas suivant ; le
quota de la famille coupe le reste, repris au pas suivant (curseur, P1). Le nombre de PNJ par niveau
monte avec la machine (DEC-141, DEC-148) : aucun plafond fixe.

**Le joueur et les PNJ du jeu** voient le même état quel que soit le niveau (KCD II, étude de base
§3.7) : le programme du jeu ne lit jamais le niveau pour décider ; il peut le lire pour le débogage.

### 3.7 Les données en colonnes

Un PNJ est une entité. Ses composants sont à largeur fixe, en colonnes d'archétype :

| Composant | Contenu | Niveaux |
|-----------|---------|---------|
| `NpcBody` | profil d'agent (`u8`), rayon, vitesse maximale | tous |
| `NpcLevel` | niveau voulu, niveau effectif, importance (`u16`) | tous |
| `NpcSeed` | graine (clé de cellule et rang, `WorldSeed`) | tous |
| `MoveGoal` | but (point, entité, lieu, voie), tolérance d'arrivée | 0 à 2 |
| `PathCursor` | poignée de chemin, index du portail, couloir | 0, 1 |
| `MoveIntent` | vitesse voulue (`Vec3` locale), cap, posture, action en cours | 0 à 2 |
| `NpcBrain` | poignée de programme, état actif (pile bornée), minuteries | 0 à 2 |
| `NpcMemory` | cases typées de taille fixe (§3.32) | 0 à 2 |
| `Percepts` | cibles perçues (N cases), dernier bruit, souvenirs | 0, 1 |
| `LanePosition` | voie, abscisse, sens | 2, 3 |

Un PNJ de foule (niveaux 2 et 3) n'a aucune entité attachée (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12). Les composants absents
d'un niveau sont retirés à la descente et rendus à la montée, par l'opération en masse d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
(§3.26) : le changement d'archétype se fait par lots, au pas du marché.

### 3.8 La table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS, iPadOS | PlayStation | Web | Chemin de repli | État |
|-------------------|-----------------|------------------|--------------------|-------------|-----|-----------------|------|
| familles par blocs sur tous les cœurs | oui | oui | oui | oui (kit, non vérifié) | fils de WebAssembly si présents | une file, signalée | mesuré ici |
| SIMD des lots (évitement, perception) | SSE4.2, AVX2, AVX-512 lus | NEON, SSE, AVX | NEON | AVX2 (non vérifié) | SIMD128 | voies scalaires de `t3dd_math` | NEON mesuré ici ; le reste conçu sans être mesuré |
| génération de tuiles en fond | workers de fond | idem | idem | idem | un worker ou rien (maillage cuit seul) | tuile par tuile, plus lente | mesuré ici |
| évitement sur la carte (`crowd_gpu`) | D3D12 calcul | Vulkan calcul | Metal calcul | (non vérifié) | WebGPU si présent | processeur, foule plus basse | **éteint** jusqu'aux brevets (T-NON-13) ; conçu sans être mesuré |
| voxélisation de tuile sur la carte | D3D12 | Vulkan | Metal | (non vérifié) | non | processeur | conçue, choisie par banc |
| modèle de langage local | après P8 | après P8 | après P8 | après P8 | bloqué, visible | répliques écrites | après P8 |

Rien n'est supposé de la machine : cœurs, mémoire, carte graphique sont lus au démarrage (DEC-148).
