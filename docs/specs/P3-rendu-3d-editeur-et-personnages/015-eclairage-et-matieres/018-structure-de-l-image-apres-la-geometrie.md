# Éclairage et matières — 3.7 à 3.13 La structure de l'image après la géométrie
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

### 3.7 L'ordre des passes (EX-1, Q-9, Q-10, SHG-F8)

`014` §3.9 fixe les sections d'une vue et leur ordre ; il laisse à ce design le contenu des sections
`AfterGeometry` et `Lighting`. Ce design y déclare ses passes par ses crochets de section
(`SectionHook`, `014` §4), dans la contribution que `014` construit pour chaque sortie ; ses passes de
sortie (envois, construction de l'arbre) vont dans la section `Scene`. Rien n'est
ajouté au graphe hors des sections ; aucune passe n'écrit une importation (`014` §3.17, règle 1).

**L'ordre dans une vue.** Les colonnes « lit » et « écrit » sont les usages déclarés au graphe : ce sont
eux qui ordonnent, avec les ancres des sections.

| # | Passe | Section | Module | Lit | Écrit | Quand elle tourne |
|---|-------|---------|--------|-----|-------|-------------------|
| 0 | `light_upload`, `light_tree_build` (ou `light_tree_refit`) | `Scene` | `lighting` | table des lumières, table de mouvement | table de la carte, arbre (§3.28) ; le mode (exact ou arbre) vient du fait `light_count`, sans passe | une fois par sortie, et seulement si `light_version` a bougé |
| 1 | `material_classify` | `AfterGeometry` | `material` | tampon de visibilité, paquets visibles, instances visibles (`014`), table des jeux, table des matières | enregistrement de tuile (`TileRecord`, 16 o) ; l'octet de masques de la cible de vitesse de `014` (bits 0 à 5), seul écrivain (règle de `014` §3.15, `032` §3.5) | la vue tourne et (la visibilité ou une classe de matière a changé) |
| 2 | `decal_view_cull`, `decal_grid_count`, `decal_grid_scan`, `decal_grid_fill`, `decal_sort` | `Lighting` | `lighting_decals` | table des décalcomanies, constantes de vue | grille des décalcomanies ; bit « décalcomanies » de `TileRecord` | la vue a des décalcomanies et (caméra ou décalcomanies ont changé) |
| 3 | `tile_lists` | `Lighting` | `material` | `TileRecord`, visibilité (programmes) | listes de tuiles par clé, paquets de pixels par programme, arguments indirects | la vue tourne |
| 4 | `shading_rate` (facultative, §3.12) | `Lighting` | `lighting` | visibilité, `TileRecord`, table des matières, dérivées de `surface.slang` (image courante seule) | image de taux (1 bit par carré de 2 × 2) | `lighting.shading_rate.enabled` |
| 5 | `shade` (une par clé et par programme) | `Lighting` | `lighting` | tout ce qui précède ; `shadow_visibility` de `024` ; terme indirect de `AmbientProvider` ; état d'exposition | couleur de scène pré-exposée ; image intermédiaire si un lecteur la demande | pour les clés que la table mesurée met en chemin `fused` |
| 5 bis | `surface_write` puis `light_apply` | `Lighting` | `material`, `lighting` | idem | image intermédiaire, puis couleur de scène | pour les clés en chemin `split`, le défaut (§3.10) |
| 6 | `light_resolve` | `Lighting` | `lighting` | lumière démodulée du mode arbre | couleur de scène | l'appareil est en mode arbre |
| 7 | `lighting_debug` (`lighting_diag`) | `Lighting` | `lighting` | selon le mode | couleur de la vue | un mode de débogage est choisi |

**La place des ombres.** Les passes de `024` qui produisent la visibilité des lumières (marquage des
pages depuis la profondeur, dessin, masques) doivent précéder les passes 5 et 5 bis. `014` §3.9 range la section
`Shadows` **après** `Lighting` dans sa table. La précision du texte de `014` qui place `Shadows` entre
`AfterGeometry` et `Lighting` est la demande `R-OCI-2` de `024`, portée par ses lots L1 et L5
(`024` §13.2) ; ce design l'accorde et n'en écrit pas une seconde. Rien n'en dépend
avant `024` : sans ses passes, la visibilité vaut 1, dite (§3.29).

**Calcul asynchrone (Q-9).** Les passes 0 et 2 sont déclarées `async_candidate` : elles ne lisent que
des tables et des constantes. Le graphe (`012`, `MeasuredPolicy`) les met sur la seconde file seulement si
la mesure de la paire le montre plus rapide. Sous Metal, la seconde file est `second_queue` ; jamais
présumé (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; table des chemins de `032` §3.9).

**Les options ne déplacent rien (Q-10, SHG-F8).** Une option allume ou éteint une passe ; elle ne la
déplace jamais. Le chemin `split` (défaut) tient la place 5 bis ; le chemin `fused`
la place 5, à la même position ; le taux d'ombrage ajoute la passe 4 à sa place. L'essai `frame_order_is_the_same_for_every_option` compile la
contribution sous chaque combinaison d'options et vérifie que l'ordre relatif des passes communes ne
change pas.

**Ce que fait Unreal, et pourquoi c'est mieux ici.** Unreal construit sa frame par l'ordre d'appel d'une
grande fonction, avec des étapes placées à deux endroits selon les options (occlusion, ombres, ciel ;
spec §4.1, SHG-F8). Ici, l'ordre vient des usages déclarés et des ancres : une étape ajoutée ne peut
pas changer en silence l'ordre des autres (EX-1), et le graphe le vérifie à la compilation.

**Une image, pas à pas, sur un exemple** (calcul, pas une mesure ; l'écran pris pour exemple n'est pas
une référence, DEC-148). Vue de 2 560 × 1 440 pixels de rendu ; rue de nuit ; 1 000 lumières, dont 200
rectangles ; 300 matières dont deux programmes de graphe ; 150 décalcomanies.

| Étape | Ce qui tourne | Ordre de grandeur du travail |
|-------|---------------|------------------------------|
| `material_classify` | 3 600 tuiles de 32 × 32 | 3,7 × 10⁶ pixels, quatre lectures dépendantes chacun |
| `light_tree_build` | 1 000 lumières, seulement si l'une a bougé | tri de 1 024 clés, 11 niveaux de réduction (Lin et Yuksel publient 0,15 ms pour 12 146 lumières sur RTX 2080, §3.24) |
| mode de lumière | 1 000 lumières dans la table, au-dessus du seuil | aucun test : le fait `light_count` choisit le mode arbre |
| décalcomanies | 150 décalcomanies, 115 200 cases | somme des cases couvertes par leurs boîtes |
| `tile_lists` | 3 600 tuiles | 30 clés au plus ; paquets de pixels pour les seules tuiles à programme |
| `surface_write`, `light_apply` (chemin `split`) ou `shade` (fusion) | 30 lancements de clé + 2 × 30 de programme, gardés | par pixel : la matière une fois ; S descentes de 10 niveaux et S lumières évaluées (mode arbre) |
| processeur | aucune passe enregistrée de nouveau quand la forme ne change pas | constant, de 1 à 10⁴ lumières |

Unreal, sur la même scène et son chemin par défaut : 1 000 passes de tramage par vue (une par lumière
non groupée), autant de tampons de constantes, des relectures du G-buffer par lumière (spec §4.2, §10) ;
sur Metal, sans test de bornes de profondeur pour les écarter.

### 3.8 Tuiles et classes (DEC-331, EX-11, Q-2)

**La tuile commune.** L'écran de rendu est coupé en tuiles de `lighting.tile_px` pixels de côté (défaut
32, à mesurer parmi 8, 16, 32 et 64 par B-tuiles). La même tuile sert au classement des matières, aux
colonnes de la grille des décalcomanies (§3.30) et au taux d'ombrage (§3.12) ; la lumière n'en emploie
aucune (§3.24). Raison : id Software aligne ses tuiles de classement sur ses grappes de décalques
(étude `013` §2.2, [E7]). Une tuile au bord de l'écran est partielle ; ses pixels hors de l'écran ne font rien.

