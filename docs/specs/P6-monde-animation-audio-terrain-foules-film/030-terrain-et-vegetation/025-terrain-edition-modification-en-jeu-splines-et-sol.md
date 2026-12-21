# Terrain et végétation — 3.29 à 3.36 Édition, modification en jeu, collision, champ de contact, splines, requête de sol
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

**Les choix de ce chapitre face à Unreal**

| Unreal fait (`001`) | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| un trait écrit dans une couche d'édition, fusionnée sur la carte, puis relue par le processeur quelques images plus tard pour la collision, l'herbe et le maillage cuit (flux A, TVG-F10) | le pinceau calcule sur le processeur, dans les blocs touchés ; la tuile d'aperçu part à la carte dans la même image ; la collision suit au même trait | collision et herbe à jour à l'image du trait ; aucune relecture | `bench/terrain-edition` |
| couches d'édition : 8 par défaut, 32 au plus, textures par composant et par couche (`001` §7) | couches creuses par blocs de 16 × 16 échantillons | mémoire proportionnelle à ce qui est touché | `bench/terrain-edition` (mémoire) |
| annulation par capture des textures de la couche (flux A, point 5) | annulation par différences de blocs (T-EDI-4) | un pas d'annulation pèse ce que le trait a touché | essai `undo_stores_only_touched_blocks` |
| aucune modification du sol en jeu (CL-14, TVG-F18) | opérations datées, rastérisées en écart, collision au même pas | cratère visible et solide au pas suivant, rejouable, sauvé | `prep-terrain-deltas`, `crater_is_solid_next_step` |
| splines rastérisées sur le processeur dans une couche réservée, vidée et refaite (CL-15) | splines en données, rastérisées à la composition, par tuile touchée, depuis la composition sans elles | une route déplacée remplace l'ancienne, rien ne s'empile | `spline_move_replaces_not_stacks` |
| hauteur et matière physique en un point, par la copie de collision ; « rien » hors des composants chargés (`001` §5) | une requête qui rend aussi pente, matière du sol, trou, état de chargement et niveau | EX-65 | `ground_query_says_level_and_loaded` |
| aucune interaction de l'herbe ; une cible de rendu par projet (TVG-F20) | un champ de contact du moteur, daté en temps du monde | herbe couchée dans le sens du pas, relevé en secondes réelles | B-herbe-7 |

### 3.29 Les couches d'édition (EX-7, EX-22, T-EDI-23, DEC-342 Q-12)

**Le modèle.** La source d'un terrain (§3.18) porte un **relief de base** (jamais réécrit par un pinceau : Asobo, GDC 2022,
« on n'édite jamais les données d'origine ») et une pile ordonnée de **couches d'édition**. Une couche porte, par
tuile, une liste de **blocs** de 16 × 16 échantillons touchés. Un bloc range, par échantillon : un écart de hauteur
`f32` (mètres), un indice de matière `u16` avec sa force `u8` (0 : la couche ne peint pas cet échantillon), et deux bits
de trou (poser, retirer).

| Champ d'une couche | Type | Défaut | Rôle |
|---|---|---|---|
| `name` | texte | « Couche n » | nom affiché |
| `strength` | ratio −1 à 1 | 1 | multiplie les écarts de hauteur (négatif : creuse ce qu'elle élevait) |
| `locked` | booléen | faux | refuse tout trait (`terrain.layer_locked`) |
| `visible` | booléen | vrai | une couche cachée n'entre pas dans la composition |
| `mask` | aucun, peint, par altitude, par pente | aucun | masque appliqué à la couche entière |

**La composition** d'un échantillon, dans l'ordre des couches :

1. `h = h_base + Σ_l strength_l × mask_l × Δh_l` (en `f64`, ordre des couches fixe) ;
2. l'indice : on part de l'indice de base ; chaque couche dont la force en ce point vaut `w > 0` remplace l'indice courant
   si `w ≥ terrain.edit.paint_replace_threshold` (0,5) ; sinon elle devient le second indice, avec le poids `w` (seulement si
   la tuile a l'option du second indice ; sinon le remplacement se fait à 0,5) ;
3. les trous : chaque couche pose ou retire ;
4. les splines (§3.35) s'appliquent en dernier.

**Bornes.** `terrain.edit.max_layers` (64). Un bloc pèse au plus 16 × 16 × (4 + 2 + 1) + 32 o ≈ 1,8 Ko ; seuls les blocs
touchés existent.

### 3.30 Les pinceaux (EX-6, EX-22, T-EDI-23)

**Où ils calculent.** Un pinceau de sculpture ou de peinture calcule **sur le processeur**, dans des tâches de
l'ordonnanceur (une par bloc touché), en `f32`. Raison : la collision et la requête de sol lisent le résultat **dans la
même image**, sans relecture de la carte. Un pinceau de 50 m de rayon à 0,5 m touche ≈ 31 000 échantillons par coup ;
à 30 coups par seconde, ≈ 10⁶ échantillons par seconde : moins d'une milliseconde sur quatre cœurs (calcul, à mesurer
par `bench/terrain-edition`). **L'érosion** (thermique et par l'eau) est un travail lourd et explicite : elle tourne **sur
la carte**, en tâche de fond de plusieurs images, et son résultat revient dans la couche par la lecture différée de
`gpu.md` §3.13, jamais attendue ; la vue montre l'érosion « en cours » (T-EDI-23 : pinceaux sur la carte, appliqué ici
aux pinceaux lourds).

