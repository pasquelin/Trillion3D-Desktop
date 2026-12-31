# Rendu de la scène — 3. Architecture … 3.12 Niveaux de détail (EX-11, Q-7, SCN-R10) (partie 1/2)
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```
 SIMULATION (pas N+1)                 IMAGE (lot d'image, workers de frame)            CARTE (image N-1)
 ────────────────────                 ─────────────────────────────────────            ─────────────────
 composants du monde                  tête de present → consommateurs des               section de la scène
 (RenderedMesh, placement)            emplacements : SceneIntake (une fois par          (une fois par sortie) :
        │                             appareil, par numéro de pas) : ajouts,            scene_upload, scene_apply
 extraction de 002-boucle-d-image/001-frame-sommaire-et-validation.md               retraits → places, quarantaine ; faits            (réserve des mobiles),
 (TransformRecord, 64 o ;             du processeur (versions, dernier                  blocks_refit
  voie de tête : disparitions)        mouvement) → interrupteurs des passes             sections de chaque vue :
 extraction du module render          graphe de rendu (012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md) :               view_setup (caméra lue
 (DrawDelta 64 o, AddedPlacement)     PlanImageTask → passes éteintes,                  à son adresse), élimination
        │                             gardées ou à enregistrer ;                         (placements à τ de la vue),
        ▼                             RecordPassesTask → seules les                     tramage ×2 → visibilité,
 emplacement de frame ──────────────▶ passes changées s'enregistrent                    pyramide, vitesse, sections
 (voies, canaux par pas)                                                                des autres modules, export
```

Quatre idées portent tout le design :

1. **La scène vit sur la carte, et le processeur ne la parcourt jamais.** Le processeur ne touche
   qu'aux **changements** (un ajout, un retrait, une matière changée), jamais à la scène entière ;
   les mouvements passent de la simulation à la carte sans que le rendu les lise sur le processeur
   (les voies de publication de `002-boucle-d-image/001-frame-sommaire-et-validation.md` sont la matière première de la carte).
2. **Tout ce qui dépend de la vue est décidé par la carte**, à partir d'un bloc de caméra lu à son
   adresse : la visibilité, le niveau de détail, la liste des paquets à tramer, le nombre et le
   contenu des dessins. Le processeur enregistre une fois les mêmes quelques commandes, que le
   graphe garde.
3. **Rien n'est refait quand rien ne change** : chaque passe a une empreinte faite des versions de
   ce qu'elle lit ; une vue dont la caméra et la scène n'ont pas bougé ne soumet aucune passe.
4. **Un seul chemin et une seule table** : tous les objets, toutes les vues, toutes les passes de
   géométrie lisent les mêmes tableaux ; il n'y a ni représentant par objet, ni commande cachée par
   objet, ni second chemin « dynamique ».

Ce découpage n'a pas de représentant de rendu par objet créé par
le jeu, pas de tableaux de scène compactés par échanges sur un fil de rendu, pas de balayage par vue
sur le processeur, pas de commande de dessin par maillage et par passe mise en cache, pas de requête
d'occlusion matérielle, pas de second chemin pour la géométrie faite à chaque image.

### 3.2 Module au choix ou socle (DEC-101)

`render` est un **module au choix**, dans la crate `t3dd_renderer` (couche 3). Il requiert `present`,
`render_graph`, `screen_pass` et `shader`, comme son manifeste l'écrit. `gpu` et `frame` viennent avec eux.

- **Pris par défaut** dans un nouveau projet des hôtes « jeu » et « éditeur » ; jamais par l'hôte
  « serveur » (aucune carte), ni par un outil sans sortie.
- **Non pris** : ses composants (`RenderedMesh`), ses commandes, ses réglages, son canal de publication
  et ses nœuds n'existent pas ; une scène qui nomme `render.rendered_mesh` le garde dans son réceptacle,
  au sens de `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (composant d'un module absent : gardé, listé, jamais perdu), et rien ne se
  dessine ; l'éditeur dit « module de rendu non choisi » dans la vue 3D.
- **Pris mais sans vue** (aucune sortie ne montre de vue 3D) : la scène ne prend ni temps ni mémoire sur
  la carte (« Tout libérer », choix du mainteneur du 2026-12-22). Aucun consommateur, aucune passe, aucun
  tableau, aucun maillage n'est gardé ; aucune image n'est demandée. Coût par image : un nœud qui lit un
  mot de résumé et rend la main. Rouvrir une vue demande un envoi complet, donc une courte attente
  (précision 16). Essai `render_without_views_costs_one_word_per_image`.
- **Éteint en marche** (`module.disable render`) : ses vues ferment leurs contributions, la scène de
  la carte est rendue par `010-carte-graphique/001-gpu-sommaire-et-validation.md` après les images en vol ; ses composants restent dans le monde.

**Sous-modules**, chacun un module au choix qui requiert `render` :

| Module | Ce qu'il apporte | Pris par défaut | Coût éteint |
|--------|------------------|-----------------|-------------|
| `render_ids` | passes d'identifiants et de composition (AOV, T-FILM-9), élimination ordonnée et déterministe, mode de référence (§3.19) | non dans un jeu ; oui dans les profils « film » et « production virtuelle » de P6e et P9c, et dans l'éditeur | aucune passe déclarée, aucun réglage, aucune commande |
| `render_diag` | vues de diagnostic (tampon de visibilité, paquets, instances, blocs, pyramide, vitesse, niveau de détail, mobiles), figer l'élimination, compteurs détaillés par passe (§3.17, §9) | oui dans l'éditeur et les builds de développement ; non dans un jeu livré | idem |
| `render_xr` | vues d'yeux par paire, stéréo en un tour, fovéation fixe par la voie du matériel (§3.8) | non ; requis par le module des casques (P2, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive)) | idem |
| `render_dense` | la hiérarchie de paquets à l'image, son format, sa résidence par groupe et sa lecture du disque, le dessin logiciel des triangles minuscules (géométrie dense, point 7) | oui dans les hôtes « jeu » et « éditeur » ; jamais l'hôte « serveur » | son code n'est pas dans le jeu livré (option de compilation) : aucune passe, aucun réglage, aucune commande |

Le manifeste de `t3dd_renderer` porte `kind = "module"` dans `[package.metadata.t3dd]` et le bloc
`[package.metadata.t3dd.module]` pour chacun des quatre modules (écrit par `rendu-L1` pour `render`,
par le lot de chaque sous-module ensuite). `t3dd_geometry` est une bibliothèque, sans clé `kind` et
sans module : elle n'a ni commande, ni réglage, ni état ; ses paramètres lui sont donnés par qui
l'appelle (le renderer, la cuisson de P4), avec leurs réglages chez l'appelant.

### 3.3 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ce qui dépend du matériel | Très petite machine | Très grosse machine | Comment le système monte |
|---------------------------|---------------------|---------------------|--------------------------|
| Mémoire de la carte | carte intégrée de 2 Gio : 10⁶ instances immobiles et une vue coûtent de l'ordre de 100 Mio (§6) ; la marge de croissance, la réserve des mobiles et les bits de paquets suivent le budget lu (`gpu.memory.budget_bytes`) ; sous pression `critical`, les bits de paquets des instances lointaines sont rendus (l'instance retombe au bit d'instance, §3.10) | carte de 48 Gio : rien ne change dans la règle ; plus de mobiles, plus de bits | les capacités se déduisent du budget lu, jamais écrites |
| Mémoire partagée ou séparée | partagée (`gpu.memory_unified`) : les voies de publication sont lues par la carte là où l'extraction les a écrites (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9) | séparée : les voies sont copiées une fois par pas, jamais par image ; la copie est une passe déclarée | le fait est lu ; deux chemins écrits |
| Cœurs du processeur | un worker : l'image du rendu tient en quelques passes courtes ; les ajouts en masse se remplissent en série | cent workers : la passe `scene_upload` découpe un ajout en masse en unités, une par bloc de places | le plan des nœuds parallèles suit `PlanInput::participants` |
| Capacités de la carte | pas de dessin indirect à compte : dessin indirect multiple, la carte met à zéro ce qui ne sert pas, puis boucle (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15) ; pas de shader de maillage : le chemin par instances de paquets ; pas d'atomiques 64 bits : rien ne change (le tampon de visibilité n'en demande pas, §3.14) ; pas d'opérations de groupe : la compaction passe par la mémoire partagée du groupe | shaders de maillage à lancement indirect, atomiques 64 bits, opérations de groupe : chemins pris si la table mesurée les dit gagnants | capacités lues au démarrage (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.6) ; table mesurée par carte (§3.13) |
| Plusieurs GPU | un appareil, une scène de la carte | **une scène de la carte par appareil**, chacune nourrie des mêmes différences ; chaque sortie rend sur l'appareil de sa fenêtre (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.4) ; aucun objet ne franchit deux appareils dans ce chantier (T-GPU-15, module éteint) | les différences publiées sont appliquées à chaque appareil qui a une vue |
| Écran à haute cadence | 60 Hz : coût par image négligeable | 480 Hz : le temps processeur du rendu, constant, vaut quelques pour cent de la période (seuil du §1 : 50 µs pour 2 083 µs) ; aucun travail par image ne dépend de la cadence | — |

Aucun trait d'une machine n'est supposé ; les chiffres de la machine de mesure ne sont que des
exemples de ce que la règle donne.

### 3.4 Ce que le jeu écrit : composants, canaux de publication, et ce que le rendu lit de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (EX-2, Q-5)

**Le composant** (déclaré par le module `render`, réfléchi par `t3dd_reflect`, documentaire au sens
de `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, chemin `render.rendered_mesh`) :

