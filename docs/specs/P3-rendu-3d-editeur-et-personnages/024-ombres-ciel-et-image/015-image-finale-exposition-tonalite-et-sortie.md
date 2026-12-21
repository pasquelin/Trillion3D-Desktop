# Ombres, ciel et image — 3.58 à 3.74 La fin d'image : exposition, bloom, tonalité, sortie, effets de caméra, zones, effets d'utilisateur, Panini (partie 7/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

Modules `final_image` (crate `t3dd_final_image`) et `camera_effects` (crate `t3dd_camera_effects`).
Sources propres : spec `001` §4.8, §4.9 ; étude `006-…-image-finale.md` ; étude de `032`
(`004-…-l-etat-de-l-art-technique-par-tech.md` §4.x : flou, profondeur de champ, bloom, exposition,
courbes, grain) que ce design **ne refait pas** ; Apple, « Performing your own tone mapping » ([S31]) ;
Polyphony Digital, *Gran Turismo 7*, SIGGRAPH 2025 ([S32], lu par la presse) ; Jimenez, SIGGRAPH 2014
([S33]).

### 3.58 L'état d'exposition sur la carte (EX-15, Q-10, DEC-294 (5), `032` R-U6)

**Deux tampons de la carte, aucun sur le processeur.**

| Tampon | Taille | Contenu | Lu par |
|--------|--------|---------|--------|
| état d'exposition | 16 octets, format de `032` §3.5 | `pre_current: f32` (pré-exposition que l'éclairage de l'image **suivante** applique), `pre_previous: f32` (celle que l'image **courante** a appliquée), `exposure: f32` (exposition de l'image courante), `version: u32` | éclairage de `015` et de `014`, ciel, nuages, brouillard, transparents, `032` (remise à l'échelle de l'historique), fin d'image |
| travail d'exposition | 64 octets | VE lissée rapide, VE lissée lente, VE cible, VE a priori, compteur d'images depuis le dernier saut | passe d'exposition seulement |

**Le déroulé d'une image N.**

1. Toute lumière écrite dans l'image N (surfaces, ciel, nuages, voile, transparents) est multipliée par
   `pre_current`, lu **dans le tampon**, tel que l'image N−1 l'a écrit.
2. `032` remet son historique à l'échelle par `pre_current / pre_previous` (même image, même tampon).
3. Dans la section `Finish`, après l'agrandissement : la première réduction de la couleur nourrit
   l'histogramme (§3.60) ; la passe d'exposition calcule `exposure_N`, puis écrit
   `pre_previous ← pre_current` et `pre_current ← exposure_N`.
4. La passe d'application multiplie la couleur par `exposure_N / pre_previous` : l'image affichée a
   **son** exposition, sans retard.

**Ce qui reste en retard.** Seule la marge de plage des demi-flottants a une image de retard après un saut
de lumière (étude `006` §5, point 2). Unreal en a jusqu'à quatre, par la copie vers le processeur
(`IMG-F12`). La couleur écrite est bornée à `image.exposure.clip` par canal (32 256 par défaut, point de
départ : la correction du mainteneur dans Trillion3D, leçon D-33 « débordement des demi-flottants ») ;
le banc `B-oci-4` compte les pixels bornés pendant un saut.

**Aucune relecture.** `image.exposure.measured` (lecture par commande) passe par un emplacement de relecture
en différé (`gpu.md` §3.13), au point de service d'une image suivante, **jamais attendu** ; il ne sert
qu'aux outils.

### 3.59 L'estimation a priori (Q-10, option)

Avant l'éclairage, une passe d'un groupe de fils estime la luminance de la scène à partir de ce qui est
déjà connu dans l'image : harmoniques de la lumière du ciel (§3.30), éclairement du soleil multiplié par
sa transmittance et sa visibilité au point de la caméra. Elle tire `pre_current` vers cette estimation
avec le poids `image.exposure.prior_weight`. **source** de l'idée : *GT7* mesure la lumière aussi par les
données du ciel et des sondes, pas seulement par la vue du joueur, pour la stabilité ([S32], presse).
Défaut : éteinte ; elle s'allume si `B-oci-4` montre moins de pixels bornés et moins de pompage
(**à mesurer**).

### 3.60 L'histogramme et l'adaptation à deux échelles de temps

**L'histogramme.** La passe qui fait la première réduction de la couleur (demi-définition, partagée avec
le bloom, §3.69) compte la luminance en `image.exposure.bins` cases logarithmiques (64 à 128) entre
`image.exposure.ev_min` et `image.exposure.ev_max` (−12 et +24 VE par défaut). Comptage par groupe de fils
en mémoire partagée, puis atomiques 32 bits. Le disque solaire et les pixels de ciel au-delà de
`image.exposure.sky_weight` pèsent moins (option).

