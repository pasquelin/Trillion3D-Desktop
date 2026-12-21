# Image temporelle — 3.21 à 3.28 L'agrandisseur analytique, étage 1 (partie 3/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

### 3.21 Le principe : un accumulateur normalisé à la grille de sortie (T-RND-41)

**Méthode `accumulate`, identité d'historique `accumulator` version 1.**

L'historique vit à la **définition de sortie**. Il tient, pour chaque pixel de sortie, une couleur
`h` et un poids `W` : le poids dit combien d'échantillons l'historique résume. C'est la forme
« accumulateur d'échantillons normalisé » : une somme pondérée de couleurs et la somme de ses poids
sur la grille de sortie (Frozen History, README du dépôt lu le 2026-12-18 : « A normalized accumulator
keeps a weighted color sum and its accumulated weight on the output lattice »). Ici, la couleur est
stockée **normalisée** (`h = Σw·c / Σw`) et le poids à part : c'est la même chose, avec une couleur
directement lisible par les autres (EX-13).

À chaque image, chaque pixel de sortie :

1. rassemble les échantillons de rendu de son voisinage, chacun pondéré par sa distance au centre du
   pixel de sortie (noyau « conscient de l'échelle » : Yang, Liu, Salvi, « A Survey of Temporal
   Antialiasing Techniques », *Computer Graphics Forum* 2020, §5.1, lu le 2026-12-18,
   https://leiy.cc/publications/TAA/TemporalAA.pdf) ;
2. relit l'historique à sa position d'avant ;
3. décide combien de l'historique garder : tests de géométrie, puis rejet par la boîte min/max du
   voisinage, jamais par moyenne et écart-type (T-NON-5) ;
4. mélange, normalise, écrit la couleur et le poids.

**Deux passes de calcul.** `upscale_prepare` (définition de rendu) et `upscale_accumulate`
(définition de sortie). L'étage 2 en ajoute une (`upscale_decide`, §3.31). L'app de référence en
enchaîne jusqu'à huit (spec §4, étape 10, a à h).

**Pourquoi cette forme bat l'historique « couleur seule »** : le poids rend explicite la confiance de
chaque pixel. Un pixel découvert repart à zéro et se remplit vite ; un pixel stable garde jusqu'à
`w_cap` échantillons. Le même poids sert au gel (§3.19), à l'étage 2 (§3.29) et aux mesures.

### 3.22 La passe de préparation (`upscale_prepare`)

**Lancement.** Groupes de 8 × 8 fils sur l'étendue de rendu ; une tuile de (8 + 2)² profondeurs en
mémoire partagée de groupe (une bordure d'un pixel). Candidate au calcul asynchrone
(`async_candidate`) : elle ne lit que la profondeur, le mouvement et les masques, déjà écrits après
`AfterGeometry` ; elle peut recouvrir `Lighting` à `Translucent`. Le graphe décide par sa politique
mesurée (`012`), jamais présumé.

**Entrées.** Profondeur, mouvement et delta de profondeur, masques (§3.5) ; tampon de visibilité si le
masque des objets fins est allumé ; couche transparente si elle existe ; `nearest_depth` couche
d'avant ; constantes de vue.

**Pour chaque pixel de rendu `q` :**

| Étape | Calcul | Source |
|-------|--------|--------|
| le plus proche | parmi les 3 × 3 voisins, l'échantillon de plus grande profondeur inversée (le plus proche de la caméra) | Karis 2014, diapositive « Dilate velocity : take front most velocity » |
| mouvement dilaté | le mouvement et le delta de profondeur de ce plus proche | idem |
| hors de l'écran | `uv(q) + mouvement` hors de [0, 1]² | — |
| désocclusion | profondeur prédite d'avant `z_p = z_proche + Δz` ; les 4 profondeurs de `nearest_depth` d'avant autour de la position d'avant (une lecture `gather`) ; **découvert** si `z_p` est plus loin que les quatre de plus que `upscale.depth.tolerance` × empreinte d'un pixel à cette profondeur | Yang 2020 §4.1 (validation de l'historique par la géométrie) |
| réactivité | `max(réactivité de la matière /15, min(1 − transmittance, upscale.translucency.reactive_cap))` ; la transmittance vient de la couche transparente (§3.24) | AMD, FSR 2, « Reactive mask » : « applications should write alpha to the reactive mask […] clamping the maximum reactive value to around 0.9 », lu le 2026-12-18, https://gpuopen.com/manuals/fsr_sdk/techniques/super-resolution-temporal |
| objet fin | §3.25 | ce design |
| mouvement inconnu, animation de pixel | lus dans l'octet de masques, écrit par `material_classify` de `015` | `015` §3.8 |

**Sorties.**

| Sortie | Format | Étendue | Durée de vie |
|--------|--------|---------|--------------|
| `upscale.dilated_motion` | RG16F (mouvement dilaté, UV) | rendu | transitoire de l'image ; lisible par le flou de mouvement de `024` |
| `upscale.prep_flags` | R16 entier : bits 0 à 3 réactivité (0 à 15), 4 découvert, 5 hors écran, 6 objet fin, 7 mouvement inconnu, 8 animation de pixel, 9 à 15 à zéro | rendu | transitoire |
| `upscale.nearest_depth` couche courante | R32F | rendu | historique |

### 3.23 La passe d'accumulation (`upscale_accumulate`)

**Lancement.** Groupes de 8 × 8 fils sur l'étendue de **sortie**. Chaque groupe charge en mémoire
partagée l'empreinte de rendu de sa tuile, plus un pixel de bord : couleur (convertie une fois en
YCoCg, Karis 2014 ; Yang 2020 §4, « clipping to color AABB in YCoCg space »), drapeaux, mouvement
dilaté. À `f = 1`, l'empreinte fait 10 × 10 ; à `f = 0,5`, 6 × 6. La passe ne relit jamais deux fois
un échantillon en mémoire vidéo.

**Notations.** `p` : pixel de sortie, centre `c_p`. `s` : échantillon de rendu, position vraie
`x_s` = centre du pixel de rendu plus la gigue, exprimée en pixels de sortie. `σ` : largeur du noyau en
pixels de sortie, tirée de `upscale.kernel.sigma` et `upscale.kernel.sigma_fill`. `L(c)` : luminance. `w_cap = upscale.history.weight_cap`.

```text
1. voisinage   S(p) = les 3 × 3 échantillons de rendu autour du plus proche de c_p
2. noyau       k_s = exp( −|x_s − c_p|² / (2 σ(p)²) )
               σ(p) = upscale.kernel.sigma si l'historique est plein ; s'élargit vers
               upscale.kernel.sigma_fill quand W_h → 0 :
               σ(p) = sigma_fill + (sigma − sigma_fill) × (W_h / w_cap)
3. poids neufs a_s = k_s / (1 + L(c_s))                       (Karis 2014, poids 1/(1+L) ;
                                                                 Yang 2020, équation 4)
4. historique  uv_p' = uv(c_p) + mouvement dilaté du plus proche de c_p
               h  = lecture bicubique (Catmull-Rom, cinq lectures bilinéaires) de accum_color
                    d'avant à uv_p' ; × pré-exposition courante / pré-exposition d'avant (§3.18)
               W_h = lecture bilinéaire de accum_weight d'avant × w_cap
5. géométrie   W_h ← 0 si découvert, hors de l'écran, coupure de la vue, ou coupure par la carte
6. rejet       B = boîte min/max YCoCg des c_s de S(p) ; élargie de upscale.thin.box_expand
               si le plus proche est un objet fin (§3.25)
               h' = h ramené vers le centre de B jusqu'à entrer dans B (écrêtage sur le segment,
                    Karis 2014 « clip line segment to box »)
               r  = clamp( |h − h'| / (taille de B + ε) , 0 , 1 )
               W_h ← W_h × (1 − upscale.reject.strength × r)
7. réactivité  W_h ← W_h × (1 − réactivité) ; × (1 − upscale.pixel_animation.reactive) si animé ;
               × (1 − upscale.motion_unknown.reactive) si mouvement inconnu
8. mélange     a_h = W_h / (1 + L(h'))
               o   = (a_h × h' + Σ a_s c_s) / (a_h + Σ a_s)
               W   = min( W_h + Σ k_s , w_cap )
9. écrit       accum_color ← o (R11G11B10, bruit de quantification ±½ dernier bit, tiré du pixel
                              et du numéro d'image : leçon D-35 de Trillion3D)
               accum_weight ← W / w_cap
               view_colour  ← composition de la couche transparente (§3.24) ou o
10. compte     si r > upscale.cut.count_threshold ou découvert : +1 dans un compteur de groupe,
               une addition atomique par groupe dans reject_count
```

**Pourquoi la boîte min/max, et pas la variance.** Le brevet US 10,116,916 (NVIDIA, étude partie 1,
§3.1) revendique la boîte « moyenne ± écart-type » ; son texte cite la boîte min/max du voisinage
comme **art antérieur**. Ce design n'écrit aucune moyenne ni aucun écart-type de couleur (T-NON-5).
Revue ciblée à chaque lot.

**Pourquoi un écrêtage continu plutôt qu'un rejet binaire.** Le rejet continu `r` réduit le poids en
proportion de l'écart. Un rejet binaire fait des sauts de netteté, que l'œil voit comme du
scintillement (Karis 2014, « Flickering » : « Clamping is an instantaneous impulse »).

**Où est l'anticrénelage des pixels sans historique.** L'app de référence ajoute une passe
d'anticrénelage spatial sur les pixels rejetés (spec §4, étape 10.f). Ici, le noyau **s'élargit de
lui-même** quand le poids est faible (étape 2) : un pixel découvert reçoit un filtre plus large, sans
passe de plus. Valeurs de `upscale.kernel.sigma` et `upscale.kernel.sigma_fill` : à mesurer sur B1 et B4.

**La sortie.** `view_colour` (RGBA16F, sortie) est la couleur de vue de `014` (§3.20 de `014`), lue
par `Helpers`, `Export` et la chaîne de `024`. L'historique `accum_color` porte l'opaque seul ; la
couleur de vue porte l'opaque et la transparence.

### 3.24 La transparence : une image séparée, composée après l'accumulation (Q-2, DEC-324)

**Mode `separate` (défaut).** `024` écrit la **couche transparente** à la définition de rendu :
couleur prémultipliée et transmittance. L'accumulation porte l'**opaque seul**. Après le mélange,
`upscale_accumulate` lit la couche transparente à `c_p` (bicubique, cinq lectures) et compose :

```text
view_colour = T.rgb + T.a × o        (T.a : transmittance ; T.rgb : prémultipliée)
```

**Gain.** Une surface transparente sans vitesse **ne laisse aucune traînée** : son historique
n'existe pas (contre la spec CL-10, où la translucidité traîne quand son matériau n'écrit pas de
vitesse). Le fond, lui, s'accumule sans être perturbé par ce qui passe devant. C'est la forme
qu'Apple donne à l'agrandisseur débruitant de MetalFX : une couche de transparence « juste agrandie,
puis composée » (étude, partie 4, §2.5, [S52]) ; et celle qu'esquissait Karis 2014 (« Ideally render
translucency separate and composite »).