| Composant | Champs | Rôle |
|-----------|--------|------|
| `RenderedMesh` | `mesh: MeshSource` (un asset, une forme de base, ou un maillage nommé) ; `materials: MaterialSetRef` (le jeu de matières par partie, forme fixée par `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` ; vide en P3 avant lui) ; `tint: LinearRgb` (facteur de couleur, sert à la lumière provisoire) ; `layers: u32` (masque de calques de vue) ; `flags: DrawFlags` (visible, porte ombre, deux faces, occulteur, testé à l'occlusion) ; `motion: MotionHint` (`Observe`, `Still`, `Moving` : dit à l'élimination où ranger l'instance, §3.10) ; `lod: LodChoice` (biais en huitièmes de niveau, niveau forcé) ; `draw_distance: DistanceRange` (mètres, 0 = sans borne) | `authored` |

`MeshSource` : `Asset(AssetRef)` (P4 le résout en poignée de session), `Shape(ShapeDesc)` (une forme
de base de `t3dd_geometry` : boîte, sphère, plan, cylindre, cône, capsule, tore, avec ses dimensions et
ses subdivisions), `Named(NameKey)` (un maillage enregistré par commande, pour les bancs, les mires et
les outils). Le renderer ne pose aucun composant d'exécution sur l'entité : la place de l'instance vit
dans ses propres tables (§3.5).

**L'extraction du module** est un système du module, à la publication du pas (nœud 9 de `002-boucle-d-image/001-frame-sommaire-et-validation.md`
§3.7), en parallèle par blocs comme l'extraction des placements. Il lit les **marques de ligne** de
`RenderedMesh` (`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.7 : seules les lignes qui ont vraiment changé) et ses **sorties par
retrait** (le journal de structure, par la même lecture que la voie de tête de `002-boucle-d-image/001-frame-sommaire-et-validation.md`,
`StorageShare::removals_since`), et écrit dans **deux canaux** du module (`PublishChannel`, `002-boucle-d-image/001-frame-sommaire-et-validation.md`
§4), chacun d'un seul type :

- **`DrawDelta`** (64 octets, une forme générée d'une source Slang, §4) :

  | Champ | Taille | Contenu |
  |-------|-------:|---------|
  | entité | 8 | indice et génération |
  | sorte, drapeaux, sorte de source | 4 | `Add`, `Remove`, `Mesh`, `Materials`, `Flags` ; `DrawFlags` (16 bits, dont les 2 bits de `MotionHint`) ; asset, forme ou nom |
  | source du maillage | 16 | la poignée d'asset de session (8 octets), ou la forme empaquetée (sorte, subdivisions, trois dimensions en `f32`), ou la `NameKey` |
  | jeu de matières | 8 | poignée de session du jeu (`015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`) |
  | calques | 4 | masque |
  | niveau | 4 | biais, niveau forcé, réserve |
  | distance | 4 | min et max en demi-flottants |
  | teinte | 8 | trois demi-flottants et une réserve |
  | identifiant d'objet | 4 | hachage stable de l'identité de l'objet de scène (passes d'identifiants, sélection) |
  | réserve | 4 | zéro |

  La source du maillage voyage **telle quelle** : la simulation ne connaît pas le registre des
  maillages du rendu. C'est `SceneIntake` (§3.5) qui la traduit en `MeshId` par une table de
  correspondance (sans allocation à l'image ; une clé neuve lance une construction en fond, l'instance
  attend « sans maillage »).
- **`AddedPlacement`** (64 octets, la forme exacte de `TransformRecord`) : pour chaque `Add`, le
  placement global courant de l'entité, pour qu'une instance qui reçoit `RenderedMesh` sans bouger
  (un objet posé il y a longtemps) ait sa place sans attendre un mouvement.

Coût de l'extraction : rien quand aucune ligne de `RenderedMesh` n'a changé (le plan du système voit
la version du type et ne tourne pas, `004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.7) ; sinon 64 octets par ligne changée, et 64 de plus
par ajout. Le système compte aussi, par pas, **les lignes de rendu dont le placement a changé** (le
filtre `AnyRowsChanged<GlobalPlacement>` sur les lignes qui portent `RenderedMesh`, sans rien copier) et
publie ce compte dans l'en-tête du pas de `DrawDelta` : c'est le **fait processeur** « la scène vue a
bougé à ce pas », qui sert aux interrupteurs des passes (§3.17), sans lire une seule fiche de placement.

**La suite et la publication complète** (`002-boucle-d-image/004-point-de-service-et-publication.md` A21.1). Toute suite de
publications s'ouvre par une publication complète ; le renderer applique la même règle à ses canaux :
la première publication de son extraction pour un monde (premier pas, monde neuf ou remplacé, trou du
journal) est **complète** (un `Add` et un `AddedPlacement` par ligne qui porte `RenderedMesh`) et
marquée comme telle ; à sa réception, `SceneIntake` retire toute instance de ce monde qui n'y est pas.
Côté placements, un pas marqué « complet » par `002-boucle-d-image/001-frame-sommaire-et-validation.md` remplace l'état de chaque instance qu'il
nomme **sans interpolation**.

**Ce que le rendu lit des placements de `002-boucle-d-image/001-frame-sommaire-et-validation.md`** (§3.9 et §3.12 de `002-boucle-d-image/001-frame-sommaire-et-validation.md`), et ce qu'il fait de
chaque drapeau :

| Ce qui arrive | Ce que fait le renderer |
|---------------|-------------------------|
| un `TransformRecord` de la voie d'une part : une ligne dont le placement global a changé, ou qui entre ou sort d'un ensemble d'affichage (même immobile) | traduit l'indice d'entité en place (table entité → place, §3.5) ; une entité sans place (lumière, caméra) est ignorée ; si l'état est **identique au bit près** au dernier état, rien ne change (une bascule d'ensemble ne fait pas d'une instance un mobile) ; sinon l'état entre dans la réserve des mobiles (§3.6) |
| `TELEPORT` | l'état neuf remplace les états gardés : aucune interpolation à travers le saut |
| `SHEARED` | l'enregistrement linéaire de suite (demande F-R2) donne la matrice exacte ; d'ici là la décomposition polaire, comptée |
| `VANISHED` (voie de tête, avant toute part : disparition d'une entité ou retrait de son placement) | l'instance de cet indice, si elle existe, est marquée **« sans placement »** et ne se dessine plus ; sa case de mobile est rendue ; le retrait de l'instance elle-même vient de `DrawDelta::Remove`. Un indice que le rendu ne tient pas est ignoré (la règle de `002-boucle-d-image/004-point-de-service-et-publication.md` A21.2 (a)). La disparition d'un indice précède toujours la fiche de son nouvel occupant : la place de l'ancienne entité est déjà en quarantaine (`DrawDelta::Remove` du même pas), la nouvelle reçoit une autre place |
| `LATE_IN`, `LATE_OUT`, `LATE_MEMBER` (présentation tardive, `LatePresented`) | l'instance est marquée **tardive** (ou ne l'est plus) ; son placement de l'image vient alors du canal de présentation tardive (ci-dessous), jamais de l'interpolation |
| `CPU_IN`, `CPU_OUT`, `CPU_MEMBER` (`CpuInterpolated`) | **aucun effet** sur le rendu : la carte interpole par la même règle et au même instant que l'interpolateur du processeur (essai `gpu_and_cpu_interpolation_agree`, pour qu'une ancre d'interface posée au-dessus d'un objet tombe sur lui au pixel près) |
| un pas « complet » | remplacement sans interpolation (ci-dessus) |

**La présentation tardive** (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12). Pour les entités `LatePresented` (le personnage du
joueur, l'arme qu'il tient), l'étage de sortie de `present` appelle, en tête de chaque image, la
fonction d'affichage du jeu et remplit le **canal de présentation tardive** de l'emplacement. Le
renderer le lit dans son appel de consommateur (§3.5, demande F-R3) et l'écrit dans un **bloc de
l'image** `late_placements` (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.16 : une adresse dans l'anneau d'envoi, lue par les
passes, jamais copiée) : une entrée de 64 octets par entité tardive, et une petite table « place →
entrée » mise à jour aux seules bascules. Ainsi, si `present` met une entité tardive dans son
**ensemble de verrou** (`present.late_latch.set`), son nœud du verrou peut réécrire l'entrée juste
avant la soumission, comme il le fait du bloc de la caméra (demande P-R2). Coût par image :
proportionnel au nombre d'entités tardives (quelques-unes), zéro sans elles.

### 3.5 La scène de la carte : places, tableaux, mises à jour (EX-3, EX-4, EX-5, EX-8, Q-4, Q-11)

**Une scène de la carte par appareil** (`DeviceScene`), possédée par le module, partagée par toutes
les sorties et toutes les vues de cet appareil. Elle est faite de tableaux en **structure de
tableaux**, indexés par la **place d'instance** (`InstanceSlot`, un `u32` stable de l'ajout au
retrait) :

