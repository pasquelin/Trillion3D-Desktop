# Ombres, ciel et image — 3.10 à 3.21 Les ombres classiques (partie 3/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

Module `shadows`, crate `t3dd_shadows`. Sources propres à cette partie : spec `001` §4.2 à §4.4 et
§4.11 ; étude `003-etudes-…-ombres-classiques.md` ; étude de `025` (`P10-rendu-avance/025-ombres-detaillees/003-…`
§2.1 à §2.5, §5) ; brevets [P1] à [P3] (étude `007-…` §1).

### 3.10 La question unique de visibilité (EX-6, T-RND-29, T-RND-35)

**Une fonction, une table.** Toute lecture d'ombre du moteur passe par une seule fonction Slang :

```text
shadow_visibility(query: ShadowQuery) -> float3      // transmittance RGB, 1 = pleine lumière
ShadowQuery { position_rel_camera: float3, normal: float3, light: uint, pixel: uint2, flags: uint }
flags : SCREEN_PIXEL (pixel valide : contact et bruit fixe lus), VOLUME (froxel : pas de contact,
        biais de volume), TRANSLUCENT (récepteur translucide), CHEAP (un seul échantillon filtré)
```

Elle lit la **table des ombres** : un enregistrement de 32 octets par lumière, indexé par `LightId`.
DEC-349 : ce design possède le nom `LightId` (défini dans `t3dd_shadows`) et le composant `LightShadow` ;
`015` importe `LightId` de `t3dd_shadows`, lit `LightShadow` et indexe sa liste gardée (DEC-325 Q-5) par lui. Les structures sont écrites en Slang et
générées en Rust (`013` §3.7), comme celles de `014`.

| Champ de `ShadowRecord` | Taille | Rôle |
|-------------------------|--------|------|
| `rung_and_flags` | 4 o | barreau courant (3 bits), barreau précédent (3 bits), fondu (8 bits, 0 à 255), drapeaux : colorée, contact, héros, `far` présent |
| `map_origin` | 4 o | case d'atlas : x et y en texels (2 × 16 bits) ; pour le soleil : indice du jeu de tranches de la vue |
| `map_size` | 2 o | côté de la case en texels (puissance de deux) |
| `transmittance_tile` | 2 o | indice de la case de transmittance colorée, `0xFFFF` = aucune |
| `depth_bias_m` | 2 o | demi-flottant, mètres |
| `slope_bias` | 2 o | demi-flottant, sans unité (mètres par unité de pente) |
| `normal_offset_texels` | 2 o | demi-flottant |
| `penumbra_m` | 2 o | demi-flottant, rayon de pénombre en mètres |
| `contact_length_m` | 2 o | demi-flottant ; 0 = pas de contact |
| `handoff_distance_m` | 2 o | demi-flottant ; distance de raccord entre deux barreaux (P10 compris) |
| `projection_index` | 4 o | indice dans le tableau des matrices de lumière (une par case, huit par octaèdre) |
| `version_low` | 4 o | 32 bits bas de la version de contenu, pour les vues de diagnostic |

**L'ordre d'évaluation**, dans la fonction : (1) le barreau et le fondu de la lumière ; (2) la carte du
barreau (tranche, case, `far`) avec son filtre ; pendant un fondu, les deux barreaux sont lus et
mélangés ; (3) la transmittance colorée si la case existe ; (4) le masque de contact si
`SCREEN_PIXEL` et si la lumière en a un ; (5) pour une lumière d'atmosphère (soleil, lune), la
transmittance de l'air (`atmosphere_light_transmittance`, §3.27) et celle des nuages (§3.36), fournies par
`sky`. C'est le **seul** endroit où cette transmittance s'applique : `CelestialLight` donne l'éclairement
hors atmosphère, et `015` ne la réapplique pas (DEC-349). (6) au-delà de la tranche `far`, l'horizon du
terrain de `030` (`terrain_horizon_visibility`), par un point d'accroche à variante neutre (§3.13). Le résultat est un `float3`.

**Sans le module.** La fonction a une variante neutre qui rend `(1, 1, 1)`. Le choix entre la variante
du module et la variante neutre se fait **au chargement** (axe `Constant` de la recette, `013`) : aucune
compilation en jeu. Le fichier d'interface (signature et variante neutre) est demandé à `014`, qui a
réservé l'interface de visibilité (`R-OCI-1`). L'implémentation vit dans `t3dd_shadows/shaders/`. Les
modules Slang à spécialisation au moment de l'édition de liens portent ce choix (**source** : guide de
Slang, « Link-time specialization », https://shader-slang.org/slang/user-guide/link-time-specialization.html,
à vérifier par le lot L1 sur la version de Slang du dépôt).