**Coût.** La couche transparente n'a pas d'accumulation temporelle : ses bords gardent le crénelage de
la définition de rendu, adouci par la lecture bicubique. **À mesurer** sur `ghost-resolve` (traînée)
et `fine-detail-flicker` (scintillement des bords transparents).

**La vitesse de la couche transparente** (réponse à la demande R-OCI-12 de `024` : « lire la vitesse
de la couche transparente, RG16F, facultative »). Elle est **lue** quand elle existe. En mode
`separate`, elle ne sert pas : la couche n'a pas d'historique, donc rien à reprojeter. En mode
`merged` et pour un fabricant (couche composée avant l'appel), `upscale_prepare` choisit le mouvement
de chaque pixel : celui de la couche quand sa transmittance est sous
`upscale.translucency.motion_cutoff` (défaut 0,5 ; à mesurer sur `ghost-resolve`), celui de l'opaque
sinon. Absente : le mouvement de l'opaque sert partout, et la réactivité tirée de la transmittance
protège seule de la traînée.

**Mode `merged` (réglage).** La couche est composée dans la couleur **avant** l'accumulation, dans
`upscale_prepare` ; sa réactivité tirée de la transmittance (§3.22) protège de la traînée. C'est la
forme que reçoivent les agrandisseurs des fabricants (« un masque simple », DEC-324 Q-2). **Décision du mainteneur (DEC-360, qui précise DEC-324)** : la transparence est **fusionnée** (`merged`)
aux deux niveaux de rendu les plus bas (0 et 1) et en **image séparée** (`separate`) aux autres (2 à 4).
Le banc B4 publie le coût et la qualité des deux modes à chaque niveau ; il ne change pas ce défaut
sans le mainteneur.

### 3.25 Le masque des objets fins (Q-1, DEC-324)

**Produit aux niveaux moyens et hauts, éteint aux niveaux bas ; éteint, il ne coûte rien** (DEC-324).
Le réglage `upscale.thin.enabled` porte une valeur par niveau ; à faux, l'axe de spécialisation
`thin` de la recette vaut 0 et la variante n'en contient aucune instruction.

**Le calcul, sans passe de plus.** Dans `upscale_prepare`, à partir du tampon de visibilité de `014` :
un pixel est **fin** si l'objet de son échantillon occupe au plus `upscale.thin.max_pixels` (défaut 2)
des 3 × 3 voisins **et** s'il est plus proche que la médiane de leurs profondeurs de plus que
`upscale.depth.tolerance`. Un fil, une feuille, un cheveu vu de loin.

**L'effet.** La boîte de rejet de ce pixel est élargie (`upscale.thin.box_expand`, défaut 1,5, à
mesurer) : l'historique d'un objet plus fin qu'un pixel n'est plus effacé à chaque image où la gigue le
manque (Karis 2014, « Flickering : missing subpixel feature's history gets clamped »).

**Contre l'app de référence.** Elle mesure une couverture avant la translucidité, la garde dans une
texture persistante et applique un test de Student sur deux passes en tuiles de 32 × 32 (spec §4,
étape 10.d ; §10). Ici : aucune passe, aucune texture persistante, aucun test statistique ; l'identité
de l'objet donne la finesse directement. Gain à mesurer sur `fine-detail-flicker` (part qui scintille)
et sur B2 (temps).

### 3.26 Les niveaux de qualité (EX-16)

Chaque niveau est un jeu de valeurs de réglages (REG-11). **Cinq niveaux, de 0 (mini) à 4 (sans plafond,
qui reste celui du film)**, comme toutes les specs (DEC-348, T-RND-40) ; `niveaux-de-rendu` en fixe les
noms. Ce design donne les valeurs de départ ; le coût et la qualité de chacun sont **publiés** par B1 et B2.

| Réglage | 0 (mini) | 1 (bas) | 2 (moyen) | 3 (haut) | 4 (sans plafond) |
|---------|----------|---------|-----------|----------|------------------|
| `upscale.method` (`auto`) | `accumulate` | `accumulate` | `accumulate` | `accumulate`, puis `learned` S si B1 à B3 le justifient | `learned` M ou L si mesuré |
| `upscale.thin.enabled` (DEC-324 : éteint aux niveaux bas) | non | non | oui | oui | oui |
| lecture de l'historique | bilinéaire (4 lectures) | bilinéaire | bicubique (5 lectures) | bicubique | bicubique |
| voisinage | 3 × 3 | 3 × 3 | 3 × 3 | 3 × 3 | 3 × 3 |
| `upscale.history.format` | R11G11B10 | R11G11B10 | R11G11B10 | R11G11B10 | RGBA16F (alpha permis) |
| `upscale.history.weight_cap` | 8 | 12 | 16 | 16 | 24 |
| `upscale.translucency.mode` (DEC-360) | `merged` | `merged` | `separate` | `separate` | `separate` |

Toutes les valeurs sont **à mesurer** ; elles partent des notions de l'étude (§6.2, paliers A à D, étendus
à cinq niveaux par DEC-348).

