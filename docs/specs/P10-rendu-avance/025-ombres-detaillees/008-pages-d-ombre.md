# Ombres détaillées — 3.9 à 3.20 : les pages d'ombre (partie 2/5)
Index : [Sommaire et validation](006-ombres-detaillees-sommaire-et-validation.md)

Module `shadows_pages`, crate `t3dd_virtual_shadows`. Sources propres à cette partie : `001` §2 à §16 ;
`003` §2.1, §2.2, §2.11 ; `004` §7 à §9 ; `005` §2.1, §2.2, §3.

### 3.9 L'espace virtuel d'une carte

**Ce que c'est.** Une carte à pages est une carte d'ombre de `V × V` texels jamais allouée en entier.
`V = shadows.pages.virtual_texels` (16 384 par défaut, à mesurer B-om-4). Elle se découpe en pages de
`P × P` texels, `P = shadows.pages.page_texels` (128 par défaut, à mesurer B-om-4). Une page est
l'unité d'allocation, de rendu, de cache et d'invalidation.

**Les niveaux.** Une carte locale a une pyramide de niveaux de détail. Le nombre de niveaux se
**déduit** : `L = log₂(V / P) + 1`, soit 8 au défaut (calcul). Aucun nombre de niveaux n'est écrit en
dur (Unreal : 8 niveaux en dur, `001` §12). Le niveau le plus grossier tient en une page.

**Le choix du niveau par pixel.** Le marquage (§3.13) et la lecture prennent le niveau dont un texel
couvre au plus `shadows.sun.texels_per_pixel` (réglage de `024`, repris pour toutes les cartes à
pages) fois l'empreinte du pixel, plus le biais de la lumière (§3.15).

**Les adresses.** Côté processeur, une page s'adresse par `(LightId, niveau, x, y)` en entiers ;
pour le soleil, `x` et `y` sont des entiers 64 bits dans la grille du monde (§3.20). Côté carte, la
carte reçoit des coordonnées relatives à l'origine de son niveau.

### 3.10 La table à deux niveaux (EX-2, Q-3, T-RND-33)

**Le répertoire.** Chaque niveau d'une carte a un répertoire : une entrée de 32 bits par **bloc** de
`B × B` pages, `B = shadows.pages.block_pages` (8 par défaut, inférence). Une entrée vaut « vide » ou
l'indice d'un bloc de feuilles.

**Les blocs de feuilles.** Un bloc de feuilles porte `B²` entrées de page de 32 bits. Il vient d'une
réserve de blocs fixée au chargement. Il n'existe que si au moins une de ses pages est demandée ou
gardée.

**Une entrée de page (32 bits).** Indice de la page physique (bits bas), drapeaux : présente,
statique valide, mobile valide, couche mobile ouverte, demandée cette image, « plus fin présent »
propagé. La disposition exacte se fixe par le lot L2 et s'écrit en Slang (structures générées,
`013` §3.7).

**Taille, par calcul.** Au défaut, un niveau de 128 × 128 pages a un répertoire de 16 × 16 = 256
entrées, soit 1 Kio. Les 8 niveaux d'une carte locale font environ 1,4 Kio de répertoires (calcul :
1 024 + 256 + 64 + 16 + 4 + 4 × 1 entrées utiles, arrondi). Un bloc de feuilles fait 256 octets.
Unreal : environ 300 Kio de tables par carte complète, balayés à chaque image (`001` §7, §10).

**Les listes, au lieu du balayage.** Deux listes de la carte graphique, à capacité fixée par la
réserve :

| Liste | Contenu | Qui la remplit |
|-------|---------|----------------|
| blocs occupés | tout bloc de feuilles vivant | l'allocation, à l'ouverture et à la fermeture d'un bloc |
| pages changées | toute page demandée neuve, invalidée, libérée ou déplacée cette image | marquage, invalidation, allocation |

Toutes les passes de gestion se lancent **indirectement**, sur la longueur de ces listes. Aucune
passe ne parcourt un répertoire entier ni l'espace virtuel. Une carte sans page changée ne coûte
aucun fil (essai `management_threads_follow_changed_pages`).

**La lecture en temps constant (INV-4 de `001`).** Après l'allocation, une passe sur les pages
changées propage, dans chaque entrée de page absente, l'indice de la page présente la plus fine au
même endroit d'un niveau plus grossier. Une lecture fait donc : répertoire → bloc → entrée → page
physique, une fois, sans boucle de repli. Même service que la propagation entre niveaux de Blender
(`005` §2.1). Essai `finest_present_level_in_one_read`.

