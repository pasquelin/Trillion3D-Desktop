# Image temporelle — 3.29 à 3.36 L'agrandisseur appris, étage 2 (partie 4/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

### 3.29 Le principe : un décideur appris sur le même accumulateur (T-RND-42)

**Méthode `learned`, même identité d'historique que `accumulate`.**

L'étage 2 ne fabrique **pas** de pixels. Il remplace les **règles écrites** de l'étage 1 par des
**décisions apprises**, pixel par pixel :

| Décision | Étage 1 (règle écrite, §3.23) | Étage 2 (réseau) |
|----------|-------------------------------|------------------|
| forme du noyau | gaussienne ronde, largeur `σ(p)` tirée du poids | **gaussienne elliptique**, trois paramètres par pixel de rendu |
| confiance d'un échantillon neuf | `1/(1 + L)` | `ρ ∈ [0, 1]`, multiplie le poids de l'échantillon |
| part d'historique gardée | `1 − r` (écrêtage) × réactivité | `κ ∈ [0, 1]`, multiplie le poids d'historique |

Le **mélange reste un calcul explicite** : la passe `upscale_accumulate` de l'étage 1, la même, lit
ces décisions au lieu de les calculer. Le passage de `accumulate` à `learned` ne coupe pas
l'historique : même couleur, même poids, même identité.

**Sources.** Deux fournisseurs indépendants ont convergé vers un réseau qui prédit un **noyau** et
laisse le mélange au calcul classique :

- Sony, « Upgrading PSSR on PlayStation 5 Pro », SIGGRAPH 2026, *Advances in Real-Time Rendering*,
  notes de l'orateur (étude, partie 4, §2.1, [S48]) : réseau qui prédit des **poids de mélange** ;
  filtre **gaussien elliptique à trois sorties**, appliqué dans l'espace d'entrée ; entrée en
  **luminance et distance de chrominance** ; environ 90 % des paramètres à 540p ou moins ;
  entraînement ramené de quatre mois de GPU à moins d'une semaine.
- Arm, « Neural Super Sampling » (étude, partie 4, §2.2, [S53]) : réseau qui prédit un noyau, code MIT.

**Pourquoi c'est plus sûr qu'un réseau de couleur.** Un réseau qui prédit la couleur peut inventer.
Ici, la sortie est une **moyenne à poids positifs** d'échantillons rendus et de l'historique : elle
reste dans leur **enveloppe convexe** (§3.32). Le moteur ne contient aucun agrandisseur génératif
(DEC-327 : « aucun module qui invente du contenu en P3 »).

### 3.30 Aucune mémoire cachée : l'autre solution que demande DEC-327

**La règle.** Le réseau **n'a pas d'état**. Aucune carte de caractéristiques qu'il produit n'est
déformée par le mouvement puis redonnée au réseau à l'image suivante. DEC-327 écarte la variante
couverte par le brevet d'Arm US 12,211,183 (revendication 1 : une carte de caractéristiques produite
par le réseau, déformée par les vecteurs de mouvement, redonnée au réseau avec l'entrée suivante ;
étude, partie 4, §3) et demande « une autre solution pour faire mieux ».

**L'autre solution : une mémoire explicite et lisible.** Tout ce que le réseau sait du passé vient de
**l'historique de sortie**, calculé par l'arithmétique de l'accumulateur, jamais par le réseau :

| Ce que le réseau lit du passé | D'où | Qui l'a calculé |
|-------------------------------|------|-----------------|
| luminance de l'historique, relue à la position d'avant de chaque échantillon | `accum_color` d'avant | le mélange explicite (§3.23) |
| distance de chrominance entre l'échantillon et l'historique (|ΔCo|, |ΔCg|) | idem | idem |
| poids accumulé `W_h / w_cap` | `accum_weight` d'avant | idem |

