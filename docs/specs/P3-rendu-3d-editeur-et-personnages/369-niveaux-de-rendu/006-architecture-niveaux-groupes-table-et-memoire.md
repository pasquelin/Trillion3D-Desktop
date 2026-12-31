# Niveaux de rendu — 3.1 à 3.8 : architecture, niveaux, groupes, la seule table, sans plafond, mémoire, machines, chemins

Index : [Sommaire et validation](004-niveaux-de-rendu-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 faits lus (163 §3.6, 010, 011)          table de politique (donnée livrée, mesurée)
        │                                          │
        ▼                                          ▼
  start_level_rule (pure) ──► défaut dérivé de `render.level` et de `render.level.<groupe>`
        │                                          │
        ▼                                          ▼
  registre des réglages (163) : sources, provenance, profils construits des déclarations levels(...)
        │  écrit à la frontière d'image, quand `013` dit « prêt » (§3.11)
        ▼
  valeurs effectives lues par chaque module ◄── plafonds de mémoire (fait dérivé, §3.7)
        │
        ▼
  mesures d'image (032, frame) ──► régulateur d'adaptation (tâche de service, §3.12)
                                         │ entrées passagères de session (R-NDR-2)
                                         ▼
                               événements, propositions (§3.14), raisons (§3.10)
```

Ce que fait `t3dd_render_levels` :

1. déclarer les sélecteurs `render.level` et `render.level.<groupe>` (quinze) ;
2. fournir la règle de départ `start_level_rule` et lire la table de politique ;
3. publier deux faits dérivés : la classe de politique (`render.levels.policy_class`) et l'enveloppe de
   mémoire (`render.levels.memory.*`) ;
4. donner à `013` la liste des valeurs atteintes par les niveaux déclarés ;
5. tenir la bascule (attente de « prêt », écriture groupée) ;
6. faire tourner le régulateur d'adaptation, la couche d'énergie et les propositions ;
7. répondre aux commandes de §9.

Il ne contient **aucune valeur de module** : les cinq valeurs de chaque réglage vivent dans la crate de
ce réglage (§3.5).

### 3.2 Module au choix ou socle (DEC-101)

`render_levels` est un **module au choix**, **actif par défaut** dans un nouveau projet qui rend une
image. Raison : tout jeu livré à des machines diverses en a besoin ; un outil sans image (serveur, cuiseur)
n'en a pas besoin.

| Cas | Ce qui se passe |
|---|---|
| projet qui ne prend pas le module | les sélecteurs `render.level*` n'existent pas ; chaque réglage garde son défaut déclaré ; les attributs `levels(...)` sont inertes (aucun profil construit) ; une commande `render.level.*` répond `module.absent` (`163`) |
| module pris, adaptation éteinte (`render.levels.adapt.enabled = false`) | aucun régulateur ne tourne ; aucune tâche de service n'est planifiée : coût nul (C-5) |
| module pris, vue figée | le régulateur dort (§3.12) |
| scène qui nomme `render.level` sans le module | la valeur est refusée au chargement avec `setting.unknown` de `163`, nom compris |

Le module dépend des modules `settings` (socle), `gpu` et `present`. Il ne dépend d'aucun module de
rendu : chaque module dépend du **mécanisme** de déclaration (`163`), pas de cette crate. Un module de
rendu éteint n'a pas de valeurs à poser ; son groupe reste listé, vide, et `render.level.table` le dit.

### 3.3 Les cinq niveaux

Le nombre et l'ordre sont **fixes** (DEC-363) : changer l'un ou l'autre changerait le sens de toutes les
tables de toutes les specs. Ce sont les seules constantes de ce design (§9, constantes).

| N° | Code | À l'écran | Intention | Départ automatique possible ? |
|:---:|---|---|---|:---:|
| 0 | `minimal` | minimal | la plus petite machine tenue ; plus petites réserves ; fonctions coûteuses éteintes ou en repli | oui |
| 1 | `low` | bas | machine modeste, portable sur batterie, petit appareil | oui |
| 2 | `medium` | moyen | défaut d'une machine inconnue (DEC-363) | oui |
| 3 | `high` | haut | machine récente à carte séparée ; plafond du départ automatique (`render.levels.auto_start_max`) | oui |
| 4 | `unbounded` | sans plafond | levée des plafonds de temps réel : film (DEC-146) et choix explicite | non, sauf réglage du projet (§3.9) |

Pourquoi le départ automatique s'arrête à `haut` par défaut : la colonne 4 des tables voisines porte des
budgets de temps de film (`image.effects.budget_ms` = 8 ms, `shadows.budget.gpu_ms` = 4 ms, `024`). Ils
ne visent pas une image tenue à 120 Hz. Le projet peut monter ce plafond (`render.levels.auto_start_max`)
pour une machine fixe connue (borne de salle, mur d'écrans) ; la table de politique le permet alors par
classe, mesure à l'appui.

### 3.4 Les quinze groupes

Un groupe = une fonction que le joueur comprend et qui a un coût propre. Chaque groupe déclare son
**goulot** (ce qui paie) et son **rang d'impact visuel** (1 : se voit le moins, baisse en premier dans
l'adaptation). Le rang est un réglage du projet (`render.levels.group.<groupe>.impact_rank`), défaut
ci-dessous (`reasoning:` ordre conseillé par les documentations publiques ; à confirmer par
`bench/niveaux-adaptation`).

| Groupe (code) | À l'écran | Domaines de réglages rangés ici | Goulot | Rang d'impact (défaut) | Adaptable en marche ? |
|---|---|---|---|:---:|:---:|
| `resolution` | résolution | `upscale.*` (bornes, mégapixels, budget) | carte | — (étage 1, `032`) | par `032` |
| `detail` | détail et distance | `render.lod.*`, `render.cull.*`, `render.dense.*`, `stream.mesh.*`, `gpu.mesh.mode` | carte, mémoire | 4 | oui |
| `textures` | textures | `stream.texture.*`, `material.texture.anisotropy`, réserves de textures | mémoire | 6 | non (mémoire) |
| `shadows` | ombres | `shadows.*` | carte | 5 | oui |
| `lighting` | lumière directe et matières | `lighting.*`, `material.*` de qualité (sous la surface, film mince, demi-précision) | carte | 8 | oui |
| `indirect_light` | lumière indirecte et reflets | réglages de la spec `370` (sondes, reflets, occlusion), `gpu.rays.mode` | carte | 7 | oui |
| `atmosphere` | ciel, nuages, brouillard, météo | `sky.*`, `fog.*`, `weather.*` | carte | 3 | oui |
| `post_image` | effets d'image | `image.*`, `camera_effects.*` | carte | 2 | oui |
| `effects` | effets et transparence | `effects.*` (particules), `transparency.*` | carte | 1 | oui |
| `vegetation_terrain` | sol et végétation | `terrain.*`, herbe, feuillage (`030`) | carte | 3 | oui |
| `characters` | personnages | cheveux, peau, tissus, `anim.*` de détail | carte, processeur | 9 | oui |
| `simulation` | physique et monde | `physics.*`, `destruction.*`, `net.body.*`, foules | processeur | 5 | seulement les réglages non marqués `simulation` |
| `audio` | son | voix, réverbération, spatialisation | processeur | 4 | oui |
| `interface` | interface | `ui.*` | mémoire | 10 | non |
| `capture` | réservé au film | réglages qui n'existent qu'aux sorties de film (`367`) | — | — | non |

Règles :

- Un réglage déclare **un** groupe (`163` §3.3, `group = "..."`), ou `group = none`. La liste est fermée :
  `163` refuse au gel un groupe inconnu (R-NDR-1, point 3).
- Un domaine peut avoir des réglages dans deux groupes (par exemple `material.texture.anisotropy` dans
  `textures`, `material.subsurface.samples` dans `lighting`) : le groupe se déclare **par champ** quand il
  diffère de celui de la structure (`163` §3.3).
- Les réglages de `gpu.mesh.mode` et `gpu.rays.mode` portent aujourd'hui `group = none` « jusqu'à ce que
  `niveaux-de-rendu` nomme ses groupes » (`010`, l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 16). Ce design les range : `detail`
  et `indirect_light` (R-NDR-4).
- Un module neuf qui ne trouve pas son groupe le demande à ce design ; il ne crée pas le sien.

### 3.5 La seule table : les cinq valeurs dans la déclaration

**La règle.** Les cinq valeurs d'un réglage s'écrivent **une fois**, dans l'attribut de sa déclaration,
à côté de son défaut. Rien d'autre ne les porte : ni fichier livré, ni section de texte, ni copie dans ce
design. La colonne « Valeur par niveau » de la spec du module est la source écrite ; la déclaration la
reprend ; l'essai `level_values_match_the_spec_table` de chaque module compare les deux (lecture du
tableau de la spec par l'outil `xtask`, comme `setting.coverage.check`).

```rust
/// Cascades of the sun shadow. The level gives the value; a player may still set it.
#[reflect(range(1..=8), unit = "cascades")]
#[setting(default = level, machine = none,
          origin = "spec: 024 §9, to_measure: bench/ombres-cascades",
          levels(minimal = 1, low = 2, medium = 3, high = 4, unbounded = 6), monotone,
          scope = track, sources = "project, platform, scene, user, session", writer = player)]
