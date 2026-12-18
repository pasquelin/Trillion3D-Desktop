# ecs — 3.12 Le placement et la hiérarchie (D12, EX-6, EX-10, Q-14) … 3.16 Les commandes et l'accès au monde
Index : [ecs.md](001-ecs-sommaire-et-validation.md)

### 3.12 Le placement et la hiérarchie (D12, EX-6, EX-10, Q-14)

**Les positions sont absolues, en `f64`, sans origine mobile** (`monde.md` Q-16). Trois
raisons, dans l'ordre de DEC-102 :

1. **Capable** : la double précision tient un monde de ±2⁴² unités (4,4·10¹² de part et
   d'autre de l'origine, 8,8·10¹² d'un bord à l'autre) avec un pas d'au plus 2⁻¹⁰ ≈ 0,00098
   unité, sous le millième (calcul sur le format : entre 2⁴² et 2⁴³, 52 bits de mantisse donnent
   un pas de 2⁴²⁻⁵² ; au-delà de 2⁴³ ≈ 8,8·10¹² unités de l'origine, le pas passe à 2⁻⁹ ≈ 0,002,
   ce que ce design ne promet pas ; `monde.md` 4.4) ; aucune
   origine à déplacer, donc aucune réécriture de toutes les positions visibles (`WLD-F9`),
   aucun repère à convertir pour le réseau (une position a le même sens sur toutes les
   machines, flux 6 de `reseau.md`), aucune dépendance du streaming de cellules (P6) à un
   recentrage (EX-22, EX-25).
2. **Rapide** : le coût est en mémoire et en bande passante (24 octets au lieu de 12 par
   position) ; mesuré (Q-ECS7, §12, un thread, 1 048 576 positions en une colonne, machine pas
   au repos) : 1,67 fois le `f32` pour l'intégration `p += v * dt`, 1,53 fois pour la distance à
   un point, 1,30 fois pour la copie vers un tampon contigu (à 65 536 positions : 2,38, 1,42 et
   1,15 fois). Les boucles
   qui veulent du `f32` vectorisé (élimination, rendu) travaillent sur des copies **relatives
   à la caméra**, calculées à l'extraction (`WorldPosition::relative_to` de `core.md`,
   `prep-maths` M9), jamais écrites dans le monde (EX-24).
3. **Réversible** : le type est `WorldPosition` de `t3dd_math` ; un changement de forme
   (par exemple une cellule entière et un décalage) ne toucherait que `t3dd_math` et la
   réflexion de ce type.

**Les composants spatiaux** (socle, module `spatial` de `t3dd_ecs`) :

| Composant | Champs | Taille | Rôle |
|-----------|--------|-------:|------|
| `Placement` | `position: WorldPosition` (3 × `f64`), `rotation: Quat` (`f32`), `scale: Vec3` (`f32`) — relatif au parent, ou au monde pour une racine | 56 octets avec l'alignement | `authored` |
| `GlobalPlacement` | `position: WorldPosition` (3 × `f64`), `linear: Mat3` (`f32`, rotation, échelle **et cisaillement**) dans le repère du monde | 64 octets avec l'alignement | `derived` |
| `ParentLink` | `parent: EntityHandle` | 8 octets | `authored` |
| `HierarchyLinks` | `first_child`, `next_sibling`, `previous_sibling` (`Option<EntityHandle>`), `depth: u16` | 28 octets | `derived`, tenu par le monde au point d'application |

Les enfants sont **chaînés par handles**, dans les deux sens, pas rangés dans un `Vec` par
entité : aucune allocation par parent, aucun pointeur, détacher un enfant coûte O(1). L'ordre
des enfants est celui de leur rattachement, et se change par commande (`entity.set_parent`
avec une position). Ces liens servent la structure (rattacher, détacher, énumérer) ; la
propagation, elle, ne les suit pas (ci-dessous). La position d'un enfant reste en `f64` : un
enfant peut être loin de son parent (un vaisseau de plusieurs kilomètres) sans perte (EX-24).

**Ce que le placement global sait porter** (contestation B5). Un enfant tourné sous un parent
d'échelle non uniforme a, dans le monde, un **cisaillement** : la position, une rotation et une
échelle par axe ne savent pas l'écrire. Le placement **local** reste position, rotation,
échelle (c'est ce que l'auteur édite) ; le placement **global** est une transformation affine :
la position en `f64` et une matrice 3 × 3 en `f32`. Composition :
`global.linear = parent.linear × (R_local × S_local)` ;
`global.position = parent.position + parent.linear × local.position` (le produit est fait en
`f64`, la matrice convertie pour l'occasion : neuf multiplications ; `WorldPosition::offset_linear`
de `t3dd_math`). Rien n'est perdu, rien
n'est refusé : un parent d'échelle non uniforme est permis, et l'enfant se dessine
cisaillé, comme la géométrie le veut. Ce que font les autres : la transformation globale de
Bevy est une affine (`GlobalTransform`, construite sur `Affine3A`, dont la documentation
dit que la décomposer suppose l'absence de cisaillement :
https://docs.rs/bevy_transform/latest/bevy_transform/components/struct.GlobalTransform.html,
version 0.20.1) ; Unity Entities calcule une matrice 4 × 4 par entité et range l'échelle non
uniforme dans une matrice à part (`PostTransformMatrix`, composée avec celle du parent :
https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/transforms-concepts.html). Ce
que cela change pour l'image : un objet attaché à un parent étiré se dessine comme sa
géométrie l'exige, au lieu d'un objet faussement tourné ou étiré dans le mauvais axe. Pour
l'interpolation et la publication (`frame.md` §3.9), une matrice sans cisaillement (colonnes
orthogonales, à la tolérance du réglage `ecs.spatial.shear_tolerance`) se publie en position,
rotation et échelle, exactes ; une matrice cisaillée se publie telle quelle, avec un drapeau,
et s'interpole colonne par colonne. `frame.md` §3.9 publie, lui, position, rotation et échelle
(64 octets) : une matrice cisaillée publiée telle quelle demande une forme d'enregistrement de
plus, qui ne tient pas dans ses 64 octets. Tranché ici pour P1, sans rien changer à sa taille :
une ligne cisaillée se publie par la décomposition la plus proche (rotation et échelle tirées de la
décomposition polaire de la matrice), avec un bit « cisaillé » dans le champ de drapeaux de
l'enregistrement, et se compte (`ecs.spatial.sheared_rows`, dans `world.status`) ; la forme
matrice exacte de l'enregistrement est au design du rendu (P3), qui lira ce bit.