### 3.11 La réserve physique

**Ce que c'est.** Une texture (ou un tampon, au chemin `compute_min32` sans atomique sur image) de
pages de `P × P` texels, au format `shadows.pages.depth_format` (`d32f` par défaut ; `d16` permis
seulement au chemin `hardware_views`, qui ne demande aucune atomique).

**Sa taille.** `pages_physiques = plancher(shadows.pages.memory_mib × 2²⁰ / octets_par_page)`, borné
par la plus grande texture lue au démarrage (`P2/010`). La mémoire est comptée dans le budget unique
de `024` (`shadows.budget.memory_mib`, demande R-OM-2). Le défaut par niveau se lit sur la mémoire
dédiée lue au démarrage, jamais sur une mémoire unifiée supposée (DEC-148).

**Exemple de ce que donne la règle** (machine de mesure, niveau `high`, défaut provisoire de 160 Mio,
pages de 64 Kio) : 2 560 pages. Ce n'est pas un défaut ; c'est un exemple (DEC-148).

**L'agrandir sans perdre le cache (EX-9, VSM-F9).** Un changement de taille ou de format est un
réglage `r`. La nouvelle réserve s'alloue hors de l'image. Les pages vivantes s'y recopient par lots
de `shadows.pages.migrate_pages_per_image` pages par image, des plus récemment lues aux plus
anciennes. Pendant la recopie, la table pointe l'ancienne ou la nouvelle réserve, page par page.
L'ancienne réserve se rend à la fin. Unreal recrée la réserve et jette tout le cache (CL-3). Essai
`pool_resize_keeps_pages`. Un changement de taille de page ou de taille virtuelle change le sens des
adresses : il jette les cartes, **annoncé** par l'événement `shadows.pages_pool_rebuilt`.

### 3.12 Les couches statique et mobile

**Ce que c'est.** Chaque page a une couche **statique** : les casseurs immobiles. Une couche
**mobile** ne s'ouvre que pour une page qui contient un mobile actif ; elle prend une place de la
réserve mobile, `shadows.pages.dynamic_share` des pages (25 % par défaut, à mesurer). Elle reçoit la
copie de la couche statique, puis les mobiles. La lecture lit la couche mobile si elle est ouverte,
sinon la statique.

**Ce qui est mobile.** La règle de `024` §3.14 : une instance immobile depuis
`shadows.cache.still_after_images` images est statique ; un mobile actif est un fait de `014`
(`last_render_move_step`). Le mode déclaré par casseur (`ShadowCasterMode`, demande R-OM-3) peut
forcer `moving` (toujours mobile : animation par sommets, déformation), `still` (jamais mobile) ou
`rigid` (mobile, mais ses pages ne se refont qu'au déplacement de sa transformation, jamais pour une
déformation).

**Mémoire, par calcul.** À 25 % de pages mobiles, une page servie coûte en moyenne 1,25 page
physique ; Unreal en tient deux pour toute page (`001` §7). Le gain se mesure à B-om-4.

**La couche mobile se ferme** quand aucun mobile n'a touché la page depuis
`shadows.cache.still_after_images` images. Sa place revient à la réserve.

### 3.13 Le marquage temporel (VSM-F2, Q-4)

**Le principe.** Une page est demandée si un pixel visible a besoin d'elle. Unreal relit toute la
profondeur à chaque image (`001` §4.1, point 4). Ici, l'écran se découpe en tuiles de
`shadows.pages.mark_tile_px` pixels. Une tuile se remarque seulement si :

1. la version de la vue pour le marquage a bougé (caméra au-delà de son pas, §3.6), ou
2. la profondeur ou la normale de la tuile a changé de plus de `shadows.pages.mark_depth_epsilon`
   (relatif) depuis son dernier marquage, ou
3. la tuile vient d'être découverte (fait de `014` : pixels sans historique), ou
4. une lumière qui touche la tuile a changé de version (carte, niveau, biais).

Les autres tuiles gardent leurs demandes. Une demande gardée vieillit (§3.14). Une passe de
comparaison de profondeur coûte une lecture par tuile ; le marquage complet n'a lieu que pour les
tuiles retenues. Essai `unchanged_tiles_are_not_marked`.