**L'enregistrement de tuile** (`TileRecord`, 16 octets, structure générée d'une source Slang) :

| Mot | Contenu |
|-----|---------|
| 0 | masque des traits de matière de la tuile (32 bits) : le « ou » des traits de chaque pixel |
| 1 | profondeur de vue la plus proche (flottant 32 bits ; mètres, distance au plan de la caméra) |
| 2 | profondeur de vue la plus lointaine (flottant 32 bits) |
| 3 | bits 0 à 7 : classe retenue ; bit 8 : mode de lumière de la vue (exact, arbre), recopié pour la clé ; bit 9 : décalcomanies présentes ; bit 10 : programme autre que le standard présent ; bit 11 : pixels de fond seuls ; bits 12 à 31 : réservés, à zéro |

**Les traits et les classes.** Chaque modèle de surface déclare des **traits** (un bit chacun, 32 au
plus) et chaque **classe** (`SurfaceClass`, 8 bits) déclare l'ensemble des traits qu'elle sait évaluer.
Une classe est déclarée par le module qui l'écrit (`ShadingClassDecl`, §4) ; ce design déclare les
classes de base :

| Classe | Traits évalués | Lobes |
|--------|----------------|-------|
| `unlit` | émission | aucun calcul de lumière |
| `standard` | diffus, spéculaire, métal, émission | diffus EON, GGX, F82-tint (§3.15) |
| `coated` | `standard` plus vernis (et sa normale propre) | plus un lobe GGX de vernis sur la base |
| `anisotropic` | `coated` plus anisotropie | GGX anisotrope ; lumières à surface approchées sur la rugosité moyenne, dites |
| `wet` | `coated` plus vernis d'eau (§3.15) | le vernis d'eau est un vernis |
| `subsurface` (sous-module `material_subsurface`) | `standard` plus sous-surface | diffus redistribué par `subsurface_scatter`, transmission par les parties minces (§3.20 bis) |
| `thin_film` (sous-module `material_thin_film`) | `coated` plus film mince | Fresnel à film mince sur la base, sous le vernis (§3.20 ter) |
| réservées (chantier des personnages) | peau, cheveux en cartes, œil, duvet | déclarées par leurs modules |