**Qui l'appelle.** L'éclairage des opaques (`015`, demande `R-OCI-7`), la lumière simple de `014`
(demande `R-OCI-1`), l'injection du volume de froxels (§3.48), la marche des nuages pour la lune et les
lumières locales (§3.35), les translucides (§3.55). Le ciel ne lit **aucune** carte d'ombre : l'ombre
volumétrique du soleil vient du volume de froxels, dans l'image (Unreal lit la carte de l'image d'avant
pour sa table de vue, `CL-4`).

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| une passe plein écran de projection **par lumière** qui écrit un masque, puis l'éclairage le lit (`001` §4.2 point 8) | aucune passe de projection : l'éclairage lit la carte par la fonction de visibilité | une lecture et une écriture plein écran de moins par lumière (inférence ; à 1 920 × 1 080, un masque RGBA8 lu et écrit coûte environ 16 Mo de bande par lumière) | `B-oci-1`, `bench/image-complete` |
| sept chemins d'ombre et des exclusions éparses (`IMG-F17`) | une table, une fonction, une échelle par lumière | même ombre pour surfaces, brouillard, translucides | essais `same_visibility_for_all_callers` |
| une ombre de translucide en niveaux de gris (`CL-19`) | transmittance RGB | un vitrail colore son ombre | mire `colored-glass-shadow` |

### 3.11 L'échelle de méthodes, par lumière et par distance (EX-7, Q-2, DEC-294 (2))

Chaque lumière a une **échelle** : une liste ordonnée de barreaux, du meilleur au plus sobre. Le
budget (§3.12) et la distance choisissent le barreau courant.

| Barreau | Pour | Ce qu'il fait | Défaut d'échelle |
|---------|------|---------------|------------------|
| `pages` | soleil, lumières héros | carte virtuelle à pages (P10, `025`) ; réservé, bloqué et dit en P3 | — |
| `cascades` | lumière directionnelle | tranches à densité cible, cache défilant (§3.13, §3.14) | directionnelle |
| `atlas` | projecteur, ponctuelle, rectangulaire | case d'atlas, statique et mobile (§3.15) ; la taille fait partie du barreau | locales |
| `atlas_slow` | locales | même case, mise à jour une image sur `k` (`k` = 2, 4, 8) | locales |
| `far` | directionnelle | carte lointaine en roulement (§3.13) | directionnelle, après `cascades` |
| `contact` | toutes | contact seul (§3.16) | toutes |
| `none` | toutes | aucune ombre, **dite** (événement et `shadows.lights.list`) | toutes |

**La distance.** Chaque barreau a une portée : `cascades` jusqu'à `shadows.sun.distance_m`, `far`
jusqu'à `shadows.sun.far.distance_m`, `atlas` jusqu'à la distance où la case voulue tombe sous
`shadows.atlas.min_tile`, `contact` jusqu'à `shadows.contact.distance_m`. Une hystérésis de
`shadows.method.distance_hysteresis` (10 % par défaut) empêche le va-et-vient au bord. Une lumière qui
sort de la portée de son dernier barreau n'a plus d'ombre parce qu'elle est **hors de portée** : ce
n'est pas une baisse, l'événement le dit autrement (`out_of_range`).

