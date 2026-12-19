# Monde ouvert — 3.9 à 3.15 : objets posés, écarts, lointain, couches, sous-mondes, précision, édition (partie 3)

Index : [003-monde-ouvert-sommaire-et-validation.md](003-monde-ouvert-sommaire-et-validation.md)

### 3.9 Les objets posés par règles (`R-TV-20`)

030 produit les fiches `ObjectPlacement`. Ce design les fait naître. Il ne refait ni le graphe, ni
l'exécuteur, ni la fiche (EX-19 de 030 : un seul système de placement).

**D'où viennent les fiches.**

| Règle de 030 | Quand | Où sont les fiches |
|---|---|---|
| lourde | à la cuisson | dans la sorte cuite `vegetation_cell` du morceau |
| légère | à la préparation du morceau (§3.5), dans la tâche `prepare` de 017 | dans le tampon de préparation, jamais écrites |

La règle légère tourne donc dans la **même file** que le streaming du monde (EX-18). Il n'y a pas de
planificateur de génération à part, ni de rayon de génération à part : la portée de la grille suffit.

**L'identité.** Chaque objet posé reçoit un `StableId` tiré de l'empreinte
`H(graine du monde, CellKey, identité de la règle, rang)` (T-MON-7). Deux machines, deux chargements,
deux ordres de fils donnent la même identité. 030 garantit déjà le même rang et les mêmes octets
pour une même graine (`placement_same_bits_x86_arm`).

**La naissance.**

| Drapeau de la fiche | Ce qui naît | Partie du morceau | Coût |
|---|---|---|---|
| `interactive = true` | une entité de scène : asset, `Placement` en `f64` (coin de cellule + placement relatif), `StableId` | autorité, dans le `CreationBatch`, datée | une ligne d'archétype |
| `interactive = false` | une instance immobile de 014, sans entité ; une forme cuite de 027 si l'asset en a une | présentation | une rangée de bloc ; aucune ligne d'ECS |

**La promotion.** Un système de jeu peut demander qu'une instance devienne une entité : un rocher
touché par une explosion, une caisse qu'on ramasse. Il appelle `WorldService::promote(instance)` ou
la commande `world.instance.promote`. Dans la même image :

1. l'instance est masquée dans son bloc (bit de masque, aucune reconstruction) ;
2. l'entité naît à la même place, avec la même identité, au pas daté ;
3. l'écart de la cellule note la promotion.

Aucun saut visible : l'instance et l'entité ont le même maillage et la même place
(`promotion_has_no_visible_jump`). Un objet promu reste une entité tant que la cellule est active.
À la sortie de la cellule, il est rangé dans l'écart s'il a changé ; sinon, il redevient une
instance au retour.

**Le mélange avec les objets de l'auteur.** Un objet posé à la main dans la scène reste un objet de
scène, rangé par §3.2. L'auteur peut **figer** un objet posé : `world.placed.bake` le copie dans la
scène, avec son identité, et l'écarte de la règle (écart de type « retiré » côté règle).

### 3.10 Les écarts de cellule

Le format est celui de 006 (`t3dd.cell_delta.v1`, §3.22.1) : en-tête avec la clé de cellule et la
**base** (empreinte du contenu du morceau, `ContentHash` du descripteur). Ce design dit ce qu'un monde
ouvert y range et quand.

| Entrée de l'écart | Quand elle s'écrit | Au retour |
|---|---|---|
| objet retiré (par `StableId`) | entité détruite ; instance cassée par promotion puis destruction | l'objet ne naît pas |
| champs `saved` changés (par `StableId`, chemin de champ) | sortie de la cellule, ou sauvegarde de partie | appliqués au lot avant l'entrée |
| objet ajouté (asset, placement, champs) | un objet de jeu laissé dans la cellule (objet posé par le joueur, cadavre gardé) | né avec le lot |
| promotion | §3.9 | l'objet naît entité |

**Qui possède un objet qui change de cellule.** Une entité mobile appartient à la cellule de sa
position au moment de la sortie. Elle passe d'un écart à l'autre : « retiré » dans l'ancienne cellule
si elle y était née, « ajouté » dans la nouvelle.

**L'écriture.** Les écarts s'écrivent en fond, par région (fichier par carré de
`world.delta.region_cells` cellules de côté, défaut 32), sans bloquer une image (T-MON-15). La
sauvegarde de partie (029) range les écarts des cellules, actives ou non.

**La version de génération.** Si la base ne correspond plus (monde recuit, règle changée), 006 garde
l'écart sans l'appliquer (`scene.cell_delta_base_changed`). Ce design ajoute la **migration
déclarée** : une règle qui change de version déclare une fonction de migration
(`DeltaMigration`, en Rust, enregistrée par le module du jeu). Elle reçoit l'ancien écart et la
nouvelle liste d'identités ; elle rend le nouvel écart. Sans migration, l'écart reste gardé et
signalé ; rien ne se perd.