**Pourquoi c'est mieux, et ce que dit la recherche.** Frozen History (Yu et Zhao, arXiv 2610.15752,
résumé lu le 2026-12-18) : « with a small temporal weight and a normalised sample accumulator, a plain
registered network improves the best published QRISP PSNR by 0.34 to 0.62 dB ». Leur réseau garde aussi
un état récurrent à basse définition (README : « the low-resolution recurrent state follows the moving
sample lattice ») ; **nous ne le prenons pas**. Le gain que nous visons vient de leurs deux autres
points, que nous prenons : l'**accumulateur normalisé** et l'**enregistrement exact** (§3.13). Ce que
coûte l'absence d'état caché est **à mesurer** (banc B13, §12) : qualité du réseau sans état contre
l'étage 1 et contre MetalFX. Rien ne prouve d'avance l'égalité avec un réseau à état ; c'est dit.

**Le poids accumulé est-il une « carte de caractéristiques » ?** Il est calculé par l'arithmétique du
mélange à partir des sorties du réseau. Ce design le **donne** au réseau comme entrée. Pour ne rien
laisser au doute, **deux variantes sont écrites et mesurées** (DEC-336) : `upscale.learned.reads_weight`
vrai ou faux ; **défaut : faux**. Le banc B13 les compare ; **on garde la meilleure qui évite les brevets** (DEC-336,
DEC-332) : si le conseil en propriété industrielle juge la lecture trop proche de la revendication,
la variante « faux » est gardée, quel que soit le banc. Le conseil lit la question avant la sortie
commerciale (DEC-163).

### 3.31 Le réseau (`upscale_decide`)

**Entrées, par pixel de rendu** (10 canaux, normalisés dans la passe, aucune donnée de plus) :

| Canal | Valeur |
|-------|--------|
| 1 | luminance de l'échantillon courant, en `log2(1 + L)` |
| 2 | luminance de l'historique relu à la position d'avant de l'échantillon, même codage |
| 3, 4 | distance de chrominance |ΔCo|, |ΔCg| (PSSR 2 : couleur relative, pas absolue) |
| 5 | poids accumulé relu (si `reads_weight`) |
| 6 | écart de profondeur maximal du 3 × 3, rapporté à l'empreinte du pixel |
| 7 | longueur du mouvement dilaté, en pixels de sortie |
| 8 | réactivité (bits 0 à 3) |
| 9 | drapeaux découvert ou hors écran (un seul canal, 0 ou 1) |
| 10 | objet fin (0 ou 1, toujours 0 au niveau bas) |

**Aucune entrée de gigue par pixel.** La gigue n'entre que dans le noyau du mélange, par la distance
de l'échantillon au centre du pixel de sortie (Karis 2014 ; Yang 2020 §5.1). Ainsi aucune valeur
« décalage de gigue agrandi » n'est portée par pixel de sortie (règle 4 de l'étude, partie 4, §3, face
au brevet d'Arm US 12,711,576).

**Sorties, par pixel de rendu** (5 canaux) : trois paramètres du noyau elliptique (la matrice inverse
de covariance, écrite par sa décomposition de Cholesky, positive par construction), `ρ` et `κ` (sortie
sigmoïde). Écrites dans `upscale.decisions` : RGBA8 normalisé + R8 normalisé, définition de rendu,
transitoire. Les bornes des paramètres du noyau sont des réglages (`upscale.learned.kernel_min_px`,
`kernel_max_px`).

**Forme, proposée comme point de départ** (aucune source ne donne ces largeurs ; **à mesurer** par B1
à B3) :

```text
rendu  : conv 3×3 (10 → c1), ReLU                       ← peu de travail à pleine définition
½      : conv 3×3 pas 2 (c1 → c2), ReLU ; conv 3×3 (c2 → c2), ReLU
¼      : conv 3×3 pas 2 (c2 → c3), ReLU ; 2 × conv 3×3 (c3 → c3), ReLU   ← l'essentiel des paramètres
½      : agrandissement ×2 (plus proche) + saut additif ; conv 3×3 (c3 → c2), ReLU
rendu  : agrandissement ×2 + saut ; conv 1×1 (c2 → 5)
tailles : S (c1, c2, c3) = (8, 16, 24) ; M = (16, 24, 32) ; L = (24, 32, 48)
```