**Le passage sans hoquet.** Changer de barreau ouvre un fondu de `shadows.method.blend_images` images
(8 par défaut, à mesurer `B-oci-15`). Pendant le fondu, l'enregistrement porte les deux barreaux et le
poids ; la fonction lit les deux et mélange. Une case d'atlas qui change de taille garde l'ancienne
case jusqu'à la fin du fondu, puis la rend à la réserve. Aucune reconstruction du monde, aucune
recompilation : les variantes de tous les barreaux sont dans le même pipeline (branche uniforme par
lumière, une seule lecture de l'enregistrement).

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| un choix global au projet, lu à la création de chaque lumière ; changer force une reconstruction complète (`001` §4.11) | un barreau par lumière, choisi à chaque point de service, fondu sur quelques images | aucun hoquet à la bascule ; une lumière lointaine ne coûte pas comme une proche | `B-oci-15` (saut visible, ms au 1 % le plus lent) |
| une plateforme sans support retombe sans message (`001` §4.11) | chaque barreau bloqué est dit avec sa raison | aucune surprise | `shadows_blocked_rung_is_said` |

### 3.12 Le budget et le repli ordonné (Q-1, DEC-294 (1), EX-1, IMG-F11)

**Deux plafonds tenus ensemble.**

| Plafond | Réglage | Mesure |
|---------|---------|--------|
| temps de carte des passes d'ombre par image | `shadows.budget.gpu_ms` | horodatage des passes d'ombre (capacité `timing` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), moyenne glissante sur `shadows.budget.window_images` ; sans horodatage, budget en nombre de cases redessinées seulement, dit |
| réserve de mémoire | `shadows.budget.memory_mib` | somme exacte des octets des tranches, des cases, des couches mobiles et des cases de transmittance |

**Le rang.** Au point de service, et seulement si la caméra a bougé de plus de
`shadows.rank.camera_step_m` ou si une lumière a changé, le processeur calcule l'importance de chaque
lumière qui porte une ombre : angle solide de sa portée vu de la caméra × intensité relative × poids
de l'auteur (`LightShadow::importance`), et `∞` pour une lumière héros. Il trie : `O(L log L)` pour
`L` lumières, **aucune boucle sur les objets** (EX-2). Les lumières non visibles ne sont pas rangées.

**La descente.** Chaque lumière part du plus haut barreau que sa distance permet. Tant qu'un plafond
est dépassé, la lumière **la moins importante qui peut encore descendre** descend **d'un** barreau :
taille de case divisée par deux jusqu'à `shadows.atlas.min_tile`, puis `atlas_slow` (période 2, 4, 8),
puis `contact`, puis `none`. La remontée se fait d'un barreau par image au plus, quand la marge
`shadows.budget.climb_margin` (15 % par défaut) est libre ; l'hystérésis évite le battement. Les
lumières mieux rangées **ne bougent pas**.

**Le modèle de coût.** La mémoire est exacte. Le temps est estimé par un modèle linéaire par barreau
(texels redessinés, objets tracés), ajusté en ligne sur les horodatages des passes, comme le modèle de
la résolution dynamique de `032` §3.39. Aucun horodatage par lumière : le coût par passe suffit.

**Brevet US 12,746,467 B2 ([P1], Activision, accordé le 2026-09-29).** La revendication 1 calcule un
facteur d'échelle composite par lumière et **l'applique uniformément à toutes les cartes** quand la
taille totale dépasse un pourcentage de la mémoire fixée. Notre voie : aucune quantité commune à toutes
les cartes ; chaque lumière a son barreau, décidé par son rang ; les lumières mieux rangées gardent leur
taille. Ce n'est pas un avis juridique : le conseil le relit (DEC-161, DEC-199). Banc `B-oci-12` :
qualité et coût de ce repli contre un facteur commun, pour mesurer ce que la voie coûte ou rapporte.

**Rien ne disparaît en silence.** Chaque descente émet `shadows.light_degraded { light, from, to,
reason }` ; chaque remontée `shadows.light_restored`. `shadows.budget.status` rend, par lumière, le
rang, le barreau, la raison et l'octet compté.

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| plafond mémoire de cache de 150 Mo, budget de mises à jour illimité, aucun plafond de temps (`001` §4.3) | temps et mémoire plafonnés, descente rang par rang | coût prévisible quand les lumières montent à 1 000 et plus | `B-oci-12`, `bench/ombres-foule` (100 à 2 000 lumières, T-RND-30) |
| une ombre sous 1/256 d'opacité ignorée sans le dire (`001` §4.3) | toute baisse dite | aucune ombre perdue sans trace | `every_degradation_is_said` |

### 3.13 Les tranches du soleil à densité cible (EX-5, Q-3, DEC-326 Q-3)

**La découpe.** `N = shadows.sun.cascades.count` tranches entre `n = shadows.sun.near_m` et
`f = shadows.sun.distance_m`. La fin de la tranche `i` mêle la loi logarithmique et la loi uniforme :
`d_i = λ · n · (f/n)^(i/N) + (1 − λ) · (n + (f − n) · i/N)`, avec `λ = shadows.sun.split_blend`
(0,8 par défaut, à mesurer `B-oci-2`). **source** : GPU Gems 3, chapitre 10, « Parallel-Split Shadow
Maps » (2007), cité par `025` §2.2.

**La forme stable.** Chaque tranche est entourée d'une sphère de rayon `r_i` ; son centre est calé sur
la grille des texels dans l'espace de la lumière (cascade stable : billet de MJP, cité par `025` §2.2). Le
rayon ne dépend pas de l'orientation de la caméra : la taille de la tranche ne change jamais quand la
caméra tourne. Le **centre**, lui, se choisit par `shadows.sun.centering` :

| Choix | Centre de la sphère | Quand la caméra tourne | Prix |
|-------|---------------------|------------------------|------|
| `slice` (défaut) | centre de la tranche du tronc | le centre se déplace : seules les **bandes neuves** se redessinent (§3.14) | aucun texel perdu derrière la caméra |
| `camera` | position de la caméra, rayon `d_i` | **aucun** redessin | la tranche couvre aussi l'arrière : environ deux fois plus de texels pour la même densité (inférence géométrique, à mesurer) |

`B-oci-2` choisit le défaut par niveau : `camera` peut gagner pour les tranches lointaines, où une bande
neuve coûte cher, et `slice` pour les proches.

**La taille.** Le texel visé à la distance `d_{i−1}` (début de la tranche) vaut
`t_i = 2 · d_{i−1} · tan(φ/2) / (H · τ)`, avec `φ` le champ vertical, `H` la hauteur de la vue en
pixels de rendu et `τ = shadows.sun.texels_per_pixel`. La taille de la tranche est
`R_i = puissance_de_deux_au_dessus(2 · r_i / t_i)`, bornée par `shadows.sun.resolution.min` et
`.max`. Une tranche bornée publie la densité atteinte (`shadows.status`). Chaque tranche a donc **sa**
taille : la première n'est plus trop dense et la dernière n'est plus trop pauvre (Unreal : une taille
unique, `CL-5`).

**La profondeur.** Projection orthographique. La plage de profondeur d'une tranche est **fixe** :
`[−shadows.sun.caster_reach_m ; 2 · r_i]` le long de la lumière. Une plage fixe garde le cache valide
quand la caméra bouge. Les objets avant le plan proche sont écrasés sur lui (pince de profondeur,
capacité `depth_clamp`) ; sans la capacité, la portée des casseurs est allongée, dit.

**Le format.** Profondeur 16 bits normalisée par défaut (`shadows.sun.depth_format = d16`), tramée
directement : aucune étape ne quantifie une carte déjà rendue. Avec une portée de 500 m, un pas vaut
500 / 65 536 ≈ 7,6 mm (calcul). `d32f` au niveau `sans plafond`.

**Le fondu entre tranches.** Les `shadows.sun.fade_fraction` derniers pour cent d'une tranche se
mélangent avec la suivante : les deux sont lues, poids linéaire. La dernière tranche se fond dans `far`,
ou dans rien si `far` est éteinte.

**La tranche `far`.** Une carte de `shadows.sun.far.resolution` texels couvre jusqu'à
`shadows.sun.far.distance_m`. Elle ne porte que les casseurs immobiles. Elle est découpée en 4 × 4
carreaux et se refait **en roulement**, un carreau par image, quand le soleil change de pas, sur 16
images. **source** : Ubisoft, *Assassin's Creed Shadows* (SIGGRAPH 2025), seconde carte de 1 024 texels
rafraîchie en roulement sur 16 images, cité par `025` §2.1 point 7. Elle tient la place de l'ombre
lointaine par champ de distance (T-RND-39, P6 et P10).

**Tranche vide.** Une tranche sans aucun pixel visible dans sa plage n'est pas lue ; son redessin,
s'il est dû, part avec un compte nul (dessin indirect à zéro, décidé par la carte depuis la pyramide de
profondeur de `014` §3.11).

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| quatre tranches de même taille (2 048 au niveau 3), loi d'exposant 3 (`001` §4.2) | taille par tranche, densité cible | à mémoire égale, plus de texels là où l'écran en demande (inférence, calcul `B-oci-2`) | `B-oci-2` : texels par pixel atteints par tranche |
| tranches qui suivent la caméra, cache éteint (`001` §4.3) | tranches de taille stable, centre calé, cache défilant | tourner la caméra ne redessine que des bandes neuves, ou rien avec `camera` | `B-oci-1`, `B-oci-2` |

