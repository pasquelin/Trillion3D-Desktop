# physique — 3.9 Événements ; 3.10 Filtrage, capteurs et test de balayage ; 3.11 Matériaux
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.9 Les événements : tableaux par pas, triés par paire, sans rappel

Décision du mainteneur : tableaux par pas, triés par paire, sans rappel ; ensemble des paires dans la
photo ; contact continu éteint par défaut, activable par forme (DEC-334, sur l'étude `007-…` §5.2).

**La bibliothèque le fait déjà** (§3.1.1). Ses rappels de contact rangent un relevé par fil, sans
attente ; après `Update`, elle rejoue tous les relevés **dans l'ordre des clés de paire**, quel que
soit le nombre de fils, tient l'ensemble des paires en contact (`PairIndex`) et écrit entrées et
sorties dans son tampon d'événements ; une sortie qu'un tampon plein refuse est écrite au pas suivant,
jamais perdue (le module des contacts, l'index des paires). Le moteur Rust **ne trie plus et ne différencie
plus** : il traduit et range. Ce qui manque est demandé (D-7).

#### 3.9.1 Ce qui part

Chaque sorte est un type `Event` de l'ECS (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10), à taille fixe, rangé dans l'anneau de
files par pas. Aucun canal à nous.

| Événement | Champs | Quand |
|-----------|--------|-------|
| `ContactBegan` | corps A et B (`BodyKey`, entité), sous-formes, point (`f64`), normale, impulsion normale, vitesses relatives avant et après, masses, pénétration, matériaux A et B, drapeau `report` (troisième réponse), drapeau `swept` | première fois qu'une paire touche (EX-11) |
| `ContactEnded` | corps, sous-formes, drapeau `destroyed` (un des deux corps a été détruit), drapeau `slept` (jamais : voir §3.9.4) | première fois qu'une paire ne touche plus |
| `ContactPersisted` | comme `ContactBegan`, impulsion cumulée du pas | chaque pas où la paire touche, **seulement** si une des deux formes l'a demandé (éteint par défaut, DEC-334) |
| `ContactHit` | comme `ContactBegan`, vitesse d'approche | quand la vitesse d'approche dépasse `physics.events.hit_speed_mps` et que la forme le demande (sons, éclats) |
| `SensorEntered`, `SensorLeft` | capteur, visiteur, sous-formes, drapeau `swept` | entrée et sortie d'un capteur (§3.10.3) |
| `BodySlept`, `BodyWoke` | corps | changement d'état de sommeil |
| `JointBroken` | liaison, corps, impulsion au moment de la rupture | rupture décidée par la bibliothèque (`jolt_broken`), lue après le pas (§3.7.12) |
| `RegionRebased` | région, ancienne et nouvelle origine | déplacement d'une région (§3.5) |
| `CapacityExceeded` | région, sorte, valeur, besoin | débordement (§3.7.9) |

Le **drapeau par forme** (EX-11) se règle par `physics.shape.set { events }` : `begin_end`, `persist`,
`hit`. **Règle du défaut de `begin_end`** : vrai pour toute forme d'un capteur ; vrai pour une forme d'un
corps cinématique ou dynamique dont le profil a au moins une réponse `report` (le projet a déclaré
vouloir être prévenu) ; faux sinon, et faux pour une forme fixe. Une paire produit ses événements dès
qu'**une** de ses deux formes les demande : un contact entre une caisse et un sol fixe est signalé par
la caisse. `persist` et `hit` : faux par défaut (DEC-334).

#### 3.9.2 Comment les événements arrivent dans l'ECS

1. **Pendant `jolt_step`**, aucun code de jeu ne tourne. La bibliothèque recueille les relevés et les
   rejoue triés (ci-dessus).
2. **Après le pas**, `physics.events` lit le tampon d'événements (`jolt_event_count`, `EVENT_WORDS`
   = 7 mots : sorte, corps A, corps B, impulsion, point), traduit les identifiants moteur en `BodyKey`
   et en entités, et écrit les événements de l'ECS dans les files de l'anneau, **dans l'ordre du
   tampon**. Aucun tri en Rust : l'ordre du tampon est déjà canonique.
3. `EVENT_BEGIN` et `EVENT_END` deviennent `ContactBegan` et `ContactEnded` ; `EVENT_OVERLAP` (paire en
   réponse `report`) devient `SensorEntered`, et sa fin `SensorLeft` ; `EVENT_STRUCK` (coup reçu par une
   poupée qui le demande) devient `RagdollStruck`.
4. Les champs que la bibliothèque n'écrit pas encore (sous-formes, normale, vitesses, matériaux,
   pénétration) restent vides jusqu'à D-7 ; le type ECS les porte déjà, pour ne pas changer d'API.

