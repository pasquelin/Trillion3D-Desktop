# Séquenceur et film — 3.1 à 3.9 : architecture, document, compilation, temps, évaluation, événements, transport, plans (partie 2)
Index : [Sommaire et validation](006-sequenceur-et-film-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Deux modules, une crate d'outil et des crates-frontière. Les noms sont à nous.

| Module | Crate | Rôle | Hôtes |
|--------|-------|------|-------|
| `sequence` | `t3dd_sequence` (neuve) | document de séquence, compilation, tête, écriture dans un monde, événements, plans et vues, lecteurs | jeu, éditeur, serveur, film |
| `film` | `t3dd_film` (neuve) | travail de film, monde isolé, régimes d'état, passe d'état, échantillons, accumulation, manifeste, recette, sorties d'image, conteneur | éditeur (soumission), hôte `film` sans fenêtre |
| `film_video` | `t3dd_film_video_apple`, `t3dd_film_video_windows`, `t3dd_film_video_android`, `t3dd_film_video_vulkan` (neuves, crates-frontière demandées au §10) | encodeurs vidéo du système, un par plateforme | hôte `film` |
| `film_apv` | dans `t3dd_film`, option éteinte | codec intra APV, seulement après la lecture de ses brevets (DEC-358) | hôte `film` |
| — | `t3dd_sequence_exchange` (neuve, outil) | lecteur et écrivain OpenTimelineIO (`T-EDI-17`) | éditeur, outil |

```
                 document de niveau ──projection (006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md)──► monde du jeu ou monde d'évaluation
                                                                      ▲
 document de séquence ──compilation hors du pas──► SequencePlan ──── sequence.write (avant anim, physics)
        │                                              │                   │
        │                                              │                   ├─► messages d'événements triés
        │                                              │                   ├─► commandes datées (SequenceTime)
        │                                              │                   ├─► son daté (020)
        │                                              │                   └─► plans → caméra de la vue
        │
        └──(octets, transport de processus)──► hôte film : monde isolé ──► passe d'état ──► points de contrôle
                                                         │
                                          image n : instants t(n,k) purs ──► rendu (014) ──► somme et poids
                                                         │
                                          EXR (persist) ──► manifeste ──► encodeur du système
```

**Module au choix ou socle (DEC-101).** `sequence` est un module au choix, **actif par défaut** dans un
nouveau projet (DEC-360) : un jeu joue presque toujours des cinématiques ; pris mais sans lecteur actif, il ne
coûte rien (aucun nœud dans le graphe du pas, interrupteur des systèmes du lot P1 `072`). `film` est un
module au choix, **non pris par défaut** : il sert l'éditeur et l'hôte `film` ; un jeu livré ne l'a pas
sauf demande du projet. `film_video` dépend de `film` et de la plateforme ; `film_apv` est éteint
(DEC-358). Un projet qui ne prend pas `sequence` : ses commandes et composants n'existent pas ; une
scène qui nomme `sequence.player@1` garde le bloc tel quel, en champ inconnu (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), et le dit à
l'ouverture (`scene.component_module_absent`).

**Très petite et très grosse machine (DEC-105, DEC-141, DEC-148).** Rien n'est supposé : le nombre de
workers, de cartes et d'encodeurs se lit au démarrage.

| Ce qui dépend du matériel | Sur 1 à 4 cœurs, une carte intégrée | Sur beaucoup de cœurs, plusieurs cartes | Règle |
|---------------------------|-------------------------------------|-----------------------------------------|-------|
| écriture des canaux | un bloc de canaux par tâche ; un seul worker suffit | blocs répartis par vol de tâches | `sequence.eval.block_channels` (défaut par banc) |
| processus de film | un processus, une carte | un processus par carte lue (`film.processes = auto`) | les cartes se lisent au démarrage de l'hôte |
| passe d'état | sur un fil de travail | idem : elle est séquentielle par nature, mais courte | — |
| encodage vidéo | moteur matériel du système s'il existe, sinon repli dit | plusieurs sessions si le système en offre | `film.encoders.list` dit ce qui existe |
| mémoire de l'accumulation | 2 plans de 32 bits par passe à la définition de sortie | idem | §6 |

### 3.2 Le document de séquence

**Une séquence est un document de scène** (`*.scene.toml`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) : même lecteur, même écrivain,
même fusion à trois voies, même annulation. Ce design n'ajoute **aucune clé de format**. Il déclare
des composants réfléchis, rangés dans le document comme tous les composants.

| Composant | Sur quel objet | Champs | Sens |
|-----------|----------------|--------|------|
| `sequence.timeline@1` | la racine du document de séquence | `rate` (`Rate` d'affichage), `start`, `end` (`RationalTime`), `working_scene` (lien de document, facultatif) | la frise ; aucune façon de jouer (T3D EX-2) |
| `sequence.binding@1` | un objet de liaison du document | `name`, `target` (`object` : `ObjectRef` dans la scène de travail ; `role` : `player:<n>` ; `brought` : un objet du document), `frame` (`world`, `parent`, `role`) | à qui écrivent les pistes posées sur cet objet |
| `sequence.events@1` | un objet du document | `fire` (champ d'événement) | porte la courbe `event` des événements |
| `sequence.commands@1` | un objet du document | `run` (champ d'événement) | porte la courbe `event` des commandes datées |
| `sequence.player@1` | un objet d'une scène de jeu | voir §3.7 | la façon de jouer une séquence dans cette scène |

**Les genres de piste.** Quatre genres sont déjà au format de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; trois genres de section
s'inscrivent dans un registre.

| Genre | Dans le fichier | Évalué par | Ce qu'il fait |
|-------|-----------------|------------|---------------|
| propriété | `[[object.track]]`, courbe `step`, `linear`, `hermite`, `bezier` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20) | `t3dd_scene::evaluate_curve` (019, DEC-349) | écrit un champ réfléchi de l'objet lié : transformation, visibilité, matière, lumière, `CameraLens`, présence d'un objet apporté |
| événement | courbe `event` sur `sequence.events@1`, clé `v = { event = "<nom>", payload = { … } }` | ce design | message trié (§3.6) |
| commande datée | courbe `event` sur `sequence.commands@1`, clé `v = { line = "<ligne t3dd.script.v1>" }` | registre des commandes (`DateTarget::SequenceTime`) | appel daté sur le temps de séquence |
| son | piste de son (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.3) | 020 | événement sonore daté `SequenceTime` |
| section | courbe de genre `section` : clé `{ t = <début>, v = { genre = "<nom>", length = <ticks>, … } }` | le genre inscrit | voir ci-dessous |

`section` est un nom de genre de courbe. `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` tient `kind` pour un texte ouvert : un lecteur sans
ce module garde la courbe et le dit (`scene.curve_kind_unknown`). **Les genres de section** :

| Genre de section | Propriétaire | Champs de la clé | Sens |
|------------------|--------------|------------------|------|
| `skeletal_clip` | 019 (§3.36) | ceux de 019 : clip, décalage, vitesse, boucle, entrée et sortie, poids, masque, mode | inscrit par 019 ; ce design ne l'évalue pas |
| `shot` | ce design | `camera` (nom de liaison), `view` (nom de vue ; absent : la première vue), `blend_in`, `blend_out` (ticks), `blend_curve` (objet et champ d'une courbe du document), `look_at`, `follow`, `focus_on` (noms de liaison et décalages) | un plan (§3.8) |
| `subsequence` | ce design | `document` (`AssetId`), `takes` (liste d'`AssetId`), `active_take`, `offset` (`RationalTime`), `scale` (rapport entier sur entier), `loop` (entier), `time_curve` (facultatif) | une sous-séquence, une prise (019 Q-28) |

**Le registre.** `SectionGenreTable` vit dans le monde (ressource du module `sequence`). Un module y
inscrit un genre à son `install` : un nom, le schéma réfléchi de sa clé, une fonction de compilation
(sections → opérations), un drapeau « écrit dans le monde » ou « délègue à son module ». Un genre
inconnu à la compilation est gardé dans le document, ignoré à l'évaluation et listé par
`sequence.status` (`unknown_section_genres`). Aucune générique dans l'API : la fonction est un pointeur
de fonction (D14).

**Les objets apportés.** Un objet du document de séquence (une caméra, un accessoire) est projeté dans
le monde où la séquence joue, au départ de la lecture, par la projection de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, sous le budget
`sequence.spawn.budget_per_step_us`. Sa présence est une piste de propriété sur son champ d'activité.
Il est retiré à l'arrêt. Un objet apporté ne pend jamais à un objet de la scène de jeu par son parent
écrit : il suit par la liaison et son repère (`frame = parent`), ce qui évite la boucle que T3D refuse.

**Les liaisons.** Une piste se pose sur un objet de liaison. Le lecteur résout la liaison au départ :
l'objet de la scène de travail (ou celui que le lecteur remplace, `bindings`), le pion d'un rôle de
joueur, ou un objet apporté. Une liaison non résolue rend `sequence.binding_unresolved {name}` ; ses
pistes se taisent, les autres jouent. Les clés d'une liaison de rôle sont dans le repère que dit `frame`
(T3D S11) : aucune clé par image n'est fabriquée.

### 3.3 La compilation : `SequencePlan`

**Quand.** La commande d'édition qui change une piste compile, **hors du pas**, dans un travail de fond
de la famille `Deferred` (ordonnanceur). Le chargement d'une séquence fait de même. Jamais pendant un
pas (D13).

**Par piste touchée** (T3D Q-1). Chaque piste a l'empreinte (`ContentHash`) de son texte dans le
document. Seules les pistes dont l'empreinte change sont recompilées. Le plan neuf porte une version.
Il s'échange **entre deux pas**, au lot de service de la piste de simulation qui joue la séquence
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) ; la tête reste où elle est ; aucun intervalle n'est rejoué, donc aucun événement
n'est redit (T3D S1, S15).

**Ce que contient le plan** (colonnes, aucune liste chaînée) :

| Table | Une ligne par | Contenu |
|-------|---------------|---------|
| `channels` | piste de propriété aplatie | liaison (rang), composant (`ComponentKey`), chemin de champ (indices de réflexion, 8 au plus), genre de valeur, tranche de courbe, rang de l'application de temps, fenêtre `[début, fin)`, mode (`replace`, `add`), courbe de poids |
| `curves` | courbe | clés en colonnes (ticks, valeurs, pentes ou poignées), genre, bords, cadence |
| `time_maps` | section de sous-séquence, et la frise | application affine rationnelle composée (§3.4) |
| `rate_groups` | cadence distincte | rang de la cadence ; les canaux qui l'emploient |
| `events` | clé d'événement ou de commande | instant, rang de piste aplatie, rang de clé, nom, charge |
| `sections` | section | genre, fenêtre, rang d'application de temps, données compilées par le genre |
| `write_groups` | composant visé | les canaux qui écrivent ce composant, et le chemin d'écriture (typé ou réfléchi) |
| `winners` | champ visé | le canal `replace` qui l'emporte, la liste des `add` |

**Priorité (EX-7, DEC-335 Q-27).** La **liste aplatie** met les pistes de la mère dans leur ordre, et une
section `subsequence` y insère, à sa place, les pistes de sa sous-séquence (récursivement). « Pour un
même champ, la piste la plus haute de la liste aplatie l'emporte en remplacement ; les additives
s'ajoutent dans l'ordre de la liste. » La table `winners` le calcule une fois, à la compilation. Essai
`flattened_order_decides_priority`. Pendant le recouvrement de deux sections de remplacement sur le
même champ, le poids d'entrée de la plus haute mélange les deux (courbe d'entrée).

**Cycles et profondeur (EX-6, Q-5).** Un parcours en profondeur avec l'ensemble des documents « en
cours » refuse un cycle : à l'édition (`sequence.subsequence.add`, `sequence.take.set`), **et** au
chargement (`sequence.subsequence_cycle`, avec la chaîne des documents). La profondeur est bornée par
`sequence.subsequence.max_depth` (défaut 16) : `sequence.subsequence_too_deep`. Coût en O(n) dans le
nombre de sections. Essais `subsequence_cycle_refused_on_edit`, `subsequence_cycle_refused_on_load`.

**Cas limite de 200 pistes.** T3D mesure 22 µs pour 200 pistes d'une image et 43 µs pour un saut
(T3D §5.2, indices non reproduits). Le banc `bench/sequenceur-pistes` reprend ce cas en natif et publie
la durée d'une image, d'un saut et d'une recompilation d'une piste.

### 3.4 Le temps

**Ce qui existe.** Les instants sont des `RationalTime` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13). Une courbe porte sa cadence
(`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20). Une conversion d'instant se fait **une fois par cadence et par image** (règle de
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, reprise par 019 §3.41).

**Ce que ce design ajoute : l'application de temps `TimeMap`.** Une application affine
`t_fille = (t_mère − début_section) × échelle + décalage`, où `échelle` est un rapport d'entiers
(`scale_num` en `i32`, `scale_den` en `u32`) et `début_section`, `décalage` des `RationalTime`. Deux
applications se composent en une seule, réduite par le plus grand diviseur commun, à la compilation :
une sous-séquence de profondeur 16 coûte **une** application par cadence et par image, comme une
séquence plate. La vitesse d'un lecteur est une application de plus, composée de même.

**L'instant d'un pas.** Pour un lecteur qui joue, l'instant de la frise au pas `s` vaut
`ancre + (s − pas_d_ancre) / cadence_du_pas × vitesse`. Il ne se calcule jamais par une somme : aucune
dérive (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Pour chaque cadence de courbe, il donne un **tick entier** et une **part** dans
`[0, 1)` (la forme que `evaluate_curve` reçoit, 019 §4.10, **accordée**), tirée du reste exact de la division entière (le seul flottant, recalculé à chaque image,
jamais accumulé). Les produits se font en entiers de 128 bits ; un produit qui dépasserait est refusé à
la compilation (`sequence.time_map_overflow`), jamais arrondi. Essai `time_map_never_overflows` sur les
bornes de `sequence.range.max_hours`.

**La plage.** `sequence.range.max_hours` (défaut 48 h) borne une frise ; au-delà, refus
(`sequence.range_too_long`). Une horloge à 24 000 pas par seconde en 31 bits s'arrête à 24,86 h (2³¹ / 24 000 s **[calcul]**).

**La déformation du temps** (`time_curve` d'une section `subsequence`, facultative). Une courbe de
`t3dd_scene` donne l'instant de la fille en fonction de celui de la mère. Elle n'est **pas exacte** :
son résultat est un flottant arrondi au tick par la règle `nearest`. Le document le dit, et l'éditeur
marque la section « temps déformé ». Sans elle, tout reste exact.

**Le code temporel.** La frise peut porter un code temporel de départ (`TimecodeFormat` de la frise) ;
`sequence.status` le rend ; une commande datée sur un code temporel nomme la base de la séquence
(`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`). Rien de neuf dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.

### 3.5 L'évaluation et l'écriture

**Le point d'écriture (EX-3, Q-2, DEC-357).** Un système `sequence.write`, phase `simulate`, déclaré
`before = ["anim", "physics"]` par les contraintes d'ordre de module de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` (A13.88 : un nom de
module vise ses systèmes de la même phase). Sans module `anim` ni `physics`, la contrainte ne lie rien.
Après lui écrivent seulement les systèmes qui **lisent** ce qu'il a écrit : l'animation (poses), la
physique (corps), la caméra (029).

**Les étapes du système, à chaque pas où un lecteur joue :**

1. Pour chaque lecteur actif, l'instant du pas, puis le couple (tick, part) par cadence de courbe (§3.4).
2. Les canaux sont évalués **par blocs** de `sequence.eval.block_channels`, sur les workers : chaque bloc
   écrit sa valeur dans une colonne de valeurs réservée par le plan. L'évaluation appelle
   `t3dd_scene::evaluate_curve`. Aucune écriture dans le monde à cette étape.
3. Les **gagnants** (`winners`) se résolvent : valeur du gagnant `replace`, puis les `add`, puis le
   mélange de poids des sections.
4. **L'écriture**, par groupe de composant :
   - **chemin typé** : un module qui déclare un composant animable (`AnimatableComponent`) donne un
     `FieldWriter` (un pointeur de fonction qui écrit un bloc de valeurs dans les lignes visées par une
     requête typée de l'ECS) ; ces écritures sont des systèmes parallèles ordinaires, avec leurs accès
     déclarés. Les composants de transformation, de visibilité, de lumière, de `CameraLens` et de
     surcharge de matière le déclarent (demandes au §13) ;
   - **chemin réfléchi** (repli) : un nœud exclusif écrit par `World::insert_reflected` en place
     (`crates/t3dd_ecs/src/entity/world.rs`), champ par champ, bornes vérifiées. `sequence.status` compte
     ces écritures (`reflected_writes`) pour qu'un projet voie ce qui mériterait un chemin typé.
5. Les événements et commandes de l'intervalle du pas partent (§3.6).

**Bornes et genres (T3D EX-8, S3, S4).** La valeur écrite est bornée par les bornes réfléchies du champ
à **chaque** image, pas seulement aux clés. Un entier s'arrondit par la règle déclarée du champ. Une
couleur s'interpole dans l'espace linéaire du champ (`ColorSpace`) ; une clé saisie en sRGB est convertie
une fois, à l'édition. Une clé refusée à l'édition l'est seule : la séquence reste valide.

**L'état d'avant (EX-5).** Au départ d'une lecture, le plan connaît les champs pilotés. Un tampon
`PriorValues`, réservé à ce moment, reçoit la valeur de chaque champ **à sa première écriture**, lue par
le même chemin. À l'arrêt, le mode de fin du lecteur (`keep` ou `restore`) décide ; une piste peut
forcer le sien (`end_mode` de la piste). Le document n'est jamais écrit (019 EX-36).

**La copie d'évaluation (Q-3, DEC-335, DEC-357).**

| Où joue la séquence | Monde écrit | Ce qui reste intact |
|---------------------|-------------|---------------------|
| dans l'éditeur, outil de séquence ouvert | un **monde d'évaluation** : un monde secondaire avec sa piste de simulation (lots P1 `mondes-graphe-de-pas`, `mondes-naissances`), où `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` projette le document de niveau et les objets apportés | le document et le monde d'édition ; la vue 3D montre le monde d'évaluation tant que l'aperçu est ouvert |
| en jeu (mode Play, jeu livré) | le monde du jeu, qui est déjà une projection | le document, qui n'est pas dans le jeu |
| en film | le monde isolé du film (§3.10) | tout le reste |

Une édition va au document ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` la projette dans le monde d'édition **et** dans le monde
d'évaluation (paquets de projection vers un autre monde, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.15). Sur un champ piloté, la
valeur affichée est la valeur animée, marquée « animé ». **Saisir une valeur à la main sur un objet
animé** (019 Q-24) : selon `sequence.autokey.mode`, le geste devient une clé à la tête
(`sequence.key.set`, une transaction, un pas d'annulation) ou change la valeur de repos dans le document.

**Coût de la copie.** Le monde d'évaluation n'existe que si l'aperçu est ouvert. Il ne porte que ce que
la projection partielle y met (`load = "deferred"` respecté). Le banc `bench/sequenceur-copie` mesure sa
mémoire et le temps de sa naissance sur la scène d'essai de 019 et sur `prep-grande-maquette`.

**Les corps simulés (T3D EX-13, S12).** Une piste qui écrit la pose d'un objet qui porte un corps de
027 écrit la **cible cinématique datée** du pas (`target_pose`, 027) au lieu de la transformation. Au
départ, le lecteur passe le corps en cinématique par commande ; à l'arrêt, il rend son type ; un
véhicule garde ses liaisons. Essai `t3d_s12_body_kinematic_during_sequence`.

**Les matières (T3D EX-16, S17).** Une piste de matière écrit la **surcharge de matière** de l'objet
(015), jamais la matière partagée.

**L'écrasement vu (EX-3, T3D S6).** Avec `sequence.verify_writes = true` (défaut : vrai dans la sortie
« test », faux ailleurs), un système de la phase `publish` compare chaque champ piloté à la valeur
écrite ; un écart émet `sequence.write_overridden {entity, component, field}`. Éteint, aucun système
n'existe.

**Rien quand rien ne joue (EX-11, D16).** Sans lecteur actif, l'interrupteur des systèmes (lot P1
`072`) retire `sequence.write` du graphe. En pause : une comparaison par lecteur ; aucune écriture.
Pendant la lecture, **zéro allocation** : colonnes du plan, tampon `PriorValues`, anneau d'événements,
tous réservés au départ. Essai `sequence_write_allocates_nothing` (C-2).

### 3.6 Les événements et les commandes datées

**L'ordre (EX-4, Q-7, DEC-339).** La clé d'ordre est **totale** :
`(instant, rang de piste dans la liste aplatie, rang de la clé dans sa piste)`. En arrière, l'ordre est
exactement l'inverse. Aucun tri à l'exécution : la table `events` du plan est déjà triée ; un intervalle
se lit par deux dichotomies.

**Les intervalles.** En avant, un pas émet les clés de `(a, b]` ; en arrière, de `[b, a)`. L'instant de
départ est **inclus** au départ de la lecture, après un saut et au tour d'une boucle ; jamais après une
reprise de pause (T3D EX-4). **Un saut n'émet rien** (019 §3.41) ; il émet `sequence.jumped` avec les
deux instants.

**Les boucles (CL-4).** Un grand pas peut franchir plusieurs tours. Chaque tour franchi émet ses clés,
au plus `sequence.events.max_loops_per_step` tours (défaut 4) ; au-delà, les tours sautés sont comptés
(`loops_skipped`) et `sequence.loops_skipped` est émis : rien n'est perdu en silence.

**La forme.** Un événement est un message trié (`SequenceEventRecord`, 40 octets : lecteur, séquence,
nom interné, instant, direction, rang de la charge dans la table du plan), publié sur le canal
d'événements de l'ECS du pas (DEC-339). Les systèmes du jeu le lisent en phase `react`. Aucun rappel.

**Deux sortes d'événements, par les attributs d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`.** Chaque clé d'événement porte une marque
`audience` (`game` ou `presentation`), écrite dans le document :

- **jeu** : un événement ordinaire du monde ; il change l'état (une porte s'ouvre). Il part sur le
  serveur qui fait foi et entre dans la photo ; un client prédit le reçoit comme tout état répliqué ;
- **présentation** : un événement déclaré `#[event(presentation)]` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5). Il porte une
  `PresentationKey { source, kind, tick, rank }` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, partie 011) : `source` est l'identité stable
  du lecteur, `kind` le type d'événement de séquence, `tick` le pas, `rank` le rang de la clé dans
  l'ordre total (§3.6). Il part partout, serveur et clients. Une resimulation le réémet avec **la même
  clé** ; le consommateur (son, effets, interface) ne rejoue pas une clé déjà jouée et fond une clé
  disparue (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5). Aucun registre de clés n'est écrit ici.
`sequence.events.mute_until {player, at}` masque les clés jusqu'à un instant.

**Les commandes datées.** Chaque lecteur actif inscrit une base de temps (`TimeBase`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) :
`span_of_step` rend l'intervalle de la frise que couvre un pas. Les lignes de la courbe `run` partent
avec `DateTarget::SequenceTime` ; le registre les applique au pas qui contient leur instant, dans
l'ordre `(date, player, source, seq)` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`. Ce design n'écrit aucun ordonnanceur de
commandes.

**Essai de propriété.** `prep-film-ordre-evenements` : sur 10⁶ plages tirées au hasard, la liste émise
en avant, retournée, égale la liste émise en arrière ; un saut n'émet rien ; un tour n'en perd aucun.

### 3.7 Le transport, les lecteurs, le réseau, le son

**Le lecteur** (`sequence.player@1`, composant d'un objet de la scène de jeu ; T3D EX-2) :

| Champ | Sens | Défaut et source |
|-------|------|------------------|
| `sequence` | l'`AssetId` du document | — |
| `autoplay` | `off`, `on_world_shown`, `on_event` | `on_world_shown` (T3D S18) |
| `loops` | 0 : un passage ; n ; −1 : sans fin | 0 |
| `speed` | rapport d'entiers | 1/1 |
| `start_at` | `RationalTime` dans la frise | début de la frise |
| `end_mode` | `keep`, `restore` | `keep` en jeu, `restore` dans l'aperçu (T3D §6 : choix de l'éditeur, retenu) |
| `view` | nom de vue ; vide : la première vue locale | vide (DEC-357) |
| `priority` | entier de 16 bits, pour la table des plans | 0 |
| `cadence` | `every_step` ou `one_in(n)` | `every_step` |
| `allow_shots` | le lecteur peut prendre une vue (§3.8) | vrai |
| `blocks_player_input`, `hides_player`, `hides_hud` | interrupteurs | faux |
| `bindings` | remplacements de liaisons | aucun |

Les défauts de ces champs sont déclarés par la réflexion du composant ; §9 les liste.

**La tête** (`SequenceHead`, composant du même objet) : état (`stopped`, `playing`, `paused`), ancre
(pas et instant), vitesse, tours restants, version du plan. **Prédite et répliquée** (DEC-136) : elle
entre dans la photo du monde. Le temps d'une séquence est une fonction pure de la tête et du pas : un
client calcule le même instant que le serveur sans rien recevoir à chaque pas (EX-10).

**Le réseau (EX-10).** Le serveur fait foi : il lance, met en pause, saute. Un client arrivé en retard
reçoit la tête dans la photo initiale ; si l'écart entre son instant et celui du serveur dépasse
`sequence.net.max_correction_ms`, il saute sans événement et émet `sequence.net_corrected`. Les
événements « jeu » partent sur le serveur ; les événements « présentation » partent partout, avec leur
`PresentationKey` (§3.6, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5).

**Les commandes de transport** : `sequence.play`, `pause`, `stop`, `seek`, `step`, `shuttle`,
`play_to`, `finish` (T3D EX-5, S13 : aussi en pause), `range.set`, `speed.set`. Toutes sont des
commandes de jeu datées (`play = input`) : elles passent par la photo et se rejouent.

**Les séquences secondaires.** Un lecteur de cadence `one_in(n)` est servi par la famille
`sequence_secondary` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9) : son budget est
`frame.family.sequence_secondary.budget_permille` ; son instant reste exact, seule sa fréquence baisse.