### 3.14 Le cache défilant, le gel et la région sale (EX-3, Q-4, D16)

**Deux couches par tranche.** La couche **statique** `S_i` (une texture de `R_i²` texels) porte les
casseurs immobiles. La couche **mobile** est une réserve de carreaux : une tranche est découpée en
carreaux de `shadows.sun.tile_texels` (256 par défaut) ; un carreau qui contient un mobile prend une
place de la réserve, reçoit la copie du carreau statique puis les mobiles. Une **table des carreaux**
(un mot de 16 bits par carreau) dit à la fonction de visibilité où lire : couche statique ou place
mobile. La réserve mobile vaut `shadows.sun.dynamic_tile_share` des carreaux (25 % par défaut).

**Le défilement.** La couche statique est adressée en anneau : le texel `(u, v)` vit en
`((u + o_x) mod R, (v + o_y) mod R)`. Quand le centre calé de la tranche avance de `(dx, dy)` texels,
seules **deux bandes** neuves se redessinent. Le décalage se fait toujours en texels entiers : un
décalage fractionnaire ferait trembler les bords (étude `003` §3.1, « Piège »). **source** pour le
principe : s&box, `ShadowMapper.FarCascade.cs`, cité par l'étude [S24] (source faible) ; Unreal a le
défilement mais l'éteint (`001` §4.3).

