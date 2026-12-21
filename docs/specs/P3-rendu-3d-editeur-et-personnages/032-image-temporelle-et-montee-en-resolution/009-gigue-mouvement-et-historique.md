# Image temporelle — 3.11 à 3.20 Gigue, mouvement, historique, coupures et gel (partie 2/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

### 3.11 La gigue (EX-4, CL-6)

**Rôle.** Décaler d'une fraction de pixel le centre d'échantillonnage à chaque image, pour que
l'accumulation voie un pixel de sortie sous plusieurs positions.

**La suite.** Par défaut, la suite de Halton en bases 2 et 3. Sources : Karis, « High Quality Temporal
Supersampling », SIGGRAPH 2014, cours *Advances in Real-Time Rendering* (diapositives « Sample
pattern : Halton (2,3) worked well enough », lues le 2026-12-18,
https://de45xmedrsdbp.cloudfront.net/Resources/files/TemporalAA_small-59732822.pdf) ; Apple, WWDC 2022
session 10103, qui conseille Halton (2,3) pour MetalFX (étude, S9). Une seconde suite est écrite et
choisie par réglage : la suite R2 (Roberts, « The Unreasonable Effectiveness of Quasirandom
Sequences », 2018, http://extremelearning.com.au/unreasonable-effectiveness-of-quasirandom-sequences/),
de discrépance basse sans période propre. Le banc B1 choisit le défaut sur `fine-detail-flicker`.

**La longueur de la suite.** Elle suit la fraction, pour garder une densité constante par pixel de
sortie :

```text
L(f) = plus petit entier impair ≥ s × max(1, 1 / f²)
s    = upscale.jitter.samples_per_pixel   (défaut 8 : Apple, S9, « 32 décalages pour 2×,
                                            soit environ huit échantillons par pixel de sortie »)
exemples (s = 8) : f = 1 → 9 ; f = 0,75 → 15 ; f = 0,5 → 33 ; f = 0,33 → 75
```

**Pourquoi impair.** Les autres effets tirent leur bruit sur des périodes en puissances de deux
(constat de la spec §4, étape 5, qui donne la raison de la longueur première de l'app de référence).
Un entier impair est premier avec toute puissance de deux : cela suffit à éviter la cohérence. Un nombre
premier n'apporte rien de plus pour ce besoin et rallonge la suite.

**La forme pure, pour le film.** `JitterPlan::offset_for_key(sequence, key, seed)` rend le décalage
d'une clé d'échantillon (`SampleKey { image, sample }` du séquenceur, `367`) et de la graine du travail,
sans état ni compteur : même clé, même décalage, sur toute machine. Le mode de référence de `014`
l'appelle en film (demande de `367`, partie `012`, §13.3 ; réponse de cette spec en partie `017`, §13.3 bis). Essai `jitter_for_a_key_is_pure`.

**L'indice.** `i = (images depuis la dernière coupure) mod L`. Le décalage vaut l'échantillon `i + 1` de
la suite, recentré dans [−0,5 ; 0,5[, en pixels de rendu. Il s'écrit dans le bloc de caméra (`014`
§3.8) ; `view_setup` en tire la projection avec gigue et garde la projection sans gigue.

**Un changement de fraction ne coupe rien** (contre CL-6 et INV-12 de la spec). Halton et R2 sont des
suites **progressives** : tout préfixe est bien réparti. Quand `L` change, l'indice continue ; seule la
période change. Aucune remise à zéro ; la gigue n'impose aucune période minimale (la borne de
fréquence de la résolution dynamique, §3.38, étape 7, sert la stabilité, pas la gigue). L'essai
`jitter_stays_well_spread_across_a_fraction_change` mesure la discrépance des 64 échantillons qui
encadrent un changement (borne : celle d'une suite sans changement, plus 10 %, à mesurer).

**Désactivable par vue** (EX-4). Une vue de capture, un reflet plan, la vue de référence et une vue sans
agrandisseur temporel portent une gigue nulle (`ViewDesc` ne change pas : la règle se lit sur la sorte
de vue et sur la méthode effective). Une capture **peut emprunter** l'indice d'une vue source sans
l'avancer (spec CL-15) : réglage de vue `upscale.view.jitter_source`.

**Remise à zéro.** À chaque coupure (§3.15), à l'image où le processeur la pose. Pour une coupure
`mass_rejection`, décidée par la carte à l'image N, le processeur ne la connaît qu'à la relecture du
compteur, en général à l'image N + 2 ou N + 3 (images en vol de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) : il remet l'indice de gigue
et le compte d'images avant le gel à zéro **à la première image qu'il prépare après cette relecture**.
Entre N et cette image, la suite continue : l'accumulateur repart vide à N et se remplit avec un
préfixe décalé de la suite, qui reste bien réparti (suite progressive). Essai
`mass_rejection_resets_the_jitter_index_at_the_first_image_after_the_readback`. À la reprise après un
gel, l'indice continue là où il s'était arrêté (§3.19).

### 3.12 Le biais de détail des textures, sans état d'échantillonneur (EX-5, TSR-F9)

**La valeur.**

```text
biais = clamp( log2(f) + upscale.mip_bias.offset , upscale.mip_bias.min , 0 )
défaut de offset : −1 (Apple, S9 : « log2(largeur de rendu / largeur de sortie) moins un pour le
                       temporel » ; même formule dans le manuel de FSR 4.1.2, « Mipmap biasing »,
                       lu le 2026-12-18) ; à mesurer sur B1 entre −1 et 0
défaut de min    : −3
```

**L'application : une multiplication, pas un état.** Les matières de ce moteur échantillonnent avec des
**dérivées exactes**, reconstruites depuis les sommets (`014` §3.14 ; la règle unique de l'étude des
matières). Le biais s'applique donc en multipliant ces dérivées par `2^biais` dans la bibliothèque de
reconstruction (`shaders/surface.slang` de `014`), avant la lecture à gradients explicites. Aucun état
d'échantillonneur n'est créé, ni par fraction ni par vue. La valeur voyage dans les constantes de vue,
en flottant 32 bits, sans quantification.

**Ce que cela demande.** Une ligne dans la bibliothèque de reconstruction de `014` : lire
`view.mip_bias_scale` et multiplier les dérivées. C'est la demande R-U4 (§13) ; elle ne change aucun
contrat de `014`, seulement le contenu d'une constante qu'il porte déjà.

**Gain contre l'app de référence.** Elle crée ou change un état d'échantillonneur à chaque variation
fine de fraction (spec TSR-F9, 1024 pas sur [−4 ; 4]) ; ici, **zéro** état, zéro allocation, aucune
quantification. Essai `mip_bias_creates_no_sampler` (compte des objets d'échantillonneur de `gpu`
avant et après cent changements de fraction : égal).

### 3.13 Le mouvement et l'enregistrement exact (EX-2, TSR-F5)

**La vitesse universelle est à `014`** (§3.15 de `014`) : écrite pour tous les pixels, avec le delta de
profondeur. Ce design ne la réécrit pas. Il fixe ses **conventions logiques** (§3.5) et en fait des
essais obligatoires.

**Les quatre erreurs d'enregistrement**, d'après Yu et Zhao, « Frozen History: When Temporal Losses
Stop Accumulation in Learned Real-Time Supersampling », arXiv 2610.15752, 2026-10-11 (résumé et
README lus le 2026-12-18, https://arxiv.org/abs/2610.15752, https://github.com/CV-AC/Frozen_history,
code MIT) : un apprentissage cache ces erreurs, un agrandisseur à règles les paie en flou. Chacune
devient un essai du contrat, joué sur le backend de référence et sur Metal :

| Erreur | Notre règle | Essai |
|--------|-------------|-------|
| 1. des vecteurs qui portent la gigue | le mouvement retire la gigue courante et celle d'avant | `motion_carries_no_jitter` : caméra et scène fixes, gigue active ; mouvement nul à 10⁻⁴ pixel de sortie près sur toute l'image |
| 2. un seul champ pour deux grilles | le mouvement est un champ continu en UV, lu à la position où on l'emploie : au centre du pixel de sortie pour l'historique, à la position avec gigue de l'échantillon pour le voisinage | `motion_is_read_where_it_is_used` : translation sous-pixel connue ; erreur de reprojection < 10⁻³ pixel de sortie |
| 3. une profondeur avec gigue (« jittered depth ») | **écart voulu, dit.** Frozen History corrige cette erreur en donnant une profondeur **sans** gigue (README : « Use unjittered depth for the registered geometry convention »). Notre profondeur est tramée par `014` avec la gigue : une profondeur sans gigue demanderait une seconde passe de profondeur. L'erreur visée est d'employer la profondeur comme si elle était sur la grille sans gigue ; ici, elle ne l'est jamais : un point se reconstruit avec l'inverse de la projection **avec** gigue (exact pour cet échantillon), la désocclusion compare des profondeurs aux positions vraies, et le réseau ne lit qu'un écart local de profondeur sur la grille de rendu, jamais reporté sur la grille de sortie. Le banc B14 compare au rejeu d'une profondeur sans gigue (deuxième tramage, banc seulement) ; un écart au-delà du bruit fait demander cette passe à `014` | `depth_is_rebuilt_with_the_jittered_inverse` : position reconstruite d'un plan connu, erreur < 10⁻⁵ de la distance ; B14 |
| 4. un chemin direct non recalé | l'échantillon courant entre dans le noyau à sa position vraie (centre de pixel de rendu plus gigue), jamais au centre du pixel de sortie | `samples_enter_at_their_true_position` : mire d'un damier fixe ; après convergence, écart au mode de référence sous le seuil de B1 |

**« Pas de vitesse » et « vitesse nulle »** (EX-2, INV-10). Le bit 5 des masques dit « mouvement
inconnu ». Une vitesse nulle encodée est une vraie vitesse nulle. Un pixel au mouvement inconnu (une
matière qui déplace ses sommets sans le dire, une animation dans le shader non déclarée) reçoit la
réactivité `upscale.motion_unknown.reactive` (défaut 0,8 ; à mesurer sur `ghost-resolve`).

**Aucun tampon de vecteurs à plus basse définition recalé par la gigue** (T-NON-5, brevet
US 12,657,655 : étude, partie 1, §3.3). Le mouvement est à la définition de rendu de l'image courante ;
aucune copie des vecteurs d'avant n'est gardée. Revue ciblée à chaque lot (§12).

### 3.14 L'historique : identité, propriétaire, format (EX-6, Q-8, EX-13)

**Propriétaire.** Tout historique de l'étage 1 et de l'étage 2 est un **historique du graphe**
(`012` §3.6, `history(name, desc, layers = 2)`). Le graphe le possède, le fait tourner, l'aliasse dans
le temps (`012` « L'alias des historiques dans le temps ») et ne fait pas avancer une couche dont tous
les écrivains sont sautés (demande R-R1 de `014`, reprise par ce design pour le gel, §3.19).

| Historique | Format | Étendue | Octets par pixel | Rôle |
|------------|--------|---------|------------------|------|
| `upscale.accum_color` | R11G11B10 flottant ; RGBA16F si `upscale.history.format = rgba16f` | sortie | 4 (8) | couleur opaque accumulée, pré-exposée |
| `upscale.accum_weight` | R8 normalisé | sortie | 1 | poids accumulé `Σw / w_cap` (§3.23) |
| `upscale.nearest_depth` | R32 flottant | rendu (capacité) | 4 | profondeur la plus proche du voisinage 3×3, pour la désocclusion de l'image suivante |

**Lisible par d'autres.** La couche d'avant de `accum_color` est donnée aux autres modules par la
poignée `previous_resolved`, lue à l'image suivante par les reflets d'écran de `lumiere-indirecte` (P10), seul lecteur (la passe `shading_rate` de `015` ne lit jamais l'image d'avant) (EX-13). Elle porte la couleur
**opaque** pré-exposée ; la pré-exposition d'avant est dans l'état d'exposition. Un agrandisseur de
fabricant écrit sa sortie dans une couleur gardée de même nom (§3.45) : le lecteur ne voit aucune
différence de forme.

**Identité.** `HistoryIdentity { name, format_version, layout_bits }`. `layout_bits` porte le format de
couleur et la présence du canal alpha (spec CL-7, CL-14). Toute différence coupe l'historique avec la
cause `format_changed`, annoncée par événement (EX-16).

**Changement d'étendue de sortie** (spec CL-5). L'accumulateur est en coordonnées normalisées : une
sortie qui change de taille sous la capacité garde l'historique (lecture bicubique à la nouvelle
grille) ; une sortie qui dépasse la capacité recompile (`012` §3.9) et coupe avec la cause
`resource_lost` : les couches neuves sont noires (`012` R1.29).

### 3.15 Les coupures : des causes uniques et observables (EX-7, Q-12, TSR-F7)

**Une seule notion.** Une **coupure** remet à zéro le poids accumulé d'une vue (et son indice de
gigue). Elle a **une cause**, une seule, choisie dans une liste fermée. Elle émet l'événement
`upscale.history_cut { view, cause, image }` et compte par cause dans `upscale.status`.

| Cause | Qui la pose | Quand | Délai |
|-------|-------------|-------|-------|
| `first_image` | le module | première image d'une vue, ou vue rouverte | aucun |
| `requested` | le jeu, la séquence, l'éditeur, un client : commande `upscale.history.cut` | à l'image suivante | aucun |
| `camera_jump` | le module, au point de service | l'angle entre deux caméras dépasse `upscale.cut.angle_fov_ratio` × champ de vision, ou le déplacement dépasse `upscale.cut.jump_m` | aucun : connu du processeur avant l'image |
| `mass_rejection` | la carte, sans relecture | la part de pixels rejetés à l'image N−1 dépasse `upscale.cut.reject_share` | une image ; la carte coupe l'image N ; le processeur l'apprend à la relecture (N + 2 ou N + 3) et remet alors l'indice de gigue à zéro (§3.11) par relecture et émet l'événement |
| `format_changed` | le module | identité d'historique changée (§3.14) | aucun |
| `method_changed` | le module | méthode effective d'une autre identité (§3.6) | aucun |
| `resource_lost` | le module | historique neuf du graphe, capacité dépassée, appareil perdu | aucun |

**La téléportation sans signal** (Q-12, DEC-324 : « signal explicite du jeu, plus détection quand une
grande part des pixels est rejetée »). Le jeu dit la coupure par `upscale.history.cut`. Si le jeu ne
dit rien, deux filets : le saut de caméra, connu du processeur ; puis la **part de pixels rejetés**,
comptée par la passe d'accumulation dans un mot de la carte (`reject_count`), lue par la même carte à
l'image suivante. Aucune lecture n'attend : la carte décide seule ; le processeur relit le compte plus
tard pour l'événement (`gpu.md` §3.21, lecture différée).

**Les mires jugent les deux sens.** `motion-reprojection` (lot `mires-rendu-mouvement` de `014`) joue
« un saut que le moteur ne doit pas lire comme une coupure » et « une vraie coupure » : la première ne
doit poser aucune coupure, la seconde au plus une image de retard (`upscale.cut.reject_share` réglé sur
ces deux cas, défaut 0,5 à mesurer).

**Les autres accumulations du moteur** (nuages, brouillard, lumière indirecte) **lisent** l'événement et
le compteur de coupure de la vue ; elles décident elles-mêmes. Un seul signal, plusieurs lecteurs : la
spec TSR-F7 voulait l'inverse.

### 3.16 L'origine du monde (EX-8, D12)

**Sans objet par construction.** Le renderer dessine relatif à la caméra, en deux flottants (`014`
§3.5) : aucun réancrage d'origine n'existe, donc aucune matrice d'avant à décaler. Le mouvement est
calculé par `014` avec la différence des positions de caméra **en 64 bits** (`t3dd_math::double`).
Essai `far_from_origin_motion_is_exact` : une scène à 10⁷ m de l'origine, caméra en translation
connue ; erreur du mouvement < 10⁻³ pixel de sortie. Le lot de mire « loin de l'origine » de `014`
(`mires-rendu-echelle`) le juge aussi en image.

### 3.17 Plusieurs vues, écran partagé (Q-11, spec CL-15)

**Une mémoire par joueur** (DEC-324 Q-11). Chaque vue a ses historiques, sa gigue, sa fraction, son
gel. Aucun partage.

| Événement | Effet |
|-----------|-------|
| une vue s'ajoute | ses historiques naissent noirs ; coupure `first_image` |
| une vue se retire | ses historiques sont rendus au graphe à la recompilation (hors de l'image) |
| la disposition change la taille d'une vue | historique gardé (coordonnées normalisées) ; la fraction effective et la longueur de gigue suivent, sans coupure (§3.11) |
| quatre vues de l'éditeur | quatre historiques ; chacune se fige seule (§3.19) : une vue immobile ne coûte rien pendant qu'une autre bouge |

Les vues d'une sortie gardent leurs propres textures (`014` §3.9) : aucune vue n'occupe un rectangle
d'une cible commune, donc aucune règle de placement par fraction haute n'est nécessaire.

### 3.18 L'exposition (spec CL-12)

L'historique garde une couleur **pré-exposée**. Quand la pré-exposition change, la passe
d'accumulation multiplie l'historique lu par `pré-exposition courante / pré-exposition d'avant`, lues
dans l'état d'exposition (§3.5) de la même image : aucune copie vers le processeur, aucun retard.
`024` produit cet état dans l'image (EX-15 de sa spec). Sans le module d'exposition, ce design lie un
tampon constant (1, 1, 1, 0), créé une fois par appareil. Un agrandisseur de fabricant reçoit la
pré-exposition et la texture d'exposition dans la forme qu'il attend (§3.50).

**Leçon D-33 de Trillion3D** (débordement des demi-flottants sans pré-exposition) : la couleur
d'entrée est déjà pré-exposée ; l'historique en R11G11B10 garde une marge (plus grande valeur
représentable 65 000 environ) ; l'essai `exposure_jump_keeps_the_history_in_range` fait sauter la
pré-exposition de 2¹⁰ et vérifie qu'aucun pixel n'atteint l'infini.

### 3.19 Converger puis geler : la scène immobile à coût nul (EX-14, Q-6, T-RND-50, TSR-F2)

**Le principe.** Une vue dont rien ne change accumule jusqu'à convergence, puis **se fige** : la gigue
s'arrête, le fait `jitter_frozen` passe à vrai, et l'interrupteur de vue de `014` (§3.17 de `014`)
éteint **toutes** ses passes, la section `Resolve` comprise. L'image gardée de la vue est relue par la
composition. La carte ne fait rien pour la vue.

**Ce qui est « rien ne change ».** Seulement des faits connus du processeur avant l'image (règle de
`014` §3.17 : aucun interrupteur sur un compte que seule la carte connaît) :

| Fait | Source |
|------|--------|
| les faits de vue de `014` (`scene_version`, `camera_version`, `late_version`, `settings_version`, `mesh_arrivals`, mobiles montrés) | `014` §3.17 |
| aucune matière animée par le temps n'est visible dans la scène | `015` : fait `animated_materials_present` (demande R-U5, §13) |
| l'exposition est posée : le temps écoulé depuis le dernier changement dépasse le temps de pose déclaré par `024` | `024` : fait `exposure_settle_images` (demande R-U6) ; absent, zéro |
| la méthode effective admet le gel | les agrandisseurs de fabricant ne l'admettent pas en P3 (§3.45) ; leur vue ne gèle pas |
| assez d'images accumulées depuis le dernier réveil | ce design : `upscale.freeze.after_images` (défaut `auto` = 2 × L(f), deux tours de gigue ; à mesurer sur B5) |

**Le réveil.** Dès qu'un fait change, le fait `jitter_frozen` repasse à faux à l'image suivante, la
gigue reprend à son indice, l'historique est intact (aucune coupure). Événements `upscale.frozen` et
`upscale.woken { cause }`.

**Pourquoi c'est juste.** Avec un enregistrement exact (§3.13), une image figée est **la même** que ce
que l'accumulation continue donnerait à convergence, à l'arrondi près : « l'oracle sans modèle montre
qu'un enregistrement exact rend le gel deux ordres de grandeur moins coûteux sur les pixels fixes »
(Frozen History, résumé lu le 2026-12-18). Le gel ne perd donc rien. Il supprime aussi la leçon D-35 de
Trillion3D (« image fixe jamais calme », un historique arrêté à 1/16 d'une image) : une image figée est
exactement calme.

**Essais.** `still_view_submits_none_of_its_passes` de `014` (zéro passe soumise), étendu à la section
`Resolve` ; `frozen_image_equals_converged_image` (écart FLIP entre l'image figée et 64 images
d'accumulation continue de plus : sous le seuil de B1) ; banc B5 (ms et énergie, figé contre continu).

### 3.20 La pause

La pause du monde (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ne change aucun fait de vue : la vue se fige comme une scène immobile,
après convergence. **Coût en pause : nul** dès la convergence. L'app de référence fige l'historique mais
garde toutes ses passes (spec CL-8, TSR-F2). Une caméra libre de débogage pendant la pause fait bouger la
caméra : la vue tourne, ce qui est voulu.

### 3.20 bis Face à Unreal, pour cette partie

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| longueur de gigue portée au nombre premier suivant (spec §4, étape 5) | longueur impaire : première avec toute puissance de deux, plus courte | convergence plus rapide d'environ 15 % à 50 % de fraction (33 contre 37 : calcul), même absence de cohérence | B1 (`fine-detail-flicker`) |
| remise à zéro de la gigue et période minimale de huit images entre deux fractions (INV-12, CL-6) | suite progressive : l'indice continue ; la gigue n'impose aucune période | la résolution dynamique suit le budget dès l'image suivante | B11 ; `jitter_stays_well_spread_across_a_fraction_change` |
| un état d'échantillonneur par valeur de biais, 1024 pas (TSR-F9) | biais appliqué aux dérivées exactes : aucun état | zéro allocation, aucune quantification | `mip_bias_creates_no_sampler` |
| vitesse écrite par les seuls objets mobiles, seuil lié au flou de mouvement (TSR-F5) | vitesse universelle de `014`, quatre essais d'enregistrement, bit « mouvement inconnu » | moins de fantômes ; le flou n'influe pas sur l'agrandissement | `motion-reprojection`, `ghost-resolve` ; essais du §3.13 |
| sept signaux d'invalidation distincts, règles à part par effet (TSR-F7) | une coupure, une cause dans une liste fermée, un événement, un compteur | chaque coupure se lit et se compte | `every_cut_has_one_cause_and_one_event` |
| téléport sous le seuil (75°, 10 000 cm) : fantôme (CL-3) | seuil relatif au champ de vision, plus la part de pixels rejetés décidée par la carte | un saut se coupe au plus une image après | `motion-reprojection` (saut non coupé, vraie coupure) |
| décalage des matrices d'avant au réancrage d'origine (CL-4) | aucun réancrage : rendu relatif à la caméra en 64 bits | aucun cas à traiter | `far_from_origin_motion_is_exact` |
| en pause, historique figé mais toutes les passes tournent (CL-8) | convergence puis gel : aucune passe | coût de carte nul au repos (C-5) | B5 ; `still_view_submits_none_of_its_passes` |
| un historique de guide, de moiré et de couverture en plus de la couleur (spec §7) | couleur et poids seulement | mémoire (§6) | B17 |

### 3.20 ter Ce que chaque passe déclare aux mires (règle R4 de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`)

`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (décision 001-3, demande à `upscaling.md`) exige que chaque passe qui garde une histoire
**déclare** ses images d'histoire, ses images pour suivre un mobile et ses images d'oubli. La mire
vérifie que la valeur déclarée est tenue. Ce design les déclare par une fonction pure de ses réglages
(`TemporalProfile`, §4), lue par la commande `upscale.status` :

| Valeur déclarée | Règle | Exemple (w_cap = 16, f = 0,5, s = 8) |
|-----------------|-------|---------------------------------------|
| images d'histoire | `ceil(w_cap / w_moyen)`, w_moyen = poids moyen d'une image neuve sur un pixel de sortie, calculé du noyau et de `f` | de l'ordre de 16 à 64 (calcul au lot L2, publié) |
| images pour suivre un mobile | **0** : la position vient du mouvement de l'image courante ; aucune image de retard (recommandation « zéro pour suivre » de `mires.md` §13.3) | 0 |
| images d'oubli après une découverte | images pour que le poids d'un pixel découvert dépasse la moitié de `w_cap` | de l'ordre de 4 à 8 (à mesurer, mire `ghost-resolve`) |
| images d'oubli sous rejet franc | 1 : un rejet total remet le poids à zéro dans l'image | 1 |
| images avant le gel | `upscale.freeze.after_images` | 2 × L(f) = 66 |

Le mutant rouge de chaque mire (règle R7 de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`) est fourni par le lot qui livre la passe :
- `ghost-resolve` : un mutant qui oublie le rejet par profondeur doit laisser une traînée mesurée ;
- `motion-reprojection` : un mutant qui laisse la gigue dans le mouvement doit faire échouer
  `motion_carries_no_jitter` et la mire ;
- `fine-detail-flicker` : un mutant qui fige le poids à 1 (aucune accumulation) doit faire monter la
  part qui scintille au-dessus du seuil.

### 3.20 quater Les essais de cette partie, en un coup d'œil

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `jitter_sequence_is_centred_and_low_discrepancy` | moyenne de la suite à 10⁻³ près de zéro ; discrépance sous celle d'un tirage uniforme de même taille | L1 |
| `jitter_length_is_odd_and_follows_the_fraction` | `L(f)` impair, croissant quand `f` baisse | L1 |
| `jitter_stays_well_spread_across_a_fraction_change` | §3.11 | L1 |
| `capture_view_borrows_the_index_without_moving_it` | CL-15 de la spec | L1 |
| `mip_bias_creates_no_sampler` | §3.12 | L1 |
| `motion_carries_no_jitter`, `motion_is_read_where_it_is_used`, `depth_is_rebuilt_with_the_jittered_inverse`, `samples_enter_at_their_true_position` | §3.13 | L2 |
| `every_cut_has_one_cause_and_one_event` | §3.15 | L3 |
| `mass_rejection_cuts_without_a_readback_wait` | la carte coupe seule ; aucune attente du processeur (compte des attentes de `gpu` : zéro) | L2 |
| `mass_rejection_resets_the_jitter_index_at_the_first_image_after_the_readback` | §3.11, « Remise à zéro » | L3 |
| `far_from_origin_motion_is_exact` | §3.16 | L2 |
| `a_new_view_starts_black_and_the_others_keep_their_history` | §3.17 | L3 |
| `exposure_jump_keeps_the_history_in_range` | §3.18 | L2 |
| `frozen_image_equals_converged_image`, `frozen_view_wakes_on_each_fact` | §3.19 | L3 |
| `pause_costs_nothing_after_convergence` | §3.20 | L3 |

**Réglages de cette partie** (table complète, bornes et valeurs par niveau : partie 8, §9) :
`upscale.jitter.sequence`, `upscale.jitter.samples_per_pixel`, `upscale.view.jitter_source`,
`upscale.mip_bias.offset`, `upscale.mip_bias.min`, `upscale.motion_unknown.reactive`,
`upscale.history.format`, `upscale.cut.angle_fov_ratio`, `upscale.cut.jump_m`,
`upscale.cut.reject_share`, `upscale.freeze.enabled`, `upscale.freeze.after_images`.