pub cascades: u8,
```

| Élément | Sens | Vérifié par |
|---|---|---|
| `levels(minimal = …, low = …, medium = …, high = …, unbounded = …)` | les cinq valeurs, dans le type du réglage ; un choix se nomme (`depth = d32f`), jamais par numéro (`NDR-R13`) ; une valeur peut être `off` pour un réglage facultatif | la dérivation `Settings` : les cinq présentes, chacune dans les bornes ; sinon ne compile pas |
| `default = level` | le défaut du réglage est la valeur du niveau effectif de son groupe ; à défaut du module (§3.2), la valeur `medium` | la dérivation : `default = level` sans `levels(...)` ne compile pas |
| `levels(..., rule)` | une valeur peut être une **règle** dérivée des faits, comme un défaut (`163` §3.3) : `high = derived(atlas_rule, reads = [...])` | la dérivation ; C-9 sur les machines synthétiques |
| `monotone` | facultatif : la valeur ne baisse jamais quand le niveau monte | `monotone_settings_never_go_down_with_the_level` |
| `adapt(step = …)` | facultatif : réglage **adaptable** par l'étage 2 (§3.12) ; seulement pour un nombre, de prise d'effet `next_boundary`, non marqué `simulation`, sans `rebuilds = pipelines` (un pas ne crée aucune variante) | la dérivation refuse `adapt` sur un réglage `simulation`, `reload`, `build` ou `rebuilds = pipelines` |
| `memory(category = "…", class = flexible | fixed)` | facultatif : le réglage est une réserve de mémoire de la carte, comptée dans l'enveloppe (§3.7) | la dérivation ; `memory_settings_declare_a_category` |

**Les profils, construits des déclarations.** Au gel, `163` construit pour chaque groupe cinq profils
(`render.level.shadows` → `minimal` … `unbounded`) à partir des attributs `levels(...)` des réglages du
groupe. Le sélecteur global `render.level` a cinq profils qui posent les quinze sélecteurs de groupe au
même nom. Le joueur choisit `bas` puis remonte les ombres : le groupe le garde (`163` §3.5).

**Le projet.** Un profil du projet de même nom remplace celui du moteur, valeur par valeur
(`163` §3.5, `extends`) ; le chargement le dit. Un nom inconnu dans un profil du projet est refusé avec le
nom (`163`). Un projet peut aussi **retirer** un niveau de son menu (`render.levels.offered`, liste) sans
le retirer du moteur : la valeur reste admise par commande, pour les bancs et le film.

**Lecture.** `render.level.table {group?, level?, setting?}` rend, pour chaque réglage : groupe, cinq
valeurs, valeur effective, source effective, et `masked_by` quand une source plus forte que le profil
cache la valeur (EX-12). C'est la « liste complète » d'EX-1, générée, jamais écrite à la main.

**Les valeurs de la résolution.** Les réglages de la fraction (`upscale.fraction.min`,
`upscale.fraction.max`, `upscale.fraction.render_megapixels`, et les autres réglages `upscale.*` par
niveau) ont leurs valeurs dans la table de `032` (partie `015`, « Les valeurs par niveau, en un coup
d'œil »). `032` en est **seul propriétaire** ; ce design ne donne aucun chiffre pour eux. Leur déclaration
reprend la table de `032` par l'attribut `levels(...)`, et l'essai `level_values_match_the_spec_table` la
compare à cette table.

Toutes les tables voisines (`010`, `014`, `015`, `016`, `017`, `024`, `026`, `027`, `028`, `030`, `032`)
entrent **telles quelles** : ce design n'en change aucune valeur (DEC-264).

### 3.5.1 Le contenu présent selon le niveau, objet par objet

**Le besoin.** Il faut pouvoir marquer un objet de la scène comme visible seulement à partir d'un
certain niveau de détail, et fixer un détail de maillage minimal selon la qualité. Un auteur pose ainsi
des débris, des petits accessoires ou des lumières d'ambiance qui n'existent pas sur une petite machine.

**Notre forme.** Un champ de composant de rendu, **`present_from`** : un `RenderLevel` et un groupe
(défaut : groupe `detail`). L'objet est **présent** quand le niveau effectif de ce groupe est au moins
`present_from`. Défaut du champ : `minimal` (toujours présent).

| Règle | Ce qu'elle garantit |
|---|---|
| Le **tri des objets à dessiner** lit ce champ avec les autres critères de visibilité | un objet absent ne coûte rien sur la carte : aucun dessin, aucune ombre, aucune entrée dans la liste de la carte |
| Un objet absent ne charge aucune ressource : la projection vers le rendu ne le publie pas, et le chargement en continu (`017`) ne le demande pas | un objet retiré a un coût nul en mémoire de la carte |
| Le champ est un **seuil de présence**, pas une valeur adaptable : l'étage 2 ne le change jamais ; il change seulement avec le niveau du groupe (bascule, §3.11) | aucun objet qui apparaît et disparaît pendant une adaptation |
| Un plancher de détail de maillage par niveau (`render.lod.min_detail`, valeur par niveau, groupe `detail`) borne le niveau de détail le plus fin permis | le détail se borne par niveau, sans champ par objet |
| Le champ et sa valeur se lisent par commande (`scene.*` de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `render.level.content {level?, group?}` : nombre d'objets présents et absents par niveau) | tout pilotable |

**Qui possède quoi.** Le tri des objets à dessiner appartient à `014` (rendu de la scène, `render.cull.*`).
Le champ `present_from` vit dans les composants de rendu de `014`. Ce design en fixe le sens et le type ;
`014` l'écrit et le lit (demande **R-NDR-11**). `render.lod.min_detail` est un réglage de `014`, ses cinq
valeurs dans sa table (même demande).

**Mesure.** Essais `absent_object_costs_nothing` (aucun dessin, aucune ressource demandée) et
`present_from_follows_the_group_level` ; banc `bench/niveaux-cout` : temps de carte et mémoire d'une
scène dense, objets marqués présents à partir de `high`, au niveau `low` et au niveau `high`.

### 3.5.2 Les branches de matière selon le niveau

**Le besoin.** Une matière doit pouvoir choisir une branche selon un niveau de qualité de matière : une
version simple sur petite machine, une version riche ailleurs.

**Notre forme.** Un **choix par niveau** dans le programme de matière : un nœud qui prend jusqu'à cinq
entrées, une par niveau (une entrée manquante reprend celle du niveau d'en dessous). Il lit le niveau
effectif du groupe `lighting`. Le choix est **résolu à la préparation**, jamais dans le nuanceur : chaque
niveau donne une variante distincte du programme, sans branche à l'exécution.

| Règle | Ce qu'elle garantit |
|---|---|
| Chaque branche **atteinte** par un niveau déclaré (§3.5, `render.levels.offered`) entre dans l'inventaire de `013` par `reached_values` | la bascule sans saccade tient (§3.11) : aucune variante de matière compilée dans une image |
| Deux niveaux qui atteignent la même branche partagent la même variante | aucune variante en double |
| Une branche jamais atteinte (niveau retiré du menu par le projet et non permis par commande) n'est pas préparée, et la préparation le dit | aucun travail inutile |
| `render.level.table {setting: "material.branches"}` liste, par matière, les branches et les niveaux qui les atteignent | tout pilotable |

**Qui possède quoi.** L'interface d'un programme de matière appartient à `015` (§3.20) ; la préparation
qui génère ses variantes à `013` et `018` (préparation des assets). Ce design fixe le sens du nœud et
la règle d'inventaire. Demande **R-NDR-12** à `015` (le nœud dans l'interface du programme), à `018`
(résolution du choix à la préparation, une variante par branche atteinte) et à `013` (ces variantes à
l'inventaire).

**Mesure.** Essais `material_branch_is_resolved_at_preparation` et
`every_reached_material_branch_is_in_the_inventory` ; `bench/niveaux-bascule` compte les variantes de
matière compilées pendant une bascule (cible 0).

### 3.6 Le niveau sans plafond

Le niveau 4 n'est pas « les plus grands nombres ». Il **lève les plafonds de temps réel** :

| Plafond de temps réel | Au niveau sans plafond | Où |
|---|---|---|
| définition interne ≤ sortie | jusqu'à 2 × par axe (`upscale.fraction.max = 32/16`) ; l'accumulateur filtre | `032` §3.37 |
| budgets de temps par module (ms) | budgets de film (colonne 4 des tables) ; une image peut durer | `024`, `015` |
| distances de vue et de détail | valeurs de la colonne 4 ; **aucun facteur multiplicatif** sur une distance | `014`, `024`, `030` |
| réserves de mémoire | plafonnées seulement par l'enveloppe (§3.7) | §3.7 |
| tirages, pas, échantillons par image | colonne 4 | modules |
| échantillons accumulés par image | **pas une valeur de niveau** : réglage du travail de film | `367` |

Règles :

- Aucun module ne lit « est-ce le niveau 4 ? » : chacun lit ses valeurs. Un artifice d'échelle (`× 10`)
  est refusé en revue (`unbounded_has_no_scale_trick` vérifie qu'aucune valeur de la colonne 4 n'est un
  multiple exact d'une constante appliquée à la colonne 3 sur tout un groupe).
- En temps réel, `sans plafond` est permis par choix explicite. L'écran du choix affiche le coût publié
  pour la classe de la machine (§3.10). Un dépassement de mémoire **fixe** est refusé avec le réglage en
  cause (§3.7).
- Le film rend son monde isolé avec `render.level = unbounded` à la portée de son étage de sortie
  (`367` §3.10). L'éditeur n'est pas touché ; rien ne se restaure (EX-20).

### 3.7 L'enveloppe de mémoire de la carte

**Le problème.** Les tables voisines donnent des réserves en Mio par niveau
(`shadows.budget.memory_mib` 16 / 64 / 80 / 192 / 384, `render.dense.resident_budget_mib`,
`effects.memory.pool_mib`, `ui.tiles.budget_bytes`…). Des réserves fixes dépassent sur petite carte
(`NDR-R7`). Le budget unique de `017` prend **ce qui reste** après les comptes non diffusés : si ceux-ci
grossissent, la mémoire diffusée s'effondre.

**La règle.** Les réserves de la carte qui dépendent du niveau se déclarent `memory(category, class)`.
L'enveloppe borne leur somme :

```text
B      = gpu.memory.budget_bytes, borné par la taille du tas lue (002 S32)
E(n)   = min( B × render.levels.memory.share[n] , render.levels.memory.cap_bytes si posé )
D      = Σ demandes des réserves déclarées (valeurs effectives du niveau, en octets)
F      = Σ planchers (valeur `minimal` de chaque réserve flexible + valeur effective des fixes)