**La région sale.** Un casseur immobile ajouté, retiré ou déplacé laisse une boîte dans le journal des
changements de scène de `014` (§3.21). Une passe de calcul projette ces boîtes dans chaque tranche et
marque les carreaux touchés. Seuls les carreaux marqués se refont : effacement par des quadrilatères
instanciés, puis tramage des casseurs qui les touchent (demande `R-OCI-11` à `014` : la vue `Shadow`
accepte un masque de carreaux et rejoue chaque dessin par carreau touché, avec quatre distances de
découpe). Si les carreaux marqués dépassent `shadows.region.full_redraw_share` (50 %), la tranche se
refait entière.

**Ce que sait le processeur.** Le processeur ne voit ni les boîtes ni les carreaux. Il voit le compteur
de version de scène **par région** de `014` (§3.21). Une tranche dont aucune région de sa portée n'a
bougé, dont le centre calé n'a pas bougé, dont le soleil n'a pas changé de pas et dont les réglages
n'ont pas bougé n'enregistre **aucune** passe (`OCI-INV-1`). Les mobiles : une tranche qui contient un
mobile actif (fait de `014` : `last_render_move_step`) rejoue ses carreaux mobiles, et seulement eux.

**Le passage du mobile à l'immobile.** Une instance immobile depuis `shadows.cache.still_after_images`
images (60 par défaut, à mesurer) entre dans la couche statique : sa boîte marque ses carreaux une fois.
Une instance qui se remet à bouger sort de la couche statique de la même façon.

**Les casseurs figés (`030` R-TV-4 (6)).** Une source de casseurs (plantes en pose de repos) peut se
déclarer « figée » : ses casseurs entrent dans la couche statique même s'ils sont animés ailleurs, et ne
salissent leur région qu'au changement de cellule de la caméra, jamais au vent.

**Le soleil qui bouge (Q-4, T-RND-34).** La direction est quantifiée par pas de
`shadows.sun.direction_step_deg`. À chaque nouveau pas, la couche statique de chaque tranche est périmée.
La première tranche se refait dans l'image ; les autres se refont une par image, de la plus proche à la
plus lointaine. Chaque tranche garde la matrice de lumière de **son** contenu : une tranche pas encore
refaite se lit avec son ancienne direction, jamais avec la nouvelle. L'écart vaut un pas (0,05°) pendant
`N − 1` images au plus.

**La caméra qui va vite.** Les bandes neuves grandissent. Au-delà de la part de redessin complet, la
tranche se refait entière. Le budget de temps compte ces redessins comme les autres.

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| cascades redessinées à chaque image, cache éteint dans le code, aide qui annonce l'inverse (`001` §4.3, `CL-2`) | cache allumé d'office ; défilement ; région sale | soleil, décor et caméra immobiles : **zéro** passe d'ombre | `B-oci-1` : passes enregistrées = 0 ; essai `still_scene_records_no_shadow_pass` |
| un décor statique qui change jette tout le cache d'une lumière (`CL-3`) | seuls ses carreaux se refont | coût proportionnel au changement | `B-oci-2` : ms contre surface changée |

### 3.15 L'atlas des lumières locales (EX-4, T-RND-31, DEC-160)

**Une texture.** `shadows.atlas.size` texels de côté (2 048 à 8 192 selon le niveau), profondeur
16 bits par défaut. Des cases carrées de puissance de deux, de `shadows.atlas.min_tile` (32) à
`shadows.atlas.max_tile` (2 048), rangées par un allocateur par moitiés (« buddy »). La réserve est
fixée au chargement du niveau : **aucune allocation** en jeu ; une case qui ne trouve pas de place fait
descendre sa lumière d'un barreau (§3.12), dit.

**Les projections.**