**Téléportation** (`frame.md` §3.9). Un saut voulu (réapparition, chargement) se marque par un
bit de commutateur du magasin de `Placement`, posé par `TrackedMut<Placement>::mark_jump()` ou par la
commande qui pose une position ; l'extraction le lit avec la ligne et l'efface après la
publication. Rien de plus par ligne que ce bit.

**La propagation** (contestations B4 et EX-6, EX-10) est un système du socle, sur changement,
de la phase **`react`** de `frame.md` §3.7 (nœud 7) : après le point d'application de
`simulate`, donc elle voit les rattachements, créations et destructions du pas, et avant la
publication. Elle écrit `GlobalPlacement` par **`set_if_changed`** (ou la tranche suivie, qui
compare de même) : une ligne n'est marquée que si sa valeur change vraiment, quelle que soit la
façon dont le jeu a écrit `Placement` (tranche entière ou ligne à ligne). L'extraction, qui lit
les marques de `GlobalPlacement`, ne copie donc que ce qui a bougé (`frame.md` §3.9) ; le coût
est une comparaison de 64 octets par ligne recalculée, sans branche dans la tranche suivie.
Elle ne parcourt **pas** les listes chaînées : par nœud, un lien suivi coûte une lecture par
handle (quatre accès dépendants) plus une lecture de `Placement` au hasard ; une foule de
10 000 personnages qui portent chacun 20 entités attachées, tous en mouvement, ferait 200 000
nœuds à ce prix. **Règle écrite pour P6b et P6d** (seconde passe, `etude-pnj-navigation.md` §8) :
**un PNJ de foule n'a pas d'entités attachées**. Ses accessoires et ses os vivent dans des
colonnes de largeur fixe de sa propre ligne (une famille d'IA, une pose de foule), évaluées par
lots ; seuls les personnages proches ou principaux portent une hiérarchie, et c'est là que la
table en ordre de parcours sert.

Elle s'appuie sur une **table de hiérarchie en ordre de parcours**, tenue par le monde :

- par arbre (une racine et ses descendants), un segment contigu de lignes
  `{ entité, rang du parent dans le segment, archétype, ligne }`, parents avant enfants ;
- tenue au point d'application de `simulate` (à la fin du nœud « entités et journal », par
  l'observateur de structure qu'inscrit le module `spatial`, §14) : un rattachement
  ou un détachement reconstruit les segments des arbres touchés (coût proportionnel à leur taille, une fois, pas à chaque pas) ; les
  segments vivent dans des blocs, comme les colonnes ;
- l'archétype et la ligne y sont tenus à jour par le nœud « entités et journal » quand une
  entité change de place (déplacement ou échange).

Deux façons de propager, chacune là où elle est la meilleure (DEC-102, pas de compromis) :

| Forme | Ce qu'elle fait | Accès par nœud | Gagne quand |
|-------|-----------------|----------------|-------------|
| **par arbres sales** | les racines dont un nœud a une ligne de `Placement` marquée (lu dans les marques, §3.6), puis leurs segments, dans l'ordre : le parent est toujours plus haut dans le même segment, déjà calculé | une lecture linéaire de la table, une lecture de `Placement` par l'archétype et la ligne (au hasard), une écriture de `GlobalPlacement` (au hasard), le parent lu dans la table de travail (linéaire) : **deux accès au hasard**, aucun accès dépendant d'un autre | peu d'arbres modifiés (scène surtout immobile) |
| **par niveaux, en parcours des lignes** | pour chaque profondeur, de la racine vers les feuilles : un parcours linéaire des colonnes `GlobalPlacement` et `Placement` des lignes de cette profondeur (archétype par archétype, bloc par bloc), le parent lu par sa ligne dans `GlobalPlacement` | lecture et écriture **linéaires** ; un accès au hasard (le parent), dont une grande part est déjà en cache quand les enfants d'un parent sont voisins | presque tout bouge (la foule) |

La forme est choisie à chaque pas par **son coût prévu sur la machine où l'on tourne**, pas
par un seuil fixe : `bevy_transform` cesse de suivre les arbres immobiles au-delà de 30 %
d'entités en mouvement (https://docs.rs/crate/bevy_transform/latest/source/src/systems.rs),
mais ce point de croisement dépend du rapport entre le coût d'un accès au hasard et celui d'un
parcours linéaire, qui change d'une machine à l'autre ; un seul banc, sur une seule machine,
ne peut pas dire qu'il vaut ailleurs (DEC-105). Donc :

