# Éclairage et matières — 3.22 à 3.32 Les lumières, l'arbre, l'éclairage direct, les décalcomanies, les profils et les motifs de lumière
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

### 3.22 La lumière dans le monde (EX-8 de l'étude Trillion3D, EX-16)

**Le composant** `LightSource` (module `lighting`, réfléchi par `t3dd_reflect`, chemin
`lighting.light_source`, documentaire au sens de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`). Une lumière est une entité qui porte ce
composant et un placement. Rien d'autre n'éclaire : ni ambiance fixe, ni ciel constant (leçon D-18 de
Trillion3D) ; le terme indirect vient de `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (§3.29).

| Champ | Type | Défaut | Rôle |
|-------|------|--------|------|
| `shape` | `LightShape` | `Point { radius_m: 0.0 }` | `Directional`, `Point { radius_m }`, `Spot { radius_m, inner_deg, outer_deg }`, `Rect { width_m, height_m, barn_door_m, barn_door_deg, two_sided }`, `Disk { radius_m, two_sided }`, `Tube { length_m, radius_m }` |
| `intensity` | `f32` | 800 (lumens d'une lampe domestique courante, à revoir sur les captures) | valeur dans l'unité ci-dessous |
| `unit` | `LightUnit` | `Lumen` | `Candela` (ponctuelle, projecteur), `Lumen` (toutes sauf la directionnelle), `Lux` (directionnelle seulement), `Nit` (formes à surface) |
| `color` | `LightColor` | `Temperature { kelvin: 6500.0 }` | `Linear([f32; 3])` ou `Temperature { kelvin }` (1 000 à 40 000 K) |
| `range` | `LightRange` | `Auto` | `Auto` (calculée, ci-dessous) ou `Meters(f32)` |
| `channels` | `u8` | `0b0000_0001` | masque ; une matière n'est éclairée que si son masque le partage (§3.16, mot 2) |
| `diffuse_scale`, `specular_scale` | `f32` | 1, 1 | réglage artistique, non physique, dit comme tel dans l'inspecteur |
| `profile` | `Option<AssetRef>` | aucun | profil de lumière photométrique (§3.31) |
| `cookie` | `Option<AssetRef>` | aucun | texture projetée (§3.32) |
| `pattern` | `Option<MaterialRef>` | aucun | motif de lumière calculé (§3.32) |
| `volumetric_scale` | `f32` | 1 | lu par le brouillard de `024` |
| `enabled` | `bool` | vrai | éteinte : retirée de la table à l'image suivante, son indice gardé |

**L'ombre d'une lumière n'est pas ici.** La demande d'ombre est le composant `LightShadow` de `024`
(son §4.1), posé sur la même entité ; ce design ne le lit pas. Le drapeau « ombre demandée » de la
table (§3.23) suit seulement la présence de `LightShadow`, pour que `shadow_visibility` saute vite une
lumière sans ombre.

**Le soleil, la lune et les autres astres appartiennent à `024`** (DEC-349 : direction, diamètre,
éclairement, nombre de soleils ; son §3.27, §3.28 ; composant `CelestialLight`, posé sur une entité
directionnelle de ce design). Ce design ne connaît qu'une forme `Directional`, sans paramètre, et
**lit** les valeurs de `024` ; il n'en pose aucune.

| Valeur | Qui la pose | Comment ce design la lit |
|--------|-------------|--------------------------|
| la direction | `024`, par l'horloge céleste, dans le placement de l'entité | par les voies de placement, comme une lampe qui bouge (§3.23) |
| l'éclairement **hors atmosphère** (`illuminance_lux`), sa couleur (`colour`) et le diamètre angulaire | `024`, champs de `CelestialLight` | `LightIntake` lit le composant quand il change (une ligne du canal, sorte `Changed`) et l'écrit dans l'enregistrement (mots 8 à 11) ; aucune autre voie |
| la transmittance de l'air, l'ombre des nuages et du relief | `024`, **par pixel**, dans `shadow_visibility` (son §3.27, `atmosphere_light_transmittance`) | rien : ce design **n'applique jamais** de transmittance ; il multiplie l'éclairement hors atmosphère par le résultat de `shadow_visibility`, comme pour toute lumière |

Une directionnelle sans `CelestialLight` (scène sans `024`, ou lumière d'auteur) garde l'intensité de
son `LightSource` et un disque ponctuel, dit par `lighting.status`. Les directionnelles occupent une
plage contiguë au début de la table, lue en entier par chaque pixel : aucune liste d'indices.

**Les unités, toutes physiques.** La table de la carte porte l'intensité lumineuse en candela pour une
lumière ponctuelle ou un projecteur, la luminance en nits pour une forme à surface, l'éclairement en lux
pour une directionnelle. Les conversions se font **au point de service**, une fois par changement :

| Forme | De lumens vers l'unité de la table | Source |
|-------|-----------------------------------|--------|
| ponctuelle, sphère | I = Φ / 4π (cd) ; sphère de rayon r : L = Φ / (4π² r²) (nit) | définition du lumen et de la candela (SI) |
| projecteur | I = Φ / (2π (1 − cos θₑ)), θₑ le demi-angle extérieur (cd) | angle solide du cône |
| rectangle, disque (une face, émetteur lambertien) | L = Φ / (π A) (nit) | luminance d'un émetteur lambertien |
| tube (cylindre, deux calottes) | L = Φ / (π · (2π r ℓ + 4π r²)) (nit) | idem, surface du tube |
| directionnelle | E en lux hors atmosphère, lu dans `CelestialLight` ou donné par l'auteur ; luminance du disque L = E / Ω, Ω l'angle solide du diamètre de `024` | définition de l'éclairement |

La température de couleur se convertit en `LinearSrgb` par le lieu de Planck et les fonctions colorimétriques
CIE 1931 à 2°, normalisée à une luminance de 1 (table de 391 valeurs de 1 000 à 40 000 K par pas de
100 K, faite par l'exemple `fit_tables`). Aucune unité « sans unité » : Unreal en a une par défaut
(5000, spec §18.2), qui ne se transpose pas d'un outil à l'autre. Essai `light_units_round_trip`
(chaque conversion aller et retour, erreur sous 10⁻⁵ en relatif).

**La portée calculée.** `Auto` donne R = √(I_max / E_seuil), E_seuil = `lighting.light.cutoff_lux`
(défaut 0,01 lux, à mesurer sur les captures et B4), I_max l'intensité dans la direction la plus forte
(profil compris). La portée est bornée par `lighting.light.max_range_m` (défaut 10 km) : une lumière plus
lointaine est dite (`lighting.light_units_clamped`). Unreal fixe une portée de 1 000 unités par défaut
(spec §18.2), sans lien avec l'intensité : une lampe forte s'y coupe net, une faible coûte loin.

### 3.23 La table des lumières (DEC-325 Q-5, EX-5, EX-12, SHG-F3)

**Une table par appareil, persistante**, mise à jour par différences, comme la scène de `014` §3.5.

- **Indices.** Une lumière vivante a un indice, `LightId` (`u32`, stable de l'ajout au retrait), le nom
  que `024` emploie déjà pour indexer sa table des ombres (son §4, DEC-325 Q-5). Un retrait passe par
  une quarantaine jusqu'au compteur des images en vol (`gpu.md` §3.12).
- **Les directionnelles** sont des lignes comme les autres, rangées dans une plage contiguë au début de
  la table (leur nombre vient de `024` et des auteurs ; rien n'en fixe la capacité ici).
- **L'enregistrement** (`LightRecord`, 64 octets, généré d'une source Slang) :

| Mots | Contenu |
|------|---------|
| 0–2 | position, partie haute (3 × `f32`) |
| 3–5 | position, partie basse (3 × `f32`) ; positions en deux flottants (D12, `014` §3.6) |
| 6 | forme (4 bits) ; drapeaux (12 : deux faces, profil, texture, motif, éclaire le translucide, éclaire le brouillard, mobile, ombre demandée, écrit par la carte, réservés) ; canaux (8) ; réservé (8) |
| 7 | direction (octaédrique 2 × 16 bits) |
| 8–10 | intensité (cd), luminance (nit) ou éclairement (lux), par canal de couleur, déjà multipliée par la couleur (3 × `f32`) |
| 11 | portée en mètres (`f32`) ; directionnelle : rayon angulaire en radians, tiré du diamètre de `CelestialLight` |
| 12 | cosinus extérieur, cosinus intérieur (2 × f16 ; projecteur) |
| 13 | rayon de la source (f16) ; échelles diffuse et spéculaire (2 × 8 bits, unorm sur [0 ; 4]) |
| 14 | indice de la fiche de forme (`u32`, `u32::MAX` : aucune) |
| 15 | indice du profil (16 bits) ; indice de la texture ou du motif (16 bits) |

- **La fiche de forme** (`LightShapeRecord`, 32 octets) : demi-largeur et demi-hauteur ou rayon du
  disque, demi-longueur et rayon du tube (2 × `f32`) ; tangente (octaédrique) ; longueur et angle des
  volets (2 × f16) ; indice de texture (`u32`) ; réservé.
- **La prise des changements** (`LightIntake`) est un **consommateur des emplacements** (le mécanisme
  F-R3 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, déjà demandé par `014`) : il prend par échange le canal `LightDelta` du module
  (64 octets : entité, sorte `Add`, `Changed`, `Remove`, `Header` ; les changements de `CelestialLight` y entrent en `Changed` ; le composant entier ;
  règle « une valeur par ligne » de `014` R2.1) et les voies de placement des pas non appliqués. Il
  traduit l'entité par **sa** table entité → `LightId` (4 octets par entité de la capacité du monde),
  écrit les enregistrements changés dans la copie processeur (`RangeBuffer`), lève leurs bits sales,
  monte `light_version`. Une entité qui n'est pas une lumière est ignorée, par la même règle que `014` R2.4.
- **Les lumières d'un autre module.** Une lumière sans entité (l'éclair de `024`, R-OCI-8 ; une lumière
  d'effet) entre par `LightTable::add_transient` : un enregistrement, une durée en images et une courbe
  d'intensité (début, sommet, fin, 4 × f16) lue par la passe d'envoi. Elle a un `LightId` comme les autres.
- **Les enregistrements écrits par la carte (R-PTC-3 (a) de `026`, accordée).** Un module dont les
  lumières naissent sur la carte (les particules) réserve une plage de places par
  `LightTable::reserve_gpu_written(n)`. Ces places portent le drapeau « écrit par la carte » (mot 6) :
  `light_upload` ne les copie jamais ; la passe du module (`effects_lights_select`) écrit leurs
  enregistrements dans la section `Scene`, et `light_tree_build` les lit **après** elle (usage déclaré au
  graphe). Le module monte `light_version` à chaque image où il en écrit une : l'arbre se refait. Une
  place sans lumière ce jour a une intensité nulle. La plage est rendue par `release_gpu_written` quand
  le dernier effet lumineux meurt.
- **Les lumières d'effets et le mode exact (DEC-354).** Les lumières d'effets **comptent** dans le seuil
  du mode exact (`light_count`), comme toute ligne de la table. Leurs plafonds sont bas : 12 lumières
  individuelles et 4 lumières de grappe par sortie (réglages de `026`, `effects.lights.max_individual` et
  `max_fused`) ; leurs places ne sont **tenues que tant qu'un effet lumineux vit**, puis rendues. Ainsi
  une scène sans effet lumineux garde le mode exact, et aucun passage d'éclairage à part n'existe pour
  les effets : ils passent par `sample_lights` comme toutes les lumières.
- **L'envoi** : la passe `light_upload` (section `Scene` de `014`, une fois par sortie, `splittable`),
  éteinte quand aucun bit n'est levé.
- **Les lumières qui bougent.** Une lumière dont un pas publie une position différente garde l'état
  d'avant et son pas dans une table creuse (`LightMotion`, 32 octets par lumière mobile) ; la passe
  `light_tree_build` l'interpole à l'instant τ de la sortie **par la fonction de `014`**
  (`R/shaders/placement.slang`, importée). La lumière sort de la table creuse quand son état n'a pas
  bougé depuis `render.movers.states` pas (la règle de `014` §3.6).
- **Rien n'est trié par chemin.** Unreal trie chaque image une clé de 32 bits par lumière pour former des
  plages par chemin (spec §4.2) ; ici il n'y a qu'un chemin. Le seul tri est celui des codes de Morton
  de l'arbre (§3.28), et seulement quand une lumière a changé.

**Coût** : zéro quand rien ne change ; 64 octets par lumière changée ; 32 octets de plus pour une forme
changée.

### 3.24 Le chemin des lumières : aucune liste, un arbre (DEC-332, DEC-346, DEC-350, T-RND-4, Q-4)

**La lecture des brevets d'AMD** (US 10,803,655 B2, revendications lues en entier sur Google Patents le
2026-12-18 ; actif jusqu'au 2036-01-11). Lecture publique, pas un avis juridique.

| Revendication | Ce qu'elle exige | Ce qu'une grille de lumières en ferait |
|---------------|------------------|----------------------------------------|
| 1 (méthode), 18 (processeur), 26 (support) | culling **par tuile** d'une liste de lumières en une liste d'indices qui recouvrent chaque pixel ; ombrage des matières avec chaque indice ; le tout dans un « graphics rendering pipeline » sur la carte (aucune exigence de « forward ») | une liste par case (tuile × tranche) est une liste par tuile : **couverte** |
| 3, 20 | un tronc par tuile, coupé par les profondeurs minimale et maximale des pixels de la tuile | des cases bornées par la profondeur de la tuile : **proche** |
| 6 (sur 3) | la profondeur du tronc de la tuile coupée en cellules ; un indice de cellule par pixel de la tuile, tiré de sa profondeur | des grappes en profondeur par tuile : **couverte** si la revendication 3 l'est |
| 15 (sur 12, sans tuile en 11) | l'écran coupé en tuiles ; la profondeur du tronc coupée en cellules ; un indice de cellule par pixel | idem |
| 7 à 9, 16, 23 | masque de profondeur de la tuile comparé au masque de profondeur de chaque lumière | aucun masque : non couverte, mais sans effet sur la revendication 1 |
| 11 | profondeur de chaque pixel ; culling d'une liste de lumières en une liste d'indices qui **affectent un pixel** ; ombrage avec chaque indice ; **aucune tuile exigée** | toute liste par pixel, par case, par cellule du monde que lit un pixel : **couverte** |

La conclusion : **aucune voie de grille de lumières n'est hors des revendications 1 et 11**. Des grappes
sans masque n'échappent qu'aux dépendantes. US 12,136,165 B2 (même famille) ajoute le masque de
profondeur de tuile, que nous n'avons pas. Le mainteneur interdit tout code couvert (DEC-332, DEC-346) :
**ce design ne construit aucune liste de lumières, ni par tuile, ni par case, ni par pixel.**

**Les voies cherchées hors de ces revendications** (recherche du 2026-12-18 ; sources lues ce jour) :

| Voie | Coût publié | Qualité publiée | Brevets relevés | Verdict |
|------|-------------|-----------------|-----------------|---------|
| Arbre de lumières, tirage par descente selon l'importance (Conty Estevez, Kulla, Sony Pictures Imageworks, SIGGRAPH 2017 et HPG 2018, https://doi.org/10.1145/3233305) | hors ligne | sans biais ; bruit qui baisse avec le nombre de tirages | aucun trouvé (deux recherches, Google Patents et USPTO par le web, 2026-12-18) | **retenue** |
| Arbre parfait construit sur la carte par codes de Morton, tirage dans l'arbre (Lin, Yuksel, I3D 2020, https://doi.org/10.1145/3384543) | construction 0,15 ms (12 146 lumières) et 0,43 ms (10⁵ lumières) sur RTX 2080 ; 8 tirages par pixel avec rayons d'ombre : 9,8 à 18,7 ms à 1920 × 1080 | erreur quadratique 0,040 à 0,064 contre 0,058 à 0,090 pour l'arbre de Moreau à temps égal | aucun trouvé | **retenue** pour la construction (sans le partage de coupes) |
| Arbre à deux niveaux, recalé (Moreau, Pharr, Clarberg, HPG 2019, https://doi.org/10.2312/hpg.20191191) | tirage 2,0 à 2,6 ms à 1 tirage par pixel, 1920 × 1080, RTX 2080 Ti, 26 000 à 86 000 triangles émetteurs ; mise à jour 0,18 à 0,89 ms | erreur 8 à 30 fois plus basse que le tirage uniforme | NVIDIA est l'employeur des auteurs ; aucun brevet trouvé sur la méthode | voie mesurée par B-lum-2 (option `two_level`) |
| Portée stochastique par roulette russe, puis listes par tuile (Tokuyoshi, Harada, JCGT 2016) | 65 536 lumières en environ 5 ms, R9 290X | sans biais de portée | forme des listes par tuile : revendication 1 d'AMD | **rejetée** |
| Arbre parfait et grille de sous-ensembles tirés par cellule (ReGIR, « grid-based light sampling ») | — | — | US 12,299,801 B2 (NVIDIA) : premier ensemble tiré par subdivision, puis second dedans | **rejetée** |
| Réservoirs, rééchantillonnage, réutilisation entre pixels ou images (ReSTIR) | — | — | US 11,948,246, US 12,039,633, US 12,646,247 (NVIDIA) ; DEC-149 | **rejetée** |
| Sous-ensemble tiré avant l'image pour tenir dans un cache | — | — | US 12,361,633, US 11,663,773 (NVIDIA) | **rejetée** |
| Arbre découpé selon l'entropie attendue de la descente | — | — | US 8,131,770 B2 (NVIDIA, déposé le 2009-01-30) | **rejetée** : notre arbre est parfait, sans critère d'entropie |
| Tirage par pixel parmi toutes les lumières, uniforme ou par puissance | 0,32 à 0,34 ms à 1 tirage (Moreau 2019) | erreur 8 à 30 fois plus haute que l'arbre | aucun relevé | gardé comme **repli** de mesure seulement |

**Le choix, et sa preuve.** Le chemin unique, par défaut, est **l'arbre de lumières** avec un tirage par
descente, pour chaque pixel, sans liste :

- **Aucune liste d'indices de lumières n'existe** (revendications 1, 11, 18, 26). Un pixel tire S
  lumières, chacune par une descente de la racine à une feuille, avec une probabilité tirée de
  l'importance estimée de chaque nœud. Il évalue chaque lumière tirée et la divise par sa probabilité.
  Une lumière tirée peut ne rien donner ; aucune lumière n'est retenue par un test de recouvrement.
- **Aucune tuile, aucun tronc, aucune profondeur de tuile** ne sert à la lumière (revendications 1, 3).
- **Aucun ensemble par subdivision** (US 12,299,801), **aucun réservoir ni historique de choix**
  (US 11,948,246, DEC-149), **aucun sous-ensemble taillé pour un cache** (US 12,361,633, US 11,663,773),
  **aucun critère d'entropie** (US 8,131,770).

**Le mode exact, sous un seuil (DEC-350).** Quand la **table de la scène** a au plus
`lighting.exact.max_lights` lumières locales (non directionnelles ; défaut 16, à mesurer par B-lum-2),
chaque pixel **évalue toute la table**, dans l'ordre de la table, sans aucun tri : aucun test contre le
cône de vue, aucun test de recouvrement, aucune liste d'indices écrite. La fenêtre de portée (§3.25)
donne zéro au-delà de R ; c'est un facteur du calcul, pas un rejet. Le nombre de lumières de la table
est un fait du processeur (`light_count`, places d'effets tenues comprises, DEC-354), connu avant
l'image : le mode est le même pour toutes les
vues d'un appareil. Aucun bruit dans ce cas courant (une pièce, une rue à quelques lampes). Le passage
d'un mode à l'autre se fait avec un fondu sur `lighting.exact.blend_images` images (défaut 8) : aucun
saut.

**L'analyse, élément par élément** (US 10,803,655 ; lecture publique, pas un avis juridique) :

| Élément de la revendication | Mode exact | Mode arbre |
|-----------------------------|------------|------------|
| rev. 1, 18, 26 : « culling, on a per tile basis, a light list » | aucun culling, aucune tuile : toute la table est lue par chaque pixel | aucun culling, aucune tuile : une descente par tirage, depuis la racine |
| rev. 1 : « to generate a list of light indices overlapping each pixel » | aucune liste générée ; l'indice est le compteur de la boucle sur la table entière | aucune liste ; l'indice tiré est consommé tout de suite, jamais écrit |
| rev. 1 : « performing surface shading […] using information related to each light index » | oui, mais sur toutes les lumières, sans liste qui les sélectionne | oui, sur les lumières tirées, sans liste |
| rev. 3, 6, 20 : tronc par tuile, profondeurs min et max, cellules de profondeur, indice de cellule par pixel | aucun : ni tronc, ni cellule, ni indice de cellule | aucun |
| rev. 11 : « generating depth values for each pixel » | la profondeur vient du tampon de visibilité de `014` | idem |
| rev. 11 : « culling a light list to a list of light indices affecting a pixel » | aucune réduction de la liste : toutes les lumières de la scène, qu'elles touchent le pixel ou non | aucune réduction : un tirage pondéré peut choisir une lumière qui ne touche pas le pixel ; rien n'est écrit |
| rev. 12, 15 : écran en tuiles ; cellules de profondeur ; indice de cellule par pixel | aucun | aucun |
| rev. 7 à 9, 16, 23 : masques de profondeur | aucun | aucun |

**Ce que le conseil relit.** Le mainteneur a tranché (DEC-350) : l'arbre est codé dès maintenant, seul
chemin, hors des revendications 1 et 11 parce qu'il ne forme aucune liste ; un conseil relit avant
toute vente. Un essai de structure (`lighting_builds_no_light_list`) vérifie qu'aucune passe n'écrit
de liste d'indices de lumières, ni par tuile, ni par case, ni par pixel, ni par vue.

**Ce que fait Unreal.** Sa grille liste les lumières par case (spec §4.2) ; son mode stochastique tire
des lumières selon un historique et exige les rayons matériels (étude `013` §2.1). **Nous faisons** un
arbre sans liste, sans historique ni rayons. **Gain** : temps de la carte en log₂ N par tirage, au lieu
du nombre de lumières par case ; tourne sur toutes les plateformes. **Banc** : B-lum-2,
`bench/cmp-eclairage`.

### 3.25 L'éclairage d'un pixel (EX-2, EX-3, EX-17, SHG-F1, SHG-F2)

Dans la passe `shade` (ou `light_apply` en chemin `split`), pour chaque pixel :

1. **Surface** : reconstruction par `surface.slang` de `014`, matière (§3.20), décalcomanies (§3.30).
2. **Directionnelles** : boucle sur leur plage de la table ; disque par LTC (§3.26) ; aucune n'est
   tirée.
3. **Lumières locales, mode exact** (la table est sous le seuil) : boucle sur toute la table, sans tri. **Mode arbre** (au-dessus) : S = `lighting.tree.samples_per_pixel` descentes (§3.28).
4. **Pour chaque lumière évaluée** : canaux, côté (face émettrice, volets), puis les lobes de la classe :
   - ponctuelle et projecteur de rayon nul : lobes évalués en un point ;
   - forme à surface ou rayon non nul : LTC (§3.26) ;
   - atténuation : E = I / max(d², r²) · w(d), fenêtre w(d) = max(0, 1 − (d/R)ⁿ), n =
     `lighting.light.window_exponent` (défaut 8, à mesurer : énergie perdue contre la loi en 1/d² sans
     fenêtre, B4). Unreal multiplie par (1 − (d/R)⁴)² (spec §18.2) : notre fenêtre coupe moins
     d'énergie avant la portée (à R/2 : 0,4 % de moins contre 12 %), et la portée vient de l'intensité ;
   - cône du projecteur : transition d'Hermite entre cosinus extérieur et intérieur ;
   - profil, texture, motif (§3.31, §3.32) : une lecture chacun ;
   - visibilité : un appel de `shadow_visibility` de `024` (§3.29), avec le `LightId`.
5. **Terme indirect** : celui de `AmbientProvider` (`lumiere-indirecte`, §3.29), le spéculaire pondéré
   par nos tables d'énergie (découpage en deux sommes et terme de F82).
6. **Émission**, puis écriture de la couleur de scène, **pré-exposée** (§3.29).

Diffus et spéculaire des lumières tirées sont gardés **démodulés** (divisés par les albédos) jusqu'à la
reconstruction (§3.27), puis remodulés par la matière de chaque pixel : la texture reste nette.

**Coût (EX-2).** Par pixel : en mode exact, les lumières locales de la table (au plus le seuil) ; en mode
arbre, S × (log₂ N nœuds + une lumière). Par image, sur le processeur : rien de plus que les
lancements fixes du §3.9. **Aucune passe par lumière, aucune géométrie englobante, aucun test de
bornes de profondeur** : une lumière à surface n'élargit pas son empreinte (EX-17), sur toutes les
plateformes.

**La lecture uniforme par vague.** En mode exact, toute la vague lit la même lumière au même tour :
chargement uniforme, sans vote. En mode arbre, les nœuds du haut de l'arbre sont lus par presque tous
les fils ; la mémoire de groupe garde les `lighting.tree.shared_levels` premiers niveaux (défaut 6, à
mesurer) quand la capacité le permet.

### 3.26 Les lumières à surface (T-RND-20)

**Une seule intégration, sans bruit**, par cosinus à transformation linéaire (LTC : Heitz, Dupuy, Hill,
Neubelt, SIGGRAPH 2016, https://dl.acm.org/doi/10.1145/2897824.2925895). Le spéculaire GGX : la forme est
transformée par la matrice inverse lue dans `ltc_ggx` (64 × 64, rugosité et angle de vue), coupée à
l'horizon, intégrée par la formule des arêtes ; amplitude et Fresnel dans la seconde texture. Le diffus :
l'irradiance exacte du polygone coupé à l'horizon (matrice identité). Le vernis : la même table, à sa
rugosité.

| Forme | Méthode | Source |
|-------|---------|--------|
| rectangle | polygone de quatre sommets ; les volets réduisent le rectangle vu depuis le pixel (découpe du polygone par les plans des volets) | Heitz et al. 2016 |
| disque, sphère | disque par l'ellipse transformée ; une sphère est le disque qui fait face au pixel | Heitz, Hill, cours de SIGGRAPH 2017, « Real-Time Line- and Disk-Light Shading with Linearly Transformed Cosines », https://blog.selfshadow.com/publications/s2017-shading-course/heitz/s2017_pbs_ltc_lines_disks.pdf (lu le 2026-12-18) |
| tube | ligne par la même méthode, plus deux calottes en disque | même source |
| directionnelle | disque à l'infini, rayon angulaire posé par `024` (§3.22) ; zéro : un point | même source |
| rectangle texturé | texture préfiltrée en niveaux de détail, lue au niveau donné par la forme transformée | Heitz et al. 2016 |

**Les tables sont refaites par nous** (T-RND-20) : l'exemple `fit_tables` ajuste les matrices sur notre
GGX (Smith corrélé en hauteur), par la méthode de l'article ; le code de référence de l'article (licence de
type BSD, mention de l'article obligatoire, étude `014` §2.4) sert d'étalon de l'erreur, jamais de source
copiée. Essai `ltc_table_reproduces_brdf_integrals` : intégrale du lobe sur des polygones tirés au
hasard, écart à la quadrature sous `lighting.ltc.max_error` (défaut 2 %).

**Brevets.** Deux recherches (étude `015` §3 ; ce design, le 2026-12-18) ne trouvent aucun brevet sur les
LTC ; « non tranché » au sens de l'étude : la liste du conseil la porte, comme le brief des personnages le
demande pour le sheen. **Ce qu'Unreal fait** : LTC aussi pour ses rectangles (spec §18.1), mais ses
rectangles sont dessinés par une sphère (CL-17) ; ici aucune forme n'est dessinée.

### 3.27 La reconstruction du bruit, sans historique de choix (DEC-149, DEC-303 (4), T-NON-1, T-NON-2)

**Quand.** Seulement en mode arbre. En mode exact, il n'y a pas de bruit et la passe ne tourne pas.

**Les nombres tirés.** Une suite de bas écart, brouillée par pixel et par image par un hachage de Owen
(Burley, « Practical Hash-based Owen Scrambling », JCGT 2020, https://jcgt.org/published/0009/04/01/) :
le bruit est décorrélé d'un pixel à l'autre et d'une image à l'autre. **Rien n'est gardé** d'une image à
l'autre sur le choix d'une lumière.

**La passe `light_resolve`.** Chaque pixel en mode arbre écrit sa lumière démodulée (diffus et
spéculaire, 2 × RGBA16F, transitoire de la vue). La passe la filtre, puis remodule par la matière du
pixel. Deux filtres, une seule entrée, choisis par `lighting.resolve.filter` :

| Filtre | Ce qu'il fait | Source |
|--------|---------------|--------|
| `atrous` (**défaut**, à confirmer par B-lum-2) | ondelette « à trous » qui évite les bords : `lighting.resolve.passes` passes d'un noyau B-spline de 5 × 5 ; à la passe `i`, les lectures sont espacées de 2ⁱ pixels. Empreinte de 125 × 125 pixels en cinq passes (rayon 2 × (1 + 2 + 4 + 8 + 16)), pour 25 lectures par pixel et par passe. Poids d'arrêt de bord : profondeur relative, angle des normales, rugosité, et écart de luminance à la variance **spatiale** 3 × 3 de l'image courante | Dammertz, Sewtz, Hanika, Lensch, « Edge-Avoiding À-Trous Wavelet Transform for fast Global Illumination Filtering », HPG 2010, https://www.uni-ulm.de/fileadmin/website_uni_ulm/iui.inst.100/institut/Papers/atrousGIfilter.pdf |
| `bilateral` | filtre bilatéral joint dans un carré de `lighting.resolve.radius_px` (défaut 2, soit 5 × 5), pondéré par profondeur, normales, rugosité | Petschnigg et al., SIGGRAPH 2004 ; Eisemann, Durand, SIGGRAPH 2004 |

**Pourquoi l'ondelette par défaut.** À coût proche (25 lectures par passe contre 25), elle couvre une
empreinte bien plus large. Le bruit d'un ou deux tirages par pixel s'étale sur plus de 5 pixels : le
bilatéral de 5 × 5 en laisse des taches. **Aucune variance gardée dans le temps** n'est lue : c'est ce
qui sépare ce filtre de sa forme spatio-temporelle (SVGF), écartée par T-NON-2. Les poids d'arrêt de bord
suivent la forme publiée et sa suite (Hanika, Dammertz, Lensch, « Edge-Optimized À-Trous Wavelets »,
Pacific Graphics 2011, https://diglib.eg.org/handle/10.1111/v30i7pp1879-1886). Recherche du
2026-12-19 : aucun filtre spatial sans historique publié en 2024-2026 ne bat l'ondelette à coût égal ;
un filtre appris d'une seule image (arXiv 2410.11625, 2024) exige un réseau par scène, il n'est pas
retenu. **Brevets** : publication de 2010, aucun brevet trouvé sur la méthode (recherche web du
2026-12-19, sommaire) ; le bilatéral de 2004 serait échu. Liste du conseil, sans bloquer.

**Ce que dit le banc.** B-lum-2 compare `atrous` (3, 4, 5 passes) et `bilateral` (rayons 1 à 3) : temps
de carte, FLIP contre le mode de référence de `014`, part de pixels qui scintillent après `032`. Si le
bilatéral gagne sur un appareil, la table de politique le choisit pour cet appareil (clé
`resolve_filter`). **Défauts traités** : D16 (la passe ne tourne qu'en mode arbre), D8 (passes
déclarées au graphe, transitoires recyclés).

**Aucun filtre guidé par une variance gardée dans le temps** : la seule accumulation dans le temps est
celle de la **couleur** par l'agrandisseur de `032` (T-NON-2). Aucun débruiteur d'un fabricant n'est
requis (DEC-146 (4)) ; le cadre commun de débruitage de P10 (DEC-303 (4)) pourra remplacer cette passe
par la même entrée.

**Pourquoi c'est mieux.** Sous le seuil, **aucun bruit** : c'est le cas courant. Au-dessus, un coût par
pixel en S × log₂ N, réglable et lisible (vue `light_mode`). Unreal tire ses lumières selon un historique
et exige les rayons matériels (étude `013` §2.1) ; sur la machine de mesure, ce mode d'Unreal ne tourne
pas.

### 3.28 L'arbre de lumières (T-RND-4, DEC-303 (2), DEC-346)

**Ce qu'il contient.** Toutes les lumières locales de la table (les directionnelles sont hors de
l'arbre). Un **arbre binaire parfait** : N feuilles complétées jusqu'à la puissance de deux suivante par
des feuilles vides (puissance nulle). Les enfants du nœud i sont 2i + 1 et 2i + 2 : aucun pointeur.

**Le nœud** (`LightTreeNode`, 32 octets, généré d'une source Slang) : boîte des centres (centre et
demi-étendue, 6 × f16, relatifs à l'origine de l'arbre, gardée en deux flottants dans les constantes) ;
rayon de portée maximal de ses lumières (f16) ; cône d'orientation (axe octaédrique 2 × 16 bits ;
cosinus de θₒ et de θₑ, 2 × f16) ; puissance totale (`f32`) ; indice de la lumière pour une feuille
(`u32`) ; réservé. Ces champs sont ceux de la mesure d'importance de Conty Estevez et Kulla (2018, §4.1).

**L'importance d'un nœud pour un point** (Conty Estevez, Kulla 2018, équation 3) : puissance × cosinus
minimal d'incidence × cosinus minimal d'orientation, divisés par la distance au carré au centre de la
boîte (bornée en dessous par sa demi-diagonale) ; **zéro** quand le point est hors de la boîte élargie par
le rayon de portée maximal. Au nœud, l'enfant gauche est pris avec la probabilité I_g / (I_g + I_d) ;
un seul nombre tiré, remis à l'échelle à chaque niveau, guide la descente (leur algorithme 2).

**La construction, sur la carte** (Lin, Yuksel 2020, §3.1, sans leur partage de coupes) :

1. `light_tree_build` (section `Scene` de `014`, une fois par appareil et par image où `light_version`
   a bougé) : interpolation des lumières mobiles à τ ; codes de Morton des centres (30 bits) ;
2. tri par base (noyau `t3dd_gpu_kernels` de `gpu.md` §3.15) ;
3. niveau des feuilles, puis niveaux internes par réduction, un passage par niveau, `splittable`.

Rien ne tourne quand rien ne change. Une lumière qui change d'intensité refait la réduction seulement
(`light_tree_refit`, sans tri). L'option `lighting.tree.two_level` (arbre des lumières immobiles construit
au point de service, arbre des mobiles par image : Moreau et al. 2019) se mesure par B-lum-2.

**Budget (DEC-303 (2)).** Le temps de la carte des passes de lumière est mesuré (temps de carte de
`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; au-dessus de `lighting.budget_ms` (par niveau), S baisse d'un tirage par pas, jusqu'à 1 ; sous
le budget, il remonte avec une hystérésis. Le signal est visible (`lighting.status`, vue `light_mode`).

**Partagé avec `P10/022` et `024`.** L'arbre est la structure que l'illumination globale réutilisera pour
tirer les lumières aux impacts de ses rayons (DEC-149), et que le brouillard de `024` lit dans ses
cases de volume : une seule écriture (bibliothèque `lighting_sample.slang`, §3.29).

**Défaut.** L'arbre n'est pas un sous-module à part : il est le chemin de `lighting`,
actif dès que le module est pris.

### 3.29 Ombres, ciel, exposition et brouillard : les interfaces avec `024`

`024` écrit son design le même jour (brouillon) ; ce design reprend ses noms (`shadow_visibility`,
`LightId`, `LightShadow`, `CelestialLight`, `wetness_at`, bits R-OCI-6) et fixe ce qu'il lit et ce
qu'il donne (§13.6).

| Interface | Sens | Forme | Sans le module de `024` |
|-----------|------|-------|-------------------------|
| visibilité d'une lumière en un point | lue ici | la fonction unique de `024` (§3.10 de son design) : `shadow_visibility(query: ShadowQuery) -> float3`, transmittance RGB, `ShadowQuery { position_rel_camera, normal, light, pixel, flags }` avec `light` = le `LightId` et le drapeau `SCREEN_PIXEL` ; l'interface et sa variante neutre sont réservées par `014` (R-OCI-1 de `024`), choisies au chargement (axe `constant` de `013`) | la variante neutre rend (1, 1, 1) ; dit (`lighting.status`, « ombres : module absent ») |
| ombre de contact | lue ici, dans la même fonction | `024` (EX-8 de sa spec) | aucune |
| direction, éclairement hors atmosphère, couleur et diamètre des astres | lus ici | placement de l'entité et `CelestialLight` de `024` (§3.22) ; la transmittance reste dans `shadow_visibility` | intensité du `LightSource`, disque ponctuel |
| état d'exposition | lu ici | 16 octets (pré-exposition courante, d'avant, exposition, version), la forme fixée par `032` §3.5 | constante (1, 1, 1, 0) |
| mouillé, flaque, ondes | lus ici | `wetness_at(position, normale, matière) -> Wetness { mouillé, flaque, normale_ondes }` du module météo de `024` (R-OCI-5, DEC-334) | sec |
| lumières d'un autre module (éclair, lumières d'effets) | données | une entité `LightSource`, ou `LightTable::add_transient` (§3.23 ; R-OCI-8 de `024`, T-EFX des effets) | — |
| table des lumières (directionnelles en tête), arbre | données | ressources de l'appareil et de la vue (`LightingResources`, §4) | — |
| bibliothèque d'éclairage | donnée | `shaders/lighting_sample.slang` : `sample_lights(p, n, …)` (les deux modes du §3.25, aucune liste) et l'évaluation d'une lumière ; le translucide et le brouillard de `024` l'importent | — |
| bits d'ombre, de voile, de transparence de la matière | donnés | mot 2 de `MaterialRecord`, sens fixé par `024` (R-OCI-6) | — |

**La lumière indirecte, une seule source.** Le terme indirect (diffus et spéculaire) vient d'un seul
fournisseur, `AmbientProvider` (§4) : `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (chantier de l'image complète), qui lit la
lumière du ciel de `024` (§3.30 de son design : neuf harmoniques et cube filtré), puis `P10/022` par la
même interface. Sa fonction : `indirect_light(p, n, v, roughness) -> IndirectSample { diffuse,
specular_prefiltered }` ; son fait de version : `ambient_version`, publié par le fournisseur. Sans
fournisseur : zéro, dit (aucune ambiance en dur, D-18). Ce design ne lit jamais la lumière du ciel en
direct.

**La pré-exposition (leçon D-33 de Trillion3D).** Toute écriture de couleur de ce design est multipliée
par la pré-exposition courante, puis bornée à la plus grande valeur finie du format de la couleur de
scène (demi-flottant). Essai `exposure_jump_keeps_lighting_finite` : pré-exposition sautée de 2¹⁰, aucun
pixel infini.

### 3.30 Les décalcomanies dans leur grille (DEC-325 Q-6, EX-10, T-RND-27, T-NON-33, SHG-F9)

**Ce que c'est.** Une décalcomanie projette une matière de surface (une tache, une affiche, une
fissure, de la boue) dans une boîte orientée du monde, sur les surfaces qui la traversent. Ici, elle ne
se **dessine** pas : elle est rangée dans une grille d'écran et **appliquée pendant l'évaluation de la
matière** du pixel, avant la lumière (DEC-325 Q-6).

**La grille, pour les décalcomanies seulement.** Les lumières n'ont pas de grille (§3.24). Les
revendications d'AMD relevées parlent de listes de **lumières** ; une liste de décalcomanies n'en est
pas une, et le conseil relit cette lecture avant toute vente (DEC-350). Colonnes : les tuiles de
`lighting.tile_px` (§3.8). Profondeur : `lighting.decals.grid.slices` tranches (défaut 32),
**exponentielles** entre z₀ = le plan proche de la vue et z₁ = `lighting.decals.grid.far_m` (défaut
1 km : une décalcomanie plus lointaine est sous le pixel) ; la même partition pour toute la vue, **sans
borne de profondeur par tuile** (rien de la revendication 3). Tranche d'une profondeur z : k = ⌊S ·
ln(z / z₀) / ln(z₁ / z₀)⌋ (grappes d'Olsson, Billeter, Assarsson, HPG 2012, étude `007` §2.4). Les
en-têtes de case et la réserve sont des historiques du graphe à deux couches : quand caméra et
`decal_version` n'ont pas bougé, les passes sont sautées (§3.13).

**Le composant** `ProjectedDecal` (sous-module `lighting_decals`, chemin `lighting.projected_decal`) :

| Champ | Type | Défaut | Rôle |
|-------|------|--------|------|
| `material` | `MaterialRef` | aucune (rien n'est projeté) | une matière de décalcomanie : couleur de base et alpha, normale, rugosité-métal-occlusion, émission (§3.19) |
| `size_m` | `[f32; 3]` | (1 ; 1 ; 1) | la boîte, dans le repère de l'entité ; l'axe Z est la direction de projection |
| `order` | `i16` | 0 | ordre d'application ; à égalité, la place la plus ancienne d'abord |
| `channels` | `DecalChannels` | tous | couleur, normale, rugosité, métal, occlusion, émission : chacun allumé ou non |
| `angle_fade_deg` | `[f32; 2]` | (60 ; 80) | fondu selon l'angle entre la normale de la surface et l'axe de projection |
| `distance_fade_m` | `[f32; 2]` | (aucun) | fondu selon la distance à la caméra |
| `layers` | `u32` | tous | masque comparé aux calques de vue de l'instance (`014` §3.4) |
| `receivers` | `DecalReceivers` | toutes les matières qui l'acceptent | filtre par le drapeau « reçoit les décalcomanies » de la matière (§3.16, mot 1) |

**L'enregistrement** (`DecalRecord`, 96 octets, généré d'une source Slang) : centre de la boîte en deux
flottants (24 o) ; matrice 3 × 3 inverse de la boîte, échelle comprise (36 o) ; identifiant de la
matière de décalcomanie (4 o) ; ordre (2 o) et canaux (2 o) ; fondus d'angle et de distance (4 × f16,
8 o) ; calques (4 o) ; drapeau « écrit par la carte » (1 o) ; réservé (17 o). Les décalcomanies
d'impact de `026` prennent des places écrites par la carte, par `DecalTable::reserve_gpu_written`, sur
la même règle que les lumières (§3.23 ; R-PTC-3 (b), accordée) : `decal_upload` les saute, la grille les
lit après la passe de `026`, qui monte `decal_version`. La table vit comme celle des lumières (§3.23) : places stables,
quarantaine, copie processeur, bits sales, un envoi par image (`decal_upload`, section `Scene`),
`decal_version`. Une décalcomanie posée sur une entité qui bouge suit son placement, par les mêmes voies
que les lumières.

**Les listes de la grille, exactes, sur un seul niveau (T-NON-33).** `decal_view_cull` teste chaque
décalcomanie contre le tronc de la vue (sphère de la boîte) et écrit sa boîte d'écran (tuiles et
tranches couvertes). `decal_grid_count` lance un fil par (décalcomanie, case de sa boîte), réparti par
somme préfixe sur la taille des boîtes (noyau de `gpu.md` §3.15) ; il teste la case **directement**
(boîte orientée contre boîte de la case, par axes séparateurs) et compte par atomique.
`decal_grid_scan` fait la somme préfixe ; `decal_grid_fill` refait le test et écrit l'indice (16 bits,
deux par mot). **Aucune liste fine n'est jamais tirée d'une liste plus grossière**, et il n'existe
qu'un niveau.
C'est l'autre voie face à US 12,064,688 (Activision) : sa revendication 1 lue décrit une division du
champ de vision en unités de plus en plus fines, chaque niveau ne testant que les décalques du niveau
grossier (étude `015`, B5) ; DEC-199 et DEC-332.

**L'ordre dans une case.** Les décalcomanies se composent dans l'ordre (`order`, puis place). Les
écritures atomiques de `decal_grid_fill` ne gardent pas l'ordre : la passe `decal_sort` trie chaque liste de
case par sa clé (tri bitonique en mémoire partagée jusqu'à `lighting.decals.sort_shared_max` entrées,
défaut 64 ; au-delà, un tri par fusion en mémoire globale, compté). Le tri ne tourne que pour les cases
qui ont au moins deux décalcomanies, et seulement quand la grille est refaite.

**L'application** (bibliothèque `shaders/decals.slang`, appelée par la passe `shade` et par
`surface_write`). Pour un pixel de matière qui accepte les décalcomanies, et dont la tuile porte le bit
« décalcomanies » (§3.8) :

1. pour chaque décalcomanie de sa case, dans l'ordre : position du pixel dans la boîte (une
   multiplication par la matrice inverse, positions relatives à la caméra) ; rejet hors de la boîte ;
2. coordonnées de texture de la décalcomanie, et leurs **dérivées exactes** : les dérivées de la position
   données par `surface.slang` de `014`, transformées par la même matrice (la règle unique de `014`
   §3.14 ; aucune dérivée d'écran fausse aux bords des triangles, limite relevée par MJP, étude `007`
   §2.12) ;
3. fondus d'angle et de distance ; alpha de la couleur de base ;
4. mélange, canal par canal, dans les paramètres de la surface : couleur, rugosité, métal, occlusion
   par mélange linéaire ; normale par réorientation (la normale de la décalcomanie, exprimée dans le
   repère tangent de la surface, puis renormalisée) ; émission ajoutée.

**Le coût.** Processeur : **zéro par décalcomanie** (aucun dessin, aucune commande). Carte : les tuiles
sans décalcomanie n'exécutent rien de plus (bit de tuile, variante sans boucle) ; une tuile marquée paie,
par pixel, les décalcomanies de sa case. Unreal dessine un cube par décalcomanie et par étape, et son
DBuffer force la prépasse complète (SHG-F9, CL-1). Banc B9 (`bench/decalcomanies`) : 10, 100, 1 000
décalcomanies sur une rue ; temps de la carte, cases au maximum, image égale à celle d'une passe
d'application par décalcomanie écrite pour le banc seulement.

**Sans limite par case, sans perte (EX-4).** La réserve a `lighting.decals.grid.pool_entries` entrées
(règle : cases × `lighting.decals.grid.mean_entries`, défaut 4, à mesurer par B9). Une case qui dépasse
est marquée **pleine** : ses pixels parcourent la liste des décalcomanies de la vue, rangée par clé,
avec le rejet hors de la boîte par pixel. L'image est juste, plus lente. Le nombre de cases pleines est
lu au point de service ; l'événement `lighting.decals.grid_overflow` part à chaque point de service où
il est non nul, et la réserve grandit pour l'image suivante dans la limite du budget. Unreal perd des
lumières et le dit une fois par session (CL-4) ; ici rien n'est perdu.

**Les décalcomanies permanentes** (posées dans un niveau, immobiles) peuvent être **cuites** dans les
textures des surfaces par la préparation des assets (P4) ; à l'exécution, seules les dynamiques vivent
(étude `007` §2.12). Ce design n'en dépend pas : une permanente non cuite reste une décalcomanie comme
les autres.

**Essais.** `decal_grid_overflow_loses_nothing` (réserve forcée à 64 entrées, image égale à celle
d'une grande réserve) ; `decal_count_draws_nothing` (aucun dessin ni lancement ajouté de 0 à 10³ décalcomanies) ;
`decals_compose_in_order` (trois décalcomanies superposées, l'ordre inversé change l'image comme
attendu) ; `fine_decal_list_never_reads_a_coarse_one` (essai de structure : la passe des décalcomanies ne
lit qu'un niveau de grille) ; `decal_gradients_are_exact` (texture rayée sur un
mur oblique, aucune frange au bord des triangles).

### 3.31 Les profils de lumière (EX-16)

**Ce que c'est.** Un profil photométrique donne l'intensité d'un luminaire selon la direction ; il vient
des fabricants de luminaires dans les formats de fichier IES LM-63 et EULUMDAT. L'import (P4, un seul
chemin d'import, `018`) lit le fichier et produit une **table normalisée** : intensité relative sur une
grille (angle vertical × angle horizontal), et l'intensité maximale en candela, qui peut remplacer
l'intensité du composant (`LightSource.unit = Candela`, valeur prise du profil).

**Sur la carte.** Un tableau de textures 2D (`lighting.profiles.resolution`, défaut 256 × 64, à mesurer
sur la galerie de profils du banc B4), une couche par profil, `lighting.profiles.capacity` couches (défaut
64, grandit au point de service jusqu'au plafond de l'appareil). Format R16F. Lecture : une par lumière
et par pixel, à la direction du pixel exprimée dans le repère de la lumière.

**Rien par image.** Le tableau ne change qu'à l'ajout ou au retrait d'un profil (`profile_version`). Un
profil de plus que la capacité attend le point de service suivant ; la lumière s'allume sans profil le
temps d'une image, comptée et dite. Unreal tient au plus 32 profils de 256 pixels (spec §18.2) ; ici les
deux sont des réglages.

**Dans la portée et dans l'arbre.** Le profil entre dans le calcul de la portée automatique (§3.22)
et dans la puissance de la feuille de l'arbre, par son intensité maximale : une lampe qui n'éclaire que
vers le bas est moins tirée au-dessus d'elle (cône d'émission θₑ de la feuille).

### 3.32 Textures projetées et motifs de lumière (EX-3, EX-16, SHG-F16, CL-16)

Deux façons de moduler une lumière :

| Sorte | Ce que c'est | Où elle vit | Coût par image |
|-------|--------------|-------------|----------------|
| **texture projetée** | une texture (fixe, ou une vidéo de P6) projetée par un projecteur ou posée sur un rectangle | la table des textures sans emplacement (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) | une lecture par lumière et par pixel ; rien d'autre |
| **motif de lumière** | un programme de matière (§3.20) évalué dans l'espace de la lumière (motif procédural, ombre de nuages qui défilent) | une case de l'atlas des motifs, de `lighting.patterns.tile_px` pixels (défaut 128), `lighting.patterns.capacity` cases (défaut 64) | **rien tant qu'elle ne change pas** ; une case redessinée quand elle change |

**Quand un motif change.** Un motif déclare ses entrées : ses paramètres, et, s'il lit le temps, sa
**cadence** (`lighting.patterns.max_rate_hz`, défaut 30, par motif en dessous). La passe
`light_pattern_update` (section `Lighting`, avant `shade`) redessine **seulement** les cases dont la
version a bougé ou dont la cadence est échue ; un motif partagé par plusieurs lumières (même matière,
mêmes paramètres) n'a qu'une case. Unreal redessine toutes les cases de son atlas à chaque image, 16
cases par défaut, et renvoie au-delà vers un masque d'écran propre à la lumière (spec §4.8, CL-16,
SHG-F16).

**Atlas plein.** La lumière de trop garde son motif sous forme de **dernière image connue** si elle en a
une, sinon s'allume sans motif ; dans les deux cas, compté, et l'événement
`lighting.pattern_atlas_full` part au point de service ; l'atlas grandit pour l'image suivante dans la
limite du budget. Jamais une passe de masque d'écran en plus.

**Essais.** `light_pattern_redraws_only_on_change` (300 images, motif fixe : une seule case dessinée,
à la première image) ; `animated_pattern_follows_its_rate` ; `full_atlas_keeps_the_last_image`.