### 3.11 Le lointain

**Couches de lointain.** Une couche (`HlodLayer`, asset) porte un constructeur, ses réglages, sa
couche parente. Chaque objet reçoit au plus une couche (champ du composant de rendu, ou règle par
sorte d'asset, ou la couche par défaut de la grille).

| Constructeur | Ce que donne la cellule | Usage | Niveau |
|---|---|---|---|
| `instances` | les objets eux-mêmes, au niveau de détail le plus bas, en instances | objets répétés | MUST |
| `merge` | les objets fondus en un maillage à **grappes hiérarchiques** (`t3dd_geometry`), matières gardées ou fondues en atlas | cas général, défaut | MUST |
| `shell` | une coque fermée par cellule (voxels, maillage de surface, simplification), matières cuites en atlas | villes et rochers vus de très loin | MUST |
| `bricks` | les objets en briques de voxels 4³ | forêts, feuillage lointain ; quand 021 le fournit | SHOULD |
| `image` | imposteurs ré-éclairables à niveaux | objets isolés très loin | SHOULD, après mesure |
| `custom` | une fonction Rust enregistrée par un module | cas d'un projet | MUST (le point d'entrée) |

**La construction** (`t3dd_world_build`, outil).

1. Niveau 0 : chaque cellule construit son lointain **depuis les objets d'origine** de ses morceaux.
2. Niveau n+1 : chaque cellule construit depuis les **grappes du niveau n** de ses cellules filles
   (Q-4). La hiérarchie de grappes borne l'erreur ; le coût reste en O(objets).
3. Chaque grappe porte deux index : la **cellule fille** d'où elle vient (8 bits) et l'**objet
   d'origine** (24 bits dans la cellule). Ils servent au masque.
4. Chaque tâche a une **clé de contenu** : format, réglages résolus de la couche, constructeur,
   niveau, et le contenu (empreinte de la géométrie, matrice, matière, textures de chaque objet ; pour
   un niveau haut, les clés des filles). Le budget de mémoire et le nombre de fils n'entrent pas dans
   la clé. Un objet déplacé reconstruit sa cellule et les cellules au-dessus, rien d'autre.
5. Les tâches passent par la cuisson répartie de 018 : admission par octets de travail, les plus
   longues d'abord, reprise après coupure, plusieurs machines.
6. Les cuissons d'atlas et de coque utilisent le rendu hors ligne de 014 (T-IO-9) ; sans carte
   graphique, la tâche échoue avec `world.hlod.gpu_unavailable` et le reste continue.

**Bornes.** `world.hlod.max_triangles_per_cell` et `world.hlod.atlas_max_px` ont un défaut par
niveau de rendu (369). Une cellule qui dépasse est simplifiée plus fort et signalée
(`world.hlod_over_budget`) : plus de lointain à des millions de triangles (leçon de Trillion3D).

**La bascule** (Q-3). Le lointain d'une cellule se dessine quand sa cellule n'est pas **prête**. Une
cellule est prête quand :

- son morceau est actif ;
- ses pages de géométrie et de texture sont résidentes au niveau voulu (lu dans `ResidentView` de 017) ;
- ses pipelines sont prêts (013) ;
- sa partition de la structure de rayons est construite (§3.6.3), quand le lancer de rayons est actif.

Pas de nombre d'images fixe (`MO-F8`). À l'intérieur du lointain, la géométrie virtualisée choisit ses
grappes par **erreur projetée à l'écran**, avec le seuil de 014. La distance ne décide rien d'autre
que la portée de chargement.

**Le masque** (EX-8). Le monde publie à chaque changement un tampon de bits : un bit par cellule fille
prête de chaque cellule de lointain dessinée. La passe de tri de 014 lit le bit de la grappe : une
grappe dont la fille est prête n'est pas dessinée. Une cellule haute dont 3 filles sur 4 sont prêtes
dessine seulement le quart manquant. Plus de recouvrement ni de trou (`MO-F9`).

**La transition.** Au moment où une fille devient prête, ses grappes de lointain et ses objets se
croisent pendant `world.hlod.fade_frames` images (défaut 4) par un tramage temporel, que
l'anticrénelage de 032 lisse. `0` coupe le fondu.

**La destruction.** Un objet retiré (écart) met à zéro le bit de son objet d'origine dans les grappes
qui le contiennent : `world.hlod.object_mask`. Un objet promu masque aussi ses grappes dans le
lointain de son niveau 0. Aucun lointain n'est reconstruit en jeu.