**La règle de la classe d'une tuile.** La classe retenue est la **première classe déclarée** (dans
l'ordre de coût croissant mesuré, `material.class.list`) dont l'ensemble de traits contient le masque de
la tuile. Une tuile qu'aucune classe ne couvre (par exemple peau et œil ensemble, si leurs modules ne
déclarent pas de classe commune) prend la **classe mixte** : la variante à branchements de toutes les
classes déclarées (axe `branch` de `013` §3.5), plus lente, comptée (`material.cost.read`,
`mixed_tiles`). Un pixel de fond (aucun triangle) n'a aucun trait ; une tuile de fond seul n'est pas
ombrée (le ciel est à `024`).

**Pourquoi c'est mieux qu'Unreal.** Unreal classe ses tuiles de 8 pixels en quatre types et dessine
chaque lumière non groupée une fois par type présent (SHG-F10, CL-11). Ici, la classe est par tuile,
et **une** passe par classe traite **toutes** les lumières : le nombre de passes ne dépend ni des
lumières ni des matières. Le champ de classe a 8 bits et les traits 32 : aucune limite de seize modèles
(EX-11).

**Le passage `material_classify`.** Un groupe par tuile (`lighting.tile_px`² fils, coupé en sous-groupes
quand la tuile dépasse le nombre de fils par groupe **lu sur l'appareil** au démarrage, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
Aucune taille de groupe n'est écrite en dur. Chaque fil lit son pixel dans
le tampon de visibilité (`014` §3.14), retrouve l'instance par la liste des paquets visibles, puis
l'identifiant de matière (§3.17), puis les traits et les bits de masques de cette matière (§3.16). Il
écrit l'octet de masques de la cible de vitesse de `014` (conventions de `032` §3.5) : bits 0 à 3, la
réactivité ; bit 4, l'animation de pixel ; bit 5, « mouvement inconnu », tiré du drapeau de la matière
(§3.16, mot 2 ; R-U5 de `032`, accordée) ; bits 6 et 7 à zéro. **Une seule source, un seul écrivain** :
`014` §3.15 dit que les canaux de masque « sont écrits par les sections qui les connaissent » ; la
section des matières les connaît ; `032` §3.5 nomme `material_classify` seul écrivain. L'ordre avec
`velocity` est un usage déclaré au graphe. Le format de la cible ne change pas : aucune précision
n'est demandée à `014`. Il
réduit en mémoire partagée le « ou » des traits, le minimum et le maximum de la profondeur, et le bit
« programme autre que le standard ». Le dernier fil écrit `TileRecord`. Coût : un passage sur les
pixels, quatre lectures dépendantes par pixel, aucune écriture par pixel hors du masque.

### 3.9 Commandes de pixels et lancements (EX-7, SHG-F6, SHG-F13, T-GPU-11, T-GPU-12)

**La clé d'un lancement** (`ShadeKey`) : classe (8 bits), mode de lumière (2 bits), décalcomanies (1 bit).
Le nombre de clés est borné à la déclaration : classes × 3 × 2. Avec les cinq classes de base : 30
clés au plus. Chaque clé est une variante d'une recette (`013` §3.5) : les trois parties sont des axes
`constant` ; toutes sont demandées au chargement (`Need::ForLoad`). Le budget de `013`
(`shader_build.budget.pipelines_per_recipe`) les compte ; `shader_build.variants.list` les dit.

**Le passage `tile_lists`.** Il lit `TileRecord`, calcule la clé de chaque tuile, et range les tuiles par
clé : comptage, somme préfixe, dispersion (noyaux de `gpu.md` §3.15). Il écrit, par clé, la liste des
indices de tuile (`u32`) et les arguments du lancement indirect : `tuiles × groupes par tuile`. Une clé
sans tuile a un compte de zéro.

**Les programmes de matière** (§3.20). Le programme **standard** évalue toute matière décrite par ses
paramètres. Un programme compilé d'un graphe de matière (P8) est un autre pipeline. Pour chaque tuile
qui porte le bit « programme autre », `tile_lists` écrit aussi des **paquets de pixels** : les
coordonnées des pixels de chaque programme (16 + 16 bits), complétées jusqu'à la largeur de vague lue
de l'appareil (G-R1 de `014`), rangées par (programme, clé, tuile). Un lancement indirect par
(programme, clé) les traite toutes. Le lancement de la clé ignore les pixels d'un autre programme (un
test au début, uniforme par vague quand la tuile n'en a pas). C'est la forme publiée par id Software
pour garder la matière uniforme dans une vague (étude `013` §2.2, [E7]) ; ici elle ne sert que pour les
programmes, pas pour chaque matière, parce que nos matières standard sont des **données**.

**L'ordre des pixels dans une vague** (`lighting.policy`, clé `pixel_order`) : `tile` (défaut sans
mesure : l'ordre de la tuile) ou `material_sorted` (les pixels d'une tuile triés par identifiant de
matière, pour des lectures de paramètres plus uniformes). B-cmd tranche (DEC-130).