**Changer de niveau en jeu.** Un niveau qui ne change pas l'identité garde l'historique ; un niveau
qui change le format coupe, avec la cause `format_changed` annoncée (EX-16). Le renderer refait la
contribution hors de l'image ; aucune compilation dans l'image (C-3).

**Les variantes de shaders** (EX-15, TSR-F4). Axes de recette, tous `Constant` (`013`, `AxisKind`) :

| Axe | Valeurs |
|-----|---------|
| `history_read` | bilinéaire, bicubique |
| `history_format` | R11G11B10, RGBA16F |
| `thin` | 0, 1 |
| `translucency` | aucune, séparée, fusionnée |
| `decider` | règles, appris |
| `reduction` | sous-groupe, mémoire partagée (choisi par la capacité `wave_ops` lue) |
| `precision` | 16 bits, 32 bits (choisi par la capacité `float16` lue) |

Les deux derniers axes ne sont **jamais** choisis par l'utilisateur : une seule valeur par appareil,
lue au démarrage. Le nombre de variantes préparées pour un appareil est donc au plus
2 × 2 × 2 × 3 × 2 = 48 par passe, **toutes préparées au chargement** pour les niveaux que le projet
déclare (`013`, porte de chargement) ; le projet typique en prépare moins de 10 (calcul). L'app de
référence décline chaque passe par taille d'onde, précision, alpha et qualité, et son code annonce
« plus de cinq minutes » pour une permutation d'onde (spec TSR-F4, commentaire, non mesuré).