L'essentiel des paramètres tourne au quart de la définition de rendu : à 4K de sortie et fraction 0,5,
à 480 × 270 environ (calcul), soit sous 540p comme PSSR 2 ([S48]).

**Ordres de grandeur** (calcul sur la forme ci-dessus, poids sans biais ; rendu 1920 × 1080, soit 4K de
sortie à la fraction 0,5 ; **aucune mesure**) :

| Taille | Paramètres | Part des paramètres au quart | Multiplications-additions par image |
|--------|------------|------------------------------|-------------------------------------|
| S | environ 21 500 | environ 64 % | environ 7,0 × 10⁹ |
| M | environ 44 000 | environ 58 % | environ 14,6 × 10⁹ |
| L | environ 85 000 | environ 65 % | environ 27,5 × 10⁹ |

Les paramètres sont surtout au quart, comme le veut PSSR 2 ; le **calcul**, lui, est surtout à pleine
définition et à la moitié, parce que ces étages ont plus de pixels. Le banc B2 dit si la première
couche doit passer à la moitié de la définition (une variante écrite, `upscale.learned.first_layer_half`).

**Coût visé.** Repère extérieur, autre matériel : le réseau S de Qualcomm (convolutions 3×3, peu de
canaux) coûte environ 1,08 ms à 1080p de sortie sur RTX 3090 en FP16 (étude, partie 2, §4.3, [S19]).
Notre cible : le **décideur S, à 4K de sortie et fraction 0,5, sous 1 ms** sur une carte à unités
matricielles. **Aucune mesure avant B2 et B3.**

### 3.32 La garantie de l'enveloppe convexe (T5 de l'étude, B15)

Par construction, la couleur écrite est `o = (a_h × h' + Σ a_s c_s) / (a_h + Σ a_s)` avec tous les poids
≥ 0 (§3.23) : `o` est dans l'enveloppe convexe de `{h'} ∪ {c_s}`. `h'` est lui-même une couleur
d'historique, écrêtée ou non. Le réseau ne règle que des poids ; il ne peut donc pas sortir de cette
enveloppe, quoi qu'il ait appris.

**Essai par propriété** `output_stays_in_the_convex_hull` : sur 10⁶ pixels tirés de scènes d'essai,
chaque composante de `o` est entre le minimum et le maximum des composantes de `{h'} ∪ {c_s}`, à
l'arrondi du format près ; une seule violation fait échouer l'essai. Joué pour chaque jeu de poids
chargé (banc B15 : compte des violations, cible zéro).

**Le garde-fou de l'écrêtage.** `upscale.learned.keep_clip` (défaut vrai) garde l'écrêtage de la boîte
min/max de l'étage 1 après la décision `κ`. B4 et B13 disent s'il faut le garder.

### 3.33 Trois chemins de multiplication, les mêmes poids (T-RND-45, DEC-142)