**La cible.** Moyenne des logarithmes entre les centiles `image.exposure.low_percent` et `.high_percent`,
puis une **courbe de clé** : `image.exposure.key_curve` (16 points, VE de la scène → compensation). Un jour
de soleil reste lumineux, une nuit reste sombre : *GT7* « n'expose pas toujours parfaitement » ([S32]).
Les valeurs par défaut sont à nous et à mesurer (`B-oci-4`) ; ce design ne reprend pas les défauts de
l'app de référence (centiles de 10 à 90 %, vitesses 3 et 1), que l'étude de Trillion3D classe comme repris
d'elle (`015-…/012-…` §12.0).

**Deux échelles de temps.** Une adaptation rapide (`image.exposure.fast_time_s`, de l'ordre de la seconde)
et une lente (`image.exposure.slow_time_s`, de l'ordre de la minute, part `image.exposure.slow_share`).
**source** : *GT7* suit les deux échelles de l'œil : courte (pupille, circuits neuronaux, quelques
secondes) et longue (récepteurs, dizaines de minutes) ([S32], presse). Les montées et descentes ont leurs
propres temps. Valeurs à mesurer sur `B-oci-4`.

### 3.61 La pose de l'exposition et le gel (`032` R-U6)

`032` gèle une vue quand l'exposition est « posée ». Le processeur ne lit pas la carte : il calcule le
fait `exposure_settle_images` à partir des réglages :

`exposure_settle_images = ceil(ln(J / ε) × τ_rapide × cadence_des_images)`,

avec `J = image.exposure.settle_jump_ev` (le plus grand saut à couvrir, 12 VE par défaut),
`ε = image.exposure.settle_ev` (0,05 VE) et `τ_rapide` la constante de temps rapide. Exemple de ce que la
règle donne : `J = 12`, `ε = 0,05`, `τ = 0,4 s`, 120 images par seconde : `ceil(5,48 × 0,4 × 120) = ceil(263,1) = 264`
images (calcul). L'exposition est posée quand aucun fait de la vue n'a bougé depuis ce nombre d'images. La
part lente ne bloque pas le gel : sa dérive est sous `ε` par image (inférence, vérifiée par l'essai
`frozen_view_keeps_its_exposure`). Sans le module, le fait vaut zéro (`032` §3.19).

Quand la vue est figée, **toutes** les passes de `Finish` sont éteintes par l'interrupteur de vue de `014` :
histogramme, exposition, bloom, application. Unreal calcule l'histogramme et copie l'exposition vers le
processeur à chaque image (`001` §4.10).

**Le banc de saut de lumière (`B-oci-4`).** Une caméra entre dans un tunnel, puis en sort, sur une scène de
mesure. Mesures : images jusqu'à 0,25 VE de la cible ; dépassement ; pompage (variance de la VE à vue
immobile) ; pixels bornés par `image.exposure.clip` ; avec et sans estimation a priori. Comparaison avec
Unreal sur la même scène (`cmp-*`).

### 3.62 L'exposition locale (option éteinte)

L'exposition locale compresse les écarts entre ombres et hautes lumières d'une même image. DEC-163 ne la
nomme pas. Elle reste **éteinte** (`image.local_exposure.enabled = false`), son algorithme se choisit au
banc `B-oci-10` entre une grille bilatérale (Chen, Paris et Durand, « Real-time Edge-Aware Image Processing
with the Bilateral Grid », SIGGRAPH 2007) et une fusion d'expositions (Mertens, Kautz et Van Reeth,
« Exposure Fusion », Pacific Graphics 2007). L'étude n'a lu aucun état de l'art récent sur ce sujet
(étude `006` §5) : rien n'est retenu sans mesure.

### 3.63 L'étalonnage : une table stable, une courbe à part (EX-16, Q-12, T-RND-47, DEC-163)

**La séparation.** Unreal met la courbe de tonalité **et** la transformation vers l'écran **dans** sa table
de couleurs (`001` §4.9) : un changement de sortie force un recalcul. Nous séparons :

| Pièce | Où | Refaite quand |
|-------|----|---------------|
| **table d'étalonnage créatif** : balance des blancs, saturation, contraste, gain, décalage, gamma par zone, courbes, mélange de fichiers de table (`.cube`) de l'auteur | `final_image`, une texture 3D de `image.grading.lut_size` (33 par défaut) côtés, RGBA16F, entrée encodée en logarithme autour du gris moyen | un réglage d'étalonnage change (`OCI-INV-10`) ; passe de calcul `async_candidate` |
| **courbe de sortie** : compression des hautes lumières jusqu'à la crête, passage de gamut, fonction de transfert | passe finale de `present` | jamais refaite : la crête est un paramètre de l'image |