**Ce que le processeur enregistre.** Pour chaque vue : un lancement indirect par clé déclarée et un par
(programme, clé) des programmes de la forme de la vue. Cette liste ne change qu'avec la forme (un
programme chargé ou retiré, une classe déclarée) : elle est **gardée** par le graphe (bandes gardées de
`012`), et ne coûte rien par image. **Elle ne dépend pas du nombre de matières ni de lumières** (EX-7).

**Niveau 2, là où la carte encode ses lancements** (T-GPU-12). Avec la capacité (Metal :
`MTLIndirectComputeCommand.setComputePipelineState`, macOS 11 et iOS 13, documentation d'Apple lue le
2026-12-18 ; Vulkan : `VK_EXT_device_generated_commands` avec un ensemble d'exécution indirect de
pipelines, si `supportedIndirectCommandsShaderStagesPipelineBinding` contient le calcul, spécification
lue le même jour), `tile_lists` écrit les commandes **seulement pour les clés et programmes non vides**,
le pipeline de chacune choisi par l'indice que donne `VariantTable::fill_list` de `013` (« a GPU-chosen
list: same index per slot, best ready variant »). Sous Direct3D 12, `ExecuteIndirect` ne change pas de
pipeline : le niveau 1 reste (les graphes de travail restent un module éteint, T-NON-8). La ligne
`dispatch_encoding` de la table mesurée (`level1`, `gpu_encoded`) se tranche par B-cmd.