| Lumière | Projection dans sa case |
|---------|-------------------------|
| projecteur | perspective, champ = cône extérieur + `shadows.atlas.spot_margin_deg` |
| ponctuelle | **octaèdre** : une seule case pour toute la sphère (**source** : HypeHype, « Stochastic Tile-Based Lighting », SIGGRAPH 2025, cité par `025` §2.3) |
| rectangulaire | demi-octaèdre tourné selon la normale du rectangle ; la pénombre suit la taille du rectangle (§3.17) |

**Tramer un octaèdre.** Dans un octant, l'application `p ↦ (x, y) / (|x| + |y| + |z|)` est une
projection centrale sur la face de l'octaèdre : une droite reste une droite. Une case octaédrique se
trame donc en huit projections centrales, une par octant, chacune découpée à son triangle par trois
distances de découpe (**inférence** géométrique ; la carte en octaèdre est publiée par Engelhardt et
Dachsbacher, « Octahedron Environment Maps », VMV 2008 ; à vérifier par le lot L4). Unreal trame six
faces de cube, en cinq tailles (`001` §4.3) ; nous tramons huit petits triangles dans une case.
Une bordure de `shadows.atlas.border_texels` texels, recopiée depuis l'octant voisin, évite les coutures
(leçon D-3 de Trillion3D : « coutures entre faces d'un cube »).

**Statique et mobile.** Chaque lumière a une case statique. Une case mobile ne s'ouvre que si un mobile
est dans la portée de la lumière : copie de la case statique, puis les mobiles. La table des ombres
pointe la case mobile tant qu'elle existe.

**La taille.** `taille = puissance_de_deux_au_dessus(rayon_écran_px × shadows.atlas.texels_per_pixel)`,
bornée. **Garde contre le va-et-vient** : une case ne rétrécit que si la taille voulue est restée sous
la moitié de la taille courante pendant `shadows.atlas.resize_hysteresis_images` images ; elle grandit
tout de suite si le budget le permet. **Expiration** : une case non lue depuis
`shadows.atlas.expire_images` images rend sa place.

**La région sale.** Comme pour le soleil : une boîte du journal dans la portée de la lumière marque la
case (pour un octaèdre : les octants touchés). Seuls ceux-là se refont.

**La répartition sous budget.** Au plus `shadows.atlas.redraw_tiles_max` cases par image et le budget de
temps. Priorité : lumières neuves, déplacées ou redimensionnées ; puis cases sales par rang ×
ancienneté. **source** : s&box limite les cartes locales redessinées par image et sert d'abord les
plus « périmées », pondérées par leur taille à l'écran [S24] (source faible).

**Brevet US 12,315,068 B2 ([P2], Warner, accordé le 2025-05-27) : la revendication 1, élément par
élément.** Texte lu le 2026-12-18 sur https://patents.google.com/patent/US12315068B2/en (priorité
2019-07-26). La revendication porte sur « une méthode pour générer un groupe de fils de shader en tuiles
pour un rendu d'ombres en temps réel ». Elle exige les quatre éléments ensemble (DEC-348, DEC-332) :

| Élément de la revendication 1 | Ce que fait ce design | Dedans ? |
|-------------------------------|-----------------------|:---:|
| (a) allouer une ou plusieurs cartes d'ombre **distinctes**, à des résolutions différentes, pour chaque lumière, faites de texels | l'atlas donne à chaque lumière une case de taille propre (§3.15) | **oui** ; cet élément seul est courant et ne suffit pas |
| (b) **comprimer** ces cartes **en quantifiant chaque texel** | aucune étape de compression. La case est tramée une fois, par le tramage matériel, directement dans son format de profondeur (`d16` ou `d32f`), choisi à l'allocation de l'atlas. Aucune représentation plus précise n'existe avant ; aucune passe ne lit une carte pour en écrire une forme plus petite. La description du brevet montre ce que « comprimer » veut dire chez lui : quadtree, plans de profondeur, quantification vectorielle par arbre, environ 30:1. Rien de cela n'est fait ici | **non** |
| (c) ranger les cartes comprimées dans une structure **conçue pour un groupe de fils de calcul en tuiles** | l'atlas est une texture unique, lue par la fonction de visibilité depuis n'importe quel étage (fragment, calcul par froxel, translucide), à l'adresse donnée par la table des ombres indexée par lumière. Il n'est ni découpé ni trié pour des groupes de calcul en tuiles d'écran ; les listes de lumières par cellule appartiennent à l'arbre de lumières de `015`, qui ne contient aucune carte | **non** |
| (d) afficher, au rendu, les cartes comprimées rangées dans la structure | les cases ne sont ni comprimées (b) ni rangées ainsi (c) | **non** |