**Le préchargement.** Les assets des sections qui commencent dans `sequence.preload.lead_s` (défaut
2 s) sont demandés au chargement (`017`) avant leur fenêtre ; un asset non résident à son heure
n'arrête rien : sa section se tait et `sequence.asset_late` est émis.

**Le son (T3D EX-15).** Les pistes de son partent par `audio.event.play` daté `SequenceTime` (020
§3.47) : la voix part à l'échantillon ; aucune dérive à corriger. En pause, la base de temps de la
séquence s'arrête et 020 suspend les voix qu'elle date.

**Le changement de scène (T3D EX-17, S19).** Pendant un changement de scène, un lancement de plus est
refusé (`sequence.scene_change_pending`).

### 3.8 Les plans et les vues

**La table des plans par vue (EX-9, Q-6, T3D EX-10).** Une ressource `ViewClaims` garde, pour chaque vue
locale, la liste des plans à l'antenne : (priorité du lecteur, ordre de départ, plan). Le premier de la
liste l'emporte ; un plan qui finit rend la vue au suivant, ou à la caméra du jeu. La vue d'un plan est
celle de sa clé, sinon celle du lecteur, sinon **la première vue locale** (DEC-357). Deux lecteurs sur
deux vues jouent sans se gêner (essai `two_views_two_shots`).