**La base neutre (T-RND-47).** La table par défaut est l'identité dans l'espace de travail (fait
`render.working_color_space` de `014`) : une couleur d'asset reste celle de l'asset jusqu'à la courbe.
C'est notre « base neutre » ; la courbe `neutral` de Khronos que `present` porte déjà en est le premier
compagnon (`014` §3.20).

**Les deux courbes prêtes (DEC-163).**

| Courbe | Propriétaire | Ce qu'elle fait |
|--------|--------------|-----------------|
| `neutral` | `present` (existe) | Khronos PBR Neutral, prolongée jusqu'à la crête par `present` (`014` §3.20) |
| `peak_adaptive` | ce design : une valeur de plus du réglage `present.final.tone_curve` de `present` (`014` §3.20, validé), ajoutée par le lot L18 ; aucun réglage de courbe propre à ce design | courbe à volume de couleur dont la crête est un paramètre (§3.64) |
| `none` | `present` | diagnostic |

**Le défaut (DEC-348).** `present.final.tone_curve` reste `neutral` jusqu'au banc `B-oci-10` ; il passe à
`peak_adaptive` si le banc la montre au moins aussi juste, et le mainteneur le confirme.

**Le film.** Une transformation de sortie de type ACES 2.0 n'est pas une troisième courbe codée : elle
entre par la lecture d'une configuration OpenColorIO cuite dans la table (T-FILM-10), plus tard, hors de
ce design.

### 3.64 La courbe `peak_adaptive` et la crête lue sur l'écran (EX-16, DEC-294 (6), IMG-F14)

**La crête.** `present` lit la crête et la donne à la passe finale à **chaque** image :

| Plateforme | Ce que le système donne | Ce que la courbe reçoit |
|------------|-------------------------|-------------------------|
| macOS, iOS (EDR) | la valeur 1,0 = blanc SDR du système ; la marge courante (`maximumExtendedDynamicRangeColorComponentValue`) change d'un instant à l'autre et peut valoir 1,0 même sur un écran EDR ; au-dessus, le système tronque ([S31]) | `peak_ratio = marge courante` ; le blanc du papier est celui du système ; `present.hdr.paper_white_nits` n'y est qu'un gain relatif |
| Windows (scRGB, HDR10) | luminance maximale de la sortie et niveau de blanc SDR (étude `006` §3.2, détails **non vérifiés**) | `peak_ratio = crête en nits / blanc du papier en nits` |
| Vulkan, Linux, Android | **non vérifié** (étude `006` §3.2) | `peak_ratio` lu si la chaîne le donne, sinon profil SDR, dit |
| SDR | — | `peak_ratio = 1` |

`HdrCaps` de `present` porte déjà `current_headroom`, `potential_headroom` et `peak_nits`
(`024-presentation-api-publique.md`) ; la demande `R-OCI-9` porte la valeur dans les constantes de la passe
finale à chaque image.

**La courbe.** Elle travaille sur le **volume de couleur**, non canal par canal :

1. passer dans un espace perceptif uniforme (Oklab : Ottosson, « A perceptual color space for image
   processing », 2020, https://bottosson.github.io/posts/oklab/, [W10]) ;
2. compresser la clarté par une courbe rationnelle dont l'épaule atteint `peak_ratio` (le blanc SDR reste
   à 1) ;
3. réduire la saturation à teinte constante quand la clarté est compressée ;
4. mêler une petite part de la même courbe appliquée canal par canal (`image.output.channel_mix`), pour le
   virage vers le blanc des sources très vives.