#### 3.9.3 La clé canonique d'une paire

Celle de la bibliothèque : `pairKey(a, b)`, les deux identifiants moteur de 32 bits, le plus petit en
haut (le module des contacts). Les identifiants moteur suivent l'ordre des `BodyKey` (§3.4.3) : la clé ne
dépend ni de l'ordre de création, ni du fil qui a vu le contact. Box2D range ses résultats par fil puis
les fusionne dans un ordre fixe pour la même raison (box2d.org, 2024-08-27, étude `007-…` §5.2).

#### 3.9.4 Ce qui part une fois, ce qui s'agrège (Q-12)

| Événement | Garantie | Règle |
|-----------|----------|-------|
| début, fin d'un contact | **une fois par transition**, au pas qui fait foi | `PairIndex` de la bibliothèque |
| entrée, sortie d'un capteur | une fois par transition | idem, plus le balayage (§3.10.4) |
| sommeil, réveil | une fois par changement | lu sur le tampon de poses (`ASLEEP_BIT`) |
| rupture | une fois | `jolt_broken_count`, `jolt_broken` (le module des liaisons) |
| contact continu | agrégé : un par paire et par pas, impulsion cumulée sur les sous-pas | éteint par défaut ; D-7 |
| choc | un par paire et par pas au plus, au-dessus du seuil | éteint par défaut ; D-7 |

**Le sommeil ne finit pas un contact.** Un corps qui s'endort garde ses paires dans l'ensemble ; la
paire ne finit que quand les corps se séparent. Chez Jolt, un capteur fixe perd son contact quand le
visiteur s'endort (spec CL-20). La règle « le sommeil ne finit pas un contact » s'écrit dans la
bibliothèque, dans `PairIndex` (demande D-7) : un seul endroit pour le web et le natif. Test :
`sleep_does_not_end_contact`, dans les tests de contrat du pont.

**Dans une rafale de rejeu**, les événements prédits sont recalculés comme au premier passage. Ceux
qui servent la présentation (son, particules, vibration) sont déclarés `#[event(presentation)]` et
portent la clé de P1 (source, sorte, pas, rang) : un événement déjà joué ne rejoue pas, un événement
disparu est annulé en fondu (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, `EffectLedger`). La physique n'écrit aucun registre.

#### 3.9.5 Le coût à la demande

- Une paire dont aucun corps n'a le drapeau `EVENTS` (la disposition des mots) n'écrit rien (`wantsEvents`,
  le module des contacts). Unity Physics, Rapier (`ActiveEvents`) et Box2D 3.1 éteignent aussi tout par
  défaut (étude `007-…` §5.2).