Trois éléments sur quatre manquent : la voie est hors de la revendication 1. **Règle écrite pour garder la
voie** : aucune compression d'une carte d'ombre (quadtree, plans de profondeur, quantification, blocs
compressés) n'entre dans ce design ni dans ses lots ; un lot qui en aurait besoin passe par le mainteneur.
La relecture du lot L4 le vérifie. `d16` reste le défaut ; `d32f` reste un réglage de qualité.

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| six faces de cube par ponctuelle, cinq tailles (`001` §4.3) | une case octaédrique, huit projections | une texture, une lecture par échantillon au lieu d'un choix de face (inférence) | `B-oci-12`, `bench/ombres-foule` |
| un changement statique jette tout le cache de la lumière (`CL-3`) | octants ou rectangle sales seuls | redessin proportionnel | `B-oci-2` |
| budget de mises à jour illimité (`001` §4.3) | cases par image et temps plafonnés | aucun pic quand 50 lumières s'allument | `bench/ombres-foule` |

### 3.16 L'ombre de contact (EX-8, DEC-160)

**Ce qu'elle fait.** Un rayon court part du pixel vers la lumière et marche dans la profondeur de la vue.
Il rattrape les petits détails que la carte rate. Elle sert de complément aux barreaux `cascades` et
`atlas`, et de **seul** barreau `contact` quand le budget l'impose.

**Comment.** Pleine définition de rendu, un fil par pixel. `shadows.contact.steps` pas (8 à 32 selon le
niveau) sur `LightShadow::contact_length_m` mètres, projetés à l'écran. Épaisseur supposée d'une surface
`shadows.contact.thickness_m`. Sortie : un masque RGBA8, quatre lumières par texel, pour les
`shadows.contact.max_lights` lumières les mieux rangées qui en ont un. Le décalage de départ vient d'un
**bruit bleu fixe** (texture CC0 de Christoph Peters, [S35]) indexé par le pixel : il ne change pas
d'une image à l'autre quand la vue est immobile ; il suit la gigue de `032` quand la vue bouge, pour que
l'agrandisseur l'intègre. **source** du principe : Bend Studio, « Screen Space Shadows », SIGGRAPH 2023
([S22]), code sous Apache-2.0 ; nous écrivons notre passe d'après la présentation, le code d'origine
sert d'étalon au banc `B-oci-3`.

**Brevet US 11,810,241 B2 ([P3], Electronic Arts, accordé le 2023-11-07).** La revendication 1 trace un
rayon **seulement** pour les pixels de bord proches d'un occulteur, choisis d'après la carte, et donne à
ces pixels la valeur du rayon. Notre voie : le contact s'applique à **tous** les pixels éclairés par la
lumière, sans choix de pixels de bord, il marche dans la profondeur de l'écran sans rayon dans la scène,
et il **multiplie** la carte au lieu de la remplacer. Le conseil relit (DEC-161).

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| contact éteint par défaut (longueur 0), 8 pas, demi-définition, bruit qui change à chaque image (`001` §4.4) | actif pour les lumières rangées ; pleine définition ; bruit fixe à l'arrêt | plus aucun scintillement de contact à l'arrêt ; détail fin | `B-oci-3` (FLIP, part qui scintille de `mires`) |

### 3.17 Le filtrage et la pénombre en mètres (CL-17, IMG-F16)

**La pénombre.** Chaque lumière déclare son rayon de pénombre **en mètres** (`LightShadow::penumbra_m`,
défaut du niveau `shadows.filter.penumbra_m`). La fonction le convertit en texels **par tranche ou par
case** : `rayon_texels = max(0,5 ; penumbra_m / taille_du_texel_en_monde)`. La netteté est donc la même
de près et de loin, tant que la tranche a assez de texels (DEC-326 Q-3). Pour une rectangulaire, la
pénombre minimale vaut la demi-diagonale du rectangle vue de la case (inférence).

**Le noyau.** Comparaison matérielle filtrée sur un disque de Poisson de `shadows.filter.taps` prises
(1, 4, 8, 16, 32 selon le niveau). La rotation du disque vient du bruit bleu fixe du pixel (§3.16) :
**aucune** rotation qui change avec le temps à l'arrêt. Le résultat **n'est pas** mis au carré (Unreal
le met au carré pour compenser un flou jugé trop fort, `001` §4.2 point 8).

**Les biais, en mètres.** Point de départ : la correction du mainteneur dans Trillion3D (leçon D-2) :
biais de profondeur de 2 cm plus 8 cm par unité de pente, plafond 50 cm, et décalage de 1,5 texel le long
de la normale divisé par le cosinus. Ce sont les défauts de `shadows.bias.depth_m`,
`shadows.bias.slope`, `shadows.bias.max_m`, `shadows.bias.normal_offset_texels` ; ils se fixent au banc
(`B-oci-3`, mire `shadow-acne-grazing`).