| Chemin (`upscale.learned.path`) | Capacité | Calcul | Plateformes |
|---------------------------------|----------|--------|-------------|
| `matrix` | `cooperative_matrix` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) | convolutions en produits de matrices entières 8 bits, ou 16 bits flottants si l'appareil n'a que ce type (types lus sur l'appareil) | D3D12 (modèle de shader à matrices), Vulkan (`VK_KHR_cooperative_matrix`), Metal (`tensor` en Metal 4, puis `simdgroup_matrix`) |
| `int8_dot` | `int8_dot` (demande G-U1) | produit scalaire de quatre entiers 8 bits empaquetés, accumulé en 32 bits | D3D12 (modèle 6.4), Vulkan (produit scalaire entier) ; Metal : bloqué (aucune instruction) |
| `plain` | aucune | flottants 16 bits si `float16`, sinon 32 bits | partout |
| `auto` (défaut) | — | le plus rapide des chemins présents, mesuré par `upscale.learned.calibrate` au premier lancement sur l'appareil, gardé dans le cache de l'appareil | — |

**Mêmes poids partout.** Les poids sont entiers 8 bits, une échelle flottante par canal de sortie ; le
chemin `plain` les convertit à la lecture. L'essai `three_paths_give_the_same_decisions` compare les
décisions des trois chemins sur un même lot d'entrées : écart au plus d'un pas de quantification. Les
trois chemins sont **compilés et validés à chaque contrôle**, même sans le matériel (DEC-142 (3)) : la
validation se fait sur le backend de référence.

**Écrits par nous, en Slang, une seule fois pour tout le moteur.** Les noyaux des trois chemins vivent
dans le module Slang commun `t3dd_matmul.slang` (`crates/t3dd_shader_build/shaders/`, lot L13), que
l'inférence par lots de l'animation (`019`) importe aussi (demande de `019`, accordée, §13.3 bis).
Aucun moteur d'inférence tiers dans le jeu. wgpu 30.0.0 a ajouté le
produit de matrices coopératives de Metal en f16 vers f32 (étude, partie 4, §2.8, [S66]) : c'est un
signe que la voie Metal existe ; ce moteur passe par sa propre couche `gpu`, donc par la ligne
`cooperative_matrix` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`. **Non vérifié** : ce que Slang 2026.24 expose des matrices
coopératives sur chaque API ; le lot L13 le vérifie avant tout code.

### 3.34 Le fichier des poids

| Champ | Contenu |
|-------|---------|
| en-tête | signature du format, version, taille (S, M, L), forme des couches, échelles de normalisation des entrées |
| poids | entiers 8 bits, alignés sur 16 octets par couche |
| échelles | un flottant 32 bits par canal de sortie de chaque couche |
| empreinte | hachage du contenu (`t3dd_collections::ContentHash`), lu par `upscale.learned.info` |
| provenance | identifiant du jeu de données, du protocole et du commit de l'outil qui l'a produit |

Lu **sans désérialisation** (D13), par un travail de fond au chargement du module (comme un paquet de
shaders, `013` §4 `begin_package_load`), jamais dans l'image. Un fichier invalide est refusé avec sa
raison (`upscale.weights_invalid`) ; la méthode `learned` est alors bloquée et dite, la vue prend
`accumulate`. Les poids par défaut sont livrés avec le module ; un projet peut charger les siens
(`upscale.learned.load`).

### 3.35 Les données et l'entraînement (DEC-165, T-RND-46)

**Les données viennent du moteur** (DEC-165). Chaque séquence est rendue deux fois :

| Rendu | Comment | Ce qui est gardé |
|-------|---------|------------------|
| entrée | la vue normale, gigue de §3.11, fraction tirée dans [0,33 ; 1], biais de détail de §3.12 | couleur pré-exposée, profondeur, mouvement, masques, couche transparente, gigue, exposition, coupures |
| cible | le mode de référence de `014` (§3.19 de `014`), à la définition de sortie, `N` échantillons décalés (argument `samples` de `render.reference.render`, que la capture remplit avec `upscale.dataset.reference_samples`, défaut 64, à mesurer : écart FLIP entre `N` et `2N` sous un seuil) | couleur linéaire pré-exposée |

**La capture** est une commande (`upscale.dataset.capture`), jouée sur une suite de caméras
enregistrée (rejeu, PIL-8). Les fichiers sont écrits hors de l'image par un travail de fond. Les
scènes : nos scènes d'essai, niveaux de démonstration, scènes générées, assets sous licence libre
vérifiée ; **jamais des images d'autres jeux** (DEC-165).

**L'entraînement** se fait par l'outil `t3dd_upscale_train`, **en Rust** (règle « tout en Rust »), sur
un GPU loué le moment venu (DEC-165). Protocole écrit par le lot L12 :

| Point | Choix | Source |
|-------|-------|--------|
| le réseau apprend dans la boucle | l'accumulateur explicite et le mélange sont **dans le graphe d'entraînement** : la perte porte sur la couleur mélangée, pas sur les décisions | Frozen History, README (« registered network with a normalized sample accumulator ») |
| perte | L1 sur la couleur, puis une part perceptuelle (SSIM) | Mercier et coll., ICCV 2023 (étude, [S19]) |
| perte temporelle | petite : poids 0,05 | Frozen History, README : « The final QRISP configurations use a temporal weight of 0.05 » ; un poids fort fige l'historique et perd 0,7 à 0,9 dB sur les images fixes |
| enregistrement | les quatre règles de §3.13, vérifiées sur les données avant l'entraînement | Frozen History |
| quantification | entraînement conscient de la quantification vers 8 bits | étude, R6 ; Arm Model Gym (QAT et PTQ, [S24]) |
| mesures de validation | FLIP en Rust (`measure` de `mires`), part qui scintille, PSNR ; ColorVideoVDP lancé à part comme outil de contrôle (règle de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` sur les outils tiers) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` §8, §10 |

**Bibliothèque d'apprentissage.** Deux candidates en Rust, lues sur crates.io le 2026-12-18 : `burn`
0.22.1 (MIT OR Apache-2.0, 2026-11-30) et `candle-core` 0.11.1 (MIT OR Apache-2.0, 2026-10-31). Choix
au lot L12 sur trois critères (DEC-102) : entraînement conscient de la quantification offert ou non,
vitesse mesurée sur la carte louée, coût d'un changement. **La licence de toute la chaîne, options
retenues comprises, est contrôlée par `tools/check.sh deny` avant tout code du lot** ; un paquet hors
liste blanche bloque le lot et remonte au mainteneur. L'outil n'entre dans aucun jeu.

### 3.35 bis Le jeu de données : forme, volume, rangement

| Point | Choix | Raison |
|-------|-------|--------|
| unité | une **séquence** : une scène, une suite de caméras, `upscale.dataset.images` images (défaut 120) | l'accumulation s'apprend sur des suites, pas sur des images seules |
| coupures | chaque séquence commence par une coupure ; des coupures tirées au hasard y sont ajoutées | le réseau apprend le remplissage d'un historique vide |
| fractions | une fraction par séquence, tirée dans [0,33 ; 1] | un seul réseau pour toutes les fractions |
| format des fichiers | une image par fichier et par plan, demi-flottants sans perte, plus un fichier de description par séquence (gigue, matrices, exposition, coupures) | lu par l'outil sans conversion |
| volume | à 1080p de sortie et fraction 0,5 : environ 30 Mo par image d'entrée et de cible (calcul : 8 plans de demi-flottants) ; 120 images × 100 séquences ≈ 360 Go | à confirmer par B12 ; le disque de la machine est limité (DEC-131) : la capture écrit sur un disque désigné par `upscale.dataset.path` et ne garde rien dans le dépôt |
| répartition | 80 % entraînement, 10 % validation, 10 % essai, par scène (aucune scène dans deux parts) | mesure honnête de la généralisation |
| licence | une fiche par scène : origine, licence vérifiée, date | DEC-165 |
| nettoyage | les fichiers d'une capture finie sont supprimés quand l'entraînement qui les lit est fini (DEC-131) ; la commande `upscale.dataset.list` montre ce qui reste | rien ne traîne |

Le banc B12 (§12) mesure le temps et la mémoire d'entraînement d'un réseau S sur une carte louée, et
dit si le volume ci-dessus suffit (courbe de la perte de validation contre le nombre de séquences).

### 3.36 Les brevets : jamais la technique brevetée, toujours une autre voie (DEC-332)

**Règle du mainteneur** (DEC-332, 2026-12-18) : « on doit jamais utiliser le code breveté mais on peut
se baser dessus pour faire mieux, il y a toujours une solution ». Chaque ligne dit donc ce qui ne
s'écrit pas **et** l'autre voie que ce design prend à la place.

| Règle | Brevet | Autre voie, dans ce design | Source |
|-------|--------|----------------------------|--------|
| aucun rejet par moyenne ± écart-type de couleur | US 10,116,916 (NVIDIA) | boîte min/max YCoCg du voisinage, citée comme art antérieur par le brevet lui-même, avec écrêtage continu ; tests de géométrie ; décision apprise `κ` (§3.23, §3.31) | étude partie 1 §3.1 ; T-NON-5 |
| aucun tampon de vecteurs d'avant à plus basse définition, agrandi et recalé | US 12,657,655 (NVIDIA) | le mouvement de l'image courante seule, à la définition de rendu, lu en UV au point d'emploi (§3.13) ; aucun vecteur d'avant gardé | étude partie 1 §3.3 ; T-NON-5 |
| aucune carte de caractéristiques du réseau déformée puis redonnée au réseau | US 12,211,183 (Arm), US 11,367,165 (Meta) | réseau sans état ; mémoire explicite : la couleur de sortie et le poids de l'accumulateur, calculés par l'arithmétique (§3.30), avec la variante sans lecture du poids (DEC-336) | étude partie 4 §3 ; DEC-327 |
| aucun placement des échantillons dans des pixels de sortie portant un « vecteur de gigue agrandi » | US 12,711,576 (Arm). Revendication 1, lue le 2026-12-18 sur Google Patents : obtenir une image basse définition dont les valeurs sont décalées des centres de pixel par des vecteurs de gigue ; **placer** ces valeurs dans des pixels d'une image de plus haute définition d'après la gigue, ces pixels portant un « vecteur de gigue agrandi » (écart entre la place et le centre du pixel de sortie) | **collecte, jamais placement** : aucun échantillon n'est écrit dans un pixel de sortie ; aucune image creuse ; aucun vecteur n'est gardé par pixel de sortie. Chaque pixel de sortie lit les 3 × 3 échantillons de son voisinage et les pèse par un noyau continu de leur distance (Karis 2014 ; Yang 2020 §5.1), calculée et oubliée dans le même fil ; un échantillon compte pour tous les pixels de son noyau. Aucune entrée de gigue au réseau (§3.31) | Google Patents, US12711576B2, revendications 1 à 20 ; étude partie 4 §3 |
| aucun débruitage de composantes de lumière qui garde la gigue pour l'agrandir ensuite | US 12,749,148 (Arm). Revendication 1, lue le 2026-12-18 sur Google Patents : projeter des composantes de lumière sur les pixels d'une image rendue, décalées par la gigue ; les débruiter **en gardant** les vecteurs de gigue ; puis agrandir ou lisser dans le temps l'image débruitée **avec** ces vecteurs | l'agrandisseur ne reçoit **qu'une couleur composée** (§3.5), jamais des composantes de lumière séparées ; il ne reçoit aucune image débruitée « avec sa gigue gardée » : toute lumière débruitée est composée dans la couleur de scène par son propre design avant `Resolve` ; l'agrandisseur-débruiteur commun reste hors de ce design (P10, T-RND-19) et devra prendre la même voie | Google Patents, US12749148B2, revendication 1 ; étude partie 4 §3 |
| aucune génération d'images par plongement prédit | US 12,749,147 (Sony) | hors de ce design (§3.51) ; seules des entrées sont publiées ; l'extrapolation sans réseau n'est essayée qu'au banc B16 (DEC-327) | étude partie 4 §3, règle 3 |
| aucune génération à vecteurs « vers l'avant » ni masques binaires à poids imposés | brevets de T-NON-4 | vecteurs « vers l'arrière » du jeu publiés dans `FrameGenInputs` (§3.51) ; le générateur est d'un autre design | T-NON-4 ; DEC-167 |

Le code fuité de FSR 4 peut être lu pour comprendre un principe, **jamais copié** (DEC-327). Aucun lot
de ce design n'en a besoin ; un lot qui le lirait le dit dans son rapport.

Le conseil en propriété industrielle relit ces brevets avant la sortie commerciale (DEC-163). Ce n'est
pas un avis juridique.

### 3.36 ter La calibration au premier lancement

`upscale.learned.calibrate` choisit le chemin et la taille sur l'appareil. Elle ne tourne **jamais dans
une image de jeu** : au premier lancement du module sur un appareil inconnu, dans un travail de fond,
sur une image d'essai interne, puis à la demande.

| Étape | Contenu |
|-------|---------|
| 1 | lire les capacités (`cooperative_matrix`, `int8_dot`, `float16`) ; la liste des chemins présents |
| 2 | pour chaque chemin présent et chaque taille, lancer `upscale_decide` sur une entrée d'essai à la définition de rendu de la vue principale, `upscale.learned.calibrate_runs` fois (défaut 16) |
| 3 | garder la médiane du temps de carte par chemin et taille (mesure par portées de `gpu`) |
| 4 | chemin retenu : le plus rapide ; taille retenue : la plus grande dont le temps tient sous `upscale.learned.budget_ms` (défaut `auto` = 10 % de la période de l'écran, à mesurer) |
| 5 | écrire le résultat dans le cache de l'appareil (empreinte de l'appareil, du pilote et des poids) ; lisible par `upscale.learned.info` |

Un pilote neuf ou des poids neufs refont la calibration. Sans mesure du temps de carte (`timing`
absent), le chemin suit l'ordre `matrix`, `int8_dot`, `plain` et la taille S.

### 3.36 quater Ce qui décide d'allumer l'étage 2 par défaut

L'étage 2 reste éteint par défaut (§3.4) jusqu'à ce que les bancs parlent. La règle, écrite d'avance
pour que le choix ne soit pas une opinion :

| Condition | Mesure | Seuil |
|-----------|--------|-------|
| plus beau | FLIP moyen contre le mode de référence, sur les scènes de B1, fractions 8/16 et 11/16 | plus bas que l'étage 1 au-delà de deux fois le bruit (règle de bruit DEC-103) |
| plus stable | part qui scintille sur `fine-detail-flicker` | au plus celle de l'étage 1 |
| sans traînée de plus | résidu de traînée sur `ghost-resolve` | au plus celui de l'étage 1 |
| tenable | temps de `upscale_decide` sur l'appareil | sous `upscale.learned.budget_ms` |
| sûr | violations de l'enveloppe convexe (B15) | zéro |

Les quatre premières lignes se jugent **par palier de capacités** (avec matrices, avec produit
scalaire, sans rien), jamais par nom de machine (DEC-148). Le rapport du lot L13 publie la table ; le
mainteneur valide le nouveau défaut.

### 3.36 quinquies Les essais de cette partie

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `output_stays_in_the_convex_hull` | §3.32 | L13 |
| `three_paths_give_the_same_decisions` | §3.33 | L13 |
| `switching_stage_keeps_the_history` | passer de `accumulate` à `learned` et retour ne coupe pas | L13 |
| `network_has_no_hidden_state` | deux lancements sur les mêmes entrées donnent les mêmes décisions, quel que soit le passé ; aucune ressource du réseau n'est un historique du graphe (revue du graphe compilé) | L13 |
| `weights_file_is_read_without_copy` | lecture sans désérialisation, aucune allocation à l'image | L13 |
| `bad_weights_fall_back_to_accumulate` | fichier invalide : refus dit, vue sur `accumulate` | L13 |
| `dataset_capture_runs_off_the_image` | aucune écriture de fichier dans l'image ; compte des attentes : zéro | L11 |
| `dataset_targets_are_the_reference_mode` | la cible vient de `render.reference.render` | L11 |
| `training_uses_the_same_mix_as_the_engine` | l'outil et la passe donnent la même couleur pour les mêmes décisions, à l'arrondi près | L12 |

### 3.36 bis Face à Unreal, pour cette partie

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| rejet par une chaîne fixe d'opérateurs 3 × 3, réglée à la main par plus de quarante variables (spec TSR-F8, §4 étape 10.e) | décisions apprises sur nos scènes, trois sorties de noyau et deux poids | moins de fantômes et de scintillement sans réglage à la main ; qualité à 2× et 3× | B1 (FLIP, part qui scintille), B13 |
| aucun réseau dans TSR ; les réseaux des fabricants arrivent par greffons (DLSS, FSR, XeSS, NSS : étude partie 4 §2.2) | un réseau à nous sur **tous** les matériels, trois chemins, mêmes poids | qualité de réseau sans dépendre d'un fabricant | B1, B3 |
| — | garantie d'enveloppe convexe, prouvée par essai sur chaque jeu de poids | aucune image inventée | B15 |
| — | l'étage 2 garde l'historique de l'étage 1 : changer d'étage ne coupe rien | bascule à chaud selon le budget | `switching_stage_keeps_the_history` |