**Ce qu'une tuile retenue fait.** Elle lit un pixel sur `shadows.pages.mark_stride` dans chaque axe.
Pour chaque lumière à pages qui touche le pixel (liste de lumières de `015`), elle demande la page du
niveau voulu (§3.9), plus une dilatation de `shadows.pages.mark_dilation` page vers le voisin le plus
proche. Elle ignore un pixel dos à la lumière, **sauf** si sa matière laisse passer la lumière de
dos : transmission par les parties minces (`subsurface_thickness > 0`, `015` partie `019` §« La
transmission par les parties minces »), sous-surface, ou deux faces (bit « deux faces » de la table
des matières de `015`). Une feuille mince, un rideau, une oreille éclairés de dos reçoivent donc
leur page. Essai `backlit_transmission_pixels_are_marked`. Un pixel flou de la profondeur de champ (rayon de
flou lu chez `024` §3.67) demande un niveau plus grossier, d'au plus
`shadows.pages.mark_blur_levels` niveaux.

**Les autres entrées.**

| Entrée | Ce qu'elle demande | Réglage |
|--------|---------------------|---------|
| première couche transparente (`024` §3.54) | pages de sa profondeur | `shadows.pages.mark_translucent` |
| surface de l'eau, lue comme une couche transparente | pages de sa surface | même réglage |
| volume de froxels (`024` §3.48) | pages du niveau grossier seulement | toujours |
| objets de premier plan d'une vue (arme, mains) | pages au biais `shadows.pages.first_person_bias` | `ViewFacts` de `014` |
| cheveux (`371`) | rien de plus : leur profondeur est dans celle de la vue | — |

**Le niveau grossier toujours demandé.** Pour chaque carte, le niveau où la carte tient en
`shadows.pages.coarse_pages` × `shadows.pages.coarse_pages` pages est demandé en entier. Il sert au
brouillard, aux translucides lointains et au repli (§3.15). Il ne dépend pas de l'écran : il ne se
remarque qu'au changement de version de la carte.

### 3.14 Le vieillissement et les lumières hors du champ

**Une page non demandée** reste présente, cachée, et vieillit. Elle se libère après
`shadows.pages.unused_images` images sans demande, ou plus tôt si l'allocation a besoin de place :
les plus anciennes d'abord (ordre par âge, tenu en compartiments d'âge, sans tri complet).

**Une lumière hors du champ** garde ses pages `shadows.pages.offscreen_keep_images` images. Son
`LightId` est stable (`024`) : aucune table de traduction d'identifiants d'une image à l'autre
(Unreal en tient une, `001` §12).

### 3.15 La priorité au débordement et le biais par lumière (EX-5, EX-6, VSM-F7)

**L'ordre de service.** Chaque page demandée et non présente reçoit une clé de priorité, sur la carte :

1. le niveau grossier d'abord (il donne une ombre partout) ;
2. puis le produit de la couverture (nombre de pixels marqués qui la demandent) et de l'importance
   de la lumière (rang de `024` §3.12 ; héros = la plus haute) ;
3. à clé égale, l'ordre des adresses (déterministe).

Un tri par compartiments (`shadows.pages.priority_buckets` compartiments, comptage puis somme
préfixe de `P2/010`) range les demandes. L'allocation sert les compartiments dans l'ordre. Les pages
libres d'abord, puis les pages cachées les plus anciennes. Une demande non servie **n'est pas
mappée** : la lecture prend la page présente la plus fine d'un niveau plus grossier (§3.10). Le
résultat est le même sur toutes les machines pour la même entrée. Essai
`overflow_serves_by_priority`.

**Le biais par lumière, décidé sur la carte.** Après l'allocation, une passe compte, par lumière, les
demandes non servies. Si une lumière en a, son biais de résolution monte d'**un** niveau pour
l'image suivante, en commençant par la lumière la moins importante qui en a. Si la réserve garde
plus de `shadows.budget.climb_margin` (réglage de `024`) de pages libres pendant
`shadows.pages.bias_climb_images` images, le biais de la lumière la plus importante qui en a un
descend d'un niveau. La table des biais vit sur la carte. Le processeur la lit en différé, par
l'anneau de lecture, **seulement** pour l'état (`shadows.pages.status`). Aucune décision ne dépend
d'un retour retardé (EX-6). Unreal : un biais global, réglé par le processeur sur un message en
retard de plusieurs images (`001` CL-2).