**Le lointain, candidat.** Les ombres à moments (Peters et Klein, I3D 2015, [S23]) filtrent comme une
texture, à un coût qui ne dépend pas du noyau, pour quatre fois la mémoire d'une profondeur 16 bits
(étude `003` §4). Elles sont un **candidat** pour `far`, départagé par `B-oci-3`, jamais un défaut sans
mesure. Les ombres à variance sont écartées (fuites, `025` §2.2).

### 3.18 Les ombres colorées des translucides (CL-19, IMG-F10)

**Ce que c'est.** Une case de transmittance colorée par case d'ombre qui a des casseurs translucides :
une cible RGBA8 (transmittance RGB) et une cible R16F (profondeur de lumière du translucide le plus
proche), à `shadows.translucent.resolution_share` de la taille de la case (½ par défaut).

**Comment.** Après les casseurs opaques de la case, les casseurs translucides se tracent avec le test de
profondeur contre l'opaque, sans écrire la profondeur. La cible RGB se mélange par **multiplication**
(la transmittance d'une pile de vitres ne dépend pas de l'ordre). La cible R16F garde le **minimum**
(mélange `min`). À la lecture, un récepteur plus loin de la lumière que ce minimum reçoit la
transmittance ; un récepteur plus proche la voit à 1. La couleur et l'opacité de transmission viennent
de la table des matières de `015` (bit « transmet en couleur », `R-OCI-6`).

**Limite dite.** Un récepteur pris **entre** deux vitres reçoit la transmittance des deux (étude `003`
§7, piège). La fumée et les volumes passent par le volume de froxels (§3.48), pas par cette case.

**Mémoire.** 6 octets par texel de la case de transmittance, au quart de la surface : 1,5 octet par
texel de la case d'ombre (calcul). Unreal : huit canaux de carte d'opacité de Fourier à demi-définition,
en niveaux de gris (`001` §4.3).

### 3.19 Ce que déclare une matière (EX-20, T-RND-38)

Quatre bits de la table GPU unique des matières de `015` (DEC-325 Q-7), demandés par `R-OCI-6` :

| Bits | Sens | Effet ici |
|------|------|-----------|
| 2 bits : sorte d'ombre | `complete`, `simplified`, `none`, réservé | `simplified` : la vue d'ombre prend le niveau de détail biaisé de `shadows.simplified_lod_bias` ; `none` : jamais tracé dans une vue d'ombre |
| 1 bit : transmet en couleur | la matière translucide écrit la case colorée | §3.18 |
| 1 bit : reçoit le voile | le translucide lit le voile par pixel | §3.55 |

Le découpage par masque (feuillage, grillage) suit la matière : la vue d'ombre lit son masque.

### 3.20 Les vues multiples (Q-5, DEC-326, DEC-331)

| Chose | Partagée ou par vue | Règle |
|-------|---------------------|-------|
| tranches du soleil | **par vue** | chaque vue principale porte ses vues d'ombre ; deux vues dont les caméras sont à moins de `shadows.views.share_distance_m` (0,2 m) et à moins de `shadows.views.share_angle_deg` (30°) partagent les tranches de la première (paire stéréo) |
| tranche `far` | partagée | centrée sur la caméra principale de la sortie |
| atlas des lumières locales | partagé par appareil | taille d'une case = celle que demande la vue où la lumière est la plus grande |
| masque de contact | par vue | écran |
| caméra de sélection d'une vue d'ombre | celle de la vue principale | les sources de `030` choisissent leurs niveaux de détail depuis elle (`R-OCI-11`, `030` R-TV-4 (5)) |
| ombre des nuages | partagée | lue dans le champ météo et la grille de lumière (§3.36) |

### 3.21 Ce que ce design laisse à P10, et comment le raccord se tient

Le barreau `pages` (cartes virtuelles, `025` §2.1), le rayon stochastique sous budget (DEC-160,
T-RND-30, partie P10), le débruiteur d'ombre (T-RND-37) et la pénombre en étages (T-RND-36) ne sont
**pas** conçus ici. Ce design leur réserve : la place dans l'échelle, le champ `handoff_distance_m`, la
fonction de visibilité unique, le budget unique, le compteur de version. L'essai
`pages_slot_is_reserved` vérifie qu'une lumière qui demande `pages` en P3 est bloquée, dite, et prend son
barreau suivant.