**Le fondu (EX-8, T3D S8).** Entrée et sortie en ticks, courbe du document (`hermite`, `bezier`,
`linear`, `step`). Pendant le fondu : position par interpolation linéaire en `f64`, orientation par
interpolation sphérique, grandeurs de l'objectif (`focal_mm`, `focus_m`, `f_number`) par interpolation
linéaire. Un genre de courbe inconnu est refusé à l'édition (`sequence.blend_kind_unknown`). Essai
`shot_blend_keeps_its_curve`.

**Ce que le plan écrit.**

| Modules pris | Ce que fait le plan |
|--------------|---------------------|
| sans `camera` (029) | il écrit la transformation et le `CameraLens` (024) de l'entité caméra que la vue lit (`CameraSource::Entity`, 014) |
| avec `camera` | il devient la couche `shot` du `CameraRig` de la vue (029 §3.45) ; la couche de jeu garde son état et son ressort sous le fondu (T3D S9) |
| en film | il écrit directement la caméra de la vue du travail, sans ressort |

**Le contrôleur du joueur n'est jamais touché** (T3D EX-11, S7) : le plan écrit une caméra, pas un
contrôleur.

**Visée, suivi, mise au point (T3D EX-18).** Calculés dans le même système, après l'écriture des
pistes : visée vers une liaison (orientation qui annule l'écart d'angle dans le monde), suivi d'une
liaison (position plus décalage dans le repère choisi), mise au point sur une liaison (`focus_m` = distance
à la liaison). **Aucune zone d'écran** (voie hors de US 11,508,116 B2, comme 029 §3.44).

