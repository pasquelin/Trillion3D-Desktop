# renderer — 3. Architecture … 3.12 Niveaux de détail (EX-11, Q-7, SCN-F10)
Index : [renderer.md](../renderer.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```
 SIMULATION (pas N+1)                 IMAGE (lot d'image, workers de frame)            CARTE (image N-1)
 ────────────────────                 ─────────────────────────────────────            ─────────────────
 composants du monde                  tête de present → consommateurs des               section de la scène
 (RenderedMesh, placement)            emplacements : SceneIntake (une fois par          (une fois par sortie) :
        │                             appareil, par numéro de pas) : ajouts,            scene_upload, scene_apply
 extraction de frame.md               retraits → places, quarantaine ; faits            (réserve des mobiles),
 (TransformRecord, 64 o ;             du processeur (versions, dernier                  blocks_refit
  voie de tête : disparitions)        mouvement) → interrupteurs des passes             sections de chaque vue :
 extraction du module render          graphe de rendu (render-graph.md) :               view_setup (caméra lue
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
   (les voies de publication de `frame.md` sont la matière première de la carte).
2. **Tout ce qui dépend de la vue est décidé par la carte**, à partir d'un bloc de caméra lu à son
   adresse : la visibilité, le niveau de détail, la liste des paquets à tramer, le nombre et le
   contenu des dessins. Le processeur enregistre une fois les mêmes quelques commandes, que le
   graphe garde.
3. **Rien n'est refait quand rien ne change** : chaque passe a une empreinte faite des versions de
   ce qu'elle lit ; une vue dont la caméra et la scène n'ont pas bougé ne soumet aucune passe.
4. **Un seul chemin et une seule table** : tous les objets, toutes les vues, toutes les passes de
   géométrie lisent les mêmes tableaux ; il n'y a ni représentant par objet, ni commande cachée par
   objet, ni second chemin « dynamique ».

Ce découpage **n'est pas** celui du moteur étudié : pas de représentant de rendu par objet créé par
le jeu, pas de tableaux de scène compactés par échanges sur un fil de rendu, pas de balayage par vue
sur le processeur, pas de commande de dessin par maillage et par passe mise en cache, pas de requête
d'occlusion matérielle, pas de second chemin pour la géométrie faite à chaque image.

### 3.2 Module au choix ou socle (DEC-101)

`render` est un **module au choix**, dans la crate `t3dd_renderer` (couche 3). Il requiert `gpu`,
`render_graph`, `shader` et `frame` (`requires = ["gpu", "render_graph", "shader", "frame"]`).

- **Pris par défaut** dans un nouveau projet des hôtes « jeu » et « éditeur » ; jamais par l'hôte
  « serveur » (aucune carte), ni par un outil sans sortie.
- **Non pris** : ses composants (`RenderedMesh`), ses commandes, ses réglages, son canal de publication
  et ses nœuds n'existent pas ; une scène qui nomme `render.rendered_mesh` le garde dans son réceptacle,
  au sens de `scene.md` (composant d'un module absent : gardé, listé, jamais perdu), et rien ne se
  dessine ; l'éditeur dit « module de rendu non choisi » dans la vue 3D.
- **Pris mais sans vue** (aucune sortie ne montre de vue 3D) : son extraction publie les changements
  (la scène de la carte reste à jour pour la vue suivante) ; aucune passe n'est déclarée ; aucune
  image n'est demandée ; coût par image : un nœud qui lit un mot de résumé et rend la main. Essai
  `render_without_views_costs_one_word_per_image`.
- **Éteint en marche** (`module.disable render`) : ses vues ferment leurs contributions, la scène de
  la carte est rendue par `gpu.md` après les images en vol ; ses composants restent dans le monde.

**Sous-modules**, chacun un module au choix qui requiert `render` :

| Module | Ce qu'il apporte | Pris par défaut | Coût éteint |
|--------|------------------|-----------------|-------------|
| `render_ids` | passes d'identifiants et de composition (AOV, T-FILM-9), élimination ordonnée et déterministe, mode de référence (§3.19) | non dans un jeu ; oui dans les profils « film » et « production virtuelle » de P6e et P9c, et dans l'éditeur | aucune passe déclarée, aucun réglage, aucune commande |
| `render_diag` | vues de diagnostic (tampon de visibilité, paquets, instances, blocs, pyramide, vitesse, niveau de détail, mobiles), figer l'élimination, compteurs détaillés par passe (§3.17, §9) | oui dans l'éditeur et les builds de développement ; non dans un jeu livré | idem |
| `render_xr` | vues d'yeux par paire, stéréo en un tour, fovéation fixe par la voie du matériel (§3.8) | non ; requis par le module des casques (P2, `presentation.md` amendement 7) | idem |
| `render_dense` | la hiérarchie de paquets à l'image, son format, sa résidence par groupe et sa lecture du disque, le dessin logiciel des triangles minuscules (amendement 3, point 7) | oui dans les hôtes « jeu » et « éditeur » ; jamais l'hôte « serveur » | son code n'est pas dans le jeu livré (option de compilation) : aucune passe, aucun réglage, aucune commande |

Le manifeste de `t3dd_renderer` porte `kind = "module"` dans `[package.metadata.t3dd]` et le bloc
`[package.metadata.t3dd.module]` pour chacun des quatre modules (écrit par `rendu-L1` pour `render`,
par le lot de chaque sous-module ensuite). `t3dd_geometry` est une bibliothèque (`kind = "library"`)
sans module : elle n'a ni commande, ni réglage, ni état ; ses paramètres lui sont donnés par qui
l'appelle (le renderer, la cuisson de P4), avec leurs réglages chez l'appelant.

### 3.3 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ce qui dépend du matériel | Très petite machine | Très grosse machine | Comment le système monte |
|---------------------------|---------------------|---------------------|--------------------------|
| Mémoire de la carte | carte intégrée de 2 Gio : 10⁶ instances immobiles et une vue coûtent de l'ordre de 100 Mio (§6) ; la marge de croissance, la réserve des mobiles et les bits de paquets suivent le budget lu (`gpu.memory.budget_bytes`) ; sous pression `critical`, les bits de paquets des instances lointaines sont rendus (l'instance retombe au bit d'instance, §3.10) | carte de 48 Gio : rien ne change dans la règle ; plus de mobiles, plus de bits | les capacités se déduisent du budget lu, jamais écrites |
| Mémoire partagée ou séparée | partagée (`gpu.memory_unified`) : les voies de publication sont lues par la carte là où l'extraction les a écrites (`frame.md` §3.9) | séparée : les voies sont copiées une fois par pas, jamais par image ; la copie est une passe déclarée | le fait est lu ; deux chemins écrits |
| Cœurs du processeur | un worker : l'image du rendu tient en quelques passes courtes ; les ajouts en masse se remplissent en série | cent workers : la passe `scene_upload` découpe un ajout en masse en unités, une par bloc de places | le plan des nœuds parallèles suit `PlanInput::participants` |
| Capacités de la carte | pas de dessin indirect à compte : dessin indirect multiple, la carte met à zéro ce qui ne sert pas, puis boucle (`gpu.md` §3.15) ; pas de shader de maillage : le chemin par instances de paquets ; pas d'atomiques 64 bits : rien ne change (le tampon de visibilité n'en demande pas, §3.14) ; pas d'opérations de groupe : la compaction passe par la mémoire partagée du groupe | shaders de maillage à lancement indirect, atomiques 64 bits, opérations de groupe : chemins pris si la table mesurée les dit gagnants | capacités lues au démarrage (`gpu.md` §3.6) ; table mesurée par carte (§3.13) |
| Plusieurs GPU | un appareil, une scène de la carte | **une scène de la carte par appareil**, chacune nourrie des mêmes différences ; chaque sortie rend sur l'appareil de sa fenêtre (`render-graph.md` §3.4) ; aucun objet ne franchit deux appareils dans ce chantier (T-GPU-15, module éteint) | les différences publiées sont appliquées à chaque appareil qui a une vue |
| Écran à haute cadence | 60 Hz : coût par image négligeable | 480 Hz : le temps processeur du rendu, constant, vaut quelques pour cent de la période (seuil du §1 : 50 µs pour 2 083 µs) ; aucun travail par image ne dépend de la cadence | — |

Aucun trait d'une machine n'est supposé ; les chiffres de la machine de mesure ne sont que des
exemples de ce que la règle donne.

### 3.4 Ce que le jeu écrit : composants, canaux de publication, et ce que le rendu lit de `frame.md` (EX-2, Q-5)

**Le composant** (déclaré par le module `render`, réfléchi par `t3dd_reflect`, documentaire au sens
de `scene.md`, chemin `render.rendered_mesh`) :

| Composant | Champs | Rôle |
|-----------|--------|------|
| `RenderedMesh` | `mesh: MeshSource` (un asset, une forme de base, ou un maillage nommé) ; `materials: MaterialSetRef` (le jeu de matières par partie, forme fixée par `eclairage.md` ; vide en P3 avant lui) ; `tint: LinearRgb` (facteur de couleur, sert à la lumière provisoire) ; `layers: u32` (masque de calques de vue) ; `flags: DrawFlags` (visible, porte ombre, deux faces, occulteur, testé à l'occlusion) ; `motion: MotionHint` (`Observe`, `Still`, `Moving` : dit à l'élimination où ranger l'instance, §3.10) ; `lod: LodChoice` (biais en huitièmes de niveau, niveau forcé) ; `draw_distance: DistanceRange` (mètres, 0 = sans borne) | `authored` |

`MeshSource` : `Asset(AssetRef)` (P4 le résout en poignée de session), `Shape(ShapeDesc)` (une forme
de base de `t3dd_geometry` : boîte, sphère, plan, cylindre, cône, capsule, tore, avec ses dimensions et
ses subdivisions), `Named(NameKey)` (un maillage enregistré par commande, pour les bancs, les mires et
les outils). Le renderer ne pose aucun composant d'exécution sur l'entité : la place de l'instance vit
dans ses propres tables (§3.5).

**L'extraction du module** est un système du module, à la publication du pas (nœud 9 de `frame.md`
§3.7), en parallèle par blocs comme l'extraction des placements. Il lit les **marques de ligne** de
`RenderedMesh` (`ecs.md` §3.7 : seules les lignes qui ont vraiment changé) et ses **sorties par
retrait** (le journal de structure, par la même lecture que la voie de tête de `frame.md`,
`StorageShare::removals_since`), et écrit dans **deux canaux** du module (`PublishChannel`, `frame.md`
§4), chacun d'un seul type :

- **`DrawDelta`** (64 octets, une forme générée d'une source Slang, §4) :

  | Champ | Taille | Contenu |
  |-------|-------:|---------|
  | entité | 8 | indice et génération |
  | sorte, drapeaux, sorte de source | 4 | `Add`, `Remove`, `Mesh`, `Materials`, `Flags` ; `DrawFlags` (16 bits, dont les 2 bits de `MotionHint`) ; asset, forme ou nom |
  | source du maillage | 16 | la poignée d'asset de session (8 octets), ou la forme empaquetée (sorte, subdivisions, trois dimensions en `f32`), ou la `NameKey` |
  | jeu de matières | 8 | poignée de session du jeu (`eclairage.md`) |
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
la version du type et ne tourne pas, `ecs.md` §3.7) ; sinon 64 octets par ligne changée, et 64 de plus
par ajout. Le système compte aussi, par pas, **les lignes de rendu dont le placement a changé** (le
filtre `AnyRowsChanged<GlobalPlacement>` sur les lignes qui portent `RenderedMesh`, sans rien copier) et
publie ce compte dans l'en-tête du pas de `DrawDelta` : c'est le **fait processeur** « la scène vue a
bougé à ce pas », qui sert aux interrupteurs des passes (§3.17), sans lire une seule fiche de placement.

**La suite et la publication complète** (`frame.md` amendement 21 point 1). Toute suite de
publications s'ouvre par une publication complète ; le renderer applique la même règle à ses canaux :
la première publication de son extraction pour un monde (premier pas, monde neuf ou remplacé, trou du
journal) est **complète** (un `Add` et un `AddedPlacement` par ligne qui porte `RenderedMesh`) et
marquée comme telle ; à sa réception, `SceneIntake` retire toute instance de ce monde qui n'y est pas.
Côté placements, un pas marqué « complet » par `frame.md` remplace l'état de chaque instance qu'il
nomme **sans interpolation**.

**Ce que le rendu lit des placements de `frame.md`** (§3.9 et §3.12 de `frame.md`), et ce qu'il fait de
chaque drapeau :

| Ce qui arrive | Ce que fait le renderer |
|---------------|-------------------------|
| un `TransformRecord` de la voie d'une part : une ligne dont le placement global a changé, ou qui entre ou sort d'un ensemble d'affichage (même immobile) | traduit l'indice d'entité en place (table entité → place, §3.5) ; une entité sans place (lumière, caméra) est ignorée ; si l'état est **identique au bit près** au dernier état, rien ne change (une bascule d'ensemble ne fait pas d'une instance un mobile) ; sinon l'état entre dans la réserve des mobiles (§3.6) |
| `TELEPORT` | l'état neuf remplace les états gardés : aucune interpolation à travers le saut |
| `SHEARED` | l'enregistrement linéaire de suite (demande F-R2) donne la matrice exacte ; d'ici là la décomposition polaire, comptée |
| `VANISHED` (voie de tête, avant toute part : disparition d'une entité ou retrait de son placement) | l'instance de cet indice, si elle existe, est marquée **« sans placement »** et ne se dessine plus ; sa case de mobile est rendue ; le retrait de l'instance elle-même vient de `DrawDelta::Remove`. Un indice que le rendu ne tient pas est ignoré (la règle de `frame.md` amendement 21 point 2 (a)). La disparition d'un indice précède toujours la fiche de son nouvel occupant : la place de l'ancienne entité est déjà en quarantaine (`DrawDelta::Remove` du même pas), la nouvelle reçoit une autre place |
| `LATE_IN`, `LATE_OUT`, `LATE_MEMBER` (présentation tardive, `LatePresented`) | l'instance est marquée **tardive** (ou ne l'est plus) ; son placement de l'image vient alors du canal de présentation tardive (ci-dessous), jamais de l'interpolation |
| `CPU_IN`, `CPU_OUT`, `CPU_MEMBER` (`CpuInterpolated`) | **aucun effet** sur le rendu : la carte interpole par la même règle et au même instant que l'interpolateur du processeur (essai `gpu_and_cpu_interpolation_agree`, pour qu'une ancre d'interface posée au-dessus d'un objet tombe sur lui au pixel près) |
| un pas « complet » | remplacement sans interpolation (ci-dessus) |

**La présentation tardive** (`frame.md` §3.12). Pour les entités `LatePresented` (le personnage du
joueur, l'arme qu'il tient), l'étage de sortie de `present` appelle, en tête de chaque image, la
fonction d'affichage du jeu et remplit le **canal de présentation tardive** de l'emplacement. Le
renderer le lit dans son appel de consommateur (§3.5, demande F-R3) et l'écrit dans un **bloc de
l'image** `late_placements` (`render-graph.md` §3.16 : une adresse dans l'anneau d'envoi, lue par les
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
   `frame.md` et à `presentation.md`). Il prend les tampons des deux canaux du rendu et les voies de
   placement des pas non encore appliqués sur cet appareil **par échange** contre des tampons vides
   de sa réserve (aucune copie, aucune allocation ; les voies de placement ne sont rendues à leur
   réserve qu'après le compteur des images en vol, puisque la carte les lit là où l'extraction les a
   écrites), puis, seul écrivain de l'allocateur de places :
   - un `Add` prend une place dans la file des places libres ; un lot d'ajouts prend **une plage
     contiguë d'un coup** (une écriture, quelle que soit sa taille) ; sa source de maillage est
     traduite en `MeshId` (table sans allocation ; une clé neuve part en construction, §3.7) ;
   - un `Remove` rend la place à une **quarantaine** qui ne la remet en circulation qu'après le
     compteur des images en vol (`gpu.md` §3.12) : aucune place n'est réutilisée tant que la carte
     peut encore la lire ;
   - il range la liste des changements et des pas à appliquer, avance le numéro de pas du processeur,
     et **monte la version de la scène** si un changement ou un placement de rendu (le compte de
     l'en-tête, §3.4) est arrivé.
   Coût : une prise de place par ajout isolé, une par lot ; un mot lu quand rien n'est arrivé. Le
   graphe de rendu n'a pas de nœud de plus. Une seconde sortie du même appareil, appelée à son tour
   (une seule image à la fois par appareil, `render-graph.md` §3.5), ne trouve rien de neuf.
2. **L'écriture des fiches** se fait dans la passe de copie `scene_upload`, **découpable**
   (`splittable`, `render-graph.md` §3.13) sur le nombre de changements de l'image : ses unités, en
   parallèle sur les workers de l'enregistrement, écrivent les fiches fixes et les entrées de la table
   entité → place dans les **copies processeur** des tampons de la scène (`RangeBuffer` de `gpu.md` :
   un par bloc de places ; chaque unité possède ses blocs, si bien qu'aucune n'écrit la copie d'une
   autre), puis en envoient les zones marquées. Une zone que l'image ne tient pas part sur les images
   suivantes (`gpu.md` §3.8) : **une place dont la fiche n'est pas encore arrivée porte la valeur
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

### 3.6 Les mobiles : interpolation sur la carte, par vue (`frame.md` §3.9, T-RND-43)

`frame.md` a décidé que **le rendu interpole sur la carte** : le processeur ne donne, par image,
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
`frame.md` laisse à P3 la mesure du seuil sous lequel interpoler sur le processeur coûterait moins :
`bench/rendu-mobiles` mesure de 10³ à 10⁶ mobiles, et peut faire de
`frame.interpolation.render_path = auto` une règle à seuil.

**Le cisaillement exact.** `frame.md` publie une ligne cisaillée par sa décomposition polaire la plus
proche, avec le bit `SHEARED`, et renvoie ici la forme exacte. Ce design demande (F-R2) qu'une ligne
cisaillée soit suivie, dans la même voie, d'un **enregistrement linéaire de suite** de 64 octets (la
matrice 3 × 3 en `f32`, 36 octets, et l'entité) ; le renderer garde ces matrices dans une **table
creuse** (case par instance cisaillée), interpolée colonne par colonne. D'ici l'amendement, la
décomposition polaire sert, comptée (`render.scene.sheared_approximated`).

**Précision loin de l'origine (D12, T-MON-2).** Les positions restent en deux flottants (partie haute,
partie basse) jusque dans les shaders ; la caméra aussi (§3.8). Toute position que lit une passe est
calculée **relative à la caméra** en soustrayant d'abord les parties hautes, puis les basses : exacte au
millimètre à 10⁷ m de l'origine (essai `relative_position_is_millimetric_at_1e7_m`, la vérité calculée
en `f64`). C'est la forme que décrit Unity pour son rendu relatif à la caméra (soustraction avant toute
autre transformation, https://docs.unity3d.com/Packages/hdrp/manual/Camera-Relative-Rendering.html) ;
ici le coût de la double précision émulée se borne à cette soustraction, une fois par instance.

### 3.7 Les maillages : format de paquet, formes de base, enregistrement (`t3dd_geometry`, T-RND-2)

**`t3dd_geometry`** est une bibliothèque Rust **à nous** (DEC-146 : le découpage en paquets et le
simplificateur sont à nous ; meshoptimizer ne sert que d'étalon dans un banc). Elle prend un maillage
indexé (`MeshData` : positions, normales, tangentes, coordonnées de texture, couleurs, parties avec
leur emplacement de matière) et rend un **maillage construit** (`BuiltMesh`) : ses niveaux, ses
paquets, ses sommets quantifiés, ses bornes. Elle tourne hors de l'image : au point de service du
renderer (une tâche de fond par maillage enregistré), à la cuisson de P4 (même code, même format),
et dans les essais.

**Le format de paquet, figé tôt** (`etude-rendu.md` §4.3 ; il sert aussi aux rayons et à P10) :

| En-tête de paquet (`MeshletHeader`, 64 octets) | Taille |
|------------------------------------------------|-------:|
| sphère englobante (centre relatif au maillage, rayon) | 16 |
| cône de faces arrière (axe octaédrique sur 2 × 8 bits, seuil sur 8 bits) et drapeaux (déformé après coup, deux faces, découpé) | 4 |
| début des sommets, début des triangles | 8 |
| nombre de sommets, nombre de triangles, emplacement de matière de la partie | 4 |
| origine du paquet dans la grille du maillage (3 × `i32`) | 12 |
| erreur propre, erreur du parent (`f32` chacune, cumulée vers la racine : leçon D-3 de Trillion3D) | 8 |
| groupe (0 hors hiérarchie ; le groupe dont le paquet est un enfant, `NO_GROUP` pour une racine ; amendement 3), page (réservé à P10) | 8 |
| borne de déplacement (demi-flottant, pour la déformation après coup, T-ANI-11), les trois largeurs de position du format de l'amendement 3 (bits 16 à 30) et un bit de réserve (amendement 3) | 4 |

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
  sommets par indice (`gpu.md` §3.7, `shaders-et-pipelines.md` §3.4).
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
  format de l'amendement 3 (amendement 3 ; d'abord une préparation de P10, §13.2) : `t3dd_geometry` construit aussi, à la cuisson, le graphe de paquets d'un maillage (groupes de
  paquets voisins simplifiés en gardant leurs bords, erreurs cumulées vers la racine) dans le même
  format d'en-tête ; **le sous-module `render_dense` s'en sert à l'image** (amendement 3). Étalon : `clusterlod`, la bibliothèque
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

### 3.8 Les vues : une table commune, des projections, des sortes (Q-10, T-PV-1, T-FILM-12, T-XR-3)

**Une vue** est ce qu'on dessine d'un point de vue : une caméra, une cible, une résolution, des
règles d'élimination. **La table des vues** de l'image (`ViewTable`) est un tableau de la carte que
toutes les passes de géométrie lisent, et que la géométrie virtualisée et les ombres liront (EX-12,
T-RND-1 amendé : « une description de vue commune à toutes les vues d'une image »).

| Champ d'une vue | Rôle |
|-----------------|------|
| sorte (`ViewKind`) | `Main`, `Editor`, `Capture`, `Eye` (paire stéréo), `Wall` (portion de mur d'un plateau), `Shadow` (P3c) |
| projection (`Projection`) | `Perspective` (champ, rapport, plan proche ; plan lointain infini), `OffAxis` (les quatre bords du plan image au plan proche : un mur de LED vu d'une caméra suivie, T-PV-1), `Orthographic`, `Physical` (focale, capteur, décentrement : la caméra de cinéma de T-FILM-12, ramenée à une projection ; distorsion et ouverture vont à l'image finale de P6e) |
| profondeur | **inversée** et en flottant 32 bits, plan lointain infini : la précision la meilleure connue pour une projection en perspective (« dans toute projection en perspective, prenez un tampon de profondeur flottant avec la profondeur inversée », NVIDIA, *Depth Precision Visualized*, https://developer.nvidia.com/content/depth-precision-visualized) |
| bloc de caméra | l'adresse du bloc de l'image qui porte la caméra (position en deux flottants, rotation, projection, gigue de l'agrandisseur), lu par la passe `view_setup` ; **aucune passe ne copie la caméra** |
| calques, biais de détail, règles | masque de calques, biais de niveau de détail, occlusion permise ou non, seuil d'erreur en pixels propre à la vue (le mur extérieur d'un plateau à qualité réglable, T-PV-1) |
| historiques de la vue | les bits de visibilité, les niveaux retenus, le τ et les matrices de son image d'avant : des historiques possédés par le graphe (§3.17), jamais dans la scène |

**La passe `view_setup`** (un groupe de calcul par image) lit les blocs de caméra **à leur adresse**
(donc après la réécriture du verrou de la caméra par `present`, `presentation.md` §3.11) et écrit les
constantes de chaque vue : matrices relatives à la caméra, plans du tronc de vision, facteur de
projection de l'erreur en pixels, matrices de l'image d'avant pour la vitesse. Toutes les passes
lisent ces constantes, jamais la caméra du processeur. Ainsi la caméra verrouillée au dernier instant
vaut pour l'élimination comme pour le tramage, sans rien réenregistrer.

**Plusieurs vues dans une image.** Les vues d'une même sortie (les quatre vues de l'éditeur, une
capture) s'éliminent **dans un seul lancement** par phase (une dimension par vue), écrivent chacune
leur liste, et partagent la scène. Le nombre de vues n'est pas écrit : `render.views.max_per_image`
se déduit de la mémoire (l'état d'une vue coûte un octet et un bit par instance, plus les bits de
paquets).

**Stéréo (T-XR-3, module `render_xr`).** Une paire `Eye` est éliminée contre l'**union** des deux
troncs (un test par instance et par paquet), puis tramée **en un seul tour** par la voie du matériel
(amplification de sommets sous Metal, multivue sous Vulkan, instanciation de vues sous Direct3D 12 :
capacité `multiview` de `gpu.md` §3.5) dans un tampon de visibilité à deux couches ; sans la
capacité, une passe par œil. La **fovéation** (T-XR-4) suit la voie du matériel (carte de taux de
tramage, taux d'ombrage variable, capacité `variable_rate`) et reste **fixe** : la fovéation pilotée
par le regard attend la lecture des brevets par le conseil (T-NON-21). Conçu sans être mesuré : la
machine de mesure n'a pas de casque.

### 3.9 L'assemblage d'une sortie : la scène une fois, puis les sections de chaque vue (EX-1 du shading, Q-10)

`render-graph.md` reçoit des **contributions** ; les ressources d'une contribution ne se nomment que
par les poignées de son propre constructeur. Or une image est faite de passes de plusieurs modules (la
géométrie ici, les matières et la lumière de `eclairage.md`, l'agrandissement de `upscaling.md`) et
de plusieurs vues. Ce design en tire la règle : **le renderer construit une seule contribution par
sortie** ; elle porte **une fois** la **section de la scène** (copies, `scene_upload`, `scene_apply`,
`blocks_refit` : §3.5, §3.6, §3.10), puis, pour chaque vue que la sortie montre, les **sections de la
vue**, dans lesquelles les autres modules déclarent leurs passes par des **crochets de section**
(`SectionHook`), avec les poignées des ressources de la vue (`ViewResources` : tampon de visibilité,
profondeur, liste des paquets visibles, liste des instances visibles et leurs placements à τ, vitesse,
couleur de la vue, constantes de la vue). On dit « section » pour ne pas confondre avec les étages de
`frame.md` (piste, image, carte).

| Section (`ViewSection`) | Qui la remplit | Contenu |
|-------------------------|----------------|---------|
| `Scene` (une fois par sortie, pas par vue) | ce design | §3.5, §3.6 |
| `Setup` | ce design | `view_setup` |
| `Geometry` | ce design | la **chaîne d'élimination** puis le tramage, phase 1, pyramide, phase 2 (§3.10 à §3.14) |
| `AfterGeometry` | `eclairage.md` (classement et shading des matières), ce design (vitesse, identifiants, sélection) | |
| `Lighting` | `eclairage.md` ; sans son module (et en P3 avant lui), la lumière simple de ce design (§3.16) | |
| `Shadows` | P3c (`ombres.md`) ; réservée parce que T-RND-29 exige dès P3 l'interface de visibilité et le compteur de version (§3.21) | vide en P3 |
| `Atmosphere` | P3c (`ciel-et-atmosphere.md`) : nuages et brouillard lisent la profondeur après les opaques et se composent avant le translucide ; la perspective aérienne s'applique aux opaques en une lecture (`etude-rendu.md` §4.3) | vide en P3 |
| `Translucent` | P3c | vide en P3 |
| `Resolve` | `upscaling.md` | agrandissement, historique |
| `Helpers` | ce design (§3.18) | dessins d'aide, grille, poignées |
| `Export` | ce design | la sortie de la vue (§3.20) |

Une section vide ne déclare **rien** : aucune passe, aucun coût. Une section est une **ancre** du
graphe (`anchor_after`) : l'ordre entre sections est fixe, l'ordre à l'intérieur se déduit des usages,
et le graphe réordonne librement pour la mémoire (`render-graph.md` §3.8). Un module qui change ses
passes (un réglage, un module allumé) demande au renderer de **refaire la contribution de la sortie**,
hors de l'image ; le graphe la recompile en fond. Un crochet qui échoue (une passe mal déclarée) laisse
la vue sans cette section, compté et dit (`render.view_section_failed`), jamais sans image. **Ce design
ne fixe pas la structure de la frame après la géométrie** : `eclairage.md` la décrit (brief de P3) ;
ce design lui donne le mécanisme et les noms de section, que `eclairage.md` peut compléter par
amendement.

**Les coutures entre lots** (pour que les lots du §14 ne se disputent aucun fichier) : la section
`Geometry` est une **chaîne de passes nommées** (`cull_instances`, `cull_meshlets`, `build_draws`,
`raster`, puis, quand leurs lots sont là, `depth_pyramid`, `cull_phase2`, `raster_phase2`) ; un lot
ajoute sa passe à la chaîne par **une ligne** de la liste de la section (`src/view/sections.rs`),
dite à son départ, et ses fichiers neufs. Il en va de même des réglages, des commandes, des recettes
du manifeste, des lignes de la politique mesurée et des sections du manuel (§14).

### 3.10 L'élimination : blocs, instances, paquets, deux phases (T-RND-1, EX-6, EX-10, Q-1, Q-6, SCN-F1, SCN-F4, SCN-F5)

**Entièrement sur la carte.** Le processeur ne teste aucun objet. Trois niveaux, puis deux phases.

**Niveau 1 : les blocs.** Les instances **immobiles** sont rangées en **blocs** de
`render.cull.block_instances` places voisines dans l'espace (ordre de Morton des centres, au point de
service), chaque bloc avec sa boîte ; les instances **mobiles** forment une **liste à part**, testée
instance par instance. Un lancement teste les blocs contre les troncs de toutes les vues (et contre
la pyramide en phase 2) ; seules les instances des blocs gardés sont testées. Coût par vue : le
nombre de blocs (10⁶ instances en blocs de 128 : environ 8 000 tests), plus les instances des blocs
visibles. Au-delà de `render.cull.block_levels_from` blocs, un niveau de plus (des blocs de blocs),
parcouru **par niveaux** (un lancement par niveau, aucun fil persistant : la carte d'Apple ne garantit
pas la progression entre groupes avant Apple11, `etude-rendu.md` §2.0 et `gpu.md` §3.5).

**Toujours juste sur la carte, optimisé par le processeur en retard.** Une instance immobile qui se
met à bouger reste dans son bloc : `scene_apply` marque le bloc ; la passe `blocks_refit` recalcule
la boîte des seuls blocs marqués, **avant** l'élimination de l'image : l'élimination est donc juste
dans l'image même. Le **rangement** (sortir une instance mobile de son bloc, ranger dans un bloc une
instance au repos depuis `render.cull.still_after_steps` pas) se décide au point de service, à partir
d'une courte liste que la carte compacte (instances qui ont changé de classe, avec leur position) et
que le processeur lit **en retard, sans jamais l'attendre** (lecture de `gpu.md` §3.13). Une instance
`Still` ne quitte jamais son bloc (sa boîte grandit) ; une `Moving` est toujours dans la liste.

**Niveau 2 : les instances.** Pour chaque instance d'un bloc gardé ou de la liste des mobiles :
placement de l'instance **pour cette vue** (le dernier état publié pour une immobile ; l'interpolation
à τ de la vue pour une mobile, §3.6 ; le bloc `late_placements` pour une tardive), calques de la vue,
distance de dessin (au plus proche et au plus loin de la sphère, sans zone de fondu implicite), tronc de
vision (sphère, puis boîte orientée si la sphère coupe un plan), choix du **niveau de détail** (§3.12).
Une instance « sans maillage » ou « sans placement » est sautée. Les instances visibles écrivent leur
placement de la vue dans la liste transitoire des instances visibles, et leur plage de paquets du niveau
retenu dans une liste compacte (une somme préfixe sur les nombres de paquets, noyau commun de `gpu.md`
§3.15, puis une recherche dichotomique par fil de paquet : la répartition de travail variable sans
fil persistant).

**Au premier lot** (`rendu-L1`, DEC-316), avant le noyau commun de la somme préfixe (`noyaux-L1`) : la
passe des instances ajoute chaque instance visible à la liste transitoire par un compteur atomique et
écrit les arguments d'un **lancement indirect d'un groupe par instance visible** ; chaque groupe
parcourt les paquets de son instance par pas de la largeur du groupe. C'est juste, sans retard et sans
lecture ; c'est moins équilibré quand une instance a beaucoup de paquets (RE Engine mesure de 0,54 à
0,05 ms en passant à une répartition plus fine, REAC 2025, §8) : `rendu-L2` remplace ce lancement par la
forme ci-dessus, dans le même fichier, sans rien garder de l'ancienne.

**Niveau 3 : les paquets.** Pour chaque paquet candidat : tronc (sphère), **cône de faces arrière**,
taille à l'écran (un paquet qui ne couvre aucun centre de pixel est éliminé, dans le respect de la
gigue), occlusion (phase 2). Les paquets gardés sont ajoutés à la **liste des paquets visibles** de la
vue, triés par groupe de tramage (§3.13).

**Les deux phases, sans retard.**

1. **Phase 1, « ce qui était visible »** : les paquets dont le **bit de visibilité de l'image
   d'avant** est levé, et qui passent le tronc de cette image, sont tramés. Ils sont les meilleurs
   occulteurs connus.
2. **La pyramide de profondeur** est construite sur la profondeur de la phase 1 (§3.11).
3. **Phase 2, « tout le reste, contre la profondeur fraîche »** : tous les paquets candidats sont
   testés contre la pyramide **de l'image courante** ; ceux qui passent et n'ont pas été tramés en
   phase 1 sont tramés. Chaque paquet testé reçoit son **nouveau bit** : visible contre cette
   pyramide.

Pourquoi cette forme (Q-6). (1) **Aucune reprojection** : la phase 2 compare des objets de l'image
courante à une profondeur de l'image courante ; il n'y a ni erreur de reprojection, ni boîte à
élargir, ni cas particulier de caméra qui saute (au pire, après un saut, la phase 1 est pauvre et la
phase 2 plus chargée : le résultat reste juste). (2) **Conservatrice par construction** : un paquet
n'est éliminé que s'il est caché derrière de la géométrie effectivement tramée dans cette image ; la
pyramide garde, pour chaque case, la profondeur la plus lointaine ; un paquet testé contre une
pyramide qui le contient lui-même est toujours gardé. (3) **Aucune lecture** : rien ne revient au
processeur. Les objets qui apparaissent derrière un mur sont tramés **dans l'image même** où ils
apparaissent.

**D'où vient cette forme, et ce que font les autres.** Les deux temps viennent de Haar et Aaltonen
(SIGGRAPH 2015,
https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf),
qui testent contre la pyramide de l'image d'avant puis retestent ; la **mémoire de la visibilité de
l'image d'avant** comme premier temps est celle de Remedy pour *Alan Wake 2* (REAC 2024,
https://enginearchitecture.org/downloads/REAC_2024_Remedy.pdf : « visibilité de l'image d'avant de
chaque grappe de géométrie », dessins « visibles » puis « précédemment éliminés » ; leurs grappes de
géométrie sont des tranches de maillage à un état de rendu, 197 000 dans l'ensemble opaque d'un lieu du
jeu, les paquets venant ensuite pour les shaders de maillage). La présentation de Vulkanised 2026
(*GPU-Driven Rendering in the Quest 2 and 3*,
https://vulkan.org/user/pages/09.events/vulkanised-2026/1415-Lucas-Silva-DevshGraphicsProgramming.pptx.pdf)
**décrit ce schéma puis l'abandonne** sur ses casques, pour son coût sur carte à tuiles (ci-dessous) et
au profit de boîtes englobantes votées contre une profondeur de basse résolution. La géométrie
virtualisée publiée par Epic et Bevy fait autrement : elle teste les paquets de l'image courante
contre la pyramide de l'image d'avant (Karis, SIGGRAPH 2021,
https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf) ; Bevy
0.16 dit sa forme expérimentale pour des « known precision issues » qui peuvent marquer à tort des
objets cachés, et « pas plus rapide sur toutes les scènes » (https://bevy.org/news/bevy-0-16/), sans
que la page en donne la cause. D'où la mesure, et le réglage `render.cull.occlusion` par vue.

**Le piège pour P10, écrit dès maintenant.** Karis explique pourquoi la géométrie virtualisée ne suit
pas l'ensemble visible de l'image d'avant : quand le niveau de détail se choisit **par paquet** dans
une hiérarchie et que le chargement retire des paquets, l'ensemble d'hier ne nomme plus les paquets
d'aujourd'hui. Notre phase 1 tient en P3 parce que le niveau se choisit par instance et que les bits
d'une instance qui change de niveau sont déclarés caducs (ci-dessous). Avec la hiérarchie de P10, la
phase 1 garde des bits par paquet et par groupe ; la pyramide d'avant ne sert qu'aux listes de rejet
(amendement 3, point 4.5) ; la forme de l'état de vue (un historique du
graphe, §3.17) ne l'empêche pas.

**Sur les cartes à tuiles, une réserve mesurée.** La présentation de Vulkanised 2026 chiffre, sur un
GPU de casque à tuiles, l'aller-retour en mémoire d'une profondeur de 32 bits pour « reprendre une
passe de rendu » entre deux phases à **plus de 0,5 ms** : la coupure entre phase 1 et phase 2 a un prix sur une carte à
tuiles. La table de politique du renderer (§3.13) porte donc, par carte, `two_phase` contre `single`
(une seule phase, sans occlusion, toute la géométrie de la vue en une passe) ; `bench/rendu-occlusion`
la remplit ; la machine de mesure (Apple, à tuiles, mémoire unifiée large) la remplit en premier.

**Les bits, et leur mémoire.** Le bit d'une instance et les bits de ses paquets vivent dans les
historiques de la vue (§3.17). Les bits de paquets coûtent un bit par paquet du **niveau le plus fin** (les niveaux plus
grossiers en ont moins et réemploient les premiers bits) ; leur total est borné par
`render.cull.meshlet_bits_budget_mib` ; une instance qui n'a pas de bits de paquets (budget atteint,
ou pression mémoire) retombe sur son **bit d'instance** : en phase 1, tous ses paquets du tronc sont
tramés si l'instance était visible. C'est plus de travail, jamais une erreur. Un **changement de
niveau de détail** rend les bits de paquets de l'instance caducs pour une image (ils parlaient des
paquets d'un autre niveau) : cette image-là, la phase 1 prend le bit d'instance, et la phase 2 écrit
les bits du niveau nouveau.

**Figer l'élimination** (`render.cull.freeze`, module `render_diag`) garde les listes et les bits
d'une vue tels quels pendant que la caméra bouge : on voit ce que la vue avait gardé.

**Les compteurs (EX-13)**, par vue et par phase, écrits par la carte dans un petit tampon lu au point
de service, des images plus tard, jamais attendu : blocs testés et gardés, instances testées et
visibles, paquets candidats, éliminés par tronc, par cône, par taille, par occlusion, tramés,
triangles tramés, dessins ; débordements. `render.cull.stats` les rend.

**Débordement d'une liste, sans trou dans l'image** (leçon D-13 de Trillion3D). Les listes de paquets
ont la capacité `render.cull.visible_capacity`, selon la règle de la liste visible (§3.14).
Une instance dont les paquets ne trouvent plus de place **n'est pas perdue** : elle est écrite dans la
**réserve grossière** de la vue avec les paquets de son **niveau le plus grossier**. Cette réserve est
dimensionnée **exactement** au point de service : la somme, sur les instances de la scène, du nombre de
paquets du niveau le plus grossier de leur maillage (le processeur connaît chaque maillage et le nombre
de ses instances) ; elle ne peut donc pas déborder. L'image montre alors l'objet plus grossier, jamais
un trou. Le débordement est compté (`render.cull_overflow`), la capacité grandit au point de service,
et à défaut (budget) la vue relève son seuil d'erreur de détail de `render.cull.overflow_coarsen_px`
par image tant que la demande dépasse la capacité, puis le redescend quand la demande retombe sous
`render.cull.overflow_release_permille` de la capacité (la marge, contre le va-et-vient). Jamais en
silence. Essai `overflow_never_leaves_a_hole`.

**Les fils persistants, plus tard et seulement où ils sont sûrs.** Un parcours de hiérarchie par des
fils qui se passent le travail économise, d'après Karis, de 10 à 60 % (« une optimisation, pas une
exigence ») ; il demande que la carte garantisse la progression entre groupes, qu'Apple ne garantit
qu'à partir d'Apple11 (fiche des capacités de Metal du 23 octobre 2026, https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf). En P3, deux niveaux de blocs
n'en ont pas besoin, et rien n'en est écrit ; P10 ajoutera à la table de politique (§3.13) une ligne
`traversal` (`levels`, ou `persistent` seulement là où la capacité `forward_progress` de `gpu.md` §3.5
est lue), remplie par la mesure.

### 3.11 La pyramide de profondeur

Un passage de calcul construit, depuis la profondeur de la phase 1, une pyramide dont chaque case
garde **la profondeur la plus lointaine** de ce qu'elle couvre (profondeur inversée : la plus
petite valeur). Le niveau 0 a la moitié de la définition de la vue, arrondie au-dessus ; une case
d'un niveau impair lit 3 × 3 cases du niveau d'en dessous pour ne rien perdre au bord ; aucun
arrondi à une puissance de deux, aucune taille fixe.

**Un seul lancement** pour toute la chaîne quand l'appareil le permet : chaque groupe réduit sa tuile
sur plusieurs niveaux, et **le dernier groupe arrivé** (un compteur atomique) réduit les niveaux du
haut, sans attente active : c'est la forme du *Single Pass Downsampler* d'AMD (« un seul lancement pour
tous les niveaux », « une seule synchronisation entre groupes au lieu d'une par niveau »,
https://gpuopen.com/manuals/fidelityfx_sdk/techniques/single-pass-downsampler/), écrite par nous en
Slang, et compatible avec l'absence de progression garantie (aucun groupe n'attend un autre). Sans
atomique de portée appareil, un lancement par groupe de niveaux. Test d'occlusion : le rectangle
d'écran de la sphère ou de la boîte projetée choisit le niveau où il couvre au plus `render.cull.occlusion_texels` × `render.cull.occlusion_texels` cases (2 par défaut ; RE Engine propose 2 × 2, 4 × 4 et 8 × 8, plus coûteux à tester mais plus fins selon la taille des paquets à l'écran, REAC 2025, §8) ;
la profondeur la plus proche de l'objet est comparée à la plus lointaine des cases. La pyramide est
une ressource transitoire du graphe (`render-graph.md` §3.10) : elle ne survit pas à l'image, et
partage sa mémoire avec les autres transitoires.

### 3.12 Niveaux de détail (EX-11, Q-7, SCN-F10)

**Le choix**, par instance et par vue, sur la carte, au niveau 2 de l'élimination : l'erreur de chaque
niveau (en mètres, dans l'espace du maillage) est mise à l'échelle par **le plus grand axe** de
l'échelle de l'instance (leçon D-5 de Trillion3D, corrigée par le mainteneur : le plus petit axe
coupait trop grossier une forme écrasée), projetée à la **distance la plus proche** de la sphère de
l'instance, et comparée au seuil `render.lod.error_px` (multiplié par le biais de la vue et de
l'instance) ; on prend le niveau le plus grossier dont l'erreur projetée est sous le seuil.

**La marge (contre SCN-F10).** Le niveau retenu à l'image d'avant (un octet par instance, dans un historique de la vue)
est gardé tant que l'erreur projetée reste dans la bande [seuil × (1 − `render.lod.hysteresis`),
seuil] ; une caméra qui oscille à la frontière ne fait plus basculer l'objet à chaque image.
**Déterministe** : même vue, même état, même niveau.

**Forcer** : par instance (`RenderedMesh.lod.forced`), par vue (`render.view.set {forced_lod}`),
globalement (`render.lod.forced`) ; le biais de même.

**La transition** : le saut se fait sous le seuil d'un pixel par défaut, caché par l'agrandisseur
temporel (le choix des systèmes à erreur sous le pixel, `etude-rendu.md` §2.2.6). Le **fondu tramé**
(les deux niveaux dessinés avec un motif complémentaire pendant `render.lod.dither_ms`) est écrit dans
le tramage et la matière neutre, éteint par défaut (`render.lod.dither = off`), mesuré par la mire
`object-detail` ; il ne coûte rien éteint (une constante de pipeline, `shaders-et-pipelines.md` §3.5).

**Grain** : l'instance pour un maillage sans hiérarchie ; le groupe de paquets pour un maillage à
hiérarchie (amendement 3).

