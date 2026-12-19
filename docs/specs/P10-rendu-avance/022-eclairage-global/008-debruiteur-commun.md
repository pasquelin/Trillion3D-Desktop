# Éclairage global — 3.28 à 3.33 : le débruiteur commun (partie 4/6)
Index : [Sommaire et validation](004-eclairage-global-sommaire-et-validation.md)

### 3.28 Le cadre commun (DEC-303 (4), Q-16, MEG-F4)

**La décision.** Un cadre commun calcule **une fois par vue** ce que tous les signaux partagent ; des
**modes**, un par signal, filtrent chacun leur signal. Un mode dont le signal n'est pas calculé à
cette image ne tourne pas, et ne coûte rien. Unreal a trois débruiteurs séparés (indirect, reflets,
lumières nombreuses), chacun avec ses seuils (MEG-F4).

**Le seul cadre du moteur, dans une crate partagée.** Ce design possède le **seul** cadre de
débruitage (DEC-303 (4)). `denoise_common`, les modes et `shaders/denoise.slang` vivent dans la crate
`t3dd_denoise` (couche 3), dont `022` est le propriétaire. `t3dd_gi`, `025` et `375` en dépendent ;
aucun n'écrit un autre débruiteur. Un seul espace de réglages : `gi.denoise.*`, déclaré par
`t3dd_denoise`. Un seul module : `gi_denoise` (§3.5 de `005`).

**Le nœud commun** `denoise_common`, à la taille de rendu :

| Sortie | Ce qu'elle porte | Source |
|--------|------------------|--------|
| reprojection | coordonnées de l'image d'avant par pixel | vitesse de `014` |
| validité d'historique | 0 à 1 : profondeur et normale reprojetées concordantes (seuils `gi.denoise.depth_ratio`, `gi.denoise.normal_deg`), objet identique (identifiant d'objet du tampon de visibilité de `014`) | profondeur, image des surfaces |
| coupure | toute cause de `032` §3.15 ; mouvement inconnu (bit 5 du masque de `015`) | `032`, `015` |
| âge par pixel | temps accumulé valide, en millisecondes | historique du cadre |

**Les modes.**

| Mode | Signal | Propriétaire du signal | Défaut |
|------|--------|------------------------|--------|
| `diffuse` | irradiance de la collecte (§3.20) | ce design | pris si `gi_gather` |
| `reflections` | reflet tracé (§3.21) | ce design | pris si `gi_reflections` |
| `shadows` | visibilité d'ombre tracée | `P10/025` | pris si `025` le demande (R-EG-11) |
| `direct` | lumière directe en mode arbre de `015` | `015` | **non pris** ; remplace `light_resolve` de `015` §3.27 par la même entrée si le banc B-eg-6 le montre meilleur (R-EG-12) |
| `path_traced` | couleur de l'aperçu du tracé de chemins, démodulée par l'albédo du premier impact | `375` | pris si `375` l'appelle ; **temporel vers le passé** : l'historique reprojeté de l'image d'avant, jamais une image future ; coupé seul quand l'aperçu ne tourne pas, ou quand la vue est immobile et que `375` accumule lui-même (R-EG-18) |

Les modes `diffuse` et `reflections` tournent **dans la même passe** quand les deux sont actifs (une
lecture du cadre, deux sorties), comme DEC-303 (4) le demande ; chacun se coupe seul.

### 3.29 L'accumulation dans le temps : la couleur, jamais un choix (T-NON-2, DEC-149)

**Démodulation.** Chaque signal entre **sans albédo** (le diffus divisé par l'albédo diffus, le reflet
par le terme de matière de `015`). La texture n'est jamais floutée. La remodulation se fait dans
`indirect_light`, à la lecture.

**Accumulation, écrite en temps.** Soit Δt la durée de l'image (ms), A l'âge du pixel (ms) et
H = `gi.denoise.history_ms` du mode. Alors :

- a = Δt / min(A + Δt, H) ;
- valeur = (1 − a) × historique reprojeté + a × neuf ;
- puis A ← min(A + Δt, H).

Au premier instant (A = 0), a = 1 : le neuf seul. Ensuite, la valeur est la moyenne des neuf sur
l'âge. Convergée, la valeur garde une mémoire de H millisecondes. À 30 ou à 240 images par seconde,
la traîne dure donc le même temps. A revient à zéro à une coupure. A est multiplié par la validité
d'historique (0 à 1).

**Le garde-fou de voisinage.** L'historique est borné dans la boîte de couleur du voisinage
**courant** 3 × 3 : **minimum et maximum** de l'image courante, en YCoCg, élargis de
`gi.denoise.clamp_extend` (part de la largeur de la boîte). Aucune plage ne vient d'une moyenne et
d'un écart (premier et second moments) : brevet US 11,600,036 évité, même forme que `025`. Aucune
donnée gardée d'une image à l'autre ne guide la boîte.

**Ce qui n'existe pas ici** (brevets lus, étude `003` §6) :

- aucune **variance gardée dans le temps** (moments accumulés) : la variance est spatiale, de l'image
  courante (US 11,600,036, US 12,423,905 évités ; cohérent avec `015` §3.27) ;
- aucun **indice de confiance tiré d'une différence d'éclairage entre deux images** (US 12,437,371
  évité) : la validité vient de la géométrie (profondeur, normale, objet) ;
- aucun **choix de lumière ou de direction gardé** (DEC-149) : seule la couleur s'accumule.