| Outil | Ce qu'il fait | Réglages propres (préfixe `terrain.brush.`) |
|---|---|---|
| `raise`, `lower` | ajoute ou retire `force × chute(r) × dt` | `rate_m_per_s` |
| `smooth` | moyenne pondérée sur un noyau gaussien | `smooth_radius_samples` |
| `flatten` | tire vers une hauteur cible (prise au premier coup, ou donnée) | `flatten_target`, `flatten_mode` (`toward`, `up_only`, `down_only`) |
| `ramp` | rampe entre deux points, largeur, pente latérale | `ramp_width_m`, `ramp_side_m` |
| `noise` | ajoute un bruit fractal tiré de Philox (graine du terrain, position) | `noise_scale_m`, `noise_octaves` |
| `terrace` | quantifie la hauteur en paliers | `terrace_step_m`, `terrace_sharpness` |
| `mirror` | recopie une moitié par symétrie (`terrain.region.set`) | — |
| `erode_thermal` | glissement des pentes au-delà d'un angle (sur la carte) | `thermal_angle_deg`, `thermal_passes` |
| `erode_water` | érosion hydraulique par gouttes (sur la carte) | `water_drops_per_m2`, `water_capacity`, `water_steps` |
| `paint` | peint l'indice de matière | `paint_strength` |
| `hole` | perce ou bouche | — |

**L'érosion sur la carte, en détail.** Elle lit la composition de la région (tuiles d'édition `f32`), tourne
`thermal_passes` ou `water_steps` lancements de calcul, un par image au plus (`terrain.brush.erode_dispatches_per_image`),
puis écrit son résultat comme **écart** d'une couche (jamais dans la base). La lecture du résultat passe par l'anneau de
lecture différée de `gpu.md` §3.13 : quelques images plus tard, sans attente. Pendant ce temps, l'aperçu montre l'état de la
carte ; la collision et la cuisson attendent le résultat lu.