**Les plans coupés.** `allow_shots = false` sur un lecteur l'empêche de prendre une vue ;
`sequence.shot.next` et `sequence.shot.previous` déplacent la tête au plan voisin (019 EX-43).

### 3.9 L'enregistrement, l'auto-clé, les outils de courbes

**L'enregistrement de plusieurs sources** (019 EX-42, demande de 019 §13.3). L'interface
`RecordingSource` est tenue ici : une source rend, à chaque pas, des valeurs datées pour des champs.
Sources livrées : transformation d'un objet, caméra (transformation et `CameraLens`), visibilité ; 019
livre la source « personnage » ; 020 peut livrer une source « micro ». `sequence.record.start` lance un
compte à rebours (`sequence.record.countdown_s`, défaut 3 s), puis enregistre dans une sous-séquence
neuve par source ; une nouvelle prise est une version de plus (DEC-335 Q-28). À l'arrêt, les pistes de
propriété passent par `reduce_keys`, la fonction commune de `t3dd_scene` (019 §3.37, **accordée**),
avec une métrique de valeur : un seul algorithme pour les os et les propriétés.

**L'auto-clé (019 EX-38).** `sequence.autokey.mode` (`off`, `key`, `track`, `all`) et
`sequence.autokey.scope` (`field`, `component`, `object`) sont des réglages d'**utilisateur** : jamais dans
le document (019 ANI-R26). L'interpolation par défaut d'une clé neuve est `sequence.key.default_kind`
(défaut `hermite`).