### 3.12 Les couches de contenu

Une couche de contenu (`ContentLayer`) est un ensemble nommé d'objets. Elle a trois états :
**déchargée**, **chargée** (en mémoire, pas entrée), **active**. Un morceau n'entre que si toutes ses
couches le permettent (`world.layer.logic = all`, ou `any`).

- **État initial** : déclaré dans la scène du monde, par couche.
- **Changement en jeu** : `world.layer.set_state` (commande datée en réseau). Le serveur a
  l'autorité ; 028 réplique l'état. Changer une couche recalcule les cellules voulues une fois.
- **Couches injectées** : un contenu additionnel (017, partie `013-contenu-telecharge.md`) ou un module de jeu
  apporte un index de morceaux à lui, attaché au monde par son nom. Le monde de base ne change pas.
  Le retrait du contenu retire ses morceaux comme une sortie normale.
- **Dans l'éditeur** : chaque couche a un état d'édition (visible, chargée) distinct de son état en
  jeu.

Une couche de contenu est une donnée de partition, pas un drapeau de rendu : elle change ce qui est
lu sur le disque.

### 3.13 Les sous-mondes placés

Un sous-monde est une scène placée par une composition de 006 (§3.6), avec ses surcharges par
instance. Deux modes, choisis par placement :

| Mode | À la cuisson | En jeu |
|---|---|---|
| `fused` (défaut) | ses objets entrent dans le rangement du monde, transformés, avec des identités dérivées de (identité du placement, identité dans le sous-monde) | rien de propre : ce sont des objets du monde |
| `whole` | un morceau à part, dans la cellule du placement | entre et sort en entier |

Un sous-monde dont tous les objets sont des instances immobiles devient des rangées d'instances
seulement (ce qu'Unreal appelle un sous-monde figé). Aucun objet de jeu de plus.

**L'édition en place** (ce qu'Unreal offre par l'édition d'un Level Instance dans son contexte).
L'auteur édite le sous-monde **là où il est placé**, entouré du monde, sans ouvrir une autre scène.

1. `world.subworld.edit_begin {placement}` ouvre le document du sous-monde en édition. Ses objets
   se montrent à la transformation du placement choisi ; le reste du monde reste visible, grisé et
   non sélectionnable (réglage `world.subworld.dim_context`, défaut vrai).