### 3.27 La mémoire et le coût

**Mémoire par vue** (calcul sur les formats ; à vérifier par B17). Sortie 3840 × 2160, fraction 11/16 = 0,6875
(rendu 2640 × 1485) :

| Ressource | Octets par pixel | Pixels | Total |
|-----------|------------------|--------|-------|
| `accum_color` (une couche vivante entre deux images) | 4 | 8,29 M | 33,2 Mo |
| `accum_weight` | 1 | 8,29 M | 8,3 Mo |
| `nearest_depth` | 4 | 3,92 M | 15,7 Mo |
| **historique persistant** | | | **57,2 Mo** |
| transitoires de l'image (`dilated_motion`, `prep_flags`) | 6 | 3,92 M | 23,5 Mo, aliasés par le graphe |

Les couches d'avant vivent pendant l'image jusqu'à leur dernière lecture ; le graphe place d'autres
transitoires dans leurs trous (`012`). L'app de référence, même sortie, fraction 67 % (la plus proche de 11/16 dans la spec), niveau Epic
(calcul de la spec §7) : environ **740 Mo** avec résurrection, **200 Mo** sans. Rapport : **3,5 à
13 fois moins**.

**Coût de carte.** Lectures par pixel de sortie pour `upscale_accumulate` : la tuile partagée (amortie),
5 lectures bilinéaires de couleur d'historique, 1 de poids, 5 de la couche transparente si elle existe ;
écritures : 4 + 1 + 8 octets. **Aucun chiffre n'est publié avant B2.** Cible du banc : au plus la
moitié du temps de l'agrandisseur de l'app de référence à même sortie, même fraction et même machine
(`bench/cmp-agrandissement`, §12). Repère extérieur, autre matériel : TSR « environ 1,5 ms » sur PS5
et Xbox Series X (étude, partie 2, §4.1, [S5]).