- **étalonnage au démarrage**, hors frame, **à côté** de celui de l'ordonnanceur (lui mesure un
  réveil, celui-ci un coût de calcul par nœud) : sur une hiérarchie synthétique de quelques
  milliers de nœuds, le monde mesure le coût par nœud des deux formes, `c_sales` et `c_niveaux`.
  La mesure est une tâche de fond posée avec `TaskTraits { family: Some(Family::Frame) }`
  (`ordonnanceur.md` `0430d6e`, §13 point 16) : seuls les workers de frame la prennent, entre
  deux exécutions, donc elle mesure **là où la propagation tourne** — sur une machine à deux
  niveaux de cœurs, un cœur lent donnerait un choix faux. Elle se fait avant le premier lot, et
  à chaque `task.topology.changed`. Coût : de l'ordre d'une milliseconde, une fois ;
- **à chaque pas**, avec `d` nœuds à recalculer et `n` nœuds attachés en tout : par niveaux si
  `n × c_niveaux < ecs.spatial.level_pass_margin × d × c_sales`, sinon par arbres sales ;
- les deux formes font **les mêmes opérations sur chaque nœud** : le choix ne change pas le
  résultat au bit près (test `propagation_forms_agree`), donc il n'entre pas dans l'invariance
  du monde.

`ecs.spatial.level_pass_margin` (défaut 1) est un multiple de coûts étalonnés sur la machine
même : sa bonne valeur ne dépend pas de la machine. Le banc annoncé `bench/ecs-hierarchie`
(deux charges : 10 000 racines × 20 attachés ; 1 % puis 100 % des racines qui bougent ;
profondeur 1 à 6 ; trois formes : listes chaînées comme témoin, arbres sales, niveaux) vérifie
que le choix étalonné n'est battu par aucune forme mesurée **au-delà du bruit** (DEC-103), à
chaque charge (DEC-130 : tout gain lisible compte, sans marge) ; si une forme gagne aux deux
charges au-delà du bruit, elle seule reste, par amendement ; si chacune gagne sur une charge, les
deux restent, choisies par l'étalonnage.

Coût attendu par nœud, avant mesure : listes chaînées, cinq à six accès dépendants ; arbres
sales, deux accès indépendants ; niveaux, une lecture et une écriture linéaires et un accès
au parent. En parallèle : les arbres sales sont des segments indépendants, donnés aux tâches
en plages ; les niveaux sont des parcours de blocs, découpés par l'ordonnanceur. Ce que les
tâches produisent en plus du placement suit le contrat de `ordonnanceur.md` §3.18 (§3.9) : la
liste des segments à reprendre passe par une sortie rangée par bloc, lue dans l'ordre ; le
nombre de lignes recalculées, par un compteur entier par participant. Les résultats
s'écrivent dans `GlobalPlacement` par ligne, en tranche suivie : seules les lignes
**réellement** changées sont marquées (§3.6). Une entité sans parent a son `GlobalPlacement`
calculé de son `Placement` quand il change. L'état est cohérent à un point unique du pas
(EX-6).

**L'interpolation** des placements entre deux pas fixes (T-CPU-6) appartient à `frame.md` :
son interpolateur garde lui-même l'état précédent des seules entités en mouvement (`frame.md`
§3.9) ; le monde ne garde pas de placement précédent. Accepté tel que `frame.md` l'écrit.

### 3.13 La réplication, prévue dès maintenant (D12)

Ce design ne réplique rien : il fixe la forme des données pour que P9 n'ait ni pont ni second
mécanisme (`NET-F1`).

| Besoin de P9 | Ce que le monde porte dès P1 |
|--------------|------------------------------|
| ce qui est répliqué (EX-24, Q-1) | `replicated` sur la déclaration du composant, dérogation par champ (`#[reflect(replicate = false)]`), et le **nom d'un réglage de quantification** par champ (`#[reflect(quantize = "net.position")]`) : la précision est un réglage, pas une constante (EX-27) |
| ce qui a changé, par destinataire (EX-25, Q-2, Q-16, Q-17) | marques de ligne (§3.6) comparées à la **dernière version acquittée** par chaque destinataire ; masque par champ calculé à l'envoi, sur les seules lignes marquées ; journal de structure gardé sur `ecs.log.retained_ticks` pas ; un destinataire plus ancien que la fenêtre reçoit un état complet |
| identité réseau (EX-22) | `NetIdentity` (64 bits) posé par P9, et son index ; pour une entité venue d'un document, dérivée de son `StableId`, donc la même sur toutes les machines sans échange ; un handle de session ne circule jamais sur le réseau |
| autorité (EX-23) | `Authority { owner: MachineId }` sur l'entité, et une petite table de dérogations par type de composant, en données ; depuis DEC-136, le monde l'impose quand il ne fait pas foi (`ecs.authority.check = remote`, §3.17.1) : systèmes d'autorité hors du graphe, structure et valeurs des entités d'une autre machine refusées ; P9 refuse en plus, à l'arrivée, une action d'un client sur ce qui ne lui appartient pas |
| atomicité (EX-26) | ce qui arrive pour une entité s'applique au même point d'application ; un **groupe** déclaré d'entités (`ReplicationGroup`) s'applique au même point ; une référence pas encore résolue (handle d'une entité pas encore reçue) reste en attente dans le champ, le reste s'applique |
| déterminisme (rejeu, prédiction) | ordre de parcours et ordre d'application déterministes, indépendants de la machine (§3.7, §3.8, invariance), versions sans horloge (§3.6) ; aléa rangé dans le monde, sans état partagé (§3.17) |
| prédiction et retour en arrière (DEC-136) | drapeau `predicted` par type, commutateur `Predicted` par entité, systèmes `predicted`, photo du pas et retour en arrière sous l'option `rollback` (§3.17) |
| détecter une désynchronisation | empreintes par composant, rangées par identité, stables d'une machine à l'autre (§3.17) |
| désigner un type sur le fil | jamais par sa clé, qui dépend des modules présents (§3.4) : P9 négocie à la connexion une table nom stable → empreinte de forme → clé locale, et refuse un type dont l'empreinte diffère |
| positions (EX-27, EX-28) | `f64` absolues, repère commun à toutes les machines (§3.12) |

Ce que P9 aura à concevoir : transport, pertinence, priorité, quantification, compression
par écart, prédiction et réconciliation. Ce que P1 lui donne de plus depuis DEC-136 : §3.17.

### 3.14 La réflexion (`t3dd_reflect`)

**Le contrat.** Une seule description statique par type, produite à la compilation par
`#[derive(Reflect)]`, rangée dans le binaire, **jamais inscrite au démarrage** : un module la
donne à son étape `declare` (`core.md` §3.7) en nommant des `&'static TypeDesc`. Elle sert
cinq consommateurs, sans seconde dérivation :

| Consommateur | Ce qu'il lit |
|--------------|--------------|
| `commandes.md` : schémas JSON, validation, catalogue | noms, types, bornes, longueurs, motifs, unités, documentation des champs |
| `reglages.md` : déclaration et formulaires des réglages | les mêmes, plus le défaut |
| `scene.md` : texte de la scène, versions, migration, remappage des références | nom stable, version, alias, champs, défaut, champs qui sont des références d'entité, rôle (ce qui s'enregistre) |
| l'inspecteur de l'éditeur (P3b) | champs, lecture et écriture par chemin, catégories et libellés (niveau « textes ») |
| le réseau (P9) | drapeaux `replicated`, nom du réglage de quantification |