| Étape | Où | Coût (à mesurer, `bench/terrain-edition`) |
|---|---|---|
| copie de la région dans un tampon de calcul | carte | une copie |
| passes thermiques (glissement au-delà de l'angle) | carte | O(échantillons × passes) |
| gouttes (prise, dépôt, évaporation) | carte | O(gouttes × pas) ; ordre des gouttes fixe, atomiques flottantes évitées par des tuiles disjointes |
| lecture différée de l'écart | carte → processeur | 4 o par échantillon, sans attente |
| écriture dans la couche, annulation par blocs | processeur | O(blocs touchés) |

**Le déterminisme de l'érosion** : l'érosion est une **édition d'auteur**, pas une autorité de jeu ; son résultat est écrit
dans la source et cuit, donc toutes les machines lisent les mêmes octets ensuite. Le calcul lui-même n'a pas à être identique
d'une carte à l'autre.

**Le trait.** Une commande `terrain.sculpt` porte un **chemin** (points, pression) ; le moteur pose des coups le long du
chemin tous les `terrain.brush.spacing` × rayon (0,25). La chute est une courbe réglable (`terrain.brush.falloff` :
`smooth`, `linear`, `sphere`, `tip`). Les défauts des réglages de pinceau sont des **valeurs d'usage à mesurer** sur la
mire `terrain-edition` ; aucun défaut de l'app de référence n'est repris (`015` §8.2 l'interdit pour ceux que
Trillion3D en tenait).

**L'aperçu immédiat.** Après chaque coup, les tuiles touchées sont **recomposées** (§3.29) et envoyées à la carte comme
**tuiles d'édition** en `f32` (R32F, 66 Ko) : l'atlas accepte les deux formats (bit de l'en-tête). Un coup qui touche un
échantillon de bord l'écrit dans les deux tuiles (règle du bord, §3.14 : la valeur composée est la même des deux côtés),
et les deux tuiles passent en format d'édition. Aucune fissure pendant l'édition : essai `edit_preview_has_no_crack`.

**La fin du trait.** Les tuiles touchées sont marquées sales ; la cuisson incrémentale (§3.18) les refait en fond ; la
tuile cuite remplace la tuile d'édition quand elle est installée. La différence visible est au plus un demi-pas (§3.14),
sous le pixel.

**La collision pendant l'édition.** La vue de l'éditeur n'a pas de physique qui tourne ; le processus « Jouer »
(`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, processus enfant) lit la source et la cuit à la volée (`018`) : il voit le relief du dernier trait.

**Les plantes et l'herbe suivent** : l'herbe relit la hauteur (§3.47) ; les plantes sont posées par leur hauteur au-dessus
du sol (§3.45) ; rien à recoller (TVG-F15).

### 3.31 L'annulation (EX-7, T-EDI-4)

Un trait est **un pas d'annulation** (geste fondu, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`). Le pas garde, pour chaque bloc touché de la couche, son
contenu d'avant (différence de bloc). L'annuler remet les blocs, recompose les tuiles et les renvoie. Un pas pèse ce que le
trait a touché, borné par `history.max_bytes` (règle de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`). La peinture de plantes et d'herbe suit la même
règle par cellule (§3.38, §3.47). Essais : `undo_stores_only_touched_blocks`, `undo_restores_bit_exact`,
`undo_paint_restores_instances`.

**Import et export.** `terrain.import` lit un relief (OpenEXR `f32`, PNG 16 bits, brut 16 bits avec un fichier de
description) dans **une couche neuve** : la base n'est jamais écrasée. La plage verticale est donnée par la commande
(`vertical`) ; une taille différente est rééchantillonnée en bilinéaire, dit dans le rapport. `terrain.export` écrit la
composition, la base ou une couche, d'une région et d'un niveau, hors de l'image.

### 3.32 La modification en jeu : opérations datées (DEC-299 (3), EX-25, Q-11, DEC-342)

**Le principe.** Le relief cuit n'est jamais réécrit en jeu. Une modification est une **opération** : une entrée datée
(`terrain.op.add`, `target_tick`), relevée et rejouée comme toute commande (DEC-330 : déplacement direct seulement par
commande datée). L'écart d'une tuile est une **fonction pure** du relief cuit et des opérations qui la touchent, triées par
(pas, rang). C'est la voie de SBGames 2024 (« chaque cratère comme quelques variables »,
https://sol.sbc.org.br/index.php/sbgames/article/view/32332, résumé lu par l'étude `017`) et d'Asobo (la source n'est
jamais éditée).

**L'opération** (`TerrainOp`, 32 octets, petit-boutiste) :

| Octets | Champ |
|---|---|
| 0 | sorte : `crater`, `raise`, `flatten`, `imprint`, `paint`, `hole` |
| 1 | profil : `bowl`, `cone`, `flat`, `smooth` |
| 2 à 3 | rang dans le pas (ordre stable) |
| 4 à 7 | pas daté |
| 8 à 11, 12 à 15 | centre x, z dans le repère de la cellule, en 1/256 m (entiers signés) |
| 16 à 19 | hauteur cible ou profondeur, en 1/1024 m (entier signé) |
| 20 à 21 | rayon en cm |
| 22 à 23 | largeur de bord (bourrelet) en cm |
| 24 à 25 | hauteur du bourrelet en mm (signé) |
| 26 à 27 | indice de matière (pour `paint`, et la matière qu'un cratère dépose) |
| 28 à 31 | second point d'un segment (`imprint`) : dx, dz en cm (signés) |

**La rastérisation** est **entière** (points fixes, produits en 64 bits) : deux machines donnent les mêmes écarts, au bit.
L'écart d'un échantillon est un entier signé en 1/1024 m (`DELTA_UNIT`). Les profils sont des polynômes entiers (cuvette
parabolique, bourrelet parabolique, cône) ; le segment d'`imprint` est une capsule. Une opération se range dans la cellule
de son centre ; elle s'applique aux tuiles que sa boîte touche (jusqu'à huit voisines).

**Le rendu.** Une tuile touchée porte une **couche d'écart** : R16 signé en `DELTA_UNIT` (± 32 m) ; au-delà, la tuile passe
en R32 signé (drapeau). La carte ajoute l'écart à la hauteur décodée. Les écarts se calculent aussi aux niveaux 1 à
`terrain.delta.max_level` (2) de la pyramide, **au même point** (l'écart est une fonction de la position) : le fondu des
sommets reste exact pendant qu'un cratère s'éloigne. Les deux tuiles d'un bord calculent le même écart sur leurs
échantillons partagés : aucune fissure.

**Les autres sortes.** `paint` écrit une couche d'indices (R16UI, 0xFFFF = rien) ; `hole` pose ou retire des bits de trou ;
`flatten` tire vers une hauteur ; `raise` ajoute une bosse.

**Le retour en arrière** (prédiction, DEC-136). L'état d'autorité est la **liste des opérations** de la cellule (prédite,
32 o par opération) ; l'écart est **dérivé**. Revenir au pas T refait l'écart des tuiles touchées par les opérations
postérieures à T, à partir des opérations ≤ T. Coût borné par `terrain.ops.max_per_cell` (4 096) : au-delà, les opérations
plus anciennes que la fenêtre de retour en arrière sont **pliées** en une opération `raster` (un bloc de 16 × 16 écarts,
512 o + 32 o d'en-tête) : la liste reste courte, l'état reste exact.

**La sauvegarde** (T-MON-15). La liste des opérations d'une cellule est un champ de l'écart `t3dd.cell_delta.v1`
(`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1), sur l'entité du terrain de la cellule. Recharger une cellule refait l'écart depuis la liste. Un écart
dont la base n'est plus l'empreinte de la cellule (relief recuit) est gardé et dit (`scene.cell_delta_base_changed`), jamais
appliqué en silence ; sa migration est celle de `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (P6).

**Brevet US 11,534,688 B2 (Take-Two).** Sa revendication 1 garde, pour un lieu loin de la caméra, un enregistrement des
marques des personnages, rejoué dans une carte de traces quand le lieu s'approche, et choisit un shader de surface selon le
type du sol (étude `017` §2.5, revendication lue). **Notre voie** : (a) l'opération est un **état du monde**, appliqué au pas
où elle arrive, que le lieu soit proche ou loin ; rien n'attend la caméra ; (b) un **seul** chemin de déformation : la sorte
du sol ne change que des **paramètres** (profondeur, raideur de l'entrée de palette), jamais le choix d'un shader. Chacun
des deux points sort du texte de la revendication ; les deux sont tenus. Avis juridique : au conseil (partie 029, §13.2).

### 3.33 La collision (EX-11, EX-12, DEC-330, demande `R-TV-7`)

**Ce que donne ce design à `027`.** Pour chaque cellule active de la physique : un champ de hauteurs en `f32` dans le repère
de la cellule (DEC-330), 129 × 129 échantillons, décodé depuis la tuile cuite plus l'écart ; une matière physique par maille ;
le sens de la diagonale de chaque maille (§3.13). Le corps et sa mise à jour en place sont à `027` (`t3dd_physics_bodies`).

**La matière d'une maille** : l'indice le plus fréquent de ses quatre coins ; à égalité, le plus petit indice ; puis
`physics_material` de son entrée de palette ; `MATERIAL_HOLE` si la maille est trouée. Une seule règle, écrite dans
`t3dd_terrain`, lue par la collision, la requête de sol et la navigation.

**Une opération** : au même pas, après la rastérisation, `terrain_feed_collision` appelle `physics.heightfield.set` (cellule,
rectangle des échantillons touchés, hauteurs, matières, `target_tick`). `027` réveille et remonte les corps posés (leçon
D-9 de Trillion3D, essai `raised_ground_lifts_resting_body` sur une pente de 0,3). La plage du champ et la décision de le
refaire (leçon D-7) sont à `027` ; ce design donne des `f32`. Le cas des 2ⁿ + 1 échantillons (leçon D-8 : erreur d'une
bibliothèque) est un essai de `027`, cité ici parce que nos tuiles ont 129 échantillons.

**Ce qui est dessiné est ce qui est solide** : au niveau 0, mêmes hauteurs (décodage exact, §3.14 ; même écart entier),
même diagonale, même trou. Essai `drawn_equals_solid` : des rayons de la carte et des rayons de la physique sur la même
tuile touchent à moins d'un pas de quantification.

### 3.34 Le champ de contact (EX-34, EX-53, TVG-F20, `024` §3.4)

**Ce que c'est.** Une texture torique centrée sur la caméra principale : `terrain.contact.extent_m` (64 m) de côté,
`terrain.contact.texel_m` (0,15 m au niveau `moyen`) ; 8 o par texel :

| Octets | Champ |
|---|---|
| 0 à 1 | direction de la flexion (x, z), 8 bits signés normés |
| 2 | force de la flexion, 8 bits |
| 3 | facteur de coupe (hauteur restante de l'herbe, 8 bits) |
| 4 à 5 | profondeur de trace, en `DELTA_UNIT` (neige, boue, sable) |
| 6 à 7 | heure de la dernière écriture, en 1/64 s du temps du monde, modulo 1 024 s |

**Le relevé sans passe à chaque image.** La flexion effective vaut `force × exp(−âge / τ)`, avec `âge` = temps du monde −
heure d'écriture et `τ` = `terrain.contact.relax_s` (1,5 s ; l'espèce d'herbe le multiplie). Le lecteur la calcule : aucune
passe ne relève le champ à chaque image (D16). Le temps est celui du monde : la pause fige, l'accéléré accélère,
la cadence ne compte pas (EX-34). La coupe repousse de même (`grass.cut.regrow_s`).

**Les pousseurs.** Le composant `ContactPusher` (rayon, hauteur, force, `leaves_trace`) se pose sur toute entité (personnage,
roue, corps). Au pas, `contact_gather` lit les pousseurs **déplacés** (détection de changement de l'ECS) et range leurs
segments (position d'avant → position) : au plus `terrain.contact.max_pushers` (256) par pas. À l'image, la passe
`contact_stamp` écrit chaque capsule dans le champ : direction = sens du mouvement (EX-34 : « dans le sens du mouvement »),
force = force du pousseur × proximité. Sur une matière `deformable`, un pousseur `leaves_trace` creuse la trace jusqu'à la
profondeur de l'entrée de palette.

**Ce qui dure.** La trace du champ est une **présentation** : elle disparaît quand elle sort de la fenêtre. Une trace qui
doit durer (un chemin dans la neige, un sillon de roue que le jeu veut garder) est une opération `imprint` posée par le jeu
(§3.32) : un état du monde, jamais un enregistrement rejoué (brevet US 11,534,688, voie du §3.32).

**La neige au sol vit dans la météo de `024`** (DEC-351 : « dans la météo de 024, avec le sol mouillé ; le terrain la lit à sa
résolution »). Ce design n'a ni état de neige, ni réglage de fonte, ni champ de neige dans l'écart d'une cellule. Il **lit**
l'épaisseur de neige par la requête de `024` (demande `R-TV-19`, partie 029 §13.3 bis), comme il lit `wetness_at`, et la rend à la
résolution du terrain : la matière de `015` blanchit selon l'épaisseur et l'orientation de la face, et la **trace du champ de
contact** (ci-dessus, octets 4 à 5) creuse localement la neige lue. Seules les traces sont à ce design ; l'accumulation, la
fonte et la persistance sont à `024`. La neige ne touche pas la collision.

**Ce qui lit le champ** : l'herbe (§3.53), les buissons (§3.43), les particules si un effet le demande (`R-TV-11`), la matière
du sol (profondeur de trace).

### 3.35 Les splines : routes, chemins, rivières (Q-14, EX-22, DEC-342)

**La donnée** (`TerrainSpline`, dans `terrain.toml`) : une liste de points (position `f64` relative à l'origine du terrain,
tangentes d'entrée et de sortie), une largeur par point, une pente latérale, une chute aux bouts, une sorte (`road`, `path`,
`river`), des effets (`raise`, `lower`, `paint` avec un indice de matière), une profondeur de lit pour une rivière, une
marque « eau » lue par le module `water` (`R-TV-15`).

**L'effet** : à la composition (§3.29, point 4), pour chaque échantillon d'une tuile touchée par la boîte de la spline
(élargie de sa chute), la distance signée à la courbe (Hermite cubique, découpée en
`terrain.spline.segments_per_point` segments, 32) donne un poids ; la hauteur tend vers la hauteur de la courbe, l'indice
vers la matière de la spline. Le calcul part de la composition **sans les splines** : déplacer un point remplace la route au
lieu de l'empiler (Bruneton et Neyret, Eurographics 2008, https://maverick.inria.fr/Publications/2008/BN08/article.pdf ;
même principe chez Asobo, GDC 2022). En `f64`, ordre fixe : mêmes octets sur deux machines.

**Coût d'une retouche** : les tuiles touchées par l'ancienne et la nouvelle boîte de la spline sont recomposées et
recuites ; l'herbe et les plantes suivent comme pour un trait.

**Ce qui n'est pas ici** : les maillages posés le long d'une spline (rambardes, ponts) sont des objets de scène ou des
instances placées par une règle à source « spline » (§3.39) ; l'eau d'une rivière est au module `water`.

### 3.36 La requête de sol (EX-10, EX-65)

**La forme** : `GroundQuery::sample(points, fields, out)` (processeur, par lots) et la commande `terrain.ground.get`.
Chaque point rend un `GroundSample` :

| Champ | Contenu |
|---|---|
| `height_m` | hauteur `f64` (composition + écart), au niveau le plus fin tenu par le processeur |
| `normal`, `slope_deg` | normale et pente de la maille (diagonale du damier) |
| `material` | indice de matière du sol (et second indice et poids s'il y en a) |
| `physics_material` | matière physique (§3.33) |
| `hole` | vrai si la maille est trouée |
| `loaded` | `Active` (hauteurs 32 bits de la physique), `Resident` (tuile résidente, copie processeur), `Absent` |
| `level` | niveau de la pyramide qui a répondu |
| `trace_m` | profondeur de trace (si le champ de contact couvre le point) ; l'épaisseur de neige se lit par la requête météo de `024` (`R-TV-19`) |

**Ce que tient le processeur** : les hauteurs 32 bits des cellules actives de la physique (§6.2) ; une copie compacte
(`q`, indices, trous) des tuiles résidentes de niveau ≤ `terrain.query.cpu_max_level` (2). Un point hors de tout rend
`Absent` : jamais une valeur devinée (EX-65).

**Sur la carte** : `terrain_height_at(position)` et `terrain_ground_at(position)` (Slang), publiées pour l'herbe, les plantes,
les particules (`026`) et les effets.

**Les lecteurs** : la physique lit sa propre porte de requêtes (matière de la cellule du champ, `027`) ; l'animation (pieds,
un pas de retard, DEC-339), le son (pas, roues, `020`), l'IA, le jeu et la navigation lisent `GroundQuery`. La navigation lit
`nav_geometry(cell)` : hauteurs, trous, `walkable` (`R-TV-13`).

**Les essais de ce chapitre**

| Essai | Ce qu'il vérifie |
|---|---|
| `brush_scales_with_workers` | un trait de 50 m : temps divisé avec les workers (efficacité publiée) |
| `edit_preview_has_no_crack` | tuiles d'édition voisines : bords identiques |
| `undo_stores_only_touched_blocks`, `undo_restores_bit_exact` | annulation par blocs |
| `base_never_rewritten` | aucun pinceau n'écrit le relief de base |
| `ops_replay_same_heights` | même liste d'opérations, mêmes écarts, sur arm64 et x86-64 |
| `crater_is_solid_next_step` | une opération au pas N : corps posé au pas N + 1 sur le fond du cratère |
| `rollback_refolds_deltas` | retour au pas T : écarts égaux à ceux d'une partie qui n'a jamais eu les opérations après T |
| `ops_round_trip_in_cell_delta` | sauvegarde et relecture d'un écart de cellule |
| `raised_ground_lifts_resting_body` | leçon D-9, pente de 0,3 |
| `hole_lets_wheel_through` | leçon D-10 |
| `drawn_equals_solid` | rayons de la carte et de la physique : même sol |
| `contact_relax_is_framerate_free` | même relevé à 30 et 120 images/s (B-herbe-7) |
| `contact_bends_along_motion` | direction de flexion = sens du pousseur |
| `spline_move_replaces_not_stacks` | déplacer un point de route : aucune double tranchée |
| `ground_query_says_level_and_loaded` | `loaded` et `level` vrais, `Absent` hors de tout |