**La gigue.** Le débruiteur travaille sur des pixels de rendu ; il lit la gigue de `032` pour
reprojeter, et rend une valeur par pixel **sans gigue gardée**. Ses sorties entrent dans `shade` ;
l'agrandisseur de `032` ne reçoit que la couleur composée (règle de `032` §3.36, brevet Arm
US 12,749,148). Essai `denoiser_keeps_energy_under_jitter` (leçon de Trillion3D : perte de lumière par
le décalage de sous-pixel).

**Les pas de résolution dynamique** (`032`) : les historiques se rééchantillonnent, jamais ne se
vident (leçon D-37 de `370`).

**L'exposition.** Historique pré-exposé ; à un saut, multiplié par le rapport des pré-expositions
(état de `032` §3.5), comme les reflets d'écran de `370`. Essai `denoiser_follows_an_exposure_jump`.

### 3.30 Le mode `reflections` : deux reprojections

Pour un lobe étroit (rugosité sous `gi.denoise.reflection_parallax_roughness`), la reprojection suit
le **point reflété** : la position virtuelle de l'impact derrière le miroir (distance d'impact le long
de la direction réfléchie), reprojetée par la vitesse de la caméra. Pour un lobe large, la reprojection
suit la surface. Entre les deux, un mélange continu selon la rugosité (aucun seuil franc, REF-F1).
Un miroir parfait garde un historique court (`gi.denoise.mirror_history_ms`) : sa netteté vient du
rayon, pas de l'accumulation.

### 3.31 Le mode `shadows` (pour `025`)

Signal : visibilité d'ombre par lumière tracée, démodulée, à un canal. Même cadre, même garde-fou.

**Le noyau ne lit jamais la distance de l'occulteur.** Le filtre spatial est **isotrope**. Son rayon
vient de deux grandeurs seulement : l'âge du pixel (§3.29, nombre d'échantillons accumulés) et la
variance spatiale mesurée sur l'image courante (3 × 3). Ni la distance au point qui fait l'ombre, ni
un cône projeté depuis la source, ni sa coupe projetée vers la caméra n'entrent (brevet
US 10,740,954, étude `003` §7). Ce mode ne reçoit pas `hit_distance`. Essai
`denoiser_kernel_ignores_occluder_distance` : deux entrées qui ne diffèrent que par la distance à
l'occulteur rendent la même sortie, au bit près, dans tous les modes. Le mode est **écrit ici une seule fois** ; `025` dit quand il le demande, ses entrées et
ses réglages par niveau (R-EG-11). Aucun débruiteur d'ombre à part (DEC-303 (4)).

### 3.32 Le filtre spatial : l'ondelette de `015`, importée

Après l'accumulation, chaque mode applique l'**ondelette à trous de `015` §3.27** (même noyau, même
poids d'arrêt de bord : profondeur, normale, rugosité, luminance par variance spatiale 3 × 3). Le
nombre de passes dépend de l'âge du pixel : `gi.denoise.spatial_passes_young` (4) sous
`gi.denoise.young_ms`, puis `gi.denoise.spatial_passes` (1). Un pixel désocclus est flou d'abord, net
ensuite, sans aucune variance gardée. Le noyau vit dans la bibliothèque de `015` ; ce design
l'importe, ne le réécrit pas (R-EG-12).

### 3.33 L'agrandisseur débruitant du système (T-RND-19, DEC-146 (4))

**Ce que c'est.** Un outil d'un fabricant prend les signaux bruités et la couleur. Il rend une image
débruitée et agrandie. Trois outils existent (étude `003` §6) :

| Outil | Où | Licence | Statut ici |
|-------|----|---------|------------|
| agrandisseur débruitant de MetalFX (Metal 4) | Apple | outil du système | option mesurée sur M2 Max |
| DLSS Ray Reconstruction | NVIDIA RTX | licence des SDK RTX de NVIDIA, fermée, hors de `deny.toml` | option conçue, non mesurée ici ; prise seulement si `032` §3.13 la lit et l'admet |
| FSR Ray Regeneration (« Redstone », SDK FSR 2.1, décembre 2025) | AMD RDNA 4 | source du SDK sous MIT ; bibliothèque signée précompilée, licence à lire | option conçue, non mesurée ici ; même condition |

Les trois passent par `t3dd_gpu` (crate-frontière déjà admise). Aucun n'entre dans le dépôt.

**La règle.** Module `gi_denoise_system`, **non pris** par défaut. Il n'est **jamais le seul
chemin** : le débruiteur commun reste compilé et prêt. Une **seule table de politique** choisit, par
appareil et par usage, selon B-eg-6 (qualité FLIP, traînées, temps, mémoire) :

| Usage | Ce que l'outil remplace, s'il est pris | Repli |
|-------|----------------------------------------|-------|
| vue en temps réel | les modes `diffuse` et `reflections` et l'agrandisseur de `032`, par une seule passe (R-EG-13) | débruiteur commun et agrandisseur de `032` |
| aperçu du tracé de chemins (`375`) | le mode `path_traced` et l'agrandisseur de l'aperçu | mode `path_traced` |

Chaque ligne s'écrit par la mesure de B-eg-6, jamais par supposition. Sa
mémoire est mesurée, affichée et libérée par commande, sous le budget de `032` (DEC-331).

**Risque juridique.** Les signaux de lumière séparés passent à un outil du système ; le brevet d'Arm
US 12,749,148 vise un débruitage qui garde la gigue puis agrandit. L'appel d'un outil du système
n'est pas notre méthode, mais le conseil le relit avant la vente (§13.3).