si D ≤ E           : plafond_i = demande_i                          (rien ne change)
si F ≤ E < D       : plafond_i = plancher_i + (demande_i − plancher_i) × (E − F) / (D − F)   (flexibles)
                     plafond_i = demande_i                          (fixes)
si E < F           : plafonds = planchers ; état `below_floor`, dit ; un niveau qui monte une réserve
                     fixe au-dessus est refusé (`render_level.memory_fixed_over`)
```

| Élément | Sens |
|---|---|
| `render.levels.memory.share` | part du budget lu que les réserves dépendantes du niveau peuvent prendre ; cinq valeurs par niveau (0,30 / 0,35 / 0,40 / 0,45 / 0,60 ; `to_measure: bench/niveaux-memoire`) ; le reste va au budget diffusé de `017` et à sa marge |
| `flexible` | réserve qui fonctionne plus petite (cache d'ombres, atlas de tuiles, réserve de particules) : elle reçoit un plafond plus bas, dit |
| `fixed` | réserve dont la taille change l'image de façon discrète (taille d'une table, nombre de cascades allouées) : jamais rognée en silence |
| plafond | publié comme **fait dérivé** `render.levels.memory.<category>_bytes` ; chaque réserve déclare `fact_limit(max = "render.levels.memory.<category>_bytes")` (`163` §3.3) ; la plage du réglage se resserre sur cette machine sans changer sa déclaration |

**Quand le budget change.** `010` publie `gpu.memory.budget_bytes` relu et les événements de pression.
Un changement de fait réévalue le plan (fonction pure, hors de l'image). Un plafond qui baisse prend effet
selon la prise d'effet de chaque réserve (`024` : reconstruction hors de l'image, aucune image perdue).
L'événement `render.level.memory_trimmed` liste les réserves rognées, d'avant et d'après.

**Mémoire unifiée.** Sur une carte à mémoire unifiée (`gpu.unified_memory`), `B` est déjà le budget du
processus côté carte (Metal : taille de travail recommandée) ; aucune somme avec la mémoire du processeur
n'est faite ici : `017` additionne les deux genres contre la mémoire permise (§3.26).

**Plusieurs mondes.** Un monde d'aperçu ou de mode Play ajoute ses réserves : la somme `D` couvre tous les
mondes qui rendent sur la même carte. Un monde figé (`032` §3.19) garde sa mémoire : elle compte.

**Plusieurs cartes.** Une enveloppe par carte (`017` : un budget par appareil) ; une réserve compte sur la
carte qui la porte.

### 3.7.1 Très petite et très grosse machine (DEC-105, DEC-141)

| Cas | Ce que la règle donne |
|---|---|
| un cœur, 2 Gio de mémoire, carte intégrée de 512 Mio de budget | la table de politique ne trouve aucune ligne plus juste que la classe « petite mémoire » : `minimal` partout ; enveloppe 0,30 × 512 Mio ≈ 154 Mio ; les réserves flexibles rognées, dit ; groupes « processeur » au plus bas ; aucun régulateur si l'adaptation est éteinte par le projet |
| téléphone qui chauffe | départ par la ligne de sa classe (chaleur tenue mesurée) ; couche de chaleur qui abaisse les bornes (§3.13) |
| navigateur | départ plafonné à `moyen` ; faits regroupés : la ligne la plus prudente de la classe |
| carte séparée de 24 Gio, 32 cœurs, écran 4K à 240 Hz | départ `haut` (plafond du départ) ; enveloppe large, aucune réserve rognée ; le budget d'image de `032` suit 240 Hz ; le joueur peut choisir `sans plafond` avec son coût |
| plusieurs cartes | une enveloppe par carte ; le départ lit la carte qui rend la sortie (`gpu.adapter.choice`) |
| mur d'écrans, borne fixe | le projet monte `render.levels.auto_start_max` et écrit sa ligne de politique, mesurée sur la machine |

Les chiffres de la machine de mesure (M2 Max, mémoire unifiée) ne sont qu'un exemple de ce que la règle
donne. Aucun trait n'est supposé : tout vient des faits.

### 3.8 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| budget de mémoire de la carte | `QueryVideoMemoryInfo`, événement de changement (par `010`) | `VK_EXT_memory_budget` (par `010`) | `recommendedMaxWorkingSetSize` (par `010`) | interface de la console (par `010`) | WebGPU : limites et `device.class` | `gpu.memory.device_bytes` × `render.levels.memory.unknown_budget_share` (0,5), dit | Metal mesuré ici ; autres conçus sans être mesurés |
| signal de chaleur | mode d'énergie effectif de Windows ; Xbox : aucun (matériel fixe) | Android : marge thermique ; Linux : aucun signal commun | état thermique et mode économie d'Apple | aucun (matériel fixe) | navigateur : aucun | couche inactive, dite dans `render.level.status` | conçu sans être mesuré (macOS : mesurable) |
| source d'énergie (batterie ou secteur, fait `power.on_battery`, R-NDR-13) | état d'alimentation du système (Windows, consoles portables Xbox) ; Xbox de salon : toujours secteur | Android : état de la batterie ; Linux : alimentation du système si présente | état d'alimentation d'Apple | toujours secteur (console de salon) ; portable : interface de la console | navigateur : aucun | fait absent : aucune réévaluation, dite | conçu sans être mesuré (macOS : mesurable) |
| mesure du temps de la carte par image | horodatages (par `032` §3.39) | horodatages | horodatages | horodatages | navigateur : selon la précision donnée | étage 2 bloqué et dit ; étage 1 en `pixel_budget` | Metal mesuré ici |
| préparation des variantes de toutes les valeurs atteintes | inventaire de `013` | inventaire de `013` | inventaire de `013` | inventaire de `013` | WebGPU : inventaire de `013` | bascule en attente, dite | conçu sans être mesuré |
| départ par faits | table de politique, classe `desktop`, `laptop`, `console`, `handheld` | `desktop`, `phone`, `tablet` | `desktop`, `laptop`, `phone`, `tablet` | ligne par console | `browser`, plafond `moyen` | `render.levels.unknown_machine_level` | conçu sans être mesuré |

Une console a un matériel fixe : sa ligne de politique est une ligne exacte, mesurée sur la console. Ses
modes (fidélité, équilibré, performance) sont des **cadences** (`011`) et des **niveaux** choisis par le
projet ; ce design ne les impose pas.