- Le contact continu est éteint par défaut (DEC-334) ; il coûte une ligne par paire et par pas.
- Le choc filtre par vitesse (idée de Box3D, seuil de vitesse d'approche, page « Events ») et par
  force (idée de Rapier, `contact_force_event_threshold`, étude `007-…` §5.2).

#### 3.9.6 Destruction et identifiants (EX-12)

- Détruire un corps émet, **au même pas**, la fin de toutes ses paires (`leaveAll`, le module des contacts) ;
  le drapeau `destroyed` est posé par le Rust, qui sait que la commande `REMOVE` vient d'être écrite.
  Unity ne le fait pas (étude `007-…` §5.2) : c'est un défaut à ne pas copier.
- Un `BodyKey` porte une génération ; un lecteur qui garde une clé et la relit après la destruction
  obtient `physics.body_unknown`. Un événement ne nomme jamais un corps réemployé sans que la
  génération le dise.

#### 3.9.7 Débordement

- La capacité par pas (`physics.events.capacity_per_step`) est la taille du tampon d'événements
  (`jolt_buffer(2, …)`), réservée au démarrage et grandie au service. Au-delà, la bibliothèque compte
  les entrées refusées (`jolt_dropped_events`) et garde les sorties dues (`jolt_owed_leaves`) ; le
  Rust publie ces compteurs par `physics.status` et un `CapacityExceeded`. L'ensemble des paires
  reste exact.
- Côté lecteurs, le compteur de pertes par lecteur de l'anneau de P1 s'applique (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10).

#### 3.9.8 Tests des événements

| Test | Ce qu'il prouve |
|------|-----------------|
| `events_order_same_any_threads` | même suite d'événements à 1, 2, 8 et 64 participants |
| `events_hash_same_on_x86_and_arm` | même empreinte de la suite sur deux architectures |
| `events_allocate_nothing` | aucune allocation en régime, 10⁴ débuts par pas compris (C-2) |
| `events_emit_nothing_at_rest` | aucun événement et aucun tri dans un monde endormi |
| `begin_end_exactly_once` | une paire qui touche puis se sépare donne un début et une fin, jamais deux |
| `destroy_emits_end_same_step` | détruire un corps finit ses paires au même pas, drapeau `destroyed` |
| `sleep_does_not_end_contact` | un corps endormi sur un capteur fixe garde sa paire |
| `resim_restores_pair_set` | après une restauration (D-5 : paires comprises), le pas redonne les mêmes événements prédits |
| `presentation_event_plays_once` | un son de choc rejoué dans une rafale ne sonne pas deux fois (clé de P1) |
| `persist_off_by_default` | aucun contact continu sans demande d'une forme |
| `event_overflow_is_counted` | un dépassement de capacité compte et le dit, l'ensemble des paires reste exact |

#### 3.9.9 Unreal contre nous

**Unreal fait** une collecte dans son solveur, une purge au pas suivant, des tables de paires et des
tableaux de notifications alloués à chaque image, une course connue sur objet détruit (PHY-F10,
CL-5). **Nous faisons** (par la bibliothèque) des tableaux triés par paire, un ensemble sauvé avec l'état, aucune allocation en
régime, la fin émise à la destruction. **Gain attendu** : zéro allocation ; même suite d'événements
de 1 à 64 fils et sur deux architectures ; aucun événement sur un objet mort sans le dire. **Banc** :
`prep-physique-evenements` (10⁴ débuts par pas ; empreinte de la suite à 1, 2, 8, 64 fils, sur
x86-64 et arm64 ; rejeu de 6 pas après restauration ; différence triée à 10⁵ paires).

### 3.10 Filtrage, capteurs et test de balayage

Décision du mainteneur : trois réponses par canal (bloquer, traverser en le signalant, ignorer) et
profils nommés, reconstruits sur les couches du solveur (DEC-296 (2)). **La bibliothèque le fait
déjà** (le module des filtres, le module des filtres) : ce chapitre dit comment le moteur Rust nomme et envoie
ses profils.

#### 3.10.1 Canaux, profils, réponses

- **64 canaux** (`CHANNELS`, le `channel` de 0 à 63 de la bibliothèque), nommés par le projet
  (`physics.channel.set`).
- Un **profil** nommé est un **filtre** de la bibliothèque (commande `FILTER`, identifiant = couche
  d'objet de Jolt) : son canal, le masque des canaux qu'il arrête (`stop`), celui des canaux qu'il
  sent (`sense`), et ses interrupteurs `query`, `physics`, `still`. `block` = `Stop`, `report` =
  `Sense`, `ignore` = ni l'un ni l'autre. Une forme porte un profil.
- **Réponse d'une paire, pour la simulation** : chaque forme regarde le canal de l'autre ; la réponse
  de la paire est **la plus faible des deux**, dans l'ordre `ignore` < `report` < `block`. Elle est
  donc symétrique (INV-5 de la spec) : `block` et `block` → collision résolue ; au moins un `report` et
  aucun `ignore` → contact signalé sans réponse ; un `ignore` → aucune paire.
- **Réponse pour une requête** : même règle entre le profil de la requête et celui de la forme (INV-6
  de la spec) : `block` arrête un `Closest`, `report` est rendu sans arrêter, `ignore` n'est pas vu.
- **Table des réponses** : celle de la bibliothèque, une case par couple de filtres pour les 512
  premiers (`PAIR_RANKS`), calculée à la définition. `physics.filter.profiles_max` (256 par défaut)
  borne le nombre de profils sous ce seuil.
- **Changer un profil.** La bibliothèque refuse de redéfinir un filtre (« a filter never changes »,
  `defineFilter`). Un profil changé devient donc un **nouvel identifiant de filtre** ; une action datée
  passe les corps du profil au nouvel identifiant au même pas. L'ancien reste défini, inutilisé.

#### 3.10.2 Sur les couches de Jolt (EX-21)

| Ce que nous voulons | Comment la bibliothèque le fait | Source |
|---------------------|---------------------------------|--------|
| aucun arbre fixe séparé d'un arbre mobile | **une seule** couche de phase large ; « deux corps fixes ne se rencontrent jamais » reste dans la table de paires | demande D-3, §3.8.2 |
| décision par paire de profils | couche d'objets = identifiant de filtre ; les filtres de paires de Jolt lisent la table | `ObjectPairs`, le module du monde |
| troisième réponse `report` | le contact devient celui d'un capteur : aucune réponse physique, contact signalé | `passThrough`, le module des contacts |
| collisions coupées entre voisins d'une poupée | groupe de collision de la poupée de Jolt | le module des poupées |
| forme simple pour simuler, forme détaillée pour les requêtes | interrupteurs `physics` et `query` du filtre | le module des filtres |

#### 3.10.3 Les capteurs (EX-24)

| Sorte de capteur | Voit | Coût | Quand le choisir |
|------------------|------|------|------------------|
| fixe | les corps éveillés ; garde la paire d'un visiteur qui s'endort (§3.9.4) | le plus bas : pas d'intégration, contacts avec les seuls corps actifs | zones de jeu, déclencheurs de porte |
| mobile (cinématique) | éveillés **et** endormis | plus haut : il cherche ses contacts à chaque pas où il bouge | zone attachée à un personnage |
| option « voit les fixes » | aussi les corps fixes | élevé contre un terrain en maillage (nuée de contacts) | rare ; déconseillé contre un terrain |

Un capteur ne dort jamais. Il n'a pas de détection continue : c'est la raison du test de balayage
(spec flux F point 6, PHY-F30 ; Box3D écrit la même limite : « Sensors do not have continuous
collision. Instead, use a ray or shape cast », page `b3ShapeDef`, lue le 2026-12-18).

#### 3.10.4 Le test de balayage des corps rapides (DEC-330)

**Le problème.** Chez Jolt, le balayage continu ignore les capteurs, et un capteur voit ses contacts
aux positions de début de pas : un petit corps rapide traverse un capteur mince en un pas sans rien
signaler (spec flux F point 6, PHY-F30).

**La règle.**
1. Après `jolt_step`, `physics.sensor_sweep` prend les corps dont le déplacement du pas dépasse
   `physics.sensor_sweep.min_m` (défaut `auto` : la moitié de la plus petite épaisseur des capteurs
   chargés), plus ceux marqués `bullet`.
2. Pour chacun, il balaie sa forme de la pose de début à la pose de fin du pas, dans la fenêtre W2
   (§3.8.3), par un lot `jolt_cast` dont le filtre **cherche le seul canal des capteurs**
   (`CAST_STOP_SOUGHT`) : la phase large de Jolt écarte par couche d'objets tout autre corps. Il faut
   tous les capteurs traversés, pas le premier : demande D-4 (mode « tous » des balayages).
3. Pour chaque capteur traversé sans paire au début ni à la fin du pas : `SensorEntered` puis
   `SensorLeft`, au même pas, drapeau `swept`, dans l'ordre de la fraction du balayage.
4. Un capteur où le corps finit son pas : l'entrée ordinaire, sans double.
5. Le balayage est linéaire, dans l'orientation de début : une rotation rapide d'un objet long n'est
   pas suivie (limite dite) ; le remède est un sous-pas de plus pour l'îlot du corps.

**Coût annoncé.** Un balayage par corps rapide, plus les capteurs sur sa trajectoire. Un monde sans
corps rapide ou sans capteur ne planifie pas le système. Mesure : `prep-physique-continu`.

**Unreal fait** des recouvrements calculés par le jeu à chaque déplacement de composant, manqués à
grande vitesse (PHY-F11, CL-9). **Nous faisons** des capteurs dans la simulation, plus ce balayage.
**Gain attendu** : aucun déclencheur manqué ; aucune requête par composant. **Test** :
`fast_body_never_crosses_sensor_silently` (balle à 500 m/s, capteur de 1 cm, 120 Hz : une entrée et
une sortie, toujours).

#### 3.10.5 Tests du filtrage et des capteurs

| Test | Ce qu'il prouve |
|------|-----------------|
| `filter_three_responses` | pour chaque couple de profils d'essai, la simulation résout, signale ou ignore comme la table le dit |
| `filter_is_symmetric` | la réponse de (a, b) égale celle de (b, a), pour toutes les paires de 256 profils |
| `query_filter_weakest_side` | une requête suit la réponse la plus faible des deux sens |
| `ragdoll_neighbours_never_collide` | deux os voisins d'une poupée ne se heurtent jamais, sans coupure temporaire de branche |
| `sensor_never_sleeps` | un capteur garde ses contacts sur 10⁴ pas immobiles |
| `fast_body_never_crosses_sensor_silently` | balle à 500 m/s, capteur de 1 cm, 120 Hz : entrée et sortie, drapeau `swept` |
| `sweep_no_double_entry` | un corps rapide qui finit dans un capteur ne reçoit qu'une entrée |

### 3.11 La table de matériaux

Décision du mainteneur : table à identifiants 16 bits ; moyenne pondérée, modes explicites,
exceptions par paire ; un seul coefficient de frottement ; zones de surface cuites ; sommeil en
secondes et en m/s (DEC-334, sur l'étude `007-…` §5.3). « Prouvée » : chaque règle a sa source, et
chaque propriété (symétrie, bornes, déterminisme) son test.

#### 3.11.1 Un matériau

| Champ | Type | Défaut (matériau par défaut du projet) | Source de l'idée |
|-------|------|----------------------------------------|------------------|
| identifiant | `u16` (`MATERIAL_ID_BITS`) | 0 | DEC-334 |
| nom | `NameKey` | `default` | — |
| frottement | `f32` | 0,6 | Box2D 3.1 (défaut 0,6, étude `007-…` §5.3) ; à mesurer |
| rebond | `f32` | 0 | Box2D, Jolt (défaut nul) |
| résistance au roulement | `f32` | 0 | Box2D 3.1 |
| vitesse de surface (tapis) | `Vec3` | 0 | Box2D 3.1 ; Jolt (`mRelativeLinearSurfaceVelocity`) |
| densité | `f32` | 1 000 kg/m³ (eau) ; à mesurer | — |
| poids du frottement, poids du rebond | `f32` | 1 | Roblox (moyenne pondérée, étude `007-…` §5.3) |
| mode de frottement, mode de rebond | `Combine` | `Weighted` | Rapier (modes et priorité), Roblox |
| sommeil : vitesse, durée | m/s, s | ceux du projet (§3.7.8) | DEC-334 |
| étiquette de surface de jeu | `u16` | 0 | DEC-334 (sans limite à 30) |
| drapeaux | bits | — | — |

#### 3.11.2 La combinaison

- **Par défaut, la moyenne pondérée** : `(f_a · p_a + f_b · p_b) / (p_a + p_b)` (Roblox,
  `PhysicalProperties`, étude `007-…` §5.3). Elle est symétrique, donc indépendante de l'ordre des
  corps. Un poids fort fait « gagner » un matériau (la glace) sans mode spécial.
- **Modes explicites** par matériau : moyenne, minimum, maximum, produit, moyenne géométrique.
  Quand deux modes diffèrent, le mode de la paire suit l'**ordre de priorité de Rapier** (moyenne
  géométrique > maximum > produit > minimum > moyenne ; la somme bornée de Rapier n'est pas reprise
  pour le frottement), puis la moyenne pondérée en dernier (étude `007-…` §5.3, docs.rs
  `CoefficientCombineRule`).
- **Exceptions par paire** : une petite table **creuse**, triée par (identifiant le plus petit, le
  plus grand), donne des valeurs fixes (pneu sur glace). Jamais de table dense : NVIDIA la juge
  « souvent impraticable » (en-tête public du matériau de PhysX, étude `007-…` §5.3).
- **Un seul coefficient de frottement** : Jolt, Box2D et Rapier n'en ont qu'un (étude
  `007-…` §5.3).
- **Où elle se calcule : dans la bibliothèque.** Aujourd'hui, la bibliothèque combine par la
  **moyenne** des frottements et des rebonds de deux corps, ou de la couche de terrain touchée
  (`SetCombineFriction`, `SetCombineRestitution`, le module du monde ; `combinedFriction`, le module du terrain),
  et la même règle sert la prise d'un pied de poupée. Demande D-8 : la bibliothèque reçoit la table
  (commande `MATERIAL_TABLE` : identifiants, valeurs, poids, modes, exceptions, version) et un
  identifiant de matériau par corps, par sous-forme et par couche de terrain ; sa fonction de
  combinaison la lit. **Le moteur Rust ne combine rien** : il tient la table comme ressource déclarée et
  réglable, l'envoie à chaque version, et lit l'explication (§3.11.5) dans la bibliothèque.

#### 3.11.3 Où un matériau s'attache, et qui prime

**Granularité** : par forme ; par triangle (indices cuits du maillage) ; par cellule de champ de
hauteur ; par segment de chaîne (Box2D 3.1, étude `007-…` §5.3) ; par **zone de surface** : une carte
d'identifiants cuite par P4, par cellule de terrain ou par texel d'un atlas, lue par une requête de
point. Le masque de texture d'Unreal (huit couleurs, calques qui se recouvrent, étude `007-…` §5.3)
n'est pas repris : la carte porte des identifiants, pas des couleurs.

**Priorité, du plus fort au plus faible** : surcharge datée du contact par commande > réglage par
corps > zone de surface ou triangle > matériau de la forme > matériau par défaut du projet. C'est
l'ordre de Roblox, de la pièce vers le défaut (étude `007-…` §5.3).

#### 3.11.4 Dans la photo, sans copie

La table, ses exceptions et sa version sont une **ressource prédite** du monde (`RollbackCopy`) :
dans la photo, rejouée. Jolt n'enregistre pas un changement de frottement dans sa sauvegarde (spec
flux F point 11) : au rejeu, le pont renvoie la table de la photo à la bibliothèque si sa version
diffère. Aucune copie par image, aucun verrou partagé
entre requêtes et simulation (PHY-F15).

#### 3.11.5 « Pourquoi ce frottement ? »

`physics.material.get_combined` rend, pour deux matériaux, deux formes ou un contact, par la
bibliothèque (demande D-8 : `jolt_material_combined`) : la valeur combinée, la règle appliquée (mode, priorité, exception), et la source de chaque entrée (corps,
zone, triangle, forme, défaut). C'est ce qu'une IA et l'éditeur utilisent (DEC-330 : « tout sera
piloté par IA »).