### 3.27 bis Les cas limites de la spec, un par un

| Cas (spec §9) | Réponse de ce design | Où |
|---------------|----------------------|----|
| CL-1 première image | coupure `first_image` ; le noyau large remplit l'image dès la première ; poids plein après quelques images | §3.15, §3.23 étape 2 |
| CL-2 coupure explicite | commande `upscale.history.cut` ; poids et indice de gigue à zéro ; événement lu par les autres accumulations | §3.15 |
| CL-3 téléport sans signal | saut de caméra relatif au champ de vision, puis part de pixels rejetés décidée par la carte | §3.15 |
| CL-4 changement d'origine | sans objet : rendu relatif à la caméra | §3.16 |
| CL-5 changement de sortie | historique gardé sous la capacité ; coupure `resource_lost` au-delà | §3.14 |
| CL-6 changement de fraction | aucune coupure ; la gigue continue ; aucun état d'échantillonneur | §3.11, §3.12 |
| CL-7 changement de format | coupure `format_changed`, annoncée | §3.14 |
| CL-8 pause | gel après convergence : aucune passe | §3.20 |
| CL-9 objets sans vitesse | vitesse universelle de `014` ; bit « mouvement inconnu » et sa réactivité | §3.13 |
| CL-10 translucidité sans vitesse | couche séparée sans historique : aucune traînée | §3.24 |
| CL-11 eau à couche unique | rien de particulier : l'eau est opaque (vitesse de `014`) ou dans la couche transparente (`024`) | — |
| CL-12 exposition | rapport des pré-expositions dans l'image, sans relecture | §3.18 |
| CL-13 orthographique | mêmes formats : la profondeur est déjà en flottant 32 bits ; la désocclusion compare des profondeurs linéaires en orthographique (branche par constante de vue) | §3.22 |
| CL-14 canal alpha | `upscale.history.format = rgba16f` ; axe de recette ; coupure annoncée au changement | §3.14, §3.26 |
| CL-15 vues multiples | une mémoire par vue ; capture qui emprunte l'indice de gigue | §3.17, §3.11 |
| CL-16 distorsion d'objectif | hors de ce design : `014` la range à l'image finale de P6 (§3.8 de `014`, projection `Physical`) ; aucune table dans l'agrandisseur | — |
| CL-17 plateforme sans support | `simple` passe toujours ; la résolution dynamique sans mesure de temps est bloquée et dite | §3.6, §3.9 |