**Deux niveaux, dont un optionnel (EX-7, Q-5).**

| Niveau | Contenu | Présent |
|--------|---------|---------|
| exécution | nom stable, version, alias, genre (structure, énumération, n-uplet, valeur opaque), champs : nom, genre de valeur, bornes, longueur, motif, unité, drapeaux (`saved`, `replicated`, `read_only`, `entity_ref`, `world_position`), défaut, empreinte de forme | partout, jeu livré compris (sauvegarde, réseau, commandes) |
| textes | documentation de chaque type et de chaque champ, titre, catégorie, indications d'éditeur | seulement si la feature `descriptions` de `t3dd_reflect` est active : éditeur, outils, hôtes de développement ; un jeu livré ne l'a que si son projet le demande (par exemple pour piloter le jeu livré par `link` avec des schémas documentés) ; accepté par `commandes.md` (son catalogue dit `texts: "absent"`) |

**L'accès aux valeurs, en Rust sûr.** Le trait `Reflect` (objet de trait, `Any` comme
super-trait) offre : la description, la lecture et l'écriture d'un champ par rang
(`field`, `field_mut`, générées par la dérivation comme un `match` sur le rang qui rend
`&self.champ`), l'affectation depuis une autre valeur réfléchie (conversion `dyn Reflect` →
`dyn Any` → type concret, contrôlée), et le parcours par un visiteur (`visit`). Aucun
décalage d'octets, aucun pointeur : la dérivation écrit le code qu'un humain écrirait, et le
compilateur le vérifie. L'essai (§10) l'a compilé et testé (écriture d'un champ par nom,
bornes vérifiées, type faux refusé). Les écritures par la réflexion passent par la porte des
commandes ou par la scène, jamais par un chemin chaud : elles coûtent un `match` et une
conversion vérifiée par champ, sans allocation pour un champ scalaire.