2. Chaque édition s'écrit **dans le document du sous-monde** (006), pas dans le monde. Une valeur
   propre à ce placement s'écrit en **surcharge** de la composition (`world.subworld.edit_begin
   {placement, target = override}`) ; le défaut est `target = source`.
3. Les **autres placements chargés** du même sous-monde se mettent à jour en direct, par la
   projection de 006. Les placements hors des régions chargées ne sont **pas** chargés pour cela :
   seuls les placements dont la cellule est dans une région chargée se projettent (chargement
   partiel). Leur nombre total est lu dans l'index des descripteurs et montré (« 12 placements, 3
   chargés »).
4. `world.subworld.edit_commit` enregistre le document du sous-monde et marque ses morceaux et son
   lointain comme périmés, pour une recuisson en fond. `world.subworld.edit_cancel` annule par
   l'historique de 006.
5. Un seul sous-monde à la fois est en édition en place par auteur. Un sous-monde imbriqué s'ouvre
   depuis celui en cours (pile d'édition, `world.subworld.edit_begin` sur un placement intérieur).

La transformation du placement s'applique en `f64` (`WorldAffine`) ; l'édition se fait dans le repère
du sous-monde, sans erreur d'arrondi loin de l'origine. Ce que 006 doit offrir pour cela est demandé
(`R-MO-14`).

### 3.14 La grande précision

**Les positions.** Toute position du monde est une `WorldPosition` absolue (socle, ECS §3.12). Il n'y a
pas d'origine mobile dans les données (T-MON-1).

**L'origine de rendu.** Le rendu choisit chaque image l'origine de la vue (la caméra). Toute matrice
envoyée à la carte est réduite en `f32` relative à cette origine, une seule fois, par `relative_to`
(T-MON-2). Ce design ne refait pas ce calcul : il publie l'origine (`world.render_origin.get`).

**La table des décalages de cellule.** Les calculs en repère du monde sur la carte (bruit du sol,
triplanaire, ombres lointaines, eau) ont besoin d'une position stable loin de l'origine. Le monde
publie, par cellule de niveau 0 proche de la vue, son **décalage entier** au coin de la cellule de la
caméra, et la position de la caméra dans sa cellule en `f32`. Un shader calcule
`fract(décalage × taille / période)` en entiers, sans `f64` sur la carte. 014 et 024 lisent la table
(T-RND-39).

**L'origine mobile** (T-MON-3, option éteinte). `world.origin.mode = rebased` est prévu pour les
appareils où `f64` coûte trop. Le monde choisit une origine entière (coin de cellule) quand la caméra
s'en éloigne de `world.origin.rebase_m` (défaut 4 096 m). Il la publie aux **régions** : régions de
simulation de 027, origine de rendu de 014, son de 020. Les positions stockées ne changent jamais.
Le mode reste éteint tant que le banc `prep-monde-precision` sur appareil modeste ne l'a pas justifié.

**La précision en réseau.** 028 code les positions relatives à la cellule de l'entité (`CellKey` +
décalage quantifié). Ce design fournit seulement la clé.

### 3.15 L'édition d'un monde plus grand que la mémoire

**Les fichiers.** La scène du monde est une scène de 006 en tranches par identifiant. Pas un fichier
par objet (006 §11). L'édition en direct à plusieurs est à 366.

**Deux auteurs, deux cellules : pas deux tranches à coup sûr.** La tranche d'un objet dépend
**seulement de son identifiant**, pas de sa cellule (006 §3.4, disposition `sharded`). Deux objets de deux
cellules tombent dans la même tranche avec une chance de 1 sur le nombre de tranches (1/256 pour un
monde en 256 tranches). La garantie ne vient donc pas du fichier. Elle vient de la **fusion à trois
voies par objet, composant et champ** et du pilote de git de 006 (§3.19, DEC-143) : deux auteurs qui
changent deux objets différents changent deux entrées différentes de la tranche, et la fusion les
réunit sans conflit. Un conflit ne naît que si deux auteurs changent **le même champ du même
objet** ; 006 le liste dans le document. Essai : `two_authors_two_cells_merge_cleanly` (deux branches,
deux objets de deux cellules forcés dans la même tranche, fusion sans conflit).

**Où vivent les produits de la cuisson.** Rien de ce que `t3dd_world_build` produit n'entre dans le
dépôt : seuls les documents écrits par une personne y sont.

| Produit | Où | Pourquoi aucun conflit |
|---|---|---|
| scène du monde, sous-mondes, couches de lointain (réglages), règles de placement | **dépôt** (documents de 006 et assets) | fusion par objet de 006 |
| index des morceaux et ses correctifs | **cache local** de cuisson (018), reconstruit | clé de contenu : même entrée, mêmes octets |
| lointain (cellules de lointain, collision grossière) | **cache local** de cuisson, ou cache d'équipe de 018 s'il existe | adressé par contenu : deux machines écrivent les mêmes octets sous la même clé |
| carte réduite | **cache local** de cuisson | idem |
| index des descripteurs de l'éditeur | **cache local** de l'éditeur, reconstruit en fond | dérivé des tranches |
| régions chargées, objets épinglés | **réglages de l'utilisateur**, hors du dépôt | propres à chacun |
| écarts de cellule d'une partie | **sauvegarde** du joueur (029) | hors du dépôt |

Un dépôt fraîchement cloné reconstruit tout cela en fond ; l'éditeur reste utilisable pendant ce
temps (lointain absent marqué « en construction »). Le jeu livré reçoit les produits par la cuisson
de livraison, jamais par le dépôt.

**L'index des descripteurs.** `t3dd_world_build` tire des tranches, en fond, un descripteur par
objet : identité, nom lisible, sorte d'asset, boîte `f64`, couches de contenu, couche de lointain,
morceau. L'éditeur charge cet index en entier (~64 octets par objet : 64 Mio pour 10⁶ objets). La
recherche, les références et l'arbre de la scène marchent sans charger les objets.

**Les régions chargées.** Une région est une boîte nommée, sauvée **par utilisateur** (hors du dépôt).
`world.region.load` projette ses objets par la projection partielle de 006 (`scene.projection.add`) ;
`world.region.unload` les retire. Un objet **épinglé** (`world.pin.add`) reste chargé quelle que soit
la région. Les régions sont des commandes : un outil ou un agent les pilote sans interface.

**Le lointain dans l'éditeur.** Le lointain cuit couvre les régions non chargées
(`world.editor.show_hlod`, défaut vrai). L'auteur voit tout le monde ; il édite ce qui est chargé.

**La carte réduite.** `t3dd_world_build` rend le monde de dessus, cellule par cellule, en tuiles d'une
texture virtuelle (même producteur que le lointain, T-IO-9). Elle se met à jour par cellule changée.

**La cuisson en fond.** Une cellule touchée dans l'éditeur se recuit en fond (rangement, index
correctif, lointain). Le mode Play lit l'index correctif sans attendre la cuisson complète du lointain :
une cellule sans lointain à jour garde l'ancien, marqué périmé (`world.hlod.status`).