**Ce que l'étage 1 ne sait pas faire, dit d'avance.** Les reflets et réfractions qui bougent autrement
que la surface (le mouvement de `014` est celui de la surface) ; les ombres qui bougent sur un fond
fixe ; les particules sans couche transparente. Ces pixels gardent la boîte min/max comme seul
garde-fou ; l'étage 2 (partie 4) apprend à réduire le poids. Mesure : `ghost-resolve` et la mire
`ghost-contact-shadow` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (P3, ombres).

### 3.28 L'agrandisseur simple et le mode de référence (Q-9)

**L'agrandisseur simple est un agrandisseur comme les autres** (DEC-324 Q-9). Méthode `simple`,
**sans historique**, derrière le même contrat. Il sert de dernier repli (§3.6) et aux vues qui
n'admettent pas d'historique (captures, reflets plans).

| Filtre (`upscale.simple.filter`) | Ce que c'est | Source |
|----------------------------------|--------------|--------|
| `bicubic` | Catmull-Rom, cinq lectures bilinéaires | Yang 2020 §6.1 (« an approximate, optimized version of Catmull-Rom interpolator with as few as five bilinear texture fetches ») |
| `edge_adaptive` | filtre qui suit les bords : notre écriture d'après l'algorithme publié de FSR 1 (« EASU »), code MIT | AMD, dépôt `GPUOpen-Effects/FidelityFX-FSR` : licence MIT lue le 2026-12-18 (fichier `license.txt`, « Copyright (c) 2021 Advanced Micro Devices, Inc. », champ de licence `MIT` de l'API de GitHub) ; l'avis est gardé dans `U/licenses/` |

Défaut : `bicubic` ; B1 dit si `edge_adaptive` gagne. L'app de référence garde l'agrandissement spatial
**dans** sa chaîne de post-traitement, avec huit méthodes (spec §13) : ici, une méthode derrière le
contrat, deux filtres, un choix mesuré.

**Le mode de référence** est celui de `014` (§3.19 de `014`) : échelle 1, N échantillons décalés
accumulés en flottants 32 bits, sans historique. Il **prend la suite de gigue de ce design**
(`JitterPlan::sequence`, §4), avec `N` = l'argument `samples` de la commande `render.reference.render` de `014`. Aucune seconde écriture de la
gigue.

### 3.28 ter L'anticrénelage sans historique à pleine définition (méthode `edge_antialias`)

**Le besoin.** Une capture d'écran, un reflet plan, une vue technique (plan, coupe, vue de dessus de
l'éditeur) rendent à pleine définition et n'admettent aucun historique : une image doit être juste
seule. `off` y laisse les escaliers ; `simple` n'agrandit que. La méthode `edge_antialias` les adoucit
sans historique, derrière **le même contrat** (§3.5) : fraction 16/16 forcée, aucune gigue, aucun
historique, identité d'historique vide.

**La méthode : un anticrénelage morphologique, choisi parmi deux** (`upscale.edge_antialias.algorithm`) :

| Algorithme | Ce qu'il fait | Source, licence | Brevets |
|------------|---------------|-----------------|---------|
| `cmaa2` (**défaut**, à confirmer par B1) | trouve les bords par contraste de luminance, retient seulement les formes sûres (« conservateur »), mélange le long du bord ; tout en calcul, deux à trois lancements | Intel, « Conservative Morphological Anti-Aliasing 2.0 », https://www.intel.com/content/www/us/en/developer/articles/technical/conservative-morphological-anti-aliasing-20.html ; dépôt `GameTechDev/CMAA2`, licence Apache-2.0 (champ de licence du dépôt, lu le 2026-12-19) ; Intel dit qu'il garde nettement plus de netteté qu'un filtre de bord simple, à coût proche | US 10,902,605 et US 11,354,807 (Intel) visent sa forme **avec multiéchantillonnage** ; notre entrée n'a qu'un échantillon par pixel (tampon de visibilité de `014`) : hors de cette forme ; le conseil relit avant la vente |
| `smaa` | trouve les bords, lit des formes plus nombreuses (diagonales, coins) dans deux tables précalculées, mélange par poids de surface | Jimenez, Echevarria, Sousa, Gutierrez, « SMAA: Enhanced Subpixel Morphological Antialiasing », Eurographics 2012, https://graphics.unizar.es/papers/SMAA-Enhanced-Subpixel-Morphological-Antialiasing.pdf ; code de référence sous licence de type MIT | aucun brevet trouvé (recherche web du 2026-12-19, sommaire) ; liste du conseil |

**Pourquoi `cmaa2` d'abord.** Une vue technique a des traits fins et des textes : il faut garder la
netteté et ne pas déformer les formes. Les auteurs de CMAA disent qu'il traite moins de formes que SMAA
1× mais floute moins, déforme moins et reste plus stable d'une image à l'autre. Il est écrit en calcul,
comme nos autres passes. B1 tranche par la mesure : si `smaa` gagne en FLIP à temps égal, la table de
politique le prend pour l'appareil.

**Recherche de l'état de l'art (2026-12-19).** Aucune méthode publiée en 2025-2026 ne bat CMAA2 ou
SMAA sur une seule image sans réseau. Un dérivé de SMAA 1× annoncé sur un forum en 2026 n'a ni article
ni mesure indépendante : non retenu.

**Écriture.** Notre écriture en Slang d'après les algorithmes publiés ; les tables de formes de SMAA
sont refaites par notre outil d'après l'article ; les avis de licence sont gardés dans `U/licenses/`,
comme ceux de FSR 1 (§3.28). Les bords se lisent sur la luminance **après** la tonalité de la sortie
quand la vue en a une (une capture d'écran), sinon sur la luminance pré-exposée bornée : la règle est
écrite dans le code de la passe, à mesurer par B1.

**Où.** Dans `Resolve`, à la place de l'agrandisseur, pour les vues dont la méthode effective est
`edge_antialias`. Les vues `Capture` et les reflets plans prennent `off`, `simple` ou `edge_antialias`
selon leur fraction (§3.6). Une vue principale peut aussi la prendre (méthode voulue, ou liste de repli).

**Défauts traités.** D16 (aucune passe pour une vue qui ne la prend pas ; une vue figée ne la refait
pas), D6 (une recette, axe `constant` de l'algorithme, préparée au chargement), D8 (passes déclarées au
graphe).

**Essais.** `edge_antialias_keeps_no_history` (aucune ressource lue d'une image à l'autre),
`edge_antialias_softens_a_stair` (une marche à 45° rendue sans gigue : variation le long du bord sous un
seuil publié), `edge_antialias_keeps_thin_lines` (une ligne d'un pixel garde son contraste à 90 %),
`edge_antialias_off_costs_nothing`.

### 3.28 bis Face à Unreal, pour cette partie

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| huit passes de calcul en chaîne (spec §4, étape 10) | deux passes (trois avec l'étage 2) | moins de lancements, moins de lectures et d'écritures en mémoire vidéo ; cible : ≤ ½ de son temps à même fraction | B2 ; `bench/cmp-agrandissement` |
| historique couleur + guide + moiré + couverture, jusqu'à quatre images (résurrection) | couleur et poids, une image | 3,5 à 13 fois moins de mémoire à 4K (calcul) | B17 |
| historique à 200 % de la sortie au niveau Epic | historique à 100 % ; lecture bicubique contre le flou de rééchantillonnage | mémoire et bande passante ÷ 4 sur l'historique ; netteté à vérifier | B1 (alternative rejetée « historique plus grand », §11, rouvrable si B1 montre une perte) |
| anticrénelage spatial des pixels rejetés, passe à part | noyau qui s'élargit quand le poids baisse, dans la même passe | une passe de moins | B2, B4 |
| couverture de géométrie fine : deux passes 32 × 32, texture persistante, test de Student | masque d'objets fins tiré du tampon de visibilité, dans la préparation | aucune passe ni texture de plus | `fine-detail-flicker`, B2 |
| translucidité composée par l'upscaler avec rejet flou | couche séparée composée après l'accumulation | aucune traînée de transparence | `ghost-resolve` |
| permutations : onde × précision × alpha × qualité (TSR-F4) | axes `Constant`, onde et précision lues une fois par appareil, tout au chargement | aucune compilation en jeu, moins de variantes | C-3 ; compte de l'inventaire |
| huit méthodes d'agrandissement spatial dans le post-traitement | `simple` derrière le contrat, deux filtres | un seul chemin | B1 |