**source** de l'idée : *GT7* mêle une version par canal et une version dans un espace uniforme qui garde
la teinte, contre la « torsion de teinte » (des feux rouges qui virent à l'orange), et la même courbe sert
le SDR et le HDR en se réglant sur la crête ([S32], presse ; diapositives non lues ; code d'exemple sous MIT
selon la presse, **non vérifié** : ce design n'en prend rien). La courbe est écrite par nous. Ses constantes
se fixent sur la mire de calibration de T-LAT-12 et au banc `B-oci-10`.

**Ce qu'elle gagne sur Unreal.** Une crête **vraie** à chaque image, contre deux crêtes figées à 1 000 et
2 000 nits (`CL-14`) ; aucun recalcul de table quand la luminosité de l'écran change (`OCI-INV-10`).

**Brevets.** Les familles de Dolby sur la gestion des écrans apparaissent, non lues (étude `007` §2) ; elles
couvrent en général le transport de métadonnées et des courbes précises, pas l'idée d'une courbe
paramétrée (inférence de l'étude). Le lot L16 les fait lire avant d'écrire la courbe (DEC-332, partie 019
§13.3).

### 3.65 Le bruit de lissage (T-RND-47)

Une texture de bruit bleu de 64 × 64 (CC0, Christoph Peters, [S35]) donne un bruit triangulaire de ±1 pas
de quantification, posé par la passe finale **après** la courbe, juste avant la quantification de la
sortie (8 ou 10 bits), jamais dans un historique (`032` partie `008`, §3.3, T-RND-48). À vue figée, le motif ne bouge
pas : aucun scintillement d'un pas. Demande `R-OCI-10` à `present` (la passe finale est la sienne). Unreal
ajoute toujours un grain triangulaire de quantification (`001` §4.9).

### 3.66 Le flou de mouvement (module `camera_effects`, EX-17, DEC-326 Q-11, CL-15)

**Place.** Section `Finish`, **après** l'agrandissement, à la définition de sortie (DEC-326 Q-11). Entrées :
la couleur de vue, la profondeur, la vitesse dilatée de `032` (§3.22 de `032`).

**L'obturateur physique.** La longueur du flou d'un pixel vaut sa vitesse par seconde multipliée par le
temps de pose : `camera_effects.shutter_s` si l'auteur le donne (cinéma : 1/48 s), sinon
`camera_effects.shutter_angle_deg / 360 × durée réelle de l'image`. Unreal ramène la vitesse à une cadence cible
de 30 Hz : à 120 images par seconde, le flou est multiplié par 4 (`CL-15`). Ici, la longueur suit le temps
de pose réel. Plafond : `camera_effects.motion_blur.max_screen_share` (5 % de la largeur).

**La méthode.** Vitesse maximale par tuile et par voisinage, puis lecture le long de la vitesse :
`camera_effects.motion_blur.samples` (8 à 16 selon le niveau). La comparaison des méthodes et leurs sources sont
dans l'étude de `032` (`004-…` §4) ; ce design n'en refait pas l'état de l'art. Les brevets du flou par
tuiles ne sont pas cherchés par les études : le lot L17 les fait lire avant d'écrire (DEC-332).

**En accumulation (T-FILM-5).** Dans le mode de référence de `014` (§3.19), le flou ne filtre pas l'écran :
chaque sous-image prend un instant de l'obturateur (demande `R-OCI-16` à `014`). Le flou est alors exact.

**Coût nul éteint.** Module non pris par défaut ; pris et éteint : aucune passe (`camera_effects_off_costs_nothing`).

### 3.67 La profondeur de champ (module `camera_effects`, DEC-331)

**Place.** Après l'agrandissement par défaut (DEC-331, révisant DEC-324 Q-4 ; **source** de DEC-331 : AMD,
FSR 4.1.2, tableau « Post processing B »). L'ordre « avant » se pose seulement pour le banc B7, sur l'ancre
`before_upscale` de `032` (§3.7 de `032`) : `camera_effects.dof.bench_order = before` n'existe que dans un build de
développement.

**La caméra physique.** Composant `CameraLens` : focale (mm), ouverture (nombre f), distance de mise au
point, capteur (36 × 24 mm par défaut, le « plein format » ; Unreal prend 24,576 mm, `001` §4.9), nombre de
lames. Le cercle de confusion se calcule par pixel. La collecte se fait à demi-définition, en anneaux, avant
et arrière-plan séparés ; la dispersion des points brillants est une option de niveau haut. L'état de l'art
est celui de l'étude de `032` (`004-…` §4) ; ce design n'y ajoute rien.

**En accumulation (T-FILM-5).** Chaque sous-image prend un point de la pupille : la profondeur de champ est
exacte (demande `R-OCI-16`).

### 3.68 Le grain, les éclats d'objectif, la vignette, les franges (module `camera_effects`, T-RND-48)

Tous sont éteints par défaut (DEC-163). La vignette et les franges chromatiques sont deux effets d'objectif de plus, dans la même passe que le grain, à force nulle par défaut. Le grain est procédural, après l'agrandissement, réglé par zone
de luminance, jamais dans l'historique. Les éclats d'objectif se tirent de la pyramide du bloom (reflets de
l'image des points brillants autour du centre optique), à coût borné par le nombre de niveaux lus. Les deux
se mesurent au banc `B-oci-10` avant d'être offerts à un niveau.

### 3.69 Le bloom (T-RND-47, DEC-163)

**La pyramide.** La première réduction (demi-définition de sortie) est partagée avec l'histogramme. Chaque
réduction suivante prend un filtre de 13 lectures ; la première seule pondère par `1 / (1 + luma)` contre les
points isolés trop brillants. La remontée prend un filtre en tente de 3 × 3. `image.bloom.levels` niveaux
(5 à 7). **source** : Jimenez, « Next Generation Post Processing in *Call of Duty: Advanced Warfare* »,
SIGGRAPH 2014 ([S33]), retenu par l'étude de `032` (§4.8).

**L'énergie.** Pas de seuil par défaut. Les poids des niveaux (`image.bloom.level_weights`) sont
**normalisés** à une somme de 1 ; l'image finale est `mélange(couleur, bloom, image.bloom.intensity)` : la
lumière totale est conservée. Unreal ajoute six gaussiennes dont les teintes totalisent 0,7881 avec une
intensité de 0,675 (`001` §4.9) : l'énergie n'est conservée que sans seuil (étude `006` §6).

**Ce qu'elle coûte de moins.** Unreal part d'une copie à 25 à 100 % de l'écran et floute six étages ; nous
partons de la moitié et ne lisons que des niveaux réduits. Gain en bande passante à mesurer (`B-oci-10`).

### 3.69 bis Le déroulé de la section `Finish`

| Ordre | Passe | Module | Lancement | Lit | Écrit |
|-------|-------|--------|-----------|-----|-------|
| 1 | `dof_prepare`, `dof_gather`, `dof_combine` | `camera_effects` (pris et actif) | calcul, demi-définition puis pleine | couleur de vue, profondeur, `CameraLens` | couleur de vue |
| 2 | `motion_blur_tiles`, `motion_blur_gather` | `camera_effects` | calcul, tuiles puis plein écran | couleur, profondeur, vitesse dilatée de `032` | couleur de vue |
| 3 | `finish_reduce0` | `final_image` | calcul, demi-définition ; histogramme en mémoire partagée puis atomiques | couleur de vue | premier niveau du bloom (pondéré contre les points isolés), histogramme |
| 4 | `bloom_down` | `final_image` | calcul, un lancement par niveau, 13 lectures | niveau précédent | niveaux réduits |
| 5 | `bloom_up` | `final_image` | calcul, un lancement par niveau, tente 3 × 3 | niveaux réduits | niveaux remontés, poids normalisés |
| 6 | `exposure_update` | `final_image` | calcul, un groupe | histogramme, travail d'exposition, courbe de clé, temps de l'image | état d'exposition (§3.58) |
| 7 | `finish_apply` | `final_image` | calcul plein écran | couleur, bloom, état d'exposition, grain, vignette et franges (si `camera_effects`) | couleur de vue exposée |

Une **ancre** `screen_effects` suit la passe 7 : les effets d'écran de `026` (T-EFX-22 : vignette de
dégâts, gouttes sur l'objectif, givre, flash) y déclarent leurs passes ; vide, elle ne coûte rien.
L'ancre publique `image_effects_scene` la suit : les effets de l'utilisateur avant la tonalité (§3.73).
La passe 7 applique aussi la projection Panini quand elle est allumée (§3.74), sans passe de plus. Avant
la passe 1, sur le processeur, les zones de réglages d'image donnent les valeurs de la vue (§3.72).

Puis `Helpers` et `Export` (`014`), puis la passe finale de `present` : table d'étalonnage, courbe de
sortie à crête, passage de gamut, [ancre `image_effects_display`, §3.73, seulement si elle n'est pas
vide], fonction de transfert, bruit de lissage, interface au blanc du papier.

**Fusion sur une carte à tuiles.** Les passes 6 et 7 ne lisent qu'un tampon de 16 octets et la couleur :
le graphe peut fondre 7 avec les dessins d'aide de la même tuile (T-GPU-8). Décidé par la politique mesurée
de `012`, jamais supposé.

### 3.69 ter Cas limites de la sortie

| Cas | Ce qui se passe |
|-----|-----------------|
| la fenêtre passe sur un écran sans EDR | `present` change de profil hors de l'image ; `peak_ratio` passe à 1 ; la table d'étalonnage ne change pas |
| la marge EDR tombe à 1,0 (économie d'énergie, luminosité au maximum) | `peak_ratio = 1` à l'image suivante : la courbe compresse comme en SDR, sans saut visible (la courbe est continue en `peak_ratio`) |
| la luminosité de l'écran change pendant le jeu | la crête change à l'image ; aucun recalcul ; essai `peak_change_keeps_the_grading_table` |
| capture d'une étape (`image.capture`) | relecture en différé, écrite hors de l'image dans un format brut à nous (en-tête et RGBA16F) ; OpenEXR après la lecture de sa licence (`P2-…/010-carte-graphique/036-…`) |
| deux sorties, deux crêtes | une courbe par sortie, une table pour toutes |
| exposition manuelle | aucun histogramme ; l'état d'exposition est posé par le processeur une fois, puis plus rien ne tourne |
| mode de référence de `014` (accumulation) | exposition manuelle imposée pendant l'accumulation, pour que la référence ne dépende pas de l'historique |

### 3.69 quater Les vues de diagnostic de la fin d'image

| Mode de `image.debug.view` | Ce qu'il montre |
|----------------------------|-----------------|
| `histogram` | l'histogramme de la dernière image et les centiles retenus, en surimpression |
| `ev_map` | la VE de chaque pixel en fausses couleurs |
| `bloom_only` | la lumière du bloom seule |
| `clipped` | les pixels bornés par `image.exposure.clip` |
| `false_colour_ev` | des plages de VE autour du gris moyen, pour régler une scène |

### 3.70 La mesure de C-11 (question O-18 du brief)

Le brief de l'image complète confie à ce design la mesure d'écart et la mesure de stabilité de C-11. Choix :

| Mesure | Comment | Juge | Seuil |
|--------|---------|------|-------|
| écart à la référence | les deux moteurs rendent la scène `cmp-*` ; on compare l'image **linéaire, avant la courbe de sortie**, exposée par la même exposition manuelle, à l'image de référence (rendu hors temps réel de l'app de référence, DEC-075), par FLIP en grande plage (HDR-FLIP) ; moyenne sur l'image | FLIP en Rust de `mires` (T-RND-28) ; **source** de la méthode : Andersson et coll., « Visualizing Errors in Rendered High Dynamic Range Images », Eurographics 2021 (version HDR de FLIP, HPG 2020) | notre écart < écart de l'app de référence (C-11) |
| stabilité | caméra immobile, 120 images après convergence ; FLIP moyen entre images successives et part des pixels qui scintillent | module `measure` de `mires` | notre valeur ≤ celle de l'app de référence |

Comparer avant la courbe de sortie retire de l'écart ce qui n'est qu'un goût d'étalonnage. Les captures côte
à côte, après courbe, sont publiées à côté (brief).

### 3.71 Ce que la fin d'image fait mieux, en résumé

| Unreal fait (`001` §4.9, §4.10) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| pré-exposition relue par le processeur, jusqu'à quatre copies en attente | état sur la carte, lu par l'éclairage de l'image suivante | aucune synchronisation avec le processeur ; une image de retard sur la marge au plus | `B-oci-4` |
| histogramme et exposition à chaque image, même immobile | coupés quand l'exposition est posée et la vue figée | zéro passe à l'arrêt | `B-oci-1` |
| courbe et transformation de sortie dans la table de couleurs ; deux crêtes figées | table créative stable, courbe de sortie à crête lue à chaque image | image juste sur tout écran ; aucun recalcul au changement de luminosité | `B-oci-10`, mire de T-LAT-12 |
| bloom de six gaussiennes, additif, copie de 25 à 100 % de l'écran | pyramide à poids normalisés depuis la demi-définition, mélange qui conserve l'énergie | moins de bande passante ; aucune lumière ajoutée | `B-oci-10` |
| flou de mouvement ramené à 30 Hz | obturateur physique sur la durée réelle | même flou à 60 et à 240 Hz pour le même obturateur | `motion_blur_follows_shutter_time` |
| profondeur de champ avec un capteur APS-C par défaut | capteur plein format par défaut, après l'agrandisseur (DEC-331) | réglages de cinéma sans conversion | B7 de `032` |

### 3.72 La zone de réglages d'image (`ImageZone`, module `final_image`)

**Ce que c'est.** Une zone du monde change l'image quand la caméra y entre : une grotte plus sombre et
bleutée, un désert plus chaud, un bâtiment sans brouillard. La zone mélange ses valeurs à celles de la
scène, par priorité et par distance au bord, sans saut. C'est la fonction des « volumes de
post-traitement » d'Unreal (priorité, rayon de fondu, poids, volume sans borne : documentation d'Epic,
https://dev.epicgames.com/documentation/en-us/unreal-engine/post-process-effects-in-unreal-engine, lue
le 2026-12-19), écrite à nous.

**Le composant** (posé par `component.set`, animable par les pistes de `367`) : une forme (`everywhere`,
boîte, sphère, capsule), une priorité (entier), un poids (0 à 1), une largeur de fondu en mètres
(`fade_m`), et des **valeurs facultatives** : chaque champ absent ne touche rien.

| Famille | Champs qu'une zone peut poser |
|---------|-------------------------------|
| exposition | mode, VE manuelle, compensation, courbe de clé, centiles, temps d'adaptation |
| étalonnage | tous les champs de `ImageGrading` (§4.6), tables `.cube` et leurs poids |
| bloom | intensité, poids des niveaux |
| brouillard | multiplicateurs de densité et teinte du brouillard de hauteur et du volume de froxels (lus comme constantes de vue ; jamais les tables du ciel) |
| effets de caméra | vignette, grain, franges (si `camera_effects`) |
| effets d'utilisateur | poids de chaque effet de la pile (§3.73) |

**La règle du mélange.** Pour chaque vue, au point de la caméra (coordonnées `f64` du monde, D12) :

1. Les valeurs de départ sont celles de la scène (`ImageGrading` et réglages `image.*`).
2. Les zones qui touchent le point sont prises par **priorité croissante**. À égalité, l'ordre de
   l'identifiant stable de l'entité : le résultat ne dépend jamais de l'ordre de chargement.
3. Chaque zone pèse `a = poids × fondu`. Le fondu vaut 1 dans la forme, 0 à `fade_m` au-dehors, en
   courbe d'Hermite sur la distance signée au bord.
4. Chaque champ posé devient `mélange(courant, valeur de la zone, a)`. Les valeurs d'exposition se
   mélangent en VE (en logarithme), les couleurs en linéaire, les températures en mired : un fondu de
   10 m ne fait jamais de saut de lumière.
5. Un composant `ImageGrading` posé **sur la caméra** passe en dernier : il gagne sur toutes les zones.

**Ce que la règle fait mieux que les volumes d'Unreal.**

| Point | Nous faisons | Gain |
|-------|--------------|------|
| quand l'évaluer | seulement quand la caméra entre dans une bande de fondu, en sort, ou qu'une zone change (version) ; sinon le résultat d'avant sert | zéro travail à vue fixe ou dans une zone (D16) |
| trouver les zones | index de grille du monde, les zones proches de la caméra seulement | coût en zones proches, pas en zones de la scène |
| le résultat | un bloc de valeurs à version ; la table d'étalonnage n'est refaite que si le bloc d'étalonnage change de plus de `image.zone.grading_step`, en fond (§3.63) | aucune table refaite pendant un fondu d'exposition seule |
| plusieurs vues | une évaluation par vue, à sa caméra (écran partagé) | chaque joueur voit sa zone |
| l'origine d'une valeur | `image.zone.explain` dit, champ par champ, les zones qui ont joué et leur poids (règle REG-5 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) | un réglage qui « ne marche pas » s'explique sans fouiller la scène |
| le jeu livré | zones sans forme visible, aucun dessin ; l'éditeur dessine leur forme et leur bande de fondu par `render.helpers.draw` | aucun coût de carte |

**Coût.** Une évaluation coûte, sur le processeur, une recherche dans la grille et un mélange de
quelques centaines d'octets par zone touchée. Aucune passe de carte de plus : les valeurs entrent dans
les constantes de vue déjà envoyées. **Défauts traités** : D16, D4 (aucune allocation : zones
touchées dans un tableau borné par `image.zone.max_active`), D12.

**Essais.** `zone_blend_is_order_independent`, `zone_fade_has_no_jump` (traversée de 10 m à 1 000
images par seconde : aucun saut au-dessus de la part qui scintille de référence),
`zone_still_camera_evaluates_nothing`, `camera_grading_wins_over_zones`, `zone_explain_lists_every_contributor`.
**Banc** : `B-oci-16` (§12.2 de la partie 018).

### 3.73 Les effets d'image écrits par l'utilisateur : deux ancres publiques

**Ce que c'est.** Un auteur écrit son propre effet d'écran (contour de bande dessinée, vision
nocturne, onde de chaleur, filtre d'analyse) sans toucher au moteur. L'effet est un **programme de
calcul Slang**, ou un graphe d'effet de l'éditeur de P8 compilé en Slang ; il devient une recette de
`013`, préparée au chargement. **Jamais de compilation en jeu** (D6, C-3).

**Les deux ancres**, déclarées au graphe de rendu par `anchor_after` (`012`, ancres d'ordre) :

| Ancre | Place | Ce que l'effet lit et écrit |
|-------|-------|-----------------------------|
| `image_effects_scene` (avant la tonalité) | après la passe 7 `finish_apply` **et** après l'ancre `screen_effects` (§3.69 bis) | la couleur de vue exposée, linéaire, en grande plage ; à lire au besoin : profondeur, vitesse dilatée de `032`, image intermédiaire de `015` (par `SurfaceNeed`), état d'exposition |
| `image_effects_display` (après la tonalité) | dans la passe finale de `present`, entre la courbe de sortie et la fonction de transfert (demande `R-OCI-20`) | la couleur rapportée à l'écran, linéaire, de 0 à la crête ; rien d'autre |

L'ancre `screen_effects` **reste aux effets d'écran des particules** (`026`, T-EFX-22) ; les deux ancres
d'utilisateur ne la remplacent pas.

**La pile d'effets** (`ImageEffectStack`, composant de la scène ou de la caméra) : une liste ordonnée
d'effets, chacun avec son ancre, son ordre, son poids (mélangeable par une zone, §3.72) et ses
paramètres. Chaque effet déclare ses lectures, ses écritures et sa définition (sortie ou demie) ; le
graphe pose les barrières, recycle les transitoires, et peut fondre un effet avec sa voisine selon la
politique mesurée de `012`.

**Les règles.**

- Une ancre vide ne coûte rien : aucune passe, aucune ressource. La passe finale de `present` reste
  une seule passe tant que `image_effects_display` est vide.
- Un effet dont la variante n'est pas prête à l'image est **sauté et dit** (`image.effect_skipped`) ;
  l'image n'attend jamais.
- Un effet ne lit que ce qu'il déclare ; le graphe refuse une lecture non déclarée à la préparation
  (`image.effect_undeclared_access`).
- Un effet qui dépasse `image.effects.budget_ms` deux secondes de suite est dit dans `image.status`,
  avec son temps de carte ; il n'est jamais coupé en silence.

**Ce que nous faisons mieux qu'Unreal.** Unreal place ses matières de post-traitement à des
emplacements de mélange (documentation d'Epic,
https://dev.epicgames.com/documentation/en-us/unreal-engine/post-process-materials-in-unreal-engine,
lue le 2026-12-19) ; ce sont des passes de pixels plein écran. Ici : un effet est un calcul (lectures
groupées, mémoire partagée), à demi-définition au choix, déclaré au graphe (barrières et mémoire
automatiques, D8), fondu avec sa voisine quand la mesure le montre, et pondéré par les zones.

**Essais.** `empty_effect_anchor_costs_nothing`, `effect_not_ready_is_skipped_and_said`,
`effect_undeclared_read_is_refused`, `screen_effects_anchor_is_unchanged`,
`display_anchor_keeps_one_final_pass_when_empty`.

### 3.74 La projection Panini pour les grands angles (module `camera_effects`)

**Ce que c'est.** À plus de 90° de champ, la perspective droite étire les bords. La projection Panini
garde droites les verticales et les lignes qui passent par le centre, et rend 150° naturels. **Source** :
Sharpless, Postle, German, « Pannini: A New Projection for Rendering Wide Angle Perspective Images »,
Computational Aesthetics 2010, https://diglib.eg.org/handle/10.2312/COMPAESTH.COMPAESTH10.009-016.

**La méthode.** Pas de passe de plus : `finish_apply` lit la couleur au point déformé (forme fermée de
l'article, paramètre `d` : 0 = perspective droite, 1 = Panini). L'échelle `camera_effects.panini.fit`
remplit l'écran sans bord noir. Le flou, le bloom et l'agrandisseur travaillent avant, en perspective
droite : la déformation ne touche pas l'historique de `032`.

**Ce qui suit la déformation.** Les aides de l'éditeur et la sélection au clic : `014` applique la même
fonction Slang `panini_warp` à ses aides, et son inverse (forme fermée) au point cliqué (demande
`R-OCI-21`). Une aide reste ainsi collée à son objet.

**Brevets.** La forme de l'article de 2010 est publique depuis 2010. Une variante à compression
verticale est visée par US 12,657,818 (« Distortion correction for environment visualizations with wide
angle views », USPTO, vue le 2026-12-19, non lue en entier) : elle n'est pas écrite ; liste du conseil.

**Réglages** : `camera_effects.panini.d`, `camera_effects.panini.fit` (§9, partie 017). Unreal offre aussi
une projection Panini dans ses réglages d'image ; ici, elle ne coûte aucune passe et les aides la suivent.
**Essai** : `panini_zero_is_identity` (au bit près), `panini_helpers_stay_on_their_object`,
`panini_pick_inverts_the_warp`.