**Ce que fait Unreal, et le gain.** Unreal enregistre sur le processeur, à chaque image, un lancement par
bac de matière visible, après une requête de visibilité des bacs (SHG-F6, spec §4.3, §18.5). Ici, la
liste est fixe et gardée : **temps processeur constant de 10 à 10³ matières visibles** ; B-cmd le
mesure (10, 100, 1 000 matières ; un et dix programmes).

### 3.10 Image intermédiaire par défaut, fusion mesurée (DEC-332, DEC-346, DEC-350, DEC-293 (3), Q-11)

**Trois chemins pour une clé**, une seule écriture de chaque fonction (les mêmes bibliothèques Slang) :

| Chemin | Ce qui se passe | Mémoire par pixel | Quand |
|--------|-----------------|-------------------|-------|
| `fused` | une passe par clé : reconstruction (`014`), matière, décalcomanies, lumières, écriture de la couleur de scène | **0** | la table mesurée la dit plus rapide pour cette clé |
| `split` | `surface_write` écrit l'image intermédiaire (§3.11) ; `light_apply` la relit et éclaire | 16 o, plus 16 o pour les classes étendues dans une réserve par tuile | sans mesure (défaut), et quand la table la dit plus rapide |
| `tile_split` | même découpe, dans **une** passe de rendu : un fragment plein écran écrit l'image intermédiaire dans la mémoire de tuile (sans mémoire vidéo), une passe de tuile (`tile_dispatch` de `012`) éclaire chaque tuile | 0 en mémoire vidéo | capacité `tile_memory` lue, et la table la dit plus rapide (banc B2) |

**Pourquoi le défaut sans mesure est `split`.** id Software rapporte que séparer la mise à jour du
G-buffer de l'éclairage est « sur la plupart des plateformes un gain net », et range la fusion complète
dans ses travaux futurs, à cause des registres (étude `013` §2.2, [E7]). La fusion est donc un **pari à
mesurer** (DEC-332). Le mainteneur a tranché le défaut : `split` (DEC-346, DEC-350) ; B-fusion mesure la fusion par
clé, et la table (`lighting.policy`, clé `surface_path`) prend le plus rapide au-delà du bruit
(DEC-130). Sur Apple9 et plus, la mise en cache dynamique des registres allège la fusion (étude `014`
§2.7) : la mesure se fait par appareil, jamais présumée (DEC-148).

**Les lecteurs de l'image intermédiaire.** Une autre section peut **demander** l'image (`SurfaceNeed`,
§4) : la diffusion sous la surface de toute matière (`material_subsurface`, §3.20 bis : profondeur,
normale et identifiant de matière des points tirés), la peau (chantier des personnages), l'occlusion et l'indirect de
`lumiere-indirecte` puis de `P10/022`, l'ombre de contact en espace écran de `024`. Quand un lecteur la demande, le chemin
`fused` écrit **en plus** l'image (forme `fused_with_surface`) ; il garde son gain de calcul, pas sa
mémoire. Sans lecteur, l'image n'existe pas : aucune ressource déclarée, aucun octet.