| Tableau | Par instance | Écrit quand |
|---------|-------------:|-------------|
| dernier état publié : position, parties haute et basse (`f32` × 6) | 24 o | par la carte, à l'application d'un pas qui nomme l'instance (§3.6) ; à l'ajout |
| dernier état publié : rotation (`f32` × 4) et échelle (`f32` × 3) | 28 o | idem |
| fiche fixe (`InstanceRecord`, 32 o : maillage, jeu de matières, calques, drapeaux et classe de mouvement, biais et niveau forcé, distance en demi-flottants, teinte en 10-10-10, identifiant d'objet, case de mobile ou « aucune ») | 32 o | à un `Add`, `Mesh`, `Materials`, `Flags` ; la case de mobile, par la carte |
| bloc d'élimination et rang dans le bloc | 4 o | au point de service qui range les blocs (§3.10) |

Soit **88 octets par instance** pour la scène, quel que soit le nombre de vues. L'état propre à une
vue (niveau retenu, bits de visibilité) n'est **pas** dans la scène : c'est un historique de la vue,
possédé par le graphe (§3.17). Plus une **table entité → place** (4 octets par entité de la capacité
du monde), écrite seulement aux ajouts et retraits, que la carte lit pour traduire un
`TransformRecord`, et sa copie processeur.

**Un consommateur par appareil, nourri une fois par pas, idempotent par le numéro de pas.** Plusieurs
sorties (les fenêtres de l'éditeur) et plusieurs vues regardent la même scène : rien de ce qui touche
à la scène ne se fait par sortie ni par vue. La scène tient **le numéro du dernier pas appliqué**
(processeur et carte) ; un pas déjà appliqué ne l'est jamais deux fois. Avec plusieurs appareils
(T-GPU-15, module éteint), chaque appareil a sa scène et son numéro, nourris des mêmes publications.

**Qui écrit quoi, et quand.**

1. **La prise des changements** (`SceneIntake`) se fait **dans l'image**, dans l'appel que la tête de
   `present` fait aux **consommateurs des emplacements** avant `PlanImageTask` (demande F-R3 à
   `002-boucle-d-image/001-frame-sommaire-et-validation.md` et à `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`). Il prend les tampons des deux canaux du rendu et les voies de
   placement des pas non encore appliqués sur cet appareil **par échange** contre des tampons vides
   de sa réserve (aucune copie, aucune allocation ; les voies de placement ne sont rendues à leur
   réserve qu'après le compteur des images en vol, puisque la carte les lit là où l'extraction les a
   écrites), puis, seul écrivain de l'allocateur de places :
   - un `Add` prend une place dans la file des places libres ; un lot d'ajouts prend **une plage
     contiguë d'un coup** (une écriture, quelle que soit sa taille) ; sa source de maillage est
     traduite en `MeshId` (table sans allocation ; une clé neuve part en construction, §3.7) ;
   - un `Remove` rend la place à une **quarantaine** qui ne la remet en circulation qu'après le
     compteur des images en vol (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.12) : aucune place n'est réutilisée tant que la carte
     peut encore la lire ;
   - il range la liste des changements et des pas à appliquer, avance le numéro de pas du processeur,
     et **monte la version de la scène** si un changement ou un placement de rendu (le compte de
     l'en-tête, §3.4) est arrivé.
   Coût : une prise de place par ajout isolé, une par lot ; un mot lu quand rien n'est arrivé. Le
   graphe de rendu n'a pas de nœud de plus. Une seconde sortie du même appareil, appelée à son tour
   (une seule image à la fois par appareil, `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.5), ne trouve rien de neuf.
2. **L'écriture des fiches** se fait dans la passe de copie `scene_upload`, **découpable**
   (`splittable`, `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.13) sur le nombre de changements de l'image : ses unités, en
   parallèle sur les workers de l'enregistrement, écrivent les fiches fixes et les entrées de la table
   entité → place dans les **copies processeur** des tampons de la scène (`RangeBuffer` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` :
   un par bloc de places ; chaque unité possède ses blocs, si bien qu'aucune n'écrit la copie d'une
   autre), puis en envoient les zones marquées. Une zone que l'image ne tient pas part sur les images
   suivantes (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8) : **une place dont la fiche n'est pas encore arrivée porte la valeur
   « sans maillage »** (les blocs neufs et les places rendues sont remis à cette valeur), donc n'est
   pas dessinée et n'est jamais lue à moitié. Les `AddedPlacement` y sont copiés comme des pas.
3. **Les placements** des pas pris sont appliqués **par la carte**, par la passe `scene_apply` (§3.6),
   un lancement par pas, dans l'ordre des pas.

Les passes de la scène (`scene_upload`, `scene_apply`, `blocks_refit`) sont portées **une seule fois
par contribution de sortie**, avant les sections des vues (§3.9), et **éteintes** pour une image où
`SceneIntake` n'a rien pris (un fait du processeur, §3.17).

**La capacité, sans allocation dans l'image.** Les tableaux sont faits de **blocs de la carte** de
`render.scene.block_slots` places ; ils croissent **par blocs ajoutés**, jamais recopiés (EX-5). Au
point de service, le module garde une **marge** de places libres de `render.scene.headroom_permille`
du nombre vivant (au moins un bloc), et l'ouverture d'une scène (`scene.open`) réserve d'avance le
nombre d'objets qu'elle annonce. **Une arrivée qui dépasse la marge dans une image** ne perd rien :
chaque entité en trop reçoit une **place d'attente** (une petite table de la carte, réservée de
même) ; la table entité → place porte alors « en attente, case k » ; `scene_apply` range ses
placements dans la case k ; au point de service suivant, qui agrandit la scène, la place d'attente
devient une place d'instance **avec son dernier placement**, et l'instance se dessine à l'image qui
suit. Compté (`render.scene.waiting`) ; essai `burst_beyond_headroom_loses_nothing`.

**Limites explicites (Q-11).** Une place est un `u32` (la valeur maximale est réservée à « aucune
place ») ; la vraie borne est le budget mémoire de la carte, lu. Au-delà du budget, la croissance est
refusée au point de service avec `render.scene_over_budget` (événement et statut, nombre d'ajouts
refusés), les ajouts restent en attente et sont repris quand le budget le permet : rien n'est perdu
en silence.

**L'identifiant stable (EX-8).** La clé publique d'une instance est **son entité** (indice et
génération) : c'est elle que nomment les commandes, l'éditeur et les extensions. La place est
interne et stable pour la vie de l'instance ; un retrait puis un ajout de la même entité dans un même
pas donnent une nouvelle place ; un ajout suivi d'un retrait dans la même image n'entre jamais dans la
scène, compté. L'identifiant d'objet stable (32 bits) sert aux passes d'identifiants et à la sélection
(§3.19, §3.20).

### 3.6 Les mobiles : interpolation sur la carte, par vue (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9, T-RND-43)

`002-boucle-d-image/001-frame-sommaire-et-validation.md` a décidé que **le rendu interpole sur la carte** : le processeur ne donne, par image,
qu'un nombre, l'instant affiché τ (`DisplayInstant`). Deux exigences en découlent ici : les objets
immobiles ne doivent rien en payer, et **chaque vue interpole à son propre instant** (deux fenêtres à
des cadences différentes, une capture image par image et la vue de l'éditeur ne montrent pas le même
τ). Il n'y a donc **pas d'« état affiché » unique par instance** : la scène garde des états **publiés**,
datés par leur pas, et chaque vue en tire le sien.

**La réserve des mobiles** (`MoverPool`, une par appareil). Une instance dont un pas publie un état
**différent** de son dernier état entre dans la réserve ; elle y tient ses **K derniers états publiés**
avec leur numéro de pas (56 octets chacun : 52 d'état et 4 de pas). K se lit des cadences
(`render.movers.states`, défaut `auto` : le nombre de pas par image de la sortie la plus lente plus
deux, au moins 3) : ainsi l'instant τ de toute vue, et le τ de l'image d'avant de cette vue, tombent
toujours entre deux états gardés. Elle **sort** de la réserve quand son dernier état a K pas sans
qu'un pas neuf la nomme : ses états sont alors tous égaux, son dernier état reste dans la scène, et
aucune vue ne peut plus l'interpoler autrement. La réserve est un tableau de la carte de
`render.movers.capacity` cases, et une file de cases libres sur la carte (prise et rendu par atomiques :
l'ordre des cases ne change aucun pixel).

**Les passes** :

- `scene_apply` (section de la scène, une fois par appareil, §3.5) : pour chaque pas pris, **dans
  l'ordre des pas** (un lancement par pas ; à 120 pas pour 60 images, deux), chaque enregistrement
  trouve sa place, compare son état au dernier (égal au bit près : rien), prend ou garde une case de la
  réserve, pousse l'état et son pas dans l'anneau de la case, écrit le dernier état dans la scène, et
  marque le bloc d'élimination de l'instance si elle est rangée dans un bloc (§3.10). Un pas
  « complet » ou un `TELEPORT` remplit l'anneau de l'état neuf. Une case manquante (réserve pleine) :
  l'instance prend le dernier état sans interpolation, comptée (`render.movers_pool_full`) ; le point de
  service agrandit la réserve. Idempotente par le numéro de pas.
- **Dans chaque vue**, l'élimination des instances (§3.10) calcule, pour une instance mobile visible, son
  placement **à l'instant τ de la vue** (lu dans le bloc de la vue) entre les deux états qui
  l'encadrent (position en deux flottants : partie haute et partie basse interpolées séparément ;
  rotation par interpolation sphérique ; échelle linéaire ; matrice cisaillée colonne par colonne), et
  **à l'instant τ de l'image d'avant de la vue** (gardé dans l'historique de la vue, §3.17), pour la
  vitesse ; elle les écrit dans la liste transitoire des instances visibles de la vue. Une instance
  immobile se lit dans la scène, sans calcul. Une instance **tardive** (§3.4) se lit dans le bloc
  `late_placements`.
- La **vitesse** (§3.15) lit ces deux placements pour un pixel d'une instance mobile ; pour une
  instance immobile, la seule caméra bouge.

Le coût processeur par image est **constant** (le τ de chaque vue, dans son bloc), sur mémoire partagée
comme séparée ; le coût de la carte suit le nombre de mobiles visibles, jamais le nombre d'instances.
`002-boucle-d-image/001-frame-sommaire-et-validation.md` laisse à P3 la mesure du seuil sous lequel interpoler sur le processeur coûterait moins :
`bench/rendu-mobiles` mesure de 10³ à 10⁶ mobiles, et peut faire de
`frame.interpolation.render_path = auto` une règle à seuil.

**Le cisaillement exact.** `002-boucle-d-image/001-frame-sommaire-et-validation.md` publie une ligne cisaillée par sa décomposition polaire la plus
proche, avec le bit `SHEARED`, et renvoie ici la forme exacte. Ce design demande (F-R2) qu'une ligne
cisaillée soit suivie, dans la même voie, d'un **enregistrement linéaire de suite** de 64 octets (la
matrice 3 × 3 en `f32`, 36 octets, et l'entité) ; le renderer garde ces matrices dans une **table
creuse** (case par instance cisaillée), interpolée colonne par colonne. D'ici l'amendement, la
décomposition polaire sert, comptée (`render.scene.sheared_approximated`).

**Précision loin de l'origine (D12, T-MON-2).** Les positions restent en deux flottants (partie haute,
partie basse) jusque dans les shaders ; la caméra aussi (§3.8). Toute position que lit une passe est
calculée **relative à la caméra** en soustrayant d'abord les parties hautes, puis les basses : exacte au
millimètre à 10⁷ m de l'origine (essai `relative_position_is_millimetric_at_1e7_m`, la vérité calculée
en `f64`). C'est la forme d'un rendu relatif à la caméra (soustraction avant toute
autre transformation) ;
ici le coût de la double précision émulée se borne à cette soustraction, une fois par instance.

### 3.7 Les maillages : format de paquet, formes de base, enregistrement (`t3dd_geometry`, T-RND-2)

**`t3dd_geometry`** est une bibliothèque Rust **à nous** (DEC-146 : le découpage en paquets et le
simplificateur sont à nous ; meshoptimizer ne sert que d'étalon dans un banc). Elle prend un maillage
indexé (`MeshData` : positions, normales, tangentes, coordonnées de texture, couleurs, parties avec
leur emplacement de matière) et rend un **maillage construit** (`BuiltMesh`) : ses niveaux, ses
paquets, ses sommets quantifiés, ses bornes. Elle tourne hors de l'image : au point de service du
renderer (une tâche de fond par maillage enregistré), à la cuisson de P4 (même code, même format),
et dans les essais.

**Le format de paquet, figé tôt** :

| En-tête de paquet (`MeshletHeader`, 64 octets) | Taille |
|------------------------------------------------|-------:|
| sphère englobante (centre relatif au maillage, rayon) | 16 |
| cône de faces arrière (axe octaédrique sur 2 × 8 bits, seuil sur 8 bits) et drapeaux (déformé après coup, deux faces, découpé) | 4 |
| début des sommets, début des triangles | 8 |
| nombre de sommets, nombre de triangles, emplacement de matière de la partie | 4 |
| origine du paquet dans la grille du maillage (3 × `i32`) | 12 |
| erreur propre, erreur du parent (`f32` chacune, cumulée vers la racine : leçon D-3 de Trillion3D) | 8 |
| groupe (0 hors hiérarchie ; le groupe dont le paquet est un enfant, `NO_GROUP` pour une racine ; géométrie dense), page (réservé à P10) | 8 |
| borne de déplacement (demi-flottant, pour la déformation après coup, T-ANI-11), les trois largeurs de position du format la géométrie dense (bits 16 à 30) et un bit de réserve (géométrie dense) | 4 |

- **Triangles** : trois indices locaux de 8 bits par triangle, empaquetés ; au plus
  `render.meshlet.max_triangles` triangles (défaut **à mesurer** entre 64, 96, 124 et 128 ; borne
  dure 128, ce que tient le champ du tampon de visibilité, §3.14) et `render.meshlet.max_vertices`
  sommets (défaut à mesurer, 64 ou 128 ; borne 256, ce que tient un indice local de 8 bits). Les
  fabricants ne s'accordent pas : NVIDIA conseille 64 sommets et 126 triangles
  (https://developer.nvidia.com/blog/advanced-api-performance-mesh-shaders/), AMD 128 sommets et
  256 triangles (https://gpuopen.com/learn/mesh_shaders/mesh_shaders-optimization_and_best_practices/) ;
  la borne de 128 triangles **exclut le choix d'AMD**, comme le font les hiérarchies publiées (128
  triangles au plus) : c'est un choix déclaré, et `bench/rendu-chemins` mesure 64 à 128.
- **Positions** : quantifiées sur une **grille propre au maillage**, de pas 2^−e mètre, e choisi par
  la précision voulue (`render.mesh.position_precision_m`, leçon D-20 de Trillion3D) ; chaque sommet
  est stocké en trois entiers de 16 bits relatifs à l'origine du paquet, dans la grille. Comme la
  grille est celle du maillage, deux paquets voisins quantifient un sommet partagé à la même valeur :
  **aucune fissure** (la condition que posent Kuth et al., *Towards Practical Meshlet Compression*,
  2024, https://arxiv.org/abs/2404.06359, pour leur quantification « alignée et sans fissure » des
  attributs dans la plage locale du paquet ; leur codec d'indices et ses chiffres sont une autre
  affaire, tranchée par `bench/geometrie-paquets`).
- **Un paquet qui dépasse 16 bits** (son étendue fait plus de 65 535 pas de grille) : le découpeur le
  **coupe** en paquets plus petits, la grille restant celle du maillage ; si un **seul triangle**
  dépasse (un triangle de plus de 6,5 m à 0,1 mm de pas), la grille de tout le maillage passe au plus
  petit pas en puissance de deux qui le tient, et la perte de précision est dite au rapport de
  construction (`geometry.precision_lowered`, avec le pas obtenu). Jamais un sommet tronqué. Essai
  `oversized_meshlet_is_split_or_its_grid_coarsened`.
- **Normales et tangentes** : codage octaédrique sur 2 × 16 bits (signe de la tangente à part) ;
  **coordonnées de texture** : deux demi-flottants, ou deux entiers de 16 bits relatifs à la plage du
  paquet quand elle dépasse la précision d'un demi-flottant ; le jeu d'attributs est dit par
  l'en-tête du maillage. **Aucune disposition de sommets** dans un pipeline : les shaders lisent les
  sommets par indice (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.7, `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.4).
- **Construction** : notre découpeur regroupe les triangles par adjacence et par proximité, sous les
  deux bornes, en visant des paquets pleins (le remplissage moyen est publié), et calcule sphère,
  cône et boîte. `bench/geometrie-paquets` le compare à meshoptimizer 1.0, dont la page de version
  dit que ses découpeurs « sont maintenant plus rapides et, pour le découpage spatial, produisent des
  paquets de meilleure qualité pour les paquets bornés par les sommets », que `partitionClusters`
  partitionne mieux les paquets disjoints, et que la bibliothèque est sous licence MIT
  (https://meshoptimizer.org/v1, lue le 2026-12-11), sur le temps de construction, le remplissage, la
  tenue des sphères et des cônes, et l'efficacité de l'élimination qu'ils donnent sur la carte ; un
  écart en notre défaveur au-delà du bruit est un défaut à corriger (DEC-130).
- **Niveaux de détail** (lot `geometrie-niveaux`) : notre simplificateur (quadriques avec attributs,
  bords de coupe verrouillés, coût de disparition des parties minces : leçons D-1, D-3, D-4 de
  Trillion3D) produit une chaîne de niveaux discrets ; l'erreur de chaque niveau est **monotone**,
  vérifiée à la construction, et un maillage qui ne l'est pas est refusé avec son niveau
  (`geometry.error_not_monotone`).
- **La hiérarchie de paquets** (lot `geometrie-hierarchie`), servie à l'image par `render_dense`, dans le
  format la géométrie dense (géométrie dense ; d'abord une préparation de P10, §13.2) : `t3dd_geometry` construit aussi, à la cuisson, le graphe de paquets d'un maillage (groupes de
  paquets voisins simplifiés en gardant leurs bords, erreurs cumulées vers la racine) dans le même
  format d'en-tête ; **le sous-module `render_dense` s'en sert à l'image** (géométrie dense). Étalon : `clusterlod`, la bibliothèque
  d'un seul fichier livrée avec meshoptimizer 1.0, qui « met en œuvre un niveau de détail continu en
  générant une hiérarchie de paquets » (https://meshoptimizer.org/v1 ; licence MIT écrite dans l'en-tête
  du fichier, lue le 2026-12-11) ; zeux.io y rapporte 1,64 milliard de triangles construits en 2 min 35 s
  à 3 min 20 s sur 16 cœurs (https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/). Outil du
  banc seulement, jamais une dépendance (DEC-146).
- **Formes de base** : boîte, sphère, plan, cylindre, cône, capsule, tore, faites par
  `t3dd_geometry` à partir de leurs dimensions et subdivisions, puis découpées comme tout maillage :
  ce sont les formes du premier lot, et celles que l'éditeur place aujourd'hui.

**L'enregistrement d'un maillage** (renderer). Un `MeshKey` nouveau (une forme, un nom, un asset
prêt) lance une tâche de fond de construction ; son résultat est écrit dans la **réserve de
géométrie** de l'appareil (trois `RangeBuffer` : en-têtes, sommets, triangles ; une plage par
maillage) au point de service, et le maillage reçoit son `MeshId` et sa fiche (niveaux, plages,
bornes, erreurs). Une instance dont le maillage n'est pas prêt **ne se dessine pas**, comptée
(`render.mesh.pending`), et se dessine dès l'image qui suit son arrivée ; l'image n'attend jamais.
Un maillage n'est rendu à la réserve qu'au dernier propriétaire parti, après le compteur des images
en vol (D-14 de Trillion3D : le partage se fait par le contenu, jamais par l'adresse). L'état de
résidence est **par maillage**, partagé par toutes ses instances (proposition EX-17 de Trillion3D).


#### Règles de réalisation du premier lot de géométrie

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.1** **Les mots de l'en-tête de paquet** (§3.7, `shaders/meshlet.slang`). Chaque champ est un mot de
   32 bits ou un vecteur de tels mots, pour que les trois API le lisent de même (aucune n'est tenue
   d'avoir des types de 8 ou 16 bits dans un tampon : DXIL n'a pas de type de 8 bits). Les 4 octets
   « cône et drapeaux » sont un mot : axe octaédrique 2 × 8 bits (bits 0 à 15), borne du sinus du
   cône sur 8 bits (code sur 255, arrondi vers le haut ; 255 : jamais éliminé en bloc ; bits 16 à
   23), drapeaux (bits 24 à 31). Les 4 octets « nombres et emplacement » sont un mot : nombre de
   sommets **moins un** (8 bits, 1 à 256), nombre de triangles moins un (8 bits), emplacement de
   matière (16 bits). La borne de déplacement est un demi-flottant dans la moitié basse de son mot.

**R1.2** **Le test du cône**, écrit avec le format : un paquet est vu de dos en entier depuis la caméra
   `c` quand `dot(d, axe) > |d|·s + r·(1 + s)`, `d = centre − c`, `r` le rayon de la sphère, `s` la
   borne du sinus. L'axe est la moyenne des normales unitaires ; `s` est mesuré depuis l'axe **tel
   que la carte le décode** (8 bits), donc l'arrondi de l'axe est compris. Un triangle d'aire nulle
   ne compte pas (il n'est jamais vu). Essai `bounds_and_cones_are_conservative`.

**R1.3** **Les drapeaux** : le bit 0 dit « découpé » : le paquet s'est fermé, ni plein ni dernier de sa
   partie, **alors qu'un triangle refusé pour l'étendue de 16 bits y aurait encore tenu par les
   nombres** (ses sommets à ajouter sous la borne, mesurés à la fermeture ; décision de l'agent qui
   conduit, 2026-12-14). Un refus pour l'étendue d'un triangle qui ne tiendrait plus par les
   nombres à la fermeture ne le pose pas ; essai `split_flag_says_the_span_closed_the_meshlet`,
   un cas de chaque sorte ; « déformé après coup » et « deux
   faces » n'ont pas encore de bit : rien ne les écrit en `geometrie-L1` ; le lot qui les écrit
   (`rendu-mobiles` ou celui de la déformation, et la matière à deux faces) prend les bits 1 et 2.

**R1.4** **L'enregistrement d'un sommet**, en mots de 32 bits : deux mots de position (trois décalages de
   16 bits, puis 16 bits de drapeaux du sommet, dont le **signe de la tangente**, bit 0) ; un mot de
   normale, un mot de tangente (octaédriques 2 × 16 bits, codage **précis** : des quatre codes
   voisins, celui dont la direction décodée est la plus proche) ; un mot par jeu de coordonnées de
   texture ; deux mots de couleur. `AttributeSet` dit les attributs présents, `VertexLayout` la
   place de chacun.

**R1.5** **Les couleurs de sommet**, que le §3.7 ne dit pas : quatre demi-flottants linéaires (rouge,
   vert, bleu, alpha), au-delà du plus grand demi-flottant ramenées à lui.

**R1.6** **Les coordonnées de texture « relatives à la plage du paquet »** : la plage ne tient pas dans
   les 64 octets de l'en-tête. Elle vit dans un tableau à part du maillage construit, `uv_ranges`
   (`UvRange { min: [f32; 2], scale: [f32; 2] }`, une par paquet et par jeu ainsi rangé ; la valeur
   est `min + code × scale`). **Comme les positions, ces plages sont sur une grille commune au jeu,
   pour tout le maillage** : un pas en puissance de deux par coordonnée (le plus fin qui met la plus
   large plage d'un paquet dans 16 bits, et toute valeur du jeu sous 2²⁴ pas), un début de plage
   multiple du pas ; la carte calcule `min + code × scale` exactement en simple précision, et un
   sommet que deux paquets partagent revient à la même valeur depuis les deux : **aucune fissure de
   texture** (essai `shared_vertices_decode_the_same_texture_coordinates`). Le choix, que le §3.7 laisse à « quand elle dépasse la précision d'un
   demi-flottant », est fait **jeu par jeu, pour tout le maillage, par la plus petite erreur
   maximale** mesurée sur ses sommets : demi-flottants, ou 16 bits sur la plage du paquet (égalité :
   demi-flottants, sans tableau). Aucun réglage : la règle compare deux erreurs. Essai
   `texture_coordinates_take_the_storage_that_loses_least`. Au plus huit jeux (`MAX_UV_SETS`, le
   masque des jeux rangés sur un octet).

**R1.7** **Les erreurs au premier niveau** : erreur propre 0, erreur du parent `+∞` (aucun niveau plus
   grossier) ; `geometrie-niveaux` les écrit ensuite.

**R1.8** **La couture de `geometrie-niveaux`** : `LodParams` et le champ `lod` de `BuildParams` (§4) ne
   sont pas écrits par `geometrie-L1` (ils seraient sans effet, donc du code mort) ; `geometrie-niveaux`
   les ajoute. La table des coutures du §14 doit donc nommer, pour ce lot, **`G/src/input.rs`** (le
   champ `lod` de `BuildParams`) et **`G/src/build.rs`** (l'appel de la chaîne de niveaux après le
   premier niveau), en plus de `G/src/lib.rs`.

**R1.9** **Le sens des faces** : aucun design ne le fixait ; `MeshData` le dit : la face avant est celle
   d'où les trois coins tournent dans le sens inverse des aiguilles d'une montre, normale
   `(b − a) × (c − a)` ; les formes de base le suivent (essai `each_basic_shape_builds_outward`).

**R1.10** **Ce que la construction refuse ou écarte** : les codes `geometry.*` du §9 sont complétés
    (`indices_not_triangles`, `index_out_of_range`, `attribute_length_mismatch`, `too_many_uv_sets`,
    `part_out_of_range`, `not_finite`, `direction_zero`, `precision_out_of_range`, `shape_invalid`,
    `too_large`) ; un triangle dont deux coins sont le même sommet est écarté et compté au rapport ;
    un tore dont le tube est aussi large que l'anneau est refusé.

**R1.11** **La grille relevée** a deux causes, dites au rapport (`CoarseningCause`) : un triangle de plus
    de 65 535 pas (§3.7), et un maillage qui s'étend à plus de 2³¹ − 1 pas de son origine (l'origine
    du paquet est sur 32 bits) ; essai `oversized_meshlet_is_split_or_its_grid_coarsened`.

**R1.12** **La structure générée** : `shader_build.bindings.generate` écrit `src/shaders/generated.rs`
    depuis `shaders/manifest.toml` et `shaders/meshlet.slang` (spec 013, `shader-build-L1`), avec
    `LAYOUT_HASH`. Personne ne la change à la main : `shared_structs_match_their_slang_source` et
    `generated_files_follow_the_hash_of_their_sources` la comparent à sa source.

**R1.13** **La conversion en demi-flottant vit dans `t3dd_math`** (DEC-072 : les maths viennent du socle,
    et de là seulement). Le lot l'écrivait une deuxième fois, après celle, privée, du moteur de
    référence de `t3dd_gpu` (`reference/execute.rs`, l'effacement d'une texture de demi-flottants).
    Elle devient le module public `t3dd_math::half` (`to_half`, `from_half`, `F16_MAX`), employé
    par les deux crates ; ses essais (l'aller-retour des 65 536 valeurs, l'arrondi au plus proche
    pair, les sous-normaux, l'infini, NaN) y vont avec elle. **Exception de fichier** de
    `geometrie-L1`, hors de sa crate : `crates/t3dd_math/src/half.rs` (nouveau),
    `crates/t3dd_math/src/lib.rs` (le module déclaré), `crates/t3dd_gpu/Cargo.toml` (la dépendance
    à `t3dd_math`, absente de toute signature publique), `crates/t3dd_gpu/src/reference/execute.rs`
    et `execute/tests.rs` (la copie privée retirée). Aucun résultat ne change : les deux écritures
    donnaient les mêmes bits. La dépendance neuve `t3dd_gpu` → `t3dd_math` (socle vers socle, sans
    cycle) est couverte par DEC-072 ; la retouche de `t3dd_gpu` est faite par cette exception de
    fichier nommée, **validée** par l'agent qui conduit le 2026-12-14 (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `062-le-moteur-de-reference-prend-la-conversion-en-demi-flottant` (archive)). **Avec elle,
    par la même exception**, passent dans `t3dd_math` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire` (archive)) : le codage
    octaédrique (`t3dd_math::octahedral`, `crates/t3dd_math/src/octahedral.rs`, déplacé de
    `t3dd_geometry` avec ses essais), la normale et l'aire d'un triangle (`t3dd_math::triangle`,
    `src/triangle.rs`, et la dimension `TRIANGLE_CORNERS` dans `src/fixed.rs`, que
    `t3dd_geometry` réexporte), les vecteurs en 64 bits (`t3dd_math::double`, `src/double.rs` ; la
    décomposition polaire de `src/stored.rs` prend son produit scalaire, sa copie privée
    retirée). `t3dd_geometry` n'écrit plus aucune de ces maths. **`f16`** : pas stable dans Rust
    1.100.0 (E0658 ; https://github.com/rust-lang/rust/issues/116909, encore ouvert, lu le 2026-12-14) ; la
    crate `half` 2.7.1 (MIT OR Apache-2.0) n'apporte que de la vitesse, hors de tout chemin d'image,
    au prix d'une dépendance : notre conversion, essayée au bit près, est gardée, `t3dd_math::half`
    restant la seule porte (raison complète : `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire` (archive), point 1).

**R1.14** **Le poids de la dispersion des normales** (réglage neuf `render.meshlet.cone_weight`, flottant,
    défaut **0,5**, bornes 0 à 1, sans unité, portée projet, prise d'effet au rechargement : les
    maillages se reconstruisent en fond ; `BuildParams::cone_weight`). Entre deux triangles qui
    ajoutent autant de sommets, le découpeur prend celui de moindre coût
    `(1 − w)·d/ρ + w·|n − a|` : `d` la distance de son centre au centre du paquet, `ρ` le rayon d'un
    disque de `max_triangles` triangles d'aire moyenne de la partie, `|n − a|` la corde entre sa
    normale et la normale moyenne du paquet (de 0 à 2, à peu près l'angle tant qu'il est petit, donc
    qui croît comme `d/ρ` sur une surface courbe). **`w = 0` rend l'ordre par la distance seule**
    (le comportement d'avant). Provenance du défaut : meshoptimizer pondère de même la dispersion
    des normales (`cone_weight`, 0,25 conseillé quand on élimine par cônes, pour **son** score,
    multiplicatif ; https://github.com/zeux/meshoptimizer, README, « Clusterization » ; version 1.0,
    https://meshoptimizer.org/v1) ; sur **notre** score, additif, l'essai
    `cone_weight_narrows_the_cones` montre des cônes plus étroits à 0,5 et à 0,75 sur un tore et une
    surface ondulée, et l'effet de 0,25 y est mêlé : 0,5 est le point de départ, **à mesurer** par
    `bench/geometrie-paquets` (taux d'élimination par cônes sur la carte contre nombre de paquets).
    Code `geometry.cone_weight_out_of_range` pour une valeur hors de [0, 1].

**R1.15** **La borne des formes de base** (réglage neuf `render.mesh.max_shape_triangles`, entier, défaut
    **2²⁴ = 16 777 216** triangles, bornes 12 (une boîte) à 2³² − 1, portée projet, prise d'effet
    immédiate pour la forme suivante ; `BuildParams::max_shape_triangles`). Les subdivisions d'une
    forme sont des `u16` sans plafond : une sphère de 65 535 segments ferait 4,3 × 10⁹ triangles et
    demanderait des dizaines de Gio avant toute erreur. Les nombres de sommets et de triangles sont
    calculés **avant toute allocation** ; au-delà de la borne, `geometry.shape_invalid` ; des
    sommets ou des indices au-delà de 32 bits, `geometry.too_large` ; une borne sous 12, les
    triangles d'une boîte, est refusée par la vérification des paramètres
    (`geometry.max_shape_triangles_out_of_range`). `build_shape` vérifie les paramètres **avant**
    de compter ou de faire la forme (essai
    `shape_parameters_are_checked_before_the_shape_is_made`). Provenance du défaut : deux
    écrans 4K à un triangle par pixel (2 × 8,3 × 10⁶) ; une forme de base n'en montre jamais plus,
    et le maillage construit tient alors en moins d'un Gio. Essai
    `shapes_too_finely_cut_are_refused_before_anything_is_allocated`.

**R1.16** **Les vecteurs en 64 bits** : la demande à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` qu'écrivait ce point est sans objet. Les
    opérations sont dans `t3dd_math::double`, par l'exception du R1.13 et `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire` (archive) ;
    `src/vector.rs` est retiré de `t3dd_geometry`.

**R1.17** **Les bornes comme la carte les lit** : sphères, cônes et boîte du maillage sont calculés sur la
    position que la carte décode, `(origine + décalage) × pas` en simple précision. (Une coordonnée
    tirée d'une position de 32 bits sur une grille en puissances de deux garde au plus 24 chiffres
    significatifs : elle tient exactement dans un flottant de 32 bits, même au-delà de 2²⁴ pas ; le
    calcul suit tout de même la lecture de la carte, et l'essai `bounds_hold_past_2_to_the_24_steps`
    le tient à 30 km de l'origine.)

**R1.18** **Piste pour `bench/geometrie-paquets` : l'ordre des triangles et des sommets dans un paquet.**
    meshoptimizer 1.0 réordonne chaque paquet pour la localité (`meshopt_optimizeMeshlet`), et
    zeux.io montre que cet ordre compte pour le tramage sur certaines cartes (« Meshlet triangle
    locality matters », 2024, https://zeux.io/2024/04/09/meshlet-triangle-locality/). Le banc mesure
    sur la carte un réordonnancement à nous contre l'ordre de croissance d'aujourd'hui ; s'il gagne
    au-delà du bruit (DEC-130), il entre au format dans le texte de ce design (l'ordre ne change pas la
    disposition, seulement le contenu).

**R1.19** **`t3dd_geometry` n'a pas de clé `kind`** (§3.2 corrigé) : `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ne connaît que `socle`,
    `module` et `tool` ; une crate sans `kind` est une bibliothèque, comme `t3dd_gpu`. La phrase du
    §3.2 « `t3dd_geometry` est une bibliothèque (`kind = "library"`) sans module » se lit
    « `t3dd_geometry` est une bibliothèque, sans clé `kind` et sans module », et la ligne de
    `docs/regles/16-decoupage-en-crates.md` et `tools/crates.tsv` du §13.6 perd « manifeste `kind = "library"`
    pour `t3dd_geometry` » ; la ligne `geometrie-L1` du §14 perd « manifeste `kind = "library"` ».

**R1.20** **`t3dd_collections` n'est pas employé** par `t3dd_geometry` : le §10 la nommait ; la crate
    dépend de `t3dd_math`, `t3dd_base` et `bytemuck` seulement (ses tables sont des `Vec` indexés,
    aucune table de hachage).

**R1.21** **Les sources des bornes** (DEC-313, lues le 2026-12-14).
    - **La sphère** : le plus petit de deux candidats, la sphère centrée sur la boîte et celle de
      Ritter (J. Ritter, « An Efficient Bounding Sphere », *Graphics Gems*, 1990 ; décrite à
      https://en.wikipedia.org/wiki/Bounding_sphere, « Ritter's bounding sphere »). Plus serrées :
      la plus petite sphère exacte (Welzl, 1991 ; le *Miniball* de Gärtner,
      https://people.inf.ethz.ch/gaertner/subdir/software/miniball.html) et la sphère « extremal
      points optimal sphere » de Larsson (2008), qui règle vitesse contre justesse. **Piste pour
      `bench/geometrie-paquets`** : le rayon gagné (donc les paquets éliminés en plus sur la carte)
      contre le temps de construction, sur le corpus du banc ; la plus serrée entre si elle gagne
      au-delà du bruit (DEC-080, DEC-130).
    - **Le test du cône** : dérivé ici (R1.2) d'une borne de l'angle entre les normales et
      l'axe ; l'élimination en bloc des paquets vus de dos par un cône de normales est celle de
      G. Wihlidal, « Optimizing the Graphics Pipeline with Compute », GDC 2016
      (https://www.gdcvault.com/play/1023109/Optimizing-the-Graphics-Pipeline-With), et de
      meshoptimizer (`meshopt_computeMeshletBounds`, README, « Clusterization »,
      https://github.com/zeux/meshoptimizer) ; notre forme borne la sphère entière plutôt qu'un
      sommet du cône, et mesure la borne sur l'axe tel que la carte le décode.


#### Règles de réalisation des canaux de l'extraction et de `SceneIntake`

Chaque règle porte un identifiant stable `R2.n`, cité par les autres parties.

**R2.1** **Une valeur par ligne, au plus** (§3.4, `MOST_PER_ROW = 1` pour `DrawDeltas` et pour `AddedPlacements`). **La règle** : une ligne qui reçoit `RenderedMesh` (une ligne neuve pour le rendu) donne **un seul `Add`**, qui porte tout `RenderedMesh` (source du maillage, matières, drapeaux, calques, niveau, distance, teinte, identifiant) ; une ligne dont `RenderedMesh` a changé donne **une seule valeur**, de sorte **`Changed`**, qui porte aussi tout `RenderedMesh` : les sortes `Mesh`, `Materials` et `Flags` d'aujourd'hui deviennent cette seule sorte, qui remplace tout l'état de l'instance ; une ligne donne au plus un `AddedPlacement`, avec son `Add`. **Les retraits** (`Remove`, lus dans le journal de structure) **vont dans la case de tête** de l'écrivain (`PER_REMOVAL = 1`), après l'en-tête du pas, jamais dans une case de bloc ; un retrait d'une entité que le rendu ne tient pas (le journal ne filtre pas les types) est ignoré par `SceneIntake`, comme un index qu'il ne tient pas (§3.4). **Aucun en-tête de bloc** : la longueur d'une voie dit combien de valeurs elle tient. **La forme déclarée** : `DrawDeltas` : `MOST_PER_ROW = 1`, `PER_REMOVAL = 1`, `HEAD = 1` ; `AddedPlacements` : `1, 0, 0`. **Essai** au lot `rendu-L1` : `a_rendered_row_gives_one_value` (une ligne neuve, et une ligne dont la source, les matières et les drapeaux changent au même pas, donnent chacune une seule valeur ; un retrait va dans la tête ; faute posée : une valeur par champ changé)

**R2.2** **La source du maillage gardée à côté de la fiche** (§3.5) : un `Changed` porte la source du maillage même quand elle n'a pas bougé ; pour ne pas chercher sa clé dans la table des maillages à chaque `Changed`, `SceneIntake` garde, **par place d'instance**, **la source seule** reçue au dernier `Add` ou `Changed` (16 octets, alignée sur 8 octets : aucun remplissage), dans une table du processeur faite par blocs avec la table entité → place (`render.scene.block_slots` places, grandie au point de service, sans allocation à l'image) ; **le `MeshId` n'y est pas répété** : la fiche fixe le porte déjà (`InstanceRecord`, champ « maillage »), lu dans sa copie processeur. Un `Changed` dont la source est la même au bit près reprend le `MeshId` de la fiche sans recherche ; seule une source neuve est cherchée (et, inconnue, part en construction de fond, l'instance attendant « sans maillage », comme aujourd'hui). **Compte mémoire** : `render.scene.mesh_sources` ; **16 octets par place, soit 16 Kio pour 10³ instances, 1,5 Mio pour 10⁵, 15 Mio pour 10⁶** ; il suit les blocs de places, rendu avec eux. **Le tableau du §6 gagne une ligne** : « sources des maillages (`render.scene.mesh_sources`) | processeur, 16 o par place, en blocs de `render.scene.block_slots` places | celle des places | 15 Mio pour 10⁶ instances »

**R2.3** **L'en-tête du pas** (§3.4, ligne « L'extraction du module… » ; §4, le commentaire de `PublishChannel<DrawDelta>`). L'extraction est un système de `publish` découpé par blocs, qui écrit chaque bloc dans sa propre case (`002-boucle-d-image/008-api-publique.md` A57.4). **La case de tête** (`HEAD = 1`) porte, à chaque pas où l'extraction est appelée, **même sans aucune ligne**, une valeur `DrawDelta` de sorte **`Header`** dont **le mot des drapeaux porte `COMPLETE`** quand `PublishSince::since()` vaut `None` (un monde vidé, ou la publication complète d'un monde vide : `SceneIntake` retire alors toute instance de ce monde), puis les retraits. La sorte `Header` prend une valeur du champ « sorte » de `DrawDelta` (4 octets « sorte, drapeaux, sorte de source ») ; sa taille ne change pas (64 octets). La sortie rangée par bloc et ses techniques connues : `002-boucle-d-image/004-point-de-service-et-publication.md` A57.16 (c)

**R2.4** **Le fait « une ligne de rendu a bougé à ce pas » sort des canaux** (§3.4, « Le système compte aussi, par pas, les lignes de rendu dont le placement a changé… publie ce compte dans l'en-tête du pas de `DrawDelta` » ; §3.17). **`SceneIntake` l'établit lui-même** sur les voies de placement qu'il prend déjà comme consommateur des emplacements (`002-boucle-d-image/002-architecture-conducteur-et-lots.md` A55.3, `placements(step)`) : il lit chaque fiche, dans l'ordre, cherche son index dans **sa copie processeur de la table entité → place**, et **s'arrête à la première qui a une place** : le fait est vrai. Une fiche d'une entité sans place (une lumière, une caméra, toute entité sans `RenderedMesh`) ne le rend jamais vrai : **la promesse « scène et caméra immobiles : aucune passe » reste tenue** quand seules de telles entités bougent. **Coût** : une lecture de la table par fiche, jusqu'à la première qui a une place ; une seule d'ordinaire quand une ligne de rendu bouge ; toutes les fiches du pas quand aucune n'en a (le pire : un pas où ne bougent que des entités sans place, une lecture de 4 octets par fiche) ; rien sans fiche. **Pourquoi c'est moins cher que l'en-tête de l'extraction** : l'extraction n'a plus de seconde requête (`AnyRowsChanged<GlobalPlacement>` sur les lignes qui portent `RenderedMesh`, un parcours des marques de bloc de deux types à chaque pas où un placement bouge), l'ECS n'a pas de prise neuve (un masque des lignes changées par type), et `SceneIntake` lit des fiches qu'il tient déjà, en s'arrêtant tôt. **Essai** au lot `rendu-L1` : **`a_moving_entity_without_a_place_keeps_the_view_held`** (une lumière et une caméra d'une autre vue bougent, aucune ligne de rendu ; la scène et la caméra de la vue immobiles : aucune passe de la vue, `last_render_move_step` ne bouge pas ; **faute posée : la somme des longueurs des voies** prise pour le fait)

**R2.5** **Ce qui fait monter `scene_version`, et seulement cela** (§3.17) : **un `Add`, un `Changed`, un `Remove` d'une instance tenue, un `Header` qui porte `COMPLETE`**. Rien d'autre : ni un placement (son fait est `last_render_move_step`, R2.4), ni un `Remove` d'un index que le rendu ne tient pas, ni un `Header` sans `COMPLETE`. **« `SceneIntake` n'a rien pris »** (§3.4, les passes de la scène éteintes ; §3.17, `scene_upload`) suit **la même règle** : aucune de ces quatre valeurs n'est arrivée

**R2.6** **Les lignes du design réécrites.** (a) **Ligne 348** (§3.4, la table de `DrawDelta`, champ « sorte, drapeaux, sorte de source ») : « `Header`, `Add`, `Changed`, `Remove` ; `DrawFlags` (16 bits, dont les 2 bits de `MotionHint`, et `COMPLETE` dans un `Header`) ; asset, forme ou nom ». (b) **Ligne 416** (§3.5, la fiche fixe `InstanceRecord`) : « à un `Add` ou à un `Changed` qui la change ; la case de mobile, par la carte » ; et, à côté de la fiche, la source du maillage du R2.2. (c) **Lignes 446-448** (§3.4, « Qui écrit quoi », R2.1) : « il range la liste des changements et des pas à appliquer, avance le numéro de pas du processeur, et **monte la version de la scène** si un `Add`, un `Changed`, un `Remove` d'une instance tenue ou un `Header` qui porte `COMPLETE` est arrivé (R2.5) ; il établit le fait « une ligne de rendu a bougé » sur les voies de placement prises (R2.4) ». (d) **Ligne 1121** (§3.17, `scene_version`) : « montée par `SceneIntake` à un `Add`, à un `Changed`, à un `Remove` d'une instance tenue, à un `Header` qui porte `COMPLETE`, et à rien d'autre (R2.5) ». (e) **Ligne 1122** (`last_render_move_step`) : « le dernier pas pris dont une fiche de placement a une place dans la table entité → place (lue jusqu'à la première, R2.4) ». (f) **Ligne 1136** (`blocks_refit`) : « aucun pas pris n'a de fiche de placement d'une entité qui a une place (R2.4) ». (g) **Ligne 1194** (le configurateur) : « changer une couleur, une jante, une finition = un `Changed` de 64 octets dans le canal, une fiche fixe de 32 octets réécrite sur la carte, la source du maillage comparée sans recherche (R2.2) ; toutes les variantes de pipelines sont dans l'inventaire (`013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.17) ; aucune recompilation, aucune image qui attend ». (h) **§4**, le commentaire des deux canaux : « written by `ChannelOut` (`DrawDeltas`: at most one value per row, `Add` or `Changed` carrying the whole `RenderedMesh`, the step `Header` with `COMPLETE` and the removals in the head case; `AddedPlacements`: at most one per row); whether a render row moved is read by `SceneIntake` on the placement lanes it takes, through its copy of the entity → place table »

**R2.7** **`SceneIntake` lit deux listes de voies par pas** (§3.4, « Qui écrit quoi », R2.1 ; §3.5) : `TakenSlot::channel(channel, step)` rend `StepLanes { head, blocks }` (`002-boucle-d-image/004-point-de-service-et-publication.md` A57.8 (b)) : les voies de tête (en-tête du pas et retraits de chaque écrivain, dans l'ordre des rangs) d'abord, puis les voies des blocs, dans l'ordre ; `TakenSlot::placements` ne change pas. Rien n'est copié : les voies prises sont rendues à la réserve après le compteur des images en vol

**R2.8** **Défauts, C-10 et C-11.** **D4** oui : aucune allocation dans l'image, la table des sources grandit par blocs au point de service ; *vérification* : `image_allocates_nothing_once_warm`. **D7** oui : rien ne change au rendu piloté par la carte ; *vérification* : les essais de `rendu-L1`. **D16** oui : `scene_version` ne monte qu'aux quatre valeurs du R2.5, et une entité sans place qui bouge n'allume aucune passe ; *vérification* : `a_moving_entity_without_a_place_keeps_the_view_held`. **D15** oui : rien n'attend ; *vérification* : le même essai d'allocation et la latence de §12, inchangés. Les autres défauts : sans objet pour cette note (aucun objet, aucun shader, aucune I/O, aucun réseau neufs) ; *vérification* : la relecture. **C-10** : moins de travail par pas (plus de seconde requête dans l'extraction, une recherche de maillage seulement quand la source change, aucune passe quand ne bougent que des entités sans place) ; **C-11** : l'image ne change pas

**R2.9** **Techniques connues (DEC-313) : sans objet pour les méthodes propres de cette note**, vérifié le 2026-12-14 : une seule valeur qui remplace l'état d'une instance, une valeur gardée par place pour éviter une recherche, et un parcours arrêté au premier trouvé sont des choix locaux, sans algorithme neuf, que rien de publié ne fait mieux à ce grain ; ce qui est connu sur ce qui est neuf ici (la sortie rangée par bloc, le curseur du lecteur, l'échange des tampons) est dans `002-boucle-d-image/004-point-de-service-et-publication.md` A57.16

**R2.10** **Ce qui change au lot `rendu-L1`** : l'extraction écrit par `ChannelOut<DrawDeltas>` et `ChannelOut<AddedPlacements>`, après sa requête, par suite de lignes (`fill(view.block(), …)`), sa tête par `head`, et lit `PublishSince` ; elle n'a plus de seconde requête sur `GlobalPlacement` ; `SceneIntake` garde la source du maillage par place (compte `render.scene.mesh_sources`), établit le fait « une ligne de rendu a bougé » sur sa table entité → place, et suit la règle de `scene_version` du R2.5 ; ses essais : la publication complète (le drapeau de tête, même pour un monde vide), `a_rendered_row_gives_one_value`, `a_moving_entity_without_a_place_keeps_the_view_held`, et `a_changed_row_keeps_its_mesh_source` (un `Changed` à source inchangée ne cherche pas la clé ; faute posée : une recherche à chaque `Changed`). Ce lot attend `frame-canaux-modules`, comme il l'attendait déjà (§14.1)

#### Règles de réalisation du trajet d'un pas jusqu'à la carte

Précision du 2026-12-21. **État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Elle répond à `002-boucle-d-image` A55.12 (a), qui demandait de le dire
ici : les voies de placement que donne le consommateur sont dans la mémoire du processeur. Aucun lot ne les fait encore
allouer visibles par la carte.

**R2.11** **La règle.** Le rendu copie chaque fiche **une fois par pas**, dans l'anneau d'envoi. Jamais une fois par
image, par vue ou par sortie. Cela vaut sur mémoire partagée comme sur mémoire séparée. La promesse « la carte lit les
voies là où l'extraction les a écrites » (§3.3, §3.5) reste due sur mémoire partagée, à un lot à venir. Ce lot demande
une mesure : le gain est une copie de 64 octets par objet qui bouge.

**R2.12** **Deux chemins, choisis par le fait `gpu.memory_unified`, un seul shader.**

| Mémoire | Qui écrit | Ce que lit `scene_apply` |
|---------|-----------|--------------------------|
| partagée | `scene_apply`, unité par unité : une tranche de l'anneau, puis son lancement | la tranche, par `upload_span` (G-R3 de la carte graphique) |
| séparée | `scene_upload`, unité par unité : une tranche, puis sa copie à une place connue d'avance | le tampon `step_records` de la carte |

Une unité tient `render.scene.upload_unit_slots` fiches. Elle copie les voies à la suite, les voies de tête d'abord. Les
données poussées disent la vue, le décalage et le nombre de fiches. Une coupure sépare deux pas ; aucune ne sépare deux
unités de blocs d'un même pas : une entité n'y a qu'une fiche. Les fiches de tête (disparitions, sorties d'un ensemble)
forment une unité à part, suivie d'une coupure : le nouvel occupant d'un indice passe toujours après.

**R2.13** **Les paquets repartent tôt.** La copie finie, la carte ne lit plus les voies. À chaque appel, `SceneIntake` rend
les paquets de l'image d'avant (`release_through`). Sa réserve se fait pour deux images. Un paquet prêté
(`held()` faux) est recopié de même : rien n'est perdu.

**R2.14** **Un pas trop grand pour l'image.** Une première publication d'un grand monde peut dépasser la région de
l'anneau, ou `step_records`. (a) Ce qui dépasse la région part avec les images suivantes (précision 25). Ce qui
dépasse `step_records` est compté perdu. Rien n'attend, rien n'alloue. (b) La couche graphique fait grandir l'anneau, et le module fait grandir `step_records`, au
point de service, avec la marge `render.scene.headroom_permille`. (c) **Une fois la place agrandie**, le module lâche le
bail de son consommateur et l'inscrit de nouveau : la boucle rend une publication complète (`002-boucle-d-image` A55.7).
(d) D'ici là, un objet dont la fiche manque garde son dernier état ; un objet neuf ne se dessine pas. (e) **Si le budget
refuse la croissance**, aucune publication n'est redemandée : `render.scene_over_budget` le dit une fois. Sans cette
règle, le module redemanderait la même publication sans fin. (f) **Une disparition perdue se répare aussi** : une
publication complète remplace tout l'état de la piste. Un indice qu'elle ne nomme pas est vide. Aucun objet détruit ne
reste donc à l'écran.

**R2.15** **Pourquoi pas garder le reste pour l'image suivante.** Les paquets appartiennent au consommateur d'une sortie. Une
sortie cachée garderait le reste, et bloquerait la scène des autres sorties du même appareil. La publication complète
répare quelle que soit la sortie. C'est la règle que suivent déjà les canaux (`002-boucle-d-image` A57.6).

**R2.16** **Commandes, événement, réglages.** `render.scene.get` gagne `placements_lost`, `republished` et
`step_records_bytes`. Événement `render.scene_republished {device, lost, wanted_bytes}`. Aucun réglage neuf.

**R2.17** **Les fichiers, en plus de ceux de `rendu-L1`** : par exception nommée, `crates/t3dd_frame/src/publish/record.rs`
(`TransformRecord` dérive `bytemuck::Pod` et `Zeroable`) et `crates/t3dd_frame/Cargo.toml` (`bytemuck`, déjà dans le
workspace). Sans cela, le rendu ne peut pas écrire une voie en octets sans `unsafe`.

**R2.18** **Les essais de `rendu-L1` en plus**, chacun vu rouge avec sa faute.

| Essai | Ce qu'il montre | Faute |
|-------|-----------------|-------|
| `a_step_is_copied_once_whatever_the_views` | quatre vues, deux sorties : 64 octets par fiche, une fois | la copie faite par vue |
| `both_memories_apply_the_same_step` (carte) | les deux chemins donnent le même état, au bit près | le décalage d'unité oublié sur un chemin |
| `a_vanished_index_and_its_new_owner_in_one_step_keep_their_order` (carte) | le nouvel occupant se dessine | la coupure après les disparitions retirée |
| `a_step_too_large_is_repaired_by_a_complete_publication` | anneau au plus petit, 20 000 objets : tous à leur place après la croissance ; un objet détruit pendant le pas perdu ne se dessine plus | la nouvelle inscription retirée |
| `a_growth_refused_asks_no_publication_again` | budget plein : une seule publication, dite une fois | la condition « place agrandie » retirée |
| `packages_go_back_at_the_next_image` | la réserve tient deux images, aucun prêt | `release_through` retiré |

**R2.19** **Défauts.** D3 et D15 : rien n'attend la carte. D4 : zéro allocation, par `image_allocates_nothing_once_warm`.
D7 : la carte applique les fiches. D13 : aucune lecture de fichier. D16 : une copie par pas, rien sans pas neuf. Les
autres : sans objet. C-10 : le coût suit les objets qui bougent, jamais la scène. C-11 : aucun objet perdu, même au
premier affichage d'un grand monde.

**R2.20** **Techniques connues, vérifiées sur internet le 2026-12-21.** La règle connue est de n'envoyer que les instances changées.
Nous faisons de même, sans parcourir la
scène pour trouver les changements : la boucle d'image donne les fiches. NVIDIA conseille de copier avant l'emploi sur
une carte séparée
(https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram) : c'est le second
chemin. Une mémoire de la carte écrite directement par le processeur existe quand le système la donne
(https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html) ; elle retirerait cette copie. À mesurer avec
`bench/rendu-1m-instances`, au lot Direct3D 12.

#### Précisions de réalisation de la scène de la carte (`rendu-L1`)

1. **Un nom de maillage voyage en empreinte.** `DrawDelta` fait 64 octets ; un `NameKey` en fait 32. Le
   message porte l'empreinte FNV-1a de 64 bits du nom. Le registre des maillages refuse un second nom de
   même empreinte. Un asset voyage par son `AssetId`.
2. **La teinte** est `[f32; 3]` en `linear_srgb`, bornée de 0 à 1 par ses 10 bits par canal.
   `MaterialSetRef` contient un `Option<AssetRef>`. `MeshShape` est la forme réfléchie de `ShapeDesc`.
3. **Ajout ou changement** : la ressource `PublishedRows` tient une génération de 4 octets par entité.
   L'extraction y lit si la carte connaît déjà l'entité.
4. **Une instance retirée puis rajoutée dans le même pas** prend une place neuve. La carte recopie son
   placement (`PlacementMove { from, to }`) avant d'appliquer les pas. `from = NONE` : pas de placement.
5. **Une place d'attente** est marquée par le bit 31 du mot entité → place. Le nombre de places reste donc
   sous 2³¹. Une case d'attente garde un `TransformRecord` entier de 64 octets.
6. **Un tampon par bloc de places** tient les quatre tableaux du bloc. Une table de tête de 32 octets, puis
   un mot par bloc, donne ces tampons aux shaders.
7. **Le propriétaire de chaque place** coûte 16 octets par place sur le processeur. Un maillage en
   construction a une fiche de zéro paquet. Un placement non reçu a une rotation nulle.
8. **La position relative à la caméra** se calcule en deux différences, puis une somme. Le compilateur de
   Metal change cet ordre par défaut et `precise` n'a pas d'effet sur cette cible. `cull_instances` se
   compile donc avec `-fp-mode precise`, sinon le millimètre à 10⁷ m est perdu.
9. **Une scène de la carte par monde affiché.** Une vue nomme son monde (`TrackId`), `MAIN` par défaut.
   La scène du §3.5 est celle d'un appareil **et** d'un monde. Deux mondes ne se mélangent jamais, même si
   leurs entités ont les mêmes numéros. Chaque scène a sa clé de consommateur, ses tableaux et ses maillages.
   L'hôte sert aujourd'hui les modules pour la piste principale seulement. Une vue d'un autre monde est donc
   refusée par `render.capability_missing`.
10. **Une image perdue ne perd rien.** La tête de l'image copie chaque fiche dans le lot de l'image. Le lot,
    le modèle et les tableaux gardent leur contenu jusqu'à l'image qui part. Un emplacement prêté peut donc
    partir avec son image : ses fiches sont déjà copiées. Seul un pas trop grand pour le lot perd des fiches.
    Une publication complète le répare.
11. **Les images d'une scène ont leur propre numéro**, celui de leur lot. Ce numéro monte toujours, même quand
    la scène est refaite. Le `FrameIndex` compte les images d'une sortie : il ne sert pas ici.
12. **La carte a fini une image** quand la relecture de ses comptes arrive. Une place rendue est reprise quand
    toutes les sorties qui montrent la scène ont fini l'image. Une sortie sans passe ne retient rien.
13. **La scène grandit par génération.** Les nouveaux tableaux se préparent hors image. La déclaration des
    passes nomme une génération ; une passe d'une ancienne génération n'écrit rien. Les paquets de tous les
    maillages d'une page de géométrie partagent un seul tampon.
14. **La caméra et la lumière passent par l'anneau d'envoi.** Aucun écrivain ne remplit encore les blocs
    d'image que le graphe promet (§3.16 de sa spec), et `rewrite_before_submit` n'existe pas. Chaque passe
    écrit donc son bloc par `recorder().upload` et le lit par son adresse. Raccord : le jour où ces blocs
    s'écrivent, `view_setup` et `shade_plain` changent chacune d'une ligne.
15. **Les régions de l'anneau d'envoi s'ouvrent à deux endroits.** Le point de service les ouvre d'avance
    (`open_upload_regions`), dès qu'une sortie a ses passes. L'image qui s'enregistre ouvre la sienne quand ce
    point est passé trop tôt (graphe de rendu, R1.12 et R1.31). Si la carte lit encore cette région, l'image se
    perd et l'image d'avant reste à l'écran.
16. **Sans vue, un monde ne garde rien** : ni consommateur, ni passe, ni tableau, ni maillage. Une vue qui
    revient refait la scène depuis une publication complète.
17. **Les liaisons des shaders** viennent de `t3dd_binding.slang` (spec des shaders, §3.7). `words.slang` ajoute
    seulement la lecture par mots.
18. **Une croissance refusée se redemande de plus en plus tard.** L'attente double à chaque refus, avec un
    plafond (`render.scene.retry_least_ms`, `render.scene.retry_most_ms`). Elle se compte en temps : une scène
    immobile redemande aussi. La scène prend entre-temps la place
    que la carte tient déjà, et la place des placements suit celle de la scène.
19. **Un lot d'image plus grand se prépare au point de service**, jamais pendant l'image. Une image dont le
    lot dépasse le tampon déclaré garde l'image d'avant ; sa contribution se redonne.
20. **Une image qui n'a pas pu lire la scène** (tenue par un autre travail) le note. La scène demande alors
    une publication complète. Un pas refusé par l'anneau d'envoi ne demande rien : il reste dans le lot,
    et l'image suivante l'applique (précision 25).
21. **La numérotation des changements vient du modèle.** Un maillage construit pendant une image change cette
    numérotation : l'image suivante le porte.
22. **Le point de service ne prend le lot pour lui seul qu'après la fin de son image.** Avant, il le lit
    seulement. Une passe qui trouve le lot pris perd son image (`render.scene_not_there`).
    Cette perte ne compte pas contre le graphe : l'image suivante trouve le lot. Essais
    `a_lot_held_during_the_passes_gives_no_form_up` et `a_lot_taken_after_the_scene_gives_no_form_up`.
    Une image qui commence à cet instant peut donc se perdre une fois. L'image d'avant reste alors à l'écran.
    Quand la tête d'une image a manqué la scène, la tête suivante règle le lot, pas le point de service.
23. **Une image dont la tête a manqué la scène n'envoie aucun tableau.** La scène ne la suit pas : elle ne saurait
    pas ce qui se perd avec elle. La sortie garde la fin de la dernière image qui a atteint la scène.
    Tant que la scène ne sait pas que la carte a eu les tableaux entiers, cette image se perd
    (`render.scene_not_arrived`) et l'image d'avant reste. Cette perte ne compte pas contre le graphe : plusieurs
    de suite ne le font pas abandonner. Une image sans tête suit la même règle : une sortie sans fenêtre joue
    ses premières images avant que son consommateur soit inscrit.
24. **Une forme plus ancienne que la scène n'est pas en faute tant que sa suite arrive.** Deux croissances de
    suite et une compilation longue lui font perdre plus d'images que `render_graph.trial.lost_images`.
    `render.scene_replaced` ne l'accuse donc pas tant que la contribution suivante, déposée, compile ou attend.
    Sans suite déposée, ou dès que le graphe refuse cette suite (mémoire pleine), cette faute l'accuse.
    La sortie abandonne alors la forme après `render_graph.trial.lost_images` images : elle repart, ou échoue
    en le disant. Le graphe ne retente pas de lui-même une suite refusée. `present.output.max_restarts` borne
    les départs.
25. **Un chargement lourd part par parties, il n'arrête pas la sortie** (2026-12-25, demande 381 ; 2026-12-28, demande 385 et
    demande 172). Une image envoie pour la scène au plus `render.scene.upload_share_permille` d'une région de l'anneau.
    Le reste va aux vues. (a) **Les objets neufs entrent par groupes**, dans leur ordre. Un objet qui attend a
    une place vide sur la carte : il ne se dessine pas. (b) **Les pas partent dans leur ordre, par
    parties, avec chaque image.** Un pas attend seulement les objets neufs qu'il apporte et ceux d'avant lui. Un
    objet arrivé plus tard ne le retient jamais. Ce qui bouge avance donc aussi quand un monde charge sans fin,
    **tant que l'anneau envoie au moins ce qui arrive**. L'attente d'un pas est alors bornée : les objets neufs d'avant lui, divisés par ceux qu'une image fait entrer, plus
    les fiches d'avant lui, divisées par celles qu'une image applique. Quand les tableaux de la carte grandissent,
    il attend aussi leur arrivée : leurs octets, divisés par ceux qu'une image envoie. **La limite** : si l'anneau,
    à la taille que le budget lui laisse, envoie moins que ce qui arrive, la file grandit et rien ne borne
    l'attente. Ce qui bouge prend alors un retard qui grandit, et s'arrête pendant l'envoi des tableaux agrandis.
    L'affichage continue. Quand le lot est plein, les fiches en trop sont perdues, et une publication complète les
    remet. Le retard disparaît quand il arrive de nouveau moins que ce que l'anneau envoie. Les objets déjà
    entrés n'ont pas de part à eux : les fiches d'un pas sont recopiées en blocs, dans leur ordre, et cet ordre
    protège un indice repris. (b bis) **Le lot rend la place de ce que la carte a**, sans attendre d'être vide :
    un reste permanent ne le remplit pas. Il est circulaire : aucune fiche ne se recopie pour cela. Une
    publication qui répare une perte attend seulement les fiches d'avant cette perte, et un lot qui la contient.
    Si la carte refuse d'agrandir le lot, la réparation part quand même, dès que le lot contient ce monde. Une
    publication complète porte plus que les objets dessinés : les caméras et les lumières ont aussi une place. Le
    besoin est donc celui de la dernière publication complète, corrigé des objets dessinés venus ou partis depuis. Une caméra ou
    une lumière venue ou partie depuis ne compte pas : la publication complète suivante la compte. Le lot grandit au moins jusqu'à ce besoin. Une
    publication qui perd des fiches n'est pas redemandée dans la même place. Le monde se répare quand la carte
    donne plus de place, ou quand assez d'objets partent. Une publication complète qui arrive annule la
    réparation des pertes d'avant elle. Chaque objet y a une seule fiche : celles des objets neufs, en double,
    ne se copient pas. Un refus d'agrandir se dit une fois, tant que la carte refuse ; un refus neuf, après une carte qui accepte, se dit de nouveau. (b ter) **Un indice repris par un autre objet
    ne montre jamais l'ancienne place.** Des fiches d'avant l'objet neuf peuvent attendre encore. Il entre alors
    seulement avec tout son pas, dans l'image qui applique ces fiches et ce pas. Une image part donc avec toutes
    ses fiches, ou ne part pas : si l'anneau en refuse une partie, l'image d'avant reste affichée. Les fiches restent dans le lot de
    la scène, commun à toutes les sorties (R2.15 tient). (c) Ce qui attend se demande à l'anneau : il grandit dès qu'il peut.
    (d) **Une image partie ne rejoue rien.** La scène garde seulement ce qui a changé après elle. Le premier
    placement d'un objet entré ne repart jamais : il remettrait l'ancien. (e) Une passe sans place dans l'anneau
    fait envoyer moitié moins à l'image suivante. La taille remonte d'un cran après une image partie entière,
    même si le chargement dure encore. Chaque essai trop tôt double le nombre d'images à attendre avant le
    suivant, jusqu'à 256 ; une taille qui tient le divise par deux : la taille ne va pas et ne vient pas. Elle ne
    descend pas sous le minimum d'une image. Ce refus ne compte jamais contre une forme prouvée, ni contre une
    forme sans forme d'avant, quelle que soit la passe refusée : si d'autres passes tiennent l'anneau plein,
    l'image d'avant reste affichée, et la sortie ne s'arrête pas. (Décision du mainteneur, 2026-12-29 : avant, la sortie échouait.) La fin du chargement et la croissance de
    l'anneau la rendent entière. **Une forme à l'essai, qui a une forme d'avant, rend sa place.** Quand l'anneau ne peut plus
    grandir, le refus de toute passe compte contre elle, dès que la scène n'envoie rien ou envoie déjà son minimum.
    Avant cela, il ne compte pas : l'image suivante envoie moins, et une forme juste n'est pas abandonnée pendant un
    chargement. Le nombre de ces images est borné par les moitiés de la part de la scène. Avec plusieurs mondes dans la sortie, un seul qui peut encore envoyer moins suffit. La forme rejetée revient d'elle-même
    quand une image a de nouveau eu sa place (spec 012, point 3) : sans elle, les tableaux agrandis n'arriveraient jamais. **L'état se lit** : `render_graph.status` donne les
    images perdues de suite faute de place et la première passe refusée ; le journal, canal `render_graph`, le
    dit une fois par suite (spec 012, point 3).
    (f) Un tampon de fiches trop court pour une image reçoit ensuite des parties à sa taille : une forme dont la
    suite est refusée dessine encore. (g) Une publication complète demandée pendant que des pas partent par
    parties attend leur fin. Si le budget retient l'anneau, le chargement dure plus longtemps, et
    `gpu.memory.status` le dit. Essais `a_heavy_load_leaves_by_parts_while_the_memory_is_full`,
    `what_moves_goes_on_while_a_load_never_ends`, `a_remainder_that_never_leaves_loses_no_record`,
    `an_image_leaves_with_all_its_records_or_not_at_all`, `a_ring_others_hold_stops_no_output`,
    `a_loss_is_repaired_though_the_card_refuses_to_grow`, `a_world_too_large_for_the_card_is_not_asked_again_without_end`,
    `a_form_on_trial_gives_its_place_back_for_want_of_room`, `a_form_on_trial_goes_back_once_the_scene_sends_its_least_then_comes_again`, `an_index_taken_again_never_shows_the_place_of_the_former_one`,
    `passes_whose_next_ones_are_refused_draw_on` et `an_image_applies_no_step_the_card_has`.
26. **La fin d'un graphe se dit une fois** (2026-12-28, demande 242). Une contribution demande un point de service quand plus
    rien ne tient ses passes (`PassSet::ask_at_end`). Le rendu rend alors ce qu'elles seules nommaient. Il
    n'interroge personne entre-temps. Essai `the_end_of_the_passes_of_a_world_that_left_asks_one_service`.