**Au-delà de `shadows.pages.bias_max`,** la lumière quitte le barreau `pages` par la descente de
`024` (raison `Memory`), dite par `shadows.light_degraded`.

**Le biais de l'auteur et du mouvement.** `PagedShadow::resolution_bias` (défaut 0) s'ajoute. Une
lumière qui bouge reçoit `shadows.pages.moving_bias` niveaux de plus. Le biais revient en
`shadows.pages.moving_bias_return_images` images après l'arrêt.

**Brevet US 12,746,467 (Activision).** Sa revendication 1 applique un facteur commun à toutes les
cartes quand la mémoire déborde (`024` §3.12). Ici, aucun facteur commun : chaque lumière a son biais,
décidé par son rang, et les lumières mieux rangées gardent le leur. Le conseil relit (DEC-161).

### 3.16 L'invalidation et sa vérification (EX-7, EX-8, VSM-F4)

**La source.** Le journal des changements de scène de `014` (§3.21) : une boîte par casseur ajouté,
retiré, déplacé ou déformé, avec l'ancienne et la nouvelle position. Aucun état par instance n'est
balayé (Unreal : état par instance et par vue mis à jour à chaque image, VSM-F4).

**La passe.** `pages_invalidate` lit les boîtes de l'image. Pour chaque boîte, elle trouve les
lumières à pages dont la portée la touche (par la table des lumières de `015`), projette la boîte
dans chaque niveau, et marque les pages présentes recouvertes : la couche statique pour un casseur
statique, la couche mobile pour un mobile. Une page déjà invalide n'est pas remarquée. Les boîtes
d'une lumière directionnelle se projettent dans chaque niveau emboîté, du plus fin au plus grossier ;
un niveau où la boîte couvre moins de `shadows.pages.coarse_invalidate_px` texels ne se remarque pas
pour un mobile (le niveau grossier s'invaliderait sinon à chaque pas, `001` CL-10).

**Ce qui n'invalide pas.** La couleur et l'intensité d'une lumière. Le masque de récepteurs (§3.17).
Un changement de réglage non structurel.

**Les changements de niveau de détail.** Un changement de grappes de `021`, ou de niveau de détail
d'un maillage chargé en flux (P4), est une boîte du journal. Au plus
`shadows.pages.lod_invalidations_max` boîtes de ce genre par image ; le reste attend l'image suivante,
compté par `shadows.pages.status` (Unreal : budget éteint par défaut, `001` CL-9).

**La vérification (EX-8).** `shadows.pages.verify {light?, max_pages?}` (développement) redessine des
pages présentes et valides dans une réserve d'essai, hors de l'image, puis compare texel à texel avec
la page cachée. Un écart au-delà de `shadows.pages.verify_tolerance` émet
`shadows.pages_verify_mismatch { light, level, x, y, texels }`. La vue de diagnostic
`pages_verify` colore les pages fautives. Essai `verify_finds_a_missed_invalidation` : une boîte
retirée exprès du journal est trouvée.

### 3.17 Le rendu des pages : une sélection, quatre façons d'écrire (EX-4, T-RND-32)

**La sélection des casseurs, une seule pour toute la géométrie.** Pour chaque page à rendre, une passe
de calcul choisit les grappes (de `021` si le module est pris, sinon les meshlets de `014`) dont la
boîte, projetée dans la carte, recouvre la page. Elle élimine par la hiérarchie de profondeur de la
page de l'image d'avant (élimination en deux temps). Elle prend le niveau de détail de la vue d'ombre
avec le biais `shadows.pages.lod_bias`. Elle saute un casseur dont la sorte d'ombre est `none`
(`024` §3.19), prend le niveau simplifié d'un casseur `simplified`. Elle saute un casseur mobile dont
l'empreinte dans la page tombe hors du **masque de récepteurs** (§3.17, plus bas). La sortie est une
liste de dessins indirects (grappe, page), à capacité tirée de la réserve.

**Les quatre façons d'écrire la profondeur.**

| Chemin | Comment | Quand il sert |
|--------|---------|---------------|
| `compute_min32` (base) | tramage en calcul des petits triangles ; chaque texel couvert fait un `min` atomique 32 bits sur la page physique (image `r32ui` ou tampon d'entiers) ; la profondeur est un flottant positif, dont les bits gardent l'ordre comme entier non signé | toute carte avec un `min` 32 bits ; base de T-RND-32 ; source : Stratus SVSM (`005` §2.1) |
| `hardware_views` | tramage matériel ; une vue par page à rendre, regroupées par lot (vues multiples ou amplification de sommets) ; la fenêtre de la vue est la page dans la réserve ; une distance de découpe borne la page | grands triangles ; cartes sans atomique sur image ; format `d16` |
| `sparse` | la réserve est une texture éparse ; la carte matérielle traduit les adresses | option ; B-om-3 tranche (coût d'un changement de liaison contre une lecture de table) |
| `tile_memory` | sur un GPU à tuiles, la profondeur s'accumule en mémoire de tuile par tramage ordinaire, puis s'écrit dans la page en un seul envoi | option ; B-om-13 ; idée publiée par Blender pour les GPU Apple (non vérifié, `005` §2.1) |

`auto` mêle `compute_min32` et `hardware_views` par taille de triangle à l'écran de la page
(`shadows.pages.compute_triangle_px`), comme le fait la géométrie virtualisée pour l'image. Aucun
chemin n'écrit autre chose que de la profondeur : aucune atomique 64 bits n'est demandée (DEC-162).
Essai `pages_run_without_atomic64` (capacité `[atomic64]` forcée absente : les pages tournent).

**L'effacement et la recopie.** Avant le rendu, une page dont la couche statique est invalide s'efface ;
une page dont seule la couche mobile est invalide reçoit la copie de la statique. Une page valide n'est
ni effacée, ni rendue, ni recopiée.

**Le masque de récepteurs, sans coût permanent (VSM-F3).** Le marquage écrit, par page, un masque de
8 × 8 cases : les cases où un pixel récepteur tombe. Ce masque a sa version. Il sert **seulement** à
écarter un casseur **mobile** dont l'empreinte ne touche aucune case marquée. Il ne rend jamais une
page invalide. Si le masque grandit (une case neuve), seules les pages concernées rejouent leurs
mobiles. Unreal : masque actif par défaut pour le soleil, qui rend la couche mobile périmée à chaque
image. Essai `receiver_mask_does_not_dirty_still_pages`. Réglage `shadows.pages.receiver_mask`.

**La hiérarchie de profondeur des pages.** Pour chaque page rendue cette image (liste des pages
changées), une passe construit sa pyramide de profondeur dans une réserve de pyramides de moitié de
côté. Les pages non rendues gardent la leur. Elle sert à l'élimination de l'image suivante.
Réglage `shadows.pages.depth_pyramid`.

**Ce que demande ce chemin à `021` (R-OM-11).** Une vue d'ombre « profondeur seule » : pas
d'identifiant de triangle, pas d'attribut ; une liste de pages cibles par lot ; le seuil d'erreur de
grappe de la vue d'ombre lu dans `shadows.pages.lod_bias`. Sans `021`, la même sélection lit les
meshlets de `014`.

**Le budget.** Au plus `shadows.pages.redraw_pages_max` pages rendues par image, en plus du budget
de temps de `024`. Les pages en trop attendent l'image suivante dans l'ordre de priorité ; leur
lecture prend le niveau plus grossier (§3.10). Elles sont comptées.

### 3.18 Le soleil : niveaux emboîtés, défilement et rotation

**Les niveaux.** Une lumière directionnelle à pages a des niveaux emboîtés centrés sur la caméra.
Chaque niveau double la portée du précédent. Le premier niveau a des texels de
`shadows.pages.sun.min_texel_m` ; le dernier couvre `shadows.pages.sun.distance_m`. Le nombre de
niveaux se déduit de ces deux réglages et de `V`. Un pixel prend le niveau le plus fin qui le couvre
avec assez de texels (§3.9).

**Le défilement.** Le centre de chaque niveau est calé sur sa grille de pages. Quand la caméra
avance, l'adressage du niveau glisse en anneau : une page garde sa place physique ; seules les
bandes de pages qui entrent sont demandées. Même principe que le cache défilant de `024` §3.14, à
l'échelle de la page.

**La profondeur fixe.** La plage de profondeur de chaque niveau est fixe :
`[−shadows.sun.caster_reach_m ; 2 × portée du niveau]` le long de la lumière (réglage de `024`).
Elle ne dépend pas de la hauteur de la caméra : aucune invalidation complète d'un niveau quand la
caméra monte (Unreal : invalidation au-delà de 90 % de la plage, `001` CL-4).

**Le soleil qui bouge (T-RND-34).** La direction est quantifiée par `shadows.sun.direction_step_deg`
(réglage de `024`). À chaque nouveau pas :

1. chaque niveau garde la matrice de **son** contenu ; la lecture ne mêle jamais deux directions
   dans un niveau ;
2. les niveaux se refont en **roulement**, du plus fin au plus grossier ; un niveau se refait dans
   des pages neuves de la réserve de rotation (`shadows.pages.sun.rotation_reserve_share`) ;
3. quand toutes les pages demandées d'un niveau sont prêtes, le niveau bascule d'un coup sur sa
   nouvelle matrice ; ses anciennes pages se libèrent ;
4. au plus `shadows.pages.sun.refresh_pages_max` pages par image pour ce roulement.

L'écart d'un niveau pas encore refait vaut un pas. Source du roulement : attribuée à Ubisoft,
*AC Shadows*, par `003` §2.1 point 7 ; **non vérifié**. La présentation de SIGGRAPH 2025 trouvée
traite des rayons de la lumière indirecte, et sa lecture a été refusée (`005` §4). Le roulement
par niveaux emboîtés est donc une **inférence** de ce design, mesurée par B-om-10.
Si la réserve de rotation manque, le niveau attend et le dit (`shadows.pages.status`). Unreal :
toute nouvelle direction invalide tout et passe en mode sans cache (`001` CL-6).

**Vues multiples.** Règle de `024` §3.20 (§3.8 ici).

### 3.19 Les lumières locales

| Lumière | Carte à pages |
|---------|---------------|
| projecteur | une carte perspective, pyramide de niveaux (§3.9) ; champ = cône extérieur + `shadows.atlas.spot_margin_deg` (réglage de `024`) |
| ponctuelle | **une** carte octaédrique virtuelle par défaut (`shadows.pages.point_layout = octahedral`) ; ou six cartes de cube (`cube`), mesurées par B-om-14 |
| rectangulaire | une demi-carte octaédrique tournée selon la normale du rectangle, comme l'atlas de `024` |

**L'octaèdre à pages.** Une seule table, une seule pyramide, au lieu de six (Unreal : six cartes par
ponctuelle, `001` §4.1 point 3). La densité de texels n'est pas uniforme sur l'octaèdre. Le marquage
prend déjà le niveau d'après l'empreinte réelle d'un texel (§3.9) : la variation se compense par le
niveau demandé. **inférence**, mesurée par B-om-14. Une page qui chevauche deux ou quatre octants se
trame en autant de projections centrales, chacune découpée à son triangle (méthode de `024` §3.15).
Une bordure de `shadows.atlas.border_texels` texels (réglage de `024`) se recopie depuis l'octant
voisin : leçon D-3 de Trillion3D (coutures).

**Une lumière trop petite pour des pages.** Si toutes les pages demandées d'une lumière locale tiennent
dans le niveau le plus grossier pendant `shadows.pages.small_light_images` images, son rang la fait
passer au barreau suivant (`atlas`), avec le fondu de `024`. Aucun mode « une page, rendue une fois »
(Unreal : lumière lointaine sourde aux objets, `001` CL-6bis, VSM-F8). La case d'atlas entend la
région sale (`024` §3.15). Essai `small_light_hears_nearby_motion`.

### 3.20 Les grands mondes (D12)

- Les matrices de chaque niveau se construisent en `f64` côté processeur, puis se ramènent à la
  caméra avant la carte (`014` : rendu relatif à la caméra en 64 bits).
- Les coordonnées de pages des niveaux du soleil sont des entiers 64 bits dans la grille du monde.
  Le défilement se fait par pages entières : aucune dérive de bord.
- La profondeur de lumière s'écrit **inversée** dans chaque niveau, pour la précision des lointains
  (`003` §2.11, source AMD).
- Les pages statiques suivent le chargement des cellules du monde (`372`) : l'arrivée ou le départ
  d'une cellule est une boîte du journal (§3.16).

Banc B-om-9 : dérive du bord d'ombre, en texels, à 0, 10, 100 et 1 000 km de l'origine. Essai
`far_from_origin_page_edges_do_not_drift`.