**Les outils de courbes (019 EX-39).** Tous sont des commandes sur des clés : `sequence.keys.scale`
(réécrit des instants ; aucune unité persistante, voie hors de US 8,134,558 B1),
`sequence.keys.flatten`, `sequence.keys.straighten`, `sequence.keys.reverse`,
`sequence.keys.reduce {tolerance}`, `sequence.keys.bake {rate}`, `sequence.buffer.store`,
`sequence.buffer.swap`. Un seul panneau de courbes sert tous les documents (§9, « Dans l'éditeur »).

**L'échange (T-FILM-4, T-EDI-17).** `t3dd_sequence_exchange` lit et écrit le JSON d'OpenTimelineIO
(0.18.1, Apache-2.0), écrit par nous. À l'écriture, une cadence NTSC devient le quotient
24000/1001 en nombre flottant ; à la lecture, une cadence à moins de `sequence.exchange.rate_snap`
(défaut 0,001 image par seconde) d'une cadence de télévision connue est rattrapée et **dite** dans le
rapport d'import. Ce qui ne passe pas (déformation du temps, genres inconnus) est listé.

### 3.9.1 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS, iPadOS | PlayStation | Web | Repli | État |
|-------------------|-----------------|------------------|--------------------|-------------|-----|-------|------|
| écriture des canaux par lots | workers | workers | workers | workers | fils selon la page (P8) | un worker | mesurable ici |
| entiers de 128 bits pour le temps | natif | natif | natif | natif | émulé par le compilateur | — | mesurable ici |
| monde d'évaluation de l'éditeur | oui | oui (Linux) | oui (macOS) | sans éditeur | sans éditeur | — | mesurable ici (macOS) |
| son daté | 020 | 020 | 020 | 020 | 020 | 020 | selon 020 |
| caméra de la vue | 014 | 014 | 014 | 014 | 014 | — | mesurable ici |