**La réserve par tuile des classes étendues.** Une classe dont l'état dépasse 16 octets par pixel
(`coated`, `anisotropic`, `wet`, `subsurface`, `thin_film`, classes réservées) écrit ses 16 octets de plus dans une **réserve**
indexée par tuile : une case de `lighting.tile_px`² × 16 octets par tuile de cette classe. La capacité
est une règle (`material.surface.extra_tiles_permille`, défaut 250 ‰ des tuiles de la vue, à mesurer) ;
elle grandit au point de service. Une tuile qui ne trouve pas de case dans l'image prend le chemin
`fused` pour cette image : l'image reste juste, le débordement est compté
(`material.surface.extra_overflow`). Ainsi la mémoire suit les tuiles complexes, pas l'écran.

**Pourquoi c'est mieux qu'Unreal.** Unreal écrit pour tout l'écran un G-buffer de 20 octets par pixel
(format « blendable » des projets neufs) ou de 80 (format adaptatif), puis le relit pour chaque lumière
non groupée (spec §7, §18.3, SHG-F10). Ici : 16 octets par défaut ; 0 octet sur les tuiles où la fusion gagne au banc ;
16 de plus seulement sur les tuiles qui en ont besoin ; une seule relecture pour toutes les lumières.

### 3.11 Le contrat de l'image intermédiaire (EX-11, SHG-F14)

