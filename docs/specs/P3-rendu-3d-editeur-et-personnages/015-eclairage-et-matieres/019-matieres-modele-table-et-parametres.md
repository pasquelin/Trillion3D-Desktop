# Éclairage et matières — 3.14 à 3.21 Les matières : modèle, formules, table, jeux, paramètres, textures, programmes, import
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

### 3.14 Le modèle de surface (T-RND-21, EX-15)

**Un modèle à nous, surensemble d'OpenPBR 1.1.** OpenPBR est le contrat d'import et de création
(DEC-162) ; le modèle interne le contient et le dépasse par des classes déclarées (§3.8). Les couches,
de bas en haut :

| Couche | Paramètres (nos noms, champs de la table §3.16) | Défaut | Bornes |
|--------|-----------------------------------------------|--------|--------|
| base | `base_color` (couleur linéaire), `base_weight` | (0,8 ; 0,8 ; 0,8), 1 | [0 ; 1] |
| base | `metalness` | 0 | [0 ; 1] |
| base | `diffuse_roughness` | 0 (le diffus est alors Lambert) | [0 ; 1] |
| interface spéculaire | `specular_weight`, `specular_color` | 1, (1 ; 1 ; 1) | [0 ; 2], [0 ; 1] |
| interface spéculaire | `specular_roughness` (perçue, α = r²) | 0,3 | [0 ; 1] |
| interface spéculaire | `specular_ior` | 1,5 | [1 ; 3] |
| interface spéculaire | `anisotropy`, `tangent_angle` (classe `anisotropic`) | 0, 0 | [0 ; 1], [0 ; 2π[ |
| vernis (classe `coated`) | `coat_weight`, `coat_color`, `coat_roughness`, `coat_ior`, `coat_darkening`, normale propre | 0, (1 ; 1 ; 1), 0, défaut de la spécification OpenPBR (à relire au lot L1), 1, celle de la base | [0 ; 1], …, [1 ; 3] |
| émission | `emission_color`, `emission_luminance` (nits, cd/m²) | (1 ; 1 ; 1), 0 | ≥ 0 |
| géométrie | `opacity` (découpe seulement), `alpha_cutoff`, `normal_scale`, `occlusion_strength` | 1, 0,5, 1, 1 | [0 ; 1] |
| mouillé (classe `wet`) | `porosity`, `wetness_bias` | 0,5, 0 | [0 ; 1], [−1 ; 1] |

Les défauts de base, de métal, de rugosité perçue, d'indice et de poids spéculaire sont ceux de la
spécification OpenPBR 1.1.2 (`open_pbr_surface.mtlx`, version 1.1.2 ; base_color 0,8, base_metalness
0, base_diffuse_roughness 0, specular_weight 1, specular_color 1, specular_roughness 0,3 ; lus le
2026-12-18) : une matière importée sans paramètre a le même aspect qu'ailleurs.

**Ce qui n'est pas dans ce modèle, et où cela vit.** Transmission et volume (verre, eau) : `024`
(transparence). Peau, duvet, œil, cheveux : classes déclarées par le chantier des personnages, sur la
même table (§3.16, champ d'extension). Deux couches de plus sont écrites **par ce design**, pour toute
matière, chacune dans son sous-module au choix :

| Couche | Paramètres (nos noms = noms d'OpenPBR 1.1) | Défaut | Bornes | Classe, sous-module | Partie |
|--------|---------------------------------------------|--------|--------|---------------------|--------|
| diffusion sous la surface (cire, marbre, jade, plastique laiteux, lait, savon, feuille) | `subsurface_weight`, `subsurface_color`, `subsurface_radius` (m), `subsurface_radius_scale` (RVB), `subsurface_scatter_anisotropy` ; `subsurface_thickness` (m ; champ à nous, absent d'OpenPBR : épaisseur pour la transmission par les parties minces, texture ou constante) | 0, (0,8 ; 0,8 ; 0,8), 1, (1 ; 0,5 ; 0,25), 0, 0 (aucune transmission) | [0 ; 1], [0 ; 1], ≥ 0, [0 ; 1], ]−1 ; 1[, ≥ 0 | `subsurface`, `material_subsurface` | §3.20 bis |
| film mince (irisation : bulle de savon, huile sur l'eau, métal chauffé, aile d'insecte, verre traité) | `thin_film_weight`, `thin_film_thickness` (µm), `thin_film_ior` | 0, 0,5, 1,4 | [0 ; 1], [0 ; 3], [1 ; 3] | `thin_film` (et ses croisements, §3.20 ter), `material_thin_film` | §3.20 ter |

Les défauts de ces deux couches sont ceux de la spécification OpenPBR 1.1 (`subsurface_radius_scale`
(1 ; 0,5 ; 0,25), `thin_film_thickness` 0,5 µm, `thin_film_ior` 1,4) ; le lot qui les écrit les relit
dans `open_pbr_surface.mtlx` avant la première ligne. Une matière OpenPBR qui porte une couche dont le
sous-module n'est pas pris la garde dans son asset ; l'import dit ce qui n'est pas rendu (§3.21).

### 3.15 Les formules et l'énergie (EX-15, T-RND-15, SHG-F15)

**Un seul jeu de formules.** Aucun « modèle ancien » à côté : chaque lumière, chaque cas limite et
chaque banc se teste une fois. L'énergie est **toujours** conservée ; aucun réglage de projet ne coupe
la compensation (EX-15). Le choix d'un lobe entre deux formules publiées n'est jamais un réglage de
projet : c'est le banc B4 qui le fixe, pour tout le moteur.

| Lobe | Formule | Source | Ce qu'Unreal fait (spec §18.1, §18.3) |
|------|---------|--------|---------------------------------------|
| diffus | Oren-Nayar qui conserve l'énergie (EON) : lobe simple de Fujii amélioré plus lobe de multi-diffusion analytique ; rugosité 0 donne Lambert | Portsmouth, Kutz, Hill, JCGT 14(1), 2025, révisé 2026-02-04 (https://jcgt.org/published/0014/01/06/) ; écrit d'après les formules de l'article, sans reprendre de code | Lambert, ou le modèle de Chan si une option de projet est allumée (éteinte dans le code) |
| spéculaire | microfacettes GGX ; masquage et ombrage de Smith corrélé en hauteur, forme exacte | Walter et al. 2007 ; Heitz, JCGT 2014 | Smith joint approché par défaut dans le modèle en couches |
| Fresnel diélectrique | Schlick, F0 tiré de l'indice et du poids spéculaire ; puissance cinq par multiplications | Schlick 1994 | F0 fixe de 0,04 pour le vernis |
| Fresnel métal | F82-tint : Schlick moins un terme en μ(1−μ)⁶ calé à μ̄ = 1/7 par `specular_color` | OpenPBR 1.1.2, https://academysoftwarefoundation.github.io/OpenPBR ; Kutz, Hašan, Edmondson 2021 ; Hoffman 2019 | Schlick entre F0 et F90 |
| multi-diffusion spéculaire | compensation : f = f₁ · (1 + F_moy · (1 − E(μo))/E(μo)), tables E(μ, α) et E_moy(α) faites par nous | Turquin 2019 (étude `007` §2.1) | active seulement selon le format du modèle en couches (SHG-F15) |
| couplage diffus-spéculaire | diffus atténué par (1 − E_spec(μo)·F_moy) ; même règle pour le vernis sur la base, plus l'assombrissement du vernis | OpenPBR 1.1.2 (couches par mélange statistique et assombrissement) | transmittance des couches ramenée par une puissance en 1/N·L |
| vernis | GGX, indice propre (F0 = ((n−1)/(n+1))²), normale propre, absorption par `coat_color` sur le trajet aller-retour | OpenPBR 1.1.2 | F0 fixe 0,04, rugosité au moins 0,02 |
| mouillé | vernis d'eau d'indice 1,33 et de rugosité basse ; diffus assombri par `porosité × mouillé` ; dans une flaque, normale aplatie puis ondes ajoutées | Lagarde 2013 (étude `007` §2.10) ; `wetness_at(position, normale, matière) -> Wetness { mouillé, flaque, normale_ondes }` donnée par le module météo de `024` (DEC-334, R-OCI-5) | aucun modèle de mouillé |

**La forme numérique (leçon EX-10 de Trillion3D).** La distribution GGX se calcule avec
sin²θh = |n × h|² par le produit vectoriel, pas 1 − (n·h)² : à la rugosité plancher, la forme usuelle
en `f32` donne des anneaux (2 685 valeurs distinctes pour 5 000 directions, étude `010` §2). Essai
`ggx_has_no_rings_at_the_floor_roughness`. Rugosité plancher : `material.roughness_floor` (défaut
0,02, à mesurer par la mire `fine-detail-flicker`). Le cosinus de vue est borné à
`material.view_cosine_floor` (défaut 10⁻⁴).

**Les tables.** Faites par nous, en Rust, hors du moteur livré (exemple de la crate,
`examples/fit_tables.rs`), versionnées comme données de la crate :

| Table | Taille | Format | Contenu |
|-------|--------|--------|---------|
| `energy_ggx` | 32 × 32 (μ, α) | R16F | albédo directionnel du lobe GGX simple |
| `energy_ggx_average` | 32 (α) | R16F | albédo moyen |
| `energy_f82` | 32 × 32 | R16F | intégrale du terme de bord de F82 (troisième canal du découpage en deux sommes) |
| `ltc_ggx` | 64 × 64 (μ, α) | deux RGBA16F | matrice inverse et amplitude, Fresnel (§3.26) |

Chaque table a son essai de reproduction (l'exemple la refait ; l'écart à la table versionnée est sous
une borne publiée) et la commande `material.tables.rebuild`.

**Le four blanc, automatique.** Sous un éclairage blanc uniforme, l'intégrale de chaque lobe et de
chaque empilement (base, base plus vernis, métal) vaut 1 pour une matière blanche sans absorption, et
au plus 1 sinon. L'essai `white_furnace_holds_for_every_lobe` l'intègre sur le processeur par
quadrature (référence en `f64`, 2¹⁶ directions par point) sur une grille de μ et de rugosités, et
compare à l'évaluation du shader (même code Slang, compilé pour le backend de référence). Tolérance :
`material.white_furnace_tolerance` (défaut 1 %, à resserrer après B4). Le mode de débogage
`white_furnace` montre l'écart sur l'image. Bevy a trouvé par ce test deux défauts réels (étude `014`
§2.5) : c'est la raison de l'exiger sur chaque lobe.

**Arithmétique 16 bits.** Là où la capacité `float16` est lue (§3.5), l'évaluation des lobes peut se
faire en demi-flottants ; elle ne s'allume que si B4 montre l'écart sous `material.half_precision_error`
(défaut 0,5 % d'énergie) sur toute la grille du four blanc.

### 3.16 La table GPU des matières (DEC-325 Q-7, T-RND-21)

**Une table unique**, indexée par l'identifiant de matière de 32 bits (`MaterialId`, poignée
générationnelle côté processeur ; seul l'indice va sur la carte). Elle vit dans un tampon à plages de
`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (`RangeBuffer`), en blocs de `material.table.block_records` enregistrements, grandi au point de
service. L'enregistrement 0 est la **matière neutre** (gris 0,5, `standard`), jamais rendue.

**L'enregistrement** (`MaterialRecord`, 128 octets, 32 mots, généré d'une source Slang) :

| Mots | Contenu |
|------|---------|
| 0 | traits (32 bits) |
| 1 | classe (8) ; programme (16) ; masques de l'agrandisseur : réactivité (4), animation de pixel (1) ; deux faces (1) ; découpe (1) ; reçoit les décalcomanies (1) |
| 2 | bits de `024` (R-OCI-6, sens fixé par `024` §3.19) : sorte d'ombre (2 : complète, simplifiée, aucune, réservé), transmet en couleur (1), reçoit le voile (1), classe de transparence (2 : défaut, verre « héros », effet) ; canaux de lumière (8) ; seuil de découpe (8, unorm) ; mouvement inconnu (1 : la matière n'a pas de vitesse juste, par exemple une texture qui défile ou un programme qui déplace ses sommets ; masque de l'agrandisseur, R-U5 de `032`) ; reçoit les décalques de personnage (1 : demande de `019-animation` §3.35.7, accordée) ; réservé (8) |
| 3–4 | `base_color` (3 × f16), `base_weight` (f16) |
| 5 | `metalness`, `specular_weight` (f16) |
| 6 | `specular_roughness`, `anisotropy` (f16) |
| 7 | `specular_ior`, `diffuse_roughness` (f16) |
| 8–9 | `specular_color` (3 × f16), `coat_weight` (f16) |
| 10–11 | `coat_color` (3 × f16), `coat_roughness` (f16) |
| 12 | `coat_ior`, `coat_darkening` (f16) |
| 13–14 | `emission_color` (3 × f16), `emission_luminance` (f16, nits) |
| 15 | `normal_scale`, `occlusion_strength` (f16) |
| 16 | `porosity`, `wetness_bias` (f16) |
| 17–19 | transformée des coordonnées de texture : échelle (2 × f16), décalage (2 × f16), rotation (f16), jeu de coordonnées (8), réservé (8) |
| 20–27 | huit indices de textures sans emplacement (`u32`, `u32::MAX` : aucune) : couleur de base, normale, rugosité-métal-occlusion, émission, vernis, normale du vernis, spéculaire, opacité |
| 28 | échantillonneur (2 bits, §3.19) ; drapeaux de texture (8) ; `tangent_angle` (f16 sur [0 ; 2π[) ; réservé (6) |
| 29 | début des paramètres du programme dans le bloc des programmes (`u32`) |
| 30 | indice de la fiche d'extension (`u32`, `u32::MAX` : aucune) : table à part de 64 octets par fiche, pour les classes déclarées par d'autres modules |
| 31 | numéro de version de l'enregistrement (`u32`) |

**Les masques pour l'agrandisseur** (`032` §3.5). La réactivité (0 à 15), le bit d'animation de pixel et
le bit « mouvement inconnu » sont lus par `material_classify` et écrits dans l'octet de masques de la vue
(bits 0 à 5), à la règle de `014` §3.15 (« écrits par les sections qui les connaissent ») ;
`material_classify` est le seul écrivain de l'octet (`032` §3.5, R-U5 accordée).

**La couche « décalque de personnage »** (demande de `019-animation`, sa partie 020 et son §3.35.7,
accordée). Une matière dont le bit « reçoit les décalques de personnage » (mot 2) est levé lit, dans le
programme standard, la fonction Slang `character_decal_sample(instance, uv) -> DecalSample` déclarée par
le module d'animation (son rendu-cible en espace UV, par instance) ; sa variante neutre, choisie au
chargement sans ce module (axe `constant` de `013`), rend « rien ». Le mélange suit celui des
décalcomanies (§3.30, étape 4) : couleur, rugosité, métal par mélange linéaire, normale par
réorientation. Une seule lecture de texture par pixel de ces matières ; zéro pour les autres.

**La découpe pour `014`** (`rendu-decoupe`, §3.13 de `014`). La bibliothèque `shaders/material.slang`
de ce design donne `material_alpha_test(material: u32, uv: float2, grads: float4) -> bool` : elle lit le
drapeau de découpe, le seuil et la texture d'opacité. C'est la seule écriture de ce test ; le groupe
de tramage découpé de `014` l'importe.

**Pourquoi c'est mieux qu'Unreal.** Unreal tient un tampon de constantes **par représentant et par
niveau de fonctionnalité**, dont il copie le pointeur dans ses bacs, d'où un numéro de série et une
validation contre l'état périmé (spec §7, CL-9). Ici, une seule table, indexée : aucun pointeur
copié, aucun état périmé possible ; une matière change par un mot.

**Lire une matière sur la carte** (esquisse des fonctions de `shaders/material.slang`, décrites en mots
pour ne pas figer la syntaxe avant `013` ; une seule écriture de chacune) :

| Fonction | Entrées | Sortie | Lectures |
|----------|---------|--------|----------|
| `pixel_material(payload)` | charge du tampon de visibilité (`014` §3.14) | identifiant de matière (`u32`) | paquet visible, instance, en-tête de paquet, en-tête de jeu, emplacement : cinq lectures, toutes dans des tampons petits et chauds |
| `material_record(id)` | identifiant | `MaterialRecord` | 128 octets, alignés sur la ligne de cache de 128 octets d'Apple et deux lignes de 64 ailleurs |
| `material_traits(id)` | identifiant | traits (`u32`) | un mot |
| `material_masks(id)` | identifiant | réactivité, animation de pixel, mouvement inconnu (6 bits) | deux mots |
| `material_alpha_test(id, uv, grads)` | identifiant, coordonnées, dérivées | vrai si le pixel est gardé | un mot, une texture |
| `evaluate_surface(input, id)` | `SurfaceInput` | `SurfaceSample` | l'enregistrement, ses textures, le programme |

### 3.17 Les jeux de matières (`MaterialSetRef` de `014` §3.4)

`014` laisse à ce design la forme du jeu de matières de `RenderedMesh` et de sa fiche fixe.

- **Côté monde.** `MaterialSetRef` est une référence à un **jeu** : un asset (P4), ou un jeu créé à
  l'exécution (`material.set.*`). Un jeu est une liste d'identifiants de matière, un par emplacement de
  matière du maillage (l'emplacement de 16 bits de l'en-tête de paquet, `014` §3.7 R1.1).
- **Côté carte.** La table des jeux (`MaterialSetHeader`, 8 octets : début dans la table des
  emplacements, nombre d'emplacements, drapeaux) et la table des emplacements (`u32` par emplacement).
- **La fiche fixe d'instance de `014`** porte, dans son champ « jeu de matières », **l'indice** de la
  poignée de session du jeu (32 bits) : c'est l'indice de la table des jeux. La génération reste
  vérifiée sur le processeur par `SceneIntake` de `014` (la poignée de 8 octets de `DrawDelta`).
  Précision demandée au texte de `014` (§13.6) : une phrase dans `003-architecture.md` §3.5, portée par
  le lot `eclairage-matieres-L1-table-des-matieres`.
- **L'identifiant de matière d'un pixel** : charge du tampon → paquet visible → instance → indice du
  jeu ; en-tête du paquet → emplacement ; `emplacements[jeu.début + min(emplacement, jeu.nombre − 1)]`.
  Un emplacement hors du jeu prend la matière neutre, compté (`material.set_slot_out_of_range`).
- **Un jeu est partagé** par toutes les instances qui le nomment ; changer une matière d'un jeu change
  toutes ses instances en un mot. Un jeu n'est rendu qu'au dernier propriétaire parti, après le compteur
  des images en vol (la quarantaine de `014` §3.5).

### 3.18 Changer un paramètre (EX-8, Q-7, SHG-F7)

**Trois sources, un seul chemin.**

1. La commande `material.param.set` (outil, agent, éditeur), au point de service.
2. Le composant `MaterialParams` d'une entité (une matière d'instance : une copie d'une matière de base,
   plus des valeurs nommées). Son extraction suit la règle de `014` §3.4 : seules les lignes changées
   (marques de l'ECS), en parallèle par blocs, dans un canal du module (`MaterialDelta`, 32 octets :
   identifiant, champ, valeur jusqu'à 16 octets, version).
3. Les paramètres globaux (`material.globals.*`) : un bloc de `material.globals.capacity` vecteurs de
   quatre flottants, lus par les programmes par indice (le pendant des collections de paramètres
   d'Unreal, sans attente).

**L'écriture.** Le module tient la copie processeur de la table (`RangeBuffer`), un bit sale par
enregistrement, un compteur de version. Une écriture est : un champ écrit dans la copie, un bit levé,
`material_version` montée (et `material_class_version` si la classe ou les traits changent). **Coût :
O(1) par paramètre, aucune allocation, aucune attente** (essai `material_change_allocates_nothing`).

**L'envoi, une fois par image** (DEC-325 Q-7). Dans l'image, la passe de copie `material_upload`
(section `Scene` de `014`, une fois par sortie, `splittable` sur le nombre de blocs sales) envoie les
zones marquées, fusionnées en plages contiguës, par l'anneau d'envoi de `gpu.md` §3.8. Plusieurs
écritures d'un même champ dans une image n'envoient que la dernière valeur. Éteinte quand aucun bit
n'est levé.

**Ce que fait Unreal, et le gain.** Unreal poste une commande de rendu par paramètre modifié, attend la
tâche globale du cache, puis réévalue tout l'ensemble des constantes du représentant (spec §4.7,
SHG-F7, CL-10). Ici : un mot, un bit, un envoi groupé, aucune attente. Essai
`material_storm_keeps_frame_time` : 10⁴ paramètres changés par image pendant 600 images, le temps
processeur de l'image reste sous la ligne de base plus `material.storm_budget_us` (défaut 200 µs, à
mesurer).

### 3.19 Les textures (DEC-334, T-IO-7)

**Les canaux, fixés ici** (le contrat ; l'encodage est à P4) :

| Emplacement | Canaux | Espace | Format sur PC et consoles | Format sur Apple et mobiles |
|-------------|--------|--------|---------------------------|-----------------------------|
| couleur de base | RVB, alpha (opacité si la découpe la lit) | sRGB | BC7 | ASTC |
| normale | R, V (B reconstruit) | linéaire, espace tangent | BC5 | ASTC |
| rugosité-métal-occlusion | R occlusion, V rugosité, B métal (ordre de glTF, norme ouverte) | linéaire | BC7 | ASTC |
| émission | RVB (multipliée par `emission_luminance`) | sRGB | BC7 | ASTC |
| vernis | R poids, V rugosité | linéaire | BC5 | ASTC |
| normale du vernis | R, V | linéaire | BC5 | ASTC |
| spéculaire | RVB couleur, A poids | sRGB, linéaire pour A | BC7 | ASTC |
| opacité | R | linéaire | BC4 | ASTC |

Toutes avec optimisation débit-distorsion à l'encodage, aucune compression neuronale (DEC-334 ; brevets
US 12,802,279, US 12,810,486, US 12,777,173, étude `015`). La texture virtuelle (mémoire résidente) est
à P4 (`017`, textures éparses dès P4, DEC-336) : la fonction d'échantillonnage de ce design
(`sample_material_texture`) appelle la fonction de résidence du module de P4 quand l'indice porte le
bit « virtuelle », la texture entière sinon. Sans ce module, toutes les textures sont entières.

**Les échantillonneurs.** Quatre, fixés au chargement, sans état par matière : anisotrope en
répétition, anisotrope bornée, linéaire bornée, au plus proche. Le niveau d'anisotropie est un réglage
par niveau de rendu (`material.texture.anisotropy`). Le biais de détail de l'agrandisseur s'applique en
multipliant les dérivées exactes de `014` par l'échelle `mip_bias_scale` des constantes de vue (`032`
R-U4) : aucun état d'échantillonneur de plus.

**L'espace de couleur.** Les matières produisent du `LinearSrgb`, l'espace du fait
`render.working_color_space` de `014` §3.20 : aucun changement demandé à `014`.

### 3.20 Programmes de matière, classes déclarées, et repli (EX-9, DEC-293 (1), D6)

**Le programme standard** évalue toute matière à partir de son enregistrement et de ses textures. La
plupart des matières n'ont que lui : elles sont des **données**.

**Un programme compilé d'un graphe** (DEC-052 ; l'éditeur de graphe est à P8, l'import à P4) est une
fonction Slang à l'interface fixée ici (`shaders/material_program.slang`) :

```rust
// Slang interface, described in Rust terms for the shared structures (generated from Slang, 013 §3.7)
#[repr(C)] pub struct SurfaceInput  { /* position relative to camera, geometric normal, shading normal, tangent and sign,
                                         uv sets (≤ 8), vertex colour, exact derivatives (014 surface.slang), time, globals index */ }
#[repr(C)] pub struct SurfaceSample { /* every field of the surface model of §3.14, after the program; traits; emission */ }
// fn evaluate(input: SurfaceInput, record: MaterialRecord, params: ProgramParams) -> SurfaceSample
```

Le compilateur du graphe en fait une recette de `013` (axe `program`), déclarée avec l'asset ; ses
variantes par clé (§3.9) sont demandées à la porte de chargement de `013` quand l'asset se charge
(`Need::ForLoad` pour une scène, `Need::Ahead` pour un asset annoncé). **Jamais de compilation en jeu.**

**Le repli, toujours prêt (DEC-293 (1)).** Si la variante d'un programme n'est pas prête à l'image, ses
pixels prennent le **programme standard** avec les paramètres de repli de l'enregistrement (le
compilateur du graphe les remplit : la valeur moyenne de chaque sortie du graphe), comptés et dits
(`material.program_fallback`). Si la variante spécialisée d'une clé n'est pas prête, la variante à
branchements de `013` sert ; si rien n'est prêt, la matière neutre. Une image n'attend jamais.

**Une classe déclarée par un autre module** (`ShadingClassDecl`, §4) apporte : son nom, ses traits,
l'agencement de son extension (§3.11), sa bibliothèque Slang de lobes (évaluation d'une lumière
ponctuelle, d'une lumière à surface, de la lumière ambiante), son rang de coût. Le module `material`
l'ajoute aux classes au point de service ; la forme des vues est refaite hors de l'image (`014` §3.9).
C'est par là que la peau, l'œil, les cartes de cheveux et le duvet entrent (chantier des personnages),
sans toucher aux fichiers de ce design.

**Les classes réservées, et ce que chacune déclarera** (chantier des personnages, DEC-159 ; ce design
ne les écrit pas, il fixe la place) :

| Classe réservée | Traits | Extension (au plus 16 o par pixel) | Lecteurs de l'image des surfaces | Contraintes déjà connues |
|-----------------|--------|------------------------------------|----------------------------------|--------------------------|
| peau | diffus, spéculaire à deux lobes, transmission mince, sous-surface | courbure, épaisseur, profil (indice de table) | la diffusion sous la surface (sa passe, son module) | DEC-166 : noyau tabulé à nous, module éteint jusqu'à l'avis d'un conseil ; la passe `subsurface_scatter` et la table `subsurface_profiles` du §3.20 bis lui sont offertes, ses designs décident |
| œil | cornée, iris, sclérotique | profondeur d'iris, indice de cornée | — | T-RND-24 : réfraction de calotte analytique |
| cartes de cheveux | lobes de fibre | tangente, décalages | — | les brins ont leur propre passe ; les cartes sont le repli de palier (T-RND-23) |
| duvet (tissu) | duvet sur toute base | poids, couleur, rugosité du duvet | — | T-RND-25 ; brevets du sheen « à lire avant d'écrire » (brief des personnages) |

**Un exemple de bout en bout : un configurateur change une jante.** L'utilisateur choisit « jante
noire ». L'outil appelle `material.set.bind {set, slot: 3, material: jante_noire}` : un mot de la table
des emplacements change, un bit sale, `material_version` monte. À l'image suivante : `material_upload`
envoie 4 octets (une plage) ; `material_classify` ne tourne que si la classe change (ici, non) ;
l'arbre est gardé ; seules les passes d'ombrage tournent. Aucune recompilation (le programme standard
sert les deux jantes), aucune image qui attend. Unreal : un changement de paramètre d'instance poste une
commande par valeur et réévalue l'ensemble des constantes (spec §4.7).

### 3.20 bis La diffusion sous la surface de toute matière (classe `subsurface`, T-RND-22, DEC-166)

**Ce que c'est.** La lumière entre dans la cire, le marbre, le jade, le lait, un plastique laiteux ou
une feuille. Elle ressort plus loin, adoucie et teintée. Sans cela, ces matières ont l'air de plâtre
peint. La peau n'est qu'un cas de cette classe ; ses lobes restent au chantier des personnages.

**Le sous-module.** `material_subsurface`, au choix du projet, dans `t3dd_material`. Il déclare la
classe `subsurface` par `ShadingClassDecl` (§3.20) : traits de `standard` plus « sous-surface ». Non
pris : la classe n'existe pas, la matière est rendue en `standard` et l'écart est dit (§3.21). Pris et
éteint : aucune passe, aucun octet.

**La règle de DEC-166, pour toute matière.** Le noyau est **tabulé et à nous** ; le sous-module reste
**éteint** (`material.subsurface.enabled = false`) jusqu'à l'avis d'un conseil sur la méthode ; le code
avance. Deux brevets bornent la voie (étude `007` §« peau », étude des brevets du rendu § 10) :

| Brevet | Ce qu'il vise | Notre voie |
|--------|---------------|------------|
| US 9,659,404 B2 (Disney, échéance 2035-03-24) | profil de diffusion **normalisé** de Burley ; points d'évaluation choisis par **l'inverse de la fonction de répartition du profil** | aucune formule de Burley : profil tiré de notre simulation ; points tirés par une loi **indépendante du profil** (ci-dessous) ; le profil n'est que **lu** en chaque point |
| US 8,064,726 B1 (NVIDIA) | profil en somme de gaussiennes, convolutions en espace texture | aucune gaussienne, aucune convolution en espace texture |

**Le profil tabulé à nous** (`subsurface_profiles`, table versionnée, refaite par `material.tables.rebuild
{table: subsurface}`). L'exemple `M/examples/fit_subsurface_profiles.rs` simule par marche aléatoire de
Monte-Carlo un milieu homogène semi-infini, puis une lame d'épaisseur donnée : phase de
Henyey-Greenstein, bord réfractant à l'indice `specular_ior`, réflexion de Fresnel au bord. Il écrit, par
albédo de diffusion simple (32 valeurs) et par anisotropie (8 valeurs) :

| Colonne | Contenu | Taille |
|---------|---------|--------|
| `R(r)` | réflectance radiale, rayon en unités du libre parcours moyen, pas logarithmique | 64 |
| `T(d)` | transmission d'une lame d'épaisseur `d`, même unité | 64 |
| albédo inverse | albédo de diffusion multiple (`subsurface_color`) vers albédo simple | une table de 256 pour toutes les lignes |

La paramétrisation suit OpenPBR 1.1 : `subsurface_radius × subsurface_radius_scale` est, par canal, le
**libre parcours moyen** ; `subsurface_color` est l'albédo de diffusion multiple. **Source** :
Portsmouth, Kutz, Hill, « OpenPBR: Novel Features and Implementation Details », arXiv 2512.23696v2,
2026-01-14, https://arxiv.org/abs/2512.23696 (CC BY 4.0, lu le 2026-12-19) : « the subsurface radius
parameter simply specifies the extinction mean free path ». Une matière importée a donc le même aspect
qu'ailleurs, sans conversion.

**L'extension de la classe** (16 octets, §3.11) :

| Mot 0 | Mot 1 | Mot 2 | Mot 3 |
|-------|-------|-------|-------|
| `subsurface_color` (3 × 8 bits sRGB), `subsurface_weight` (8) | libre parcours moyen des trois canaux, 3 × 10 bits en log₂ de 10⁻⁵ à 10 m | anisotropie (8 bits signés), ligne d'albédo (8), épaisseur (`f16`, m) | réservé |

**Les passes** (section `Lighting`, après `light_apply` ; lancement indirect sur la liste des tuiles de
la classe, `tile_lists` de L2) :

1. `light_apply` (ou `shade_fused`) écrit, pour les seuls pixels `subsurface`, l'éclairement diffus
   **démodulé** dans le transitoire `subsurface_irradiance` (RGBA16F, définition de rendu). Le
   spéculaire va directement à la couleur de scène.
2. `subsurface_scatter` : chaque pixel tire `material.subsurface.samples` points dans le plan tangent.
   Le rayon suit une **loi exponentielle fixe**, de moyenne le plus grand libre parcours des trois
   canaux (forme fermée, sans table) ; l'angle est uniforme. Les nombres sont ceux du §3.27 : suite de
   bas écart brouillée par hachage de Owen, **neuve à chaque image**, rien n'est gardé. Chaque point est
   projeté à l'écran ; sa distance en 3D vient de la profondeur ; son poids est `R(d) / p(d)` par canal.
   Un point hors de l'écran, hors de `material.subsurface.max_radius_px` ou d'une autre matière est
   rejeté, le reste renormalisé.
3. Le résultat est remodulé par l'albédo du pixel, puis ajouté à la couleur de scène, pré-exposé.

Le bruit restant se lisse par l'historique de couleur de `032`, comme celui du mode arbre (T-NON-2).

**La transmission par les parties minces** (oreille d'une statue de cire, bougie, feuille). Quand
`subsurface_thickness > 0`, `lighting_sample` ajoute pour chaque lumière vue **de dos** la lumière
`E · T(épaisseur) · max(0, −n·l)`, visibilité de `024` comprise (§3.29). Une lecture de table de plus,
seulement pour ces pixels.

**Ce que la voie gagne.** Toute matière OpenPBR porte sa diffusion par ses seuls paramètres, sans
profil à créer à part. Le coût ne touche que les tuiles de la classe (zéro ailleurs) et se lit par
`material.cost.read`. La spec `001` n'a pas lu la diffusion d'Unreal : le lot la fait lire par le
lecteur de specs et l'écrit dans `001` ; `bench/cmp-eclairage` ajoute une scène de cire et de marbre pour la
comparaison C-10 et C-11.

**Autres voies, mesurées ou écartées.**

| Voie | Source | Verdict |
|------|--------|---------|
| diffusion séparable, deux convolutions 1D, sous 0,5 ms à 1080p | Jimenez et al., EGSR 2015, Computer Graphics Forum 34(4), https://graphics.unizar.es/papers/Separable-Subsurface-Scattering.pdf | repère publié dans B-sss ; non écrite : noyau ajusté sur un profil fixé, juste pour une seule forme de profil ; aucun brevet trouvé (recherche du 2026-12-19), Activision employeur d'un auteur |
| hybride tracé et réservoirs (Omniverse RTX), 2,38 ms par noyau | Zhang, d'Eon (NVIDIA), cours « Advances in Real-Time Rendering », SIGGRAPH 2025, https://www.advances.realtimerendering.com/s2025/content/sss-siggraph-2025-advances-published.pdf | écartée : réservoirs (DEC-149) et rayons matériels obligatoires |
| diffusion normalisée de Burley à l'écran | Golubev, SIGGRAPH 2018 | écartée : US 9,659,404 |

**Mesure.** Banc `bench/sous-surface` (B-sss, §12.3) ; sphères de cire, de marbre, de jade et de lait au
banc B4, contre notre marche aléatoire sur le processeur. **Défauts traités** : D16 (aucune passe sans
tuile de la classe, rien gardé d'une image à l'autre), D6 (une recette, axe `constant` des classes),
D8 (passes déclarées au graphe).

### 3.20 ter Le film mince (irisation ; classe `thin_film`, sous-module `material_thin_film`)

**Ce que c'est.** Une couche transparente très fine (bulle de savon, huile sur l'eau, métal chauffé,
aile d'insecte, verre traité) fait des franges de couleur qui changent avec l'angle. Les paramètres
`thin_film_*` d'OpenPBR sont rendus ici, au lieu d'être seulement gardés.

**Le sous-module qui l'écrit.** `material_thin_film`, au choix du projet, dans `t3dd_material`
(`M/src/thin_film.rs`, `M/shaders/thin_film.slang`), lot `eclairage-matieres-L12-film-mince`. Il
déclare la classe `thin_film` : traits de `coated` plus « film ». Une matière sans vernis prend la même
classe avec `coat_weight = 0`. Non pris : la classe n'existe pas et l'écart est dit (§3.21).

**Où agit le film.** Sur l'interface spéculaire de la base (diélectrique ou métal), **sous** le vernis,
comme dans OpenPBR 1.1 (notes d'OpenPBR citées au §3.20 bis, §4 : le film « sits atop the base
substrate »). Le Fresnel de la base devient `mélange(F_base, F_film, thin_film_weight)`.

**La méthode : Fresnel à film mince, préintégré, sans bruit.** Somme d'Airy des deux interfaces, puis
intégration spectrale faite **dans le domaine de Fourier**, la sensibilité de l'œil approchée par des
gaussiennes : le résultat RVB est anticrénelé, il ne scintille pas aux fortes épaisseurs. **Source** :
Belcour, Barla, « A Practical Extension to Microfacet Theory for the Modeling of Varying Iridescence »,
ACM TOG 36(4), SIGGRAPH 2017, https://hal.archives-ouvertes.fr/hal-01518344v2. Les notes d'OpenPBR
(arXiv 2512.23696v2, 2026-01-14, §4) la nomment : « The currently recommended thin-film model is that of
[Belcour et Barla] ». Elle dépasse la table d'Airy simple demandée : une table échantillonnée sur trois
longueurs d'onde fait des bandes de couleur fausses aux films épais ; la préintégration les retire.

| Variante (`material.thin_film.sensitivity`) | Ce qu'elle lit | Décidée par |
|---------------------------------------------|----------------|-------------|
| `gaussian` (défaut) | rien : sensibilité en gaussiennes, forme fermée | B4 : temps et FLIP |
| `table` | texture RVB `thin_film_sensitivity` (128 × 64 : différence de chemin optique × déphasage), refaite par `fit_tables` d'après les fonctions colorimétriques CIE 1931, la forme montrée par les auteurs | B4 |

**Le métal sous le film.** Le film veut l'indice complexe de la base. Le F82-tint (§3.15) ne le donne
pas : le lot le tire de `base_color` et `specular_color` par la conversion de Gulbrandsen, « Artist
Friendly Metallic Fresnel », JCGT 3(4), 2014, https://jcgt.org/published/0003/04/03/, puis la vérifie
au banc B4 contre les métaux de l'annexe D des notes d'OpenPBR.

**Rugosité, lumières à surface, ambiant.** Dans le lobe GGX, le film se lit à l'angle de la demi-direction
(méthode de l'article). Pour une lumière à surface (LTC, §3.26) et pour la lumière ambiante, il se lit à
l'angle de la direction dominante du lobe : approximation dite, écart publié par B4.

**La vérité du banc.** Dans le mode de référence de `014` (§3.19), le film se calcule **par longueur
d'onde tirée**, la pile de Fresnel et d'Airy complète (annexe E des notes d'OpenPBR, « locally
spectral »). Le temps réel est jugé contre cette vérité spectrale, pas contre lui-même.

**L'extension de la classe** : mots 0 à 2 de `coated` (§3.11) ; mot 3 : `thin_film_weight` (8 bits),
`thin_film_ior` (8 bits sur [1 ; 3]), `thin_film_thickness` (`f16`, µm).

**Brevets.** Aucun brevet trouvé sur la méthode de Belcour et Barla (Unity, Inria ; recherche web du
2026-12-19, sommaire) : liste du conseil, sans bloquer. Formules écrites d'après l'article, aucun code
des auteurs repris.

**Coût.** Une trentaine d'opérations par lobe, seulement dans les tuiles de la classe ; zéro ailleurs.
**Défauts traités** : D6 (une classe, axe `constant`, aucune permutation par matière), D16 (rien ne
tourne sans tuile de la classe).

### 3.21 Le contrat d'import OpenPBR (T-RND-21)

La fonction pure `material_from_openpbr(&OpenPbrParams) -> (MaterialParamsDesc, Vec<OpenPbrLoss>)` de
`t3dd_material` est **la seule** traduction. L'import de P4 (`018`, un seul chemin d'import) l'appelle ;
la commande `material.import.openpbr` aussi.

| OpenPBR 1.1 | Notre champ | Règle |
|-------------|-------------|-------|
| `base_weight`, `base_color` | `base_weight`, `base_color` | identité |
| `base_metalness` | `metalness` | identité |
| `base_diffuse_roughness` | `diffuse_roughness` | identité (EON est le diffus rugueux de la norme) |
| `specular_weight`, `specular_color`, `specular_roughness`, `specular_ior` | mêmes noms | identité ; `specular_color` est la teinte F82 pour un métal |
| `specular_roughness_anisotropy`, `geometry_tangent` | `anisotropy`, `tangent_angle` | classe `anisotropic` |
| `coat_*` | `coat_*` | classe `coated` |
| `emission_luminance`, `emission_color` | mêmes noms | identité (nits) |
| `geometry_opacity` | `opacity` | découpe seulement ; une opacité partielle est une transparence (`024`), dite |
| `geometry_normal`, `geometry_coat_normal` | textures de normale | identité |
| `subsurface_weight`, `subsurface_color`, `subsurface_radius`, `subsurface_radius_scale`, `subsurface_scatter_anisotropy` | mêmes noms | identité ; classe `subsurface` (§3.20 bis) ; sans `material_subsurface` : gardés dans l'asset, la matière rendue en `standard` avec `subsurface_color` en couleur de base, dit dans `OpenPbrLoss` |
| `thin_film_weight`, `thin_film_thickness`, `thin_film_ior` | mêmes noms | identité ; classe `thin_film` ou croisement (§3.20 ter) ; sans `material_thin_film` : gardés, non rendus, dits dans `OpenPbrLoss` |
| `fuzz_*`, `transmission_*`, `geometry_thin_walled` | classes déclarées (personnages, `024`) | gardés dans l'asset ; sans leur module : non rendus, dits dans `OpenPbrLoss` |

Les fichiers glTF passent par OpenPBR (correspondance publiée des extensions KHR vers OpenPBR) ; c'est
l'affaire de l'import de P4. MaterialX 1.39.6 (Apache-2.0) est la forme de référence des nœuds pour
l'éditeur de graphe de P8.

**Essais.** `openpbr_defaults_give_our_defaults` ; `openpbr_round_trip_keeps_every_supported_field` ;
`unsupported_openpbr_layers_are_said` ; et au banc B4, les sphères de la galerie d'OpenPBR (Apache-2.0)
contre notre intégrateur de référence.