**Les attributs** (`#[reflect(…)]`) : `rename`, `alias("ancien_nom")`, `skip`,
`default = expr`, `range(a..=b)`, `length(a..=b)`, `pattern = "…"`, `unit = "m/s"` (liste
fermée d'unités, vérifiée par la dérivation), `replicate = bool`, `quantize = "réglage"`,
`read_only`, `editor(category = "…", hidden)` (niveau « textes »). Au niveau du type :
`name = "module.nom"`, `version = N`, `alias("module.ancien")`. La documentation vient des
commentaires `///`, gardés seulement au niveau « textes ».

**Ajouts de la seconde passe aux attributs et aux genres.**

| Ajout | Sens | Pourquoi | Vérifié par |
|-------|------|----------|-------------|
| `editor(display = "color" \| "angle" \| "length" \| "slider" \| "hidden")` (niveau « textes ») | la forme sous laquelle l'inspecteur montre le champ ; `hidden` existait | DEC-144 (`etude-debug.md` §4, point 4) : l'inspecteur de P3b lit la réflexion, il ne devine pas qu'un `[f32; 4]` est une couleur | test de dérivation ; absent du jeu livré (niveau « textes ») |
| `unit` : la liste fermée d'unités prend les **unités photométriques** de `PhotometricUnit` (`core.md`, `core-L1` : lumen, candela, lux, nit…), et celles de l'audio : décibels (`dB`, `dBTP`), sonie (`LKFS`), échantillons (`samples`) | une lumière, un niveau sonore, une taille de bloc audio se déclarent dans leur unité réelle | DEC-181 (`etude-usages-hors-jeu.md` §3.5, §9.1) ; `etude-audio.md` §4 (demande à `reglages.md`) | la dérivation refuse une unité hors de la liste ; le contrôle de forme traite un changement d'unité comme aujourd'hui (version exigée) |
| `color_space = "…"` sur tout champ d'un type de couleur, valeur prise dans `ColorSpace` (`core.md`) | l'espace dans lequel la valeur est écrite et lue | DEC-181 (`etude-usages-hors-jeu.md` §2.4) : une couleur d'un document dit dans quel espace elle est ; les transformations sont à P3c et P2 | la dérivation **refuse** un champ de couleur sans espace (message qui nomme le champ) ; changer l'espace d'un champ existant exige une version, comme une unité |
| genres `relation` (§3.18), `asset_ref` (§3.3), `rate` (`Rate` de `core.md`), `timecode` (`Timecode` de `core.md`) et `timecode_format` (`TimecodeFormat { rate, drop_frame }` de `core.md`) | la scène, les commandes et le réseau savent ce que le champ désigne. Un `Timecode` seul ne désigne aucun instant : `core.md` en sépare le format. Un champ de genre `timecode` **dit donc d'où vient son format**, par l'un de deux attributs, et la dérivation refuse un champ qui n'en porte aucun (`ecs.timecode_without_format`, avec le nom du champ) : `timecode(format = "24000/1001", drop_frame = false)`, un format fixe, ou `timecode(format_field = "…")`, le nom d'un champ voisin de genre `timecode_format` (le format change avec la donnée, par exemple celui d'une source) | DEC-151, DEC-145, DEC-181 | tests du lecteur et de l'écrivain pour chaque genre (L1) ; `timecode_field_without_format_refused` (L2) |
| genres `cell_key` (`CellKey`, §3.22.1) et `text_key` (troisième passe) : un champ `text_key` porte une **clé de texte** que la localisation résout, jamais un texte montré tel quel ; un écran de `scene.md` refuse une chaîne littérale dans un tel champ (`scene.md` §3.22.2, T-UI-9) | le texte d'un jeu se traduit sans toucher aux données ; la clé d'une cellule se lit partout de la même façon | T-MON-1, T-UI-9, T-UI-10 | tests du lecteur et de l'écrivain (L1) |
| `#[component(group_key)]`, `#[component(relation(…))]`, `#[component(cosmetic)]`, `#[system(cosmetic)]` (dérivation de L6) | §3.19, §3.18, §3.20 | — | tests de compilation réussie et refusée (L6) |

**Le contrat de la réflexion est une donnée, pas la dérivation** (T-ECS-10, `etude-p1-ecs.md`
R10). `TypeDesc`, `FieldDesc` et `VariantDesc` sont un **contrat de données** (nom stable, version,
alias, genres, bornes, drapeaux, empreinte de forme) ; leur source est aujourd'hui
`#[derive(Reflect)]`, demain peut-être la réflexion à la compilation du langage (objectif de projet
de Rust « réflexion et `comptime` », accepté pour 2026 à 2028, expérimental :
https://rust-lang.github.io/goals/2026/reflection-and-comptime.html, lu par l'étude). Règle :
`ReflectReader`, l'écrivain, le rédacteur de schémas de `commandes.md`, la scène et le réseau ne
lisent **que** ces descripteurs et le trait `Reflect`, jamais un attribut ni un détail de la
dérivation. Test `handwritten_desc_passes_reader_tests` (L1) : un `TypeDesc` écrit à la main, sans
dérivation, passe les mêmes tests du lecteur, de l'écrivain et de l'empreinte de forme que son jumeau
dérivé (L2 : `derived_desc_equals_handwritten`). Le suivi de l'objectif de Rust se fait à chaque fin
de chantier, au rapport.

**Noms et versions (EX-25, pour `scene.md`).** Le nom stable d'un type est `module.nom` en
`snake_case` ; un renommage garde l'ancien nom en alias, consulté seulement quand un nom
lu est inconnu : une construction qui n'ouvre que des documents à jour ne paie rien. Chaque
type porte une **version** (entier, posée par l'auteur) et une **forme** calculée à la
compilation : pour chaque champ, son nom, ses alias et son genre, plus une empreinte du tout. Le
contrôle (un test qui compare à la forme enregistrée dans le dépôt) refuse ce qui est
dangereux, et seulement cela (accord avec `scene.md` §3.5) : un champ **existant** — retrouvé par
son nom ou un alias — dont le **genre** ou l'**unité** change sans que la version change (le sens, lui, ne se voit pas : c'est à l'auteur). Ajouter ou retirer un
champ, ajouter une variante, renommer avec un alias passent sans version : la scène remplit un
champ ajouté par le défaut actuel et garde un champ retiré comme inconnu. La migration elle-même
est à `scene.md`.

**Les types fournis** : entiers, flottants, booléen, `String`, `Option<T>`, `Vec<T>`,
tableaux, énumérations sans et avec données ; `NameId`, `StableId`, `Nanos` (`core.md`) ;
`Vec3`, `Quat`, `Mat4`, `WorldPosition` (`t3dd_math`, par leurs accesseurs publics) ;
`EntityHandle` (implémenté dans `t3dd_ecs`, genre `entity_ref`).

**Le chemin d'un champ** (amendement 1, avec l'amendement 2 de `core.md`). `FieldPath` n'est plus
défini ici : il vit dans `t3dd_base` (`core.md` §3.3), parce que l'erreur du moteur le porte et que
`t3dd_base` ne peut pas nommer `t3dd_reflect` ; `t3dd_reflect` le **réexporte**, et ses signatures
ne changent pas. `t3dd_base` n'y voit que des rangs ; **la réflexion en donne le sens**, par le
`TypeDesc` de chaque niveau : dans une structure ou un n-uplet, le rang du champ ; dans une liste
ou un tableau, l'indice de l'élément ; dans une énumération à données, **deux pas**, le rang de la
variante puis celui du champ (le chemin se lit alors depuis la seule description, et un chemin
vers une variante qui n'est pas la variante courante est refusé, `ReflectError::NoSuchField`) ;
`Option` ne prend pas de pas. La réflexion écrit la forme en noms (`/spawn/count`,
`/items/3/count`, `/shape/sphere/radius`) depuis le type de départ (`write_path_names`). La
capacité est celle de `core.md` : 31 octets de rangs, au moins 6 pas de toute taille et jusqu'à 31
pas de rang sous 128. Ce qu'elle laisse dehors est vérifié : le test
`declared_types_fit_field_paths` (L1) parcourt chaque type déclaré, sans entrer deux fois dans un
type récursif, et refuse celui dont le chemin le plus long vers un champ, en comptant 5 octets par
indice de liste, dépasse la capacité, en nommant le type et le chemin ; dans un type récursif, un
chemin trop long est refusé là où il faudrait le construire (`ReflectError::PathTooLong` : une
liaison d'interface, un pas d'édition de la scène), et le lecteur de valeurs continue sa lecture
et écrit dans ses erreurs un chemin marqué tronqué.

**Une seule dérivation, et des lecteurs éprouvés** (`commandes.md` §3.3.1, contestation B7).
Trois voies :

| Voie | Ce qu'elle donne | Ce qu'elle coûte |
|------|------------------|------------------|
| **(c) retenue** — garder des analyseurs éprouvés pour la syntaxe (`serde_json` pour les commandes, `toml_edit` pour les réglages, `toml_parser` pour la scène), et **un seul lecteur et un seul écrivain du sens**, pilotés par la réflexion, **écrits une fois** dans `t3dd_reflect` (ci-dessous : lecteur à événements, adaptateurs `serde` en option), sans aucune dérivation `serde` sur nos types | une seule source des noms, des bornes et des champs inconnus (refusés pour une commande ; pour la scène, la graine peut les garder dans un réceptacle, au choix de `scene.md`) ; des lecteurs éprouvés ; rien à écrire par format ni par type | un appel indirect par champ (lecture hors des frames : commandes, fichiers) ; `serde` sans dérivation dans `t3dd_reflect` (`serde` 1.0.229 tire seulement `serde_core`, licences contrôlées : ok) ; les messages d'erreur sont écrits une fois, avec le chemin du champ et la plage admise. Essai D (§10) : aller-retour JSON exact, valeur hors bornes et champ inconnu refusés, sans dérivation |
| (a) un lecteur et un écrivain JSON à nous, pilotés par la réflexion | une seule dérivation | réécrire un lecteur JSON, puis un par format (réglages, scène) |
| (b) garder la dérivation `serde` à côté | rien à écrire | deux dérivations par type qui peuvent diverger ; un test `reflect_names_match_serde` ; deux coûts de compilation |

**Retenue** (tour d'accord, point 6) : aucune dérivation `serde` sur nos types ; **un seul
lecteur de valeurs et un seul écrivain, pilotés par la réflexion, dans `t3dd_reflect`** ;
`t3dd_command` (JSON par `serde_json`), `t3dd_settings` (TOML par `toml_edit`) et `t3dd_scene`
(TOML en flux par `toml_parser`) l'emploient.

**Un lecteur à événements, deux entrées.** Les trois formats n'arrivent pas sous la même forme :
`serde_json` pilote un visiteur `serde` ; `toml_parser` 1.1.5 est un analyseur « qui pousse » des
événements avec leur empan, sans arbre ni `serde` (sa documentation :
https://docs.rs/toml_parser/latest/toml_parser/) ; `toml_edit` 0.25.19 rend un arbre dont chaque
valeur garde sa position (et n'offre `serde` que par une option, qui tire `serde_core` et
`serde_spanned` : https://docs.rs/crate/toml_edit/latest/features). Le cœur est donc un **lecteur à
événements**, sans `serde` :

| Pièce | Où | Ce qu'elle fait | Qui l'emploie |
|-------|----|-----------------|---------------|
| `ReflectReader` | `t3dd_reflect`, toujours | remplit une `&mut dyn Reflect` (partie de sa valeur de départ) à partir d'**événements de valeur** : début et fin de table, clé, début et fin de liste, scalaire avec son genre (entier, flottant, booléen, texte) et son **empan** dans le texte. Typage strict (un texte n'est jamais un nombre, un flottant jamais un entier), bornes, longueurs et motifs vérifiés pendant la lecture, une seule passe ; noms de champ et de variante, puis leurs **alias** seulement si le nom est inconnu ; champs inconnus refusés, ou gardés selon l'appelant : le lecteur saute alors la valeur et rend au réceptacle de l'appelant le chemin du champ et l'**empan de toute la valeur**, dont l'appelant tire le **texte d'origine** (`scene.md` §3.4 : l'écrivain le remet à l'identique). Ni nom de structure réservé ni `serde_spanned` : les événements portent déjà les empans. Chaque erreur donne le chemin du champ (`/spawn/count`), la plage admise et l'empan | `t3dd_scene` (événements de `toml_parser`, en flux, sans arbre) ; `t3dd_settings` (parcours de l'arbre de `toml_edit`, positions comprises) |
| `ReflectSeed` | `t3dd_reflect`, option `serde` | adaptateur : un `serde::de::DeserializeSeed` qui traduit les appels du visiteur `serde` en événements pour `ReflectReader` ; les erreurs sont les mêmes, plus la ligne et la colonne de `serde_json` | `t3dd_command` (JSON) |
| écrivain : `Reflect::visit` et `ValueVisitor` | `t3dd_reflect`, toujours | parcourt une valeur, champ par champ, dans l'ordre de déclaration, avec les noms stables | `t3dd_scene` et `t3dd_settings` écrivent leur TOML par ce parcours (`toml_writer`, `toml_edit`) |
| `ValueToSerde` | `t3dd_reflect`, option `serde` | adaptateur : `serde::Serialize` pour une `&dyn Reflect`, au-dessus du même parcours | `t3dd_command` (résultats JSON) |

L'option `serde` n'expose que ces deux adaptateurs et la conversion de `ReflectError` en erreur
`serde` ; elle tire `serde` 1.0.229 sans dérivation (qui ne tire que `serde_core`). `t3dd_settings`
et `t3dd_scene` n'ont pas besoin de `serde` du tout. Deux couches de syntaxe TOML coexistent
(`toml_edit` pour les réglages, qui réécrit un fichier en gardant sa forme ; `toml_parser` seul
pour la scène, en flux) et partagent le même analyseur de base (`toml_edit` lit par
`toml_parser`) : le point 6 du tour d'accord l'admet ; chacun dit pourquoi dans son design.

**Les alias sur les variantes d'énumération** (`scene.md` attente 4) : `#[reflect(alias("ancien"))]`
se pose aussi sur une variante ; `VariantDesc` porte ses alias ; le lecteur ne les consulte que si
le nom lu est inconnu, comme pour les champs et les types (EX-25).

**Ce que `commandes.md` demande en plus, et ce que ce design donne :**

- **une valeur de départ pour tout type d'argument** : `TypeDesc::default_value` (§4). Elle
  est facultative en général (un handle d'entité n'a pas de défaut qui ait un sens) ; la
  dérivation la remplit quand le type implémente `Default` ou quand chaque champ a un
  `#[reflect(default = …)]` ou un type qui en a une. Un type sans valeur de départ ne peut
  pas servir d'argument : c'est l'enregistrement de la commande qui le refuse, en nommant le
  champ fautif, avant tout démarrage ;
- **`field_mut` par rang pour tout type d'argument** : déjà dans le trait `Reflect`, pour
  tout type dérivé ; les types fournis (`Option`, `Vec`, tableaux, énumérations) l'ont aussi,
  par rang d'élément ou de variante ;
- **un seul endroit pour la graine et l'écrivain** : `t3dd_reflect`, tranché par le tour
  d'accord ; `t3dd_command` n'écrit pas les siens.

### 3.15 Ce que le monde fournit à `scene.md`, et ce qu'il lui laisse

| `scene.md` aura besoin de | Ce design le fournit | Où |
|---------------------------|----------------------|-----|
| retrouver un type de composant par le nom écrit dans un document, même ancien | registre par nom stable, alias, version et empreinte de forme de chaque type ; module propriétaire, pour nommer un module absent | §3.4, §3.14 |
| créer et lire un composant sans connaître son type à la compilation | `World::insert_reflected(entity, key, &dyn Reflect)` — qui **marque la ligne changée** à la version du nœud qui l'appelle, comme toute écriture (attente 8) — et `read_reflected(entity, key)` (une valeur réfléchie empruntée), avec l'accès exclusif ; `World::type_by_name` (nom stable, alias, module absent nommé par le préfixe du nom) ; valeurs construites depuis le défaut du type puis remplies champ par champ | §3.4, §3.14, §4 |
| ranger les valeurs du document sans une allocation par valeur, et les projeter sans conversion par valeur (attente 1) | colonne détachée par type (`DetachedColumn`), hors archétype, qui copie des lignes vers une autre colonne détachée, dont celles d'un `CreationBatch` ; `Clone` exigé des composants `authored` (attente 7) | §3.8 |
| réserver les handles de tous les objets avant la création, pour remplir les références (`scene.md` §3.11) | `World::reserve_entities`, dans un nœud exclusif (frontière ou lot de service) : de vrais `EntityHandle`, connus d'avance, dans un ordre déterministe ; `EcsError::Reserved` tant que l'entité n'est pas créée | §3.3 |
| une référence pendante (attente 3) | `EntityHandle::DANGLING`, toujours `Stale` | §3.3 |
| un lien vers un objet d'un autre document (attente 5) | `ObjectLink { document, object }`, type du socle | §3.3 |
| des identités qui ne s'écrasent pas (attente 6) | l'index des identités stables refuse une identité présente (`IdentityTaken`, ou ajout retiré et signalé pour un changement différé) | §3.3 |
| retrouver une entité par son identité de document | composant `StableIdentity` et son index | §3.3 |
| un nom lisible séparé de l'identité (Q-22) | composant `Name` | §3.3 |
| la hiérarchie et le placement | `ParentLink`, `HierarchyLinks`, `Placement`, `GlobalPlacement` | §3.12 |
| charger beaucoup d'entités sans bloquer la frame (EX-31 ; attente 2) | `CreationBatch` : sections par archétype en colonnes détachées, handles réservés en bloc, **groupes jamais coupés** ; appliqué dans un nœud exclusif (frontière ou lot de service) sous un budget en fraction du pas ; un groupe trop gros est appliqué entier et compté | §3.8 |
| savoir ce qui a changé dans le monde pour mettre le document à jour (jeu dans l'éditeur, enregistrement incrémental) | marques de ligne par composant et journal de structure, par version ; un composant de rôle `authored` — tout ce que la scène écrit — est suivi par ligne d'office, quel que soit `ecs.change.default_tracking` (§3.6, Q-ECS3) | §3.6 |
| savoir ce qui s'enregistre | le rôle de chaque type (`authored` seulement) et le drapeau `saved` de chaque champ | §3.2, §3.14 |
| remapper les références entre entités à l'enregistrement et au chargement | champs de genre `entity_ref` décrits par la réflexion | §3.14 |
| vérifier qu'un monde rechargé est le même | empreinte de **contenu** (§3.16) : entités rangées par `StableIdentity`, composants par nom stable, références d'entité remplacées par l'identité stable de leur cible ; la même d'une construction et d'une machine à l'autre | §3.16 |
| le défaut d'un type (EX-8, EX-24, Q-17) | `TypeDesc::default_value` | §3.14 |
| relire un ancien nom de variante (EX-25 ; attente 4) | alias sur les variantes d'énumération | §3.14 |
| lire et écrire le texte de la scène en flux | `ReflectReader` (événements de `toml_parser`, sans `serde`) et le parcours `visit` pour écrire | §3.14 |

Ce que ce design **laisse** à `scene.md` : le format du document en source et sa forme
textuelle ; les versions du document et leur migration (EX-21, EX-22) ; les renommages
déclarés au-delà des alias de type et de champ ; ce qui est fait d'une donnée que le code ne
connaît plus (EX-23) et d'un type dont le module est absent (gardé dans le document, jamais
dans le monde) ; la politique des défauts, gravés ou hérités (EX-24, Q-17) ; les compositions,
variantes et surcharges (EX-26, EX-27) ; la source des identités stables d'un document et
leur politique de copie (EX-28) ; les liens entre documents (EX-29) ; l'annulation (EX-30,
`StepSink` de `commandes.md`) ; la projection document → monde et le lien vivant entre les
deux ; le calendrier de mise en place progressive (EX-31) au-delà de `CreationBatch` ; le chemin
lisible d'une entité (EX-14) ; la fusion de deux versions (Q-20).

### 3.16 Les commandes et l'accès au monde

**`WorldRead` et `WorldAccess`** (`commandes.md` `1a9ad54`, §4). Les deux traits sont définis
par `commandes.md` dans `t3dd_command` (la crate des commandes ne dépend pas du monde, §3.1) :
`WorldRead` (`with_resource`, `as_any`) pour lire, `WorldAccess: WorldRead`
(`with_resource_mut`, `as_any_mut`) pour écrire. Ce design les implémente ainsi :

- **`World` implémente les deux.** `as_any` rend `&World`, `as_any_mut` `&mut World` : les
  commandes `entity.*`, `component.*`, `world.*`, `system.*` de ce design reçoivent le vrai
  type ; les autres domaines lisent par la réflexion. Les écritures prennent `&mut World` dans
  le nœud 1 de la frontière, l'une après l'autre ;
- **la vue du nœud de lecture implémente `WorldRead`.** Le nœud 2 de la frontière (« lectures
  de la frontière », construit par `t3dd_frame`) tient une `StorageShare`, prise à la liaison
  de son graphe (§3.9) ; dans chaque tâche, il lit par elle (amendement 26 point 1 : la part implémente
  `WorldRead`, sans type de vue entre les deux), qui emprunte
  en partagé, à la demande et sans attente, les magasins et ressources que la lecture touche, et
  les rend à sa fin. Son `as_any` rend la part elle-même, dont les méthodes de lecture
  (`entity.get`, `component.get`, `world.*` en lecture) sont celles de `World` en lecture.
  Plusieurs lectures tournent ainsi **en parallèle**, sans `&World` partagé entre tâches ;
- **l'accès à une ressource passe par une fermeture** (`with_resource`, `with_resource_mut`), et
  non par une référence rendue : une ressource vit dans une cellule à emprunt contrôlé que les
  nœuds tiennent aussi, et la garde d'emprunt doit vivre le temps de l'accès ;
- **la table des lectures de la frontière est une ressource du monde de chaque piste.** Son type,
  `BoundaryReads`, est à `t3dd_command`, qui ne connaît pas l'ECS ; ce design l'enveloppe dans
  une ressource du socle (`BoundaryReadsResource`), créée avec chaque monde, que `with_resource`
  trouve par le `TypeId` de `BoundaryReads`. Le nœud 1 y range les lectures du pas (`&mut`) ; le
  nœud 2 la lit en partagé, et l'état de chaque lecture y est un mot atomique que les tâches de
  lecture posent sans prise exclusive. Ce n'est pas une donnée de jeu : aucun système ne la
  déclare, et ses changements ne réveillent personne (sa version de type n'avance que par le
  nœud 1).

**Classes d'effet.** Les commandes de ce design agissent sur le **monde vivant** : leur
classe est `control` (`commandes.md` §3.4 : « monde vivant en jeu ») ou `observe`. Modifier
le **document** passe par les commandes `scene.*` (classe `edit`, un pas d'annulation), qui
projettent leur effet dans le monde. Un agent qui veut un changement enregistré et annulable
appelle `scene.*` ; celui qui veut agir sur une partie en cours appelle `entity.*`.

**L'empreinte du monde** (`commandes.md`, test `effect_matches_reach` ; `scene.md`). Deux
formes, calculées par un parcours en lecture avec l'empreinte de contenu BLAKE3 de `core.md`
(`ContentHash`), sans allocation :

| Forme | Ce qu'elle couvre | Sert à |
|-------|-------------------|--------|
| `layout` | toutes les entités dans l'ordre de leur index, leur génération, leur archétype désigné par l'ensemble trié des **noms stables** de ses types, leur rang de ligne, leurs composants **rangés par nom stable**, chaque valeur par la réflexion (flottants par leurs bits) | rejeu et invariance (§3.8) : le même script donne le même monde avec deux tailles de bloc et à 1, 2, 3, 8, 64 participants. Elle ne lit ni clé de type, ni taille de bloc, ni adresse : rien de la machine. Elle dépend de l'ensemble des modules présents (un module absent n'a pas de composants), ce qui est voulu : c'est un autre monde |
| `content` | les entités qui ont un `StableIdentity`, rangées par elle ; leurs composants `authored` **rangés par nom stable** ; les références d'entité remplacées par l'identité stable de leur cible | enregistrer, recharger, comparer : deux constructions du même jeu, deux machines, rendent la même empreinte pour le même contenu |