Un seul contrat, fixé ici, généré d'une source Slang (`shaders/surface_image.slang`), le même sur
toutes les plateformes et pour tous les chemins. Format de la cible : `RGBA32Uint` (une texture de
quatre mots ; sous `tile_split`, le même agencement dans le bloc d'image).

| Mot | Bits | Contenu | Codage |
|-----|------|---------|--------|
| 0 | 0–23 | couleur de base | trois fois 8 bits, codage sRGB (perte bornée par `surface_contract_is_one`) |
| 0 | 24–31 | métal | 8 bits linéaires |
| 1 | 0–23 | normale de surface (après la carte de normales et les décalcomanies) | octaédrique 2 × 12 bits, codage précis (le plus proche des quatre codes voisins, règle de `014` R1.4) |
| 1 | 24–31 | rugosité spéculaire | 8 bits, rugosité perçue (α = r²) |
| 2 | 0–31 | identifiant de matière | 32 bits |
| 3 | 0–7 | poids spéculaire | 8 bits sur [0 ; 2] |
| 3 | 8–15 | indice de réfraction | 8 bits sur [1 ; 3] |
| 3 | 16–23 | rugosité du diffus | 8 bits |
| 3 | 24–31 | occlusion de la matière | 8 bits |

**L'extension** (16 octets, dans la réserve par tuile) est **déclarée par la classe** : chaque classe
donne son agencement dans sa déclaration (`ShadingClassDecl::extension_layout`), généré d'une source
Slang. Les classes de base de ce design :

| Classe | Mot 0 | Mot 1 | Mot 2 | Mot 3 |
|--------|-------|-------|-------|-------|
| `coated` | poids, rugosité, indice du vernis (3 × 8 bits), assombrissement (8 bits) | normale du vernis (2 × 12 bits) | couleur du vernis (3 × 8 bits sRGB) | réservé |
| `anisotropic` | comme `coated` | comme `coated` | comme `coated` | anisotropie (8 bits), angle de la tangente (12 bits) |
| `wet` | comme `coated` (vernis d'eau) | comme `coated` | humidité, porosité (2 × 8 bits) | réservé |
| `subsurface`, `thin_film` | agencements donnés aux §3.20 bis et §3.20 ter | | | |

**L'émission** n'entre pas dans l'image : la passe qui écrit l'image l'ajoute directement à la couleur
de scène, pré-exposée (§3.29).

**Les essais du contrat.** `surface_contract_is_one` : aller-retour de chaque champ sur des valeurs
tirées au hasard (cent mille), erreur maximale par champ publiée et bornée (couleur : une valeur 8 bits
sRGB ; normale : 0,03° ; rugosité : 1/255) ; décodage identique entre le Rust de référence et le
shader, sur le backend de référence et sur Metal. `extension_layout_is_declared_once` : une classe sans
agencement déclaré ne peut pas écrire dans la réserve.

### 3.12 Le taux d'ombrage en calcul (T-RND-10, demande de `014` §13.6)

**Ce que c'est.** Sur une zone où la lumière varie peu, un seul pixel d'un carré de 2 × 2 évalue les
lumières, et sa lumière **démodulée** est donnée aux trois autres, qui la remodulent par leur propre
matière : la texture reste nette, seule la lumière est partagée. id Software rapporte 1 à 2 ms gagnées
par image (Fuller, Hammer, Graphics Programming Conference 2025, « Variable-Rate Compute Shaders in DOOM:
The Dark Ages » ; étude `013` §2.2, [E8]). Le taux matériel ne cadence pas un ombrage fait en calcul :
la décision est à nous.

**Les brevets cherchés** (Google Patents et USPTO par le web, 2026-12-18 ; lectures publiques, pas un
avis juridique) :

| Brevet | Ce qu'il couvre | Ce que nous faisons |
|--------|-----------------|---------------------|
| US 10,388,063 B2 (Microsoft, actif jusqu'au 2037-08-23) | reprojeter le pixel vers l'image d'avant, analyser le détail de l'image d'avant contre un seuil, en tirer le taux | **aucune lecture de l'image d'avant** |
| US 2023/0086288 A1 (Qualcomm, demande) | carte de fréquence tirée d'une analyse de couleur d'une image précédente | idem |
| US 10,930,022 B2, US 11,308,658 B2 (NVIDIA) | taux tiré du mouvement (amorti sur deux images ; seuils de vitesse par axe) | **aucun mouvement lu** |
| US 9,934,606 B2 (Intel, déposé 2014-09-16) | régularité lue dans le G-buffer : d'abord dans le pixel (échantillons), puis par groupe ; ombrage du taux bas d'abord, réutilisé aux taux hauts | un seul niveau, le carré 2 × 2 ; aucune analyse dans le pixel ; aucune réutilisation d'un taux à l'autre |
| US 10,235,799 B2 (Microsoft, actif jusqu'au 2037-06-30 ; revendications lues sur Google Patents le 2026-12-18) | rev. 1 : ombrer les primitives à taux variable ; pour chaque tuile d'écran, un **tampon de coordonnées** des échantillons ombrés et un **tampon de contrôle d'exécution** (leur nombre, un indice par échantillon) ; puis des passes différées (rev. 6 : éclairage, décalques…) sur ce seul sous-ensemble | le tramage de `014` est à plein taux, aucune primitive n'est ombrée à taux variable ; **aucun tampon de coordonnées ni de contrôle** : dans `shade`, le fil du premier pixel d'un carré marqué évalue, les trois autres copient ; aucune liste de pixels par tuile |

**La voie retenue : la décision vient de l'image courante seule, avant l'ombrage.** Dans la passe
`shading_rate` (après `material_classify`), un carré est marqué « un sur quatre » si ses quatre pixels
ont **la même instance et la même matière**, des normales dont le cosinus deux à deux dépasse
`lighting.shading_rate.normal_cos`, une profondeur sur le plan du premier pixel à
`lighting.shading_rate.depth_ratio` près (plan donné par les dérivées exactes de `014` §3.14), et une
rugosité au-dessus de `lighting.shading_rate.min_roughness` (un reflet net reste à plein taux). Rien
n'est lu de l'image d'avant, ni du mouvement ; aucune luminance n'est analysée. L'ombrage du carré
marqué se fait une fois ; aucun autre taux n'existe.

**Prudence.** Éteint par défaut (`lighting.shading_rate.enabled = false`) jusqu'à deux conditions : le
banc B-VRCS (temps et FLIP contre le plein taux, stabilité sur `fine-detail-flicker`), et la lecture par
le conseil de US 9,934,606 et US 10,235,799 (DEC-332). La passe est écrite et testée ; son défaut se
change par un réglage. **Unreal fait** un taux matériel par tuile, inopérant sur un ombrage en calcul ;
**nous faisons** un taux en calcul décidé sans l'image d'avant ; **gain** attendu : 1 à 2 ms au rapport
publié d'id, à mesurer par B-VRCS.

### 3.13 Ce qui ne coûte rien quand rien ne change (D16, EX-5, C-5, T-RND-50)

**Les faits du processeur de ce design**, connus avant `PlanImageTask` :

| Fait | D'où il vient |
|------|---------------|
| `material_version` | montée à toute écriture prise dans la table des matières (§3.18) |
| `material_class_version` | montée quand une écriture change la classe ou les traits d'une matière, ou qu'une classe est déclarée |
| `light_version` | montée à tout changement pris de la table des lumières (ajout, retrait, champ, mouvement) (§3.23) |
| `decal_version` | idem pour les décalcomanies (§3.30) |
| `profile_version` | profils, textures et motifs de lumière (§3.31, §3.32) |
| `animated_materials_present` | au moins une instance vivante porte une matière marquée `ANIMATED` (programme qui lit le temps, ou paramètre animé) ; tenu au point de service par un compte |
| `ambient_version` | fait du fournisseur du terme indirect (`AmbientProvider`, §3.29), seule source de lumière indirecte |
| `exposure_settled` | fait de `024` (exposition posée) |

**Les interrupteurs** (`014` §3.17 donne la règle ; ce design y ajoute ses faits) :

| Passe | Éteinte quand |
|-------|---------------|
| toutes les passes de ce design dans une vue | la vue est éteinte par `014` **et** aucun de nos faits n'a bougé depuis la dernière image de la vue, **et** `animated_materials_present` est faux |
| `material_classify` | la visibilité de la vue n'a pas été retramée et `material_class_version` n'a pas bougé |
| `light_tree_build`, `light_tree_refit` | `light_version` n'a pas bougé : l'arbre d'avant sert (ressource de l'appareil) |
| passes de la grille des décalcomanies | caméra, `decal_version` et les réglages de la grille n'ont pas bougé (même règle) |
| `tile_lists` | rien de ce qu'elle lit n'a changé |
| `shade`, `surface_write`, `light_apply`, `light_resolve` | rien de ce qu'elles lisent n'a changé |

**Ce que cela donne.** Scène, caméra, lumières et matières immobiles : aucune passe, aucun octet
envoyé. Une matière change de couleur : seules les passes d'ombrage tournent ; ni l'arbre ni le
classement. Une lumière bouge, caméra fixe : arbre et ombrage, pas le classement. La caméra bouge :
tout tourne, mais aucun octet n'est envoyé pour les lumières ni les matières.

**Ce que ce design demande au texte de `014`** (§13.6) : que les faits d'un module qui déclare des
passes dans les sections entrent dans l'interrupteur de la vue (une ligne de la table « Les faits du
processeur », `005-groupes-de-tramage-et-dessins-indirects.md` §3.17), par une méthode du crochet de
section (`SectionHook::facts`, §4). Sans elle, une vue immobile dont une matière change resterait
éteinte : faux. **Le repli, présent dans le jeu livré**, tant que la précision n'est pas écrite : nos crochets
publient leurs faits dans la version de leurs réglages de section, que `014` compte déjà dans
`settings_version` (« les réglages du rendu et ceux des sections de la vue », `014` §3.17). Un fait qui
bouge monte cette version : la vue se rallume par le mécanisme existant, et une image est demandée par la
route de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`ImageRequestHandle::request`). Juste dans tout jeu livré ; le coût en plus (toutes
les passes de la vue tournent, pas seulement les nôtres) est compté (`lighting.status`,
`facts_by_settings`). Aucun module de diagnostic n'est requis.

**Le fait pour `032`** (R-U5). `animated_materials_present` est publié comme fait du processeur, lu par
le gel de l'historique de `032` : une matière animée visible empêche le gel.

**Essais.** `lights_still_send_nothing` (10⁴ lumières immobiles, 300 images : zéro octet envoyé, zéro
construction d'arbre) ; `tree_is_kept_when_only_a_material_changes` ; `facts_relight_a_still_view_without_the_precision` ; `animated_material_keeps_the_view_on`
; `still_view_submits_none_of_its_passes` relancé avec les deux modules pris.