#### 3.11.6 Ce qui le prouve

| Test ou banc | Propriété |
|--------------|-----------|
| `combine_is_symmetric` | 10⁶ paires tirées : f(a, b) = f(b, a) au bit près, pour chaque mode et chaque couple de modes |
| `combine_bounds_hold` | le résultat reste entre les bornes des deux entrées (sauf exception par paire) |
| `combine_is_deterministic` | même résultat sur x86-64 et arm64 sous l'option de déterminisme |
| `pair_exception_wins` | une exception par paire prime sur la règle |
| `priority_order_holds` | la surcharge datée prime sur le corps, qui prime sur la zone, puis la forme, puis le défaut |
| `material_table_no_copy_at_rest` | aucune écriture de la table sans commande |
| `material_change_is_replayed` | une modification datée se rejoue au même pas |
| `prep-physique-materiaux` | coût par contact : moyenne pondérée, racine du produit, table creuse, à 10⁵ contacts ; zones lues en lot (points par ms) |

**Unreal fait** quatre modes avec surcharge, un type de surface limité à 30 par défaut, un masque à
huit couleurs, une table recopiée sous verrou à chaque image, et le sommeil en pas avec deux jeux de
défauts (étude `007-…` §5.3, PHY-F15, PHY-F29). **Nous faisons** une table versionnée dans la photo,
une moyenne pondérée symétrique, des zones par identifiants, un sommeil en secondes. **Gain attendu** :
aucun coût au repos, aucune limite de surfaces, même durée de sommeil à toute cadence. **Banc** :
`prep-physique-materiaux`.
