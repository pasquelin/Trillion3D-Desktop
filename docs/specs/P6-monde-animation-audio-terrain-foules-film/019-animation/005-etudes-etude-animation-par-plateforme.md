# Étude R&D : animation (évaluation, mélange, motion matching, cinématique inverse, visages, déformation, foules) — partie 3/3
Index : [etude-animation.md](002-etudes-etude-animation.md)

## 4. Par plateforme

Rien n'est supposé de la machine ; chaque capacité se lit au démarrage (DEC-148).

| Plateforme | Ce qui compte pour l'animation | Chemin | Repli |
|------------|-------------------------------|--------|-------|
| **PC Windows, Linux (x86-64, AVX2 ou AVX-512)** | beaucoup de cœurs, GPU séparé (transfert), file de calcul asynchrone | évaluation CPU en lots SIMD larges ; skinning et foules sur GPU, tampons persistants par plages | niveau de CPU de base (T-BUILD-2), SIMD plus étroit |
| **PC avec plusieurs GPU** | un second GPU pour du calcul peu couplé | foules ou simulations de cheveux en calcul sur le second GPU (T-GPU-15), module éteint au départ | un seul GPU |
| **Apple (macOS, iOS), ARM64** | mémoire unifiée, GPU à tuiles, NEON ; ACL y est testé en continu | évaluation CPU NEON ; skinning et foules sur GPU, sans copie | — |
| **Consoles (Xbox, PlayStation)** | matériel fixe, noyaux et GPU connus ; aucun chiffre public | écrit comme le PC ; **conçu sans être mesuré** (DEC-142) | — |
| **Android** | mobile : chaleur, bande passante, GPU variables, ARM64 ou ARM ; Pixel 7 testé par ACL | mêmes chemins que le PC, niveaux de détail plus bas ; moins d'influences si le palier l'impose | foules par textures d'animation cuites si le calcul GPU manque |
| **Web (WebGPU, WASM)** | calcul oui ; SIMD WASM ; fils sous condition d'isolation **[non vérifié]** ; ACL y est testé avec et sans SIMD | évaluation CPU WASM (SIMD si présent) ; skinning GPU en calcul | CPU scalaire ; textures d'animation cuites |
| **Serveur sans GPU** | pas de rendu ; plusieurs milliers de personnages de classe A | classe A seule sur CPU, sans peau, sans visage | — |

Rien de ce tableau n'est mesuré chez nous : tout banc tourne sur la machine du moment (M2 Max),
et ce qu'elle n'exécute pas est « conçu sans être mesuré » jusqu'à une machine qui le mesure.

### 4.1 Table « capacité, chemin, repli » (DEC-142)

| Capacité lue au démarrage | Chemin | Repli (écrit, bloqué si le matériel manque) |
|---------------------------|--------|----------------------------------------------|
| Calcul GPU | évaluation de foule et skinning sur GPU | skinning sur CPU (serveurs, tests) ; textures d'animation cuites |
| File de calcul asynchrone ou priorité de file | travaux de fond du répartiteur (cheveux, foule lointaine) | tranches bornées dans la file de calcul (DEC-173) |
| Matrices coopératives | réseaux appris (Learned Motion Matching, déformeur) sur GPU | réseau sur CPU (SIMD) ; module éteint |
| Largeur SIMD (128, 256, 512 bits) | lots de 4, 8 ou 16 personnages | lot de 4 ; scalaire |
| Nombre de cœurs | créneaux d'animation par thread | 1 cœur : fréquence réduite agressive |
| Mémoire unifiée ou séparée | écriture directe ou copie par plages | copies étalées |
| GPU d'un seul fabricant (TensorRT) | audio vers visage de NVIDIA | visèmes cuits (défaut) |

### 4.2 Le répartiteur CPU/GPU (DEC-173) : quelles tâches ont les deux versions ?

| Tâche | Deux versions ? | Pourquoi | Condition |
|-------|-----------------|---------|-----------|
| Échantillonnage et mélange de clips d'une foule | **oui** | même donnée de clip ; parallèle sans branche | cosmétique (classe B), jamais relue dans la même image |
| Skinning | **oui** (GPU par défaut, CPU pour serveurs et tests) | EX-13, DEC-142 | le résultat CPU n'est pas bit à bit celui du GPU |
| Évaluation de morphs de visage | **oui** (calcul GPU, SIMD CPU) | poids creux ; surtout la fréquence | classe B |
| Recherche de motion matching | **oui, pour PNJ du niveau 1** | recherche exhaustive parallèle | retard d'une image toléré ; **pas** pour l'autorité |
| Réseau appris | **oui** (CPU `tract`, GPU) | selon matrices coopératives | classe B |
| Compression des clips, cuisson | **CPU** au cook ; GPU en travail de fond possible | une fois par contenu | sans importance pour l'image |
| Cinématique inverse, gameplay, sockets, pose de classe A | **CPU seulement** | dépend de la scène, doit être identique | DEC-173 |
| Ragdoll | **CPU** (solveur P5) | autorité | — |

## 5. Ce qui fera de nous les meilleurs, et ce qui reste un pari

**La combinaison.** (1) Un format de clip et de pose uniques de l'héros à la foule : c'est ce qui manque au moteur le plus répandu (ANI-F12) et ce qui rend le continuum possible. (2) Un coût borné : budget en ms, dégradation en niveaux avant tout ralentissement, pose inchangée gratuite. (3) Une autorité claire : classes A et B. (4) Aucun brevet, aucune donnée non commerciale, aucune dépendance MPL.

**Paris à mesurer** : codec à nous face à ACL ; recherche de motion matching à 120 Hz ; qualité de DQS par région ; 10 000 figurants GPU ; identité de la classe A entre x86-64 et ARM64 ; tout modèle appris.

## 6. Ce que les designs déjà écrits doivent prévoir dès maintenant

| Design | Section | À prévoir **[inférence]** |
|--------|---------|---------------------------|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | colonnes et photo | une colonne « état de classe A » compacte (clip, temps, état, paramètres) ; aucune pose complète dans la photo ; la pose de classe B hors photo |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | pas fixe, rappel après délai | un créneau d'animation étalé (motion matching, IK) rappelé à 5-20 Hz ; interpolation de pose entre deux pas à 120 Hz |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | tâches par lots, budget | tâche « lot de personnages » ; déclaration d'une version GPU (DEC-173) ; budget d'animation lu par la boucle |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | réglages, domaines, modules, fusion | tout réglage déclaré (fréquence de recherche, influences, tolérance du codec, budget) ; domaines `anim` et `trace` ; modules `animation`, `motion_matching`, `ik`, `face`, `anim_learned` (éteint), `crowd_anim` ; clips et graphes fusionnables |
| P2 (rhi, render-graph) | files et passes | file de calcul de fond à priorité ; tampons persistants par plages ; une passe « skinning » déclarée au graphe, pas de barrière à la main (D8) |
| P3 (visibility buffer) | positions précédentes | vecteurs de mouvement par os (T-RND-43) |

## 7. Où le reste se range dans le plan

Voir la section 9 : chaque changement y est rangé dans son chantier.

## 8. Les dix recommandations

| # | Recommandation | Chantier | Mesure |
|---|----------------|----------|--------|
| **R1** | Codec de clips à nous en Rust, erreur en distance de sommet, ACL (MIT) comme étalon de banc | P4, P6 | `prep-anim-codec` : rapport, erreur au 99e centile, µs par pose |
| **R2** | Évaluation par lots SoA en SIMD ; graphe compilé en tableaux ; inertialisation par défaut | P6 | `prep-anim-eval-lots`, `prep-anim-melange` |
| **R3** | Motion matching classique en module, recherche étalée à 5-20 Hz ; pas de variété de phases avant avis | P6 | `prep-mm-recherche` : µs par personnage, coût mémoire |
| **R4** | Modèles appris : modules éteints, après P8 ; données à nous ou CC BY ; jamais MotionBricks comme dépendance | P8 | `prep-anim-appris` (comparateur) |
| **R5** | Solveurs IK à nous, verrouillage d'orteil à contacts annotés au cook ; ragdoll actif par moteurs et blend par os, contrôle appris en pari | P5, P6 | `prep-anim-ik` ; `prep-physique-moteurs` (étude de physique) |
| **R6** | Visage : contrôles creux (FACS), correspondance ARKit/MediaPipe à l'import, visèmes cuits, audio vers visage en module éteint | P6, P3 | `prep-face-morphs` |
| **R7** | Déformation : LBS + DQS par région + os correctifs, déformeur appris éteint ; un seul chemin de skinning GPU en calcul, tampon persistant, pose inchangée détectée, chemin CPU écrit | P2, P3, P6 | `prep-skin-qualite`, `prep-skin-gpu` |
| **R8** | Foules : évaluation GPU du même format que les héros, quatre niveaux alignés sur l'IA, déphasage par graine ; reciblage au cook | P6, P6 | `bench/animation-foule` |
| **R9** | Classes A et B d'état d'animation ; test d'identité x86-64 / ARM64 | P1, P6, P9 | `prep-anim-identite` |
| **R10** | Outils de débogage d'animation dès le design (trace, diagnostic du motion matching, tampon de poses de classe A) | P6, P8 | commandes et test de rejeu |

La plus grave si on l'oublie est R9 : sans elle, le tir rembobiné peut diverger entre machines.

## 9. Changements proposés, chantier par chantier (une ligne chacun)

- **P1** : ajouter la colonne d'état d'animation de classe A et la tâche « lot de personnages » ; réglage
  et domaine `anim`.
- **P2** : file de calcul de fond et tampons persistants par plages.
- **P3 / P3** : une passe de skinning pour toutes les passes ; vecteurs de mouvement par os.
- **P3** : arrêter avec P6 l'interface de l'animation de l'œil et du visage.
- **P4** : cuire le codec, les os correctifs, les visèmes et les contacts de pied.
- **P5** : boîtes de combat animées déterministes ; requêtes de sol en lots ; interface de pose cible.
- **P6** : design `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` à trois étages (autorité, héros, foule) ; modules séparés.
- **P6** : lier les quatre niveaux d'animation à T-IA-1 ; phase par graine.
- **P8 / P8** : panneaux de coût et de motion matching ; modèles appris en modules éteints.
- **P9 / P9** : répliquer la classe A ; foule par graine.
- **`docs/regles/03-techniques-de-pointe/00-sommaire.md`** : ajouter, après décision, des lignes T-ANI-* et des
  lignes T-NON pour : variété de phases (US 12,403,400), jeux de données non commerciaux, dépendance
  à un portage MPL (`ozz-animation-rs`), MotionBricks comme dépendance, audio vers visage d'un seul
  fabricant comme chemin par défaut.

## 10. Bancs de préparation à écrire avant de choisir (machine de mesure du moment)

Un banc qui tourne ici ne prouve rien pour les autres plateformes : tout chiffre porte sa machine,
sa commande et son commit.

| Banc | Mesure |
|------|--------|
| `prep-anim-codec` | compression, erreur en distance de sommet, µs par pose, notre codec contre ACL (MIT) |
| `prep-anim-eval-lots` | µs par personnage de 1 à 1 000, 1 à N cœurs, SoA contre AoS, zéro allocation |
| `prep-anim-melange` | fondu double, inertialisation, dead blending : µs, pop, position des pieds |
| `prep-mm-recherche` | arbre kd, SIMD exhaustif, GPU ; base de 1 h à 30 Hz ; µs et mémoire |
| `prep-anim-ik` | µs par solveur ; glissement du pied en cm/s |
| `prep-skin-gpu`, `prep-skin-qualite` | ms GPU par million de sommets, LBS contre DQS, pose inchangée ; écart au maillage de référence en mm |
| `prep-face-morphs` | ms par visage à 50, 200, 800 morphs, GPU contre SIMD |
| `prep-foule-anim` | ms GPU par 1 000 puis 10 000 figurants ; contre une texture d'animation cuite |
| `prep-anim-identite` | état de classe A identique sur x86-64 et ARM64 ; départage du motion matching |
| `prep-anim-budget` | le budget en ms tient sous charge croissante, sans pic |

## 11. Questions pour le mainteneur (la recommandation en premier, DEC-088)

1. **Le codec de clips.** (a) **Recommandé : l'écrire en Rust à nous, ACL en étalon de banc.**
   (b) Lier ACL en C++ (frontière à autoriser, DEC-083). (c) Reprendre un portage tiers : écarté,
   MPL-2.0.
2. **Le motion matching.** (a) **Recommandé : module classique dans P6 pour les héros, sans variété
   de phases.** (b) Seulement un graphe d'états en P6, le motion matching plus tard.
3. **Les modèles appris d'animation.** (a) **Recommandé : modules éteints, après P8, sur nos données
   seulement.** (b) Jamais. (c) Dès P6 avec un modèle du commerce : non, licences et matériel.
4. **Les données de mouvement.** (a) **Recommandé : constituer une base de captures à nous (ou sous
   licence commerciale lue par un conseil) ; 100STYLE (CC BY 4.0) seulement pour prototyper.**
   (b) N'utiliser que des jeux ouverts : non, les meilleurs sont non commerciaux.
5. **Les brevets.** (a) **Recommandé : ajouter l'animation à la liste du conseil (DEC-172) : US
   12,403,400 (phases), les brevets de synchronisation des lèvres relevés, et tout brevet de
   déformation ou de foule à chercher.** (b) Ne pas les relire : risque.
6. **Les deux classes d'état d'animation (A et B).** (a) **Recommandé : oui, inscrites dès le design de
   P1 (colonne) et de P6.** (b) Laisser tout l'animation hors photo : le tir rembobiné peut diverger.
7. **L'audio vers visage appris.** (a) **Recommandé : module facultatif éteint ; défaut = visèmes
   cuits.** (b) Défaut = Audio2Face de NVIDIA : écarté, un seul fabricant, licence propre.
8. **Les foules sur matériel faible.** (a) **Recommandé : évaluation GPU du format de clip, avec textures
   d'animation cuites en repli seulement.** (b) Textures cuites partout : plus simple, moins beau.

## 12. Ce qui n'est pas vérifié

> **Mise à jour du 2026-12-18 :** plusieurs points ci-dessous sont levés ou remplacés. Brevets (revendication 1 lue), licences de jeux de données (CMU, 100STYLE, BONES-SEED) et licence de la bibliothèque de visage : parties 4 et 5, §14 et §15. Ce qui reste non vérifié : §15.8.

- **Les revendications des brevets** : je n'ai lu que des résumés de l'office des brevets et de
  Google Patents ; **titulaires et statuts des brevets de synchronisation des lèvres**
  (US 12,154,204, 12,518,455, 11,887,238) ne sont pas lus. L'absence de brevet sur le Learned
  Motion Matching, le DQS et les foules par textures n'est pas prouvée.
- **Talks de GDC** (For Honor, Gears of War, Assassin's Creed Unity, Alan Wake 2) : GDC Vault demande une connexion ; titres connus, chiffres non lus.
- **FABRIK et CCD** : de mémoire. **CMU**, **MediaPipe**, **CAMDM** : licences non lues ou secondaires. **MotionBricks** : licences contradictoires, matériel non donné, non reproduit. **Unity, Godot** : aucune page lue.
- **Coût du motion matching** : un message de forum (matériel inconnu) et un FAQ tiers. **Déformeur appris, contrôle physique appris, lèvres apprises** : aucun chiffre de coût lu. **Limites de WebGPU** : non relues.
- **Chiffres d'ACL** : mesurés par l'auteur (Ryzen 2950X, Pixel 7, iPad Pro pour la page de performance ; plateforme non nommée pour 2018).
- **Aucun chiffre de cette étude n'est une mesure de notre moteur.** Les ordres de grandeur « de
  l'ordre de 100 µs par personnage » sont des inférences à valider par `prep-anim-eval-lots`.
- **Le texte de RigLogic et de ses licences** : non lu ; aucun emprunt prévu.

## 13. Sources principales

ACL : https://github.com/nfrechette/acl, https://nfrechette.github.io/2023/12/16/acl_v2.1.0/,
https://nfrechette.github.io/2018/09/08/acl_v1.1.0/ ; ozz-animation :
https://guillaumeblanc.github.io/ozz-animation/documentation ; caisses : API de crates.io
(`ozz-animation-rs`, `bevy_animation`, `bevy_animation_graph`, `tract-onnx`, `k`) ; brevet EA :
https://patents.google.com/patent/US12403400 ; Holden : https://theorangeduck.com/page/learned-motion-matching,
/dead-blending, /inverse-kinematics-foot-locking, /control-operators-interactive-character-animation ;
code et données : https://github.com/orangeduck/Motion-Matching,
https://github.com/ubisoft/ubisoft-laforge-animation-dataset, https://www.ianxmason.com/100style/,
https://github.com/sebastianstarke/AI4Animation, https://amass.is.tue.mpg.de/license.html ;
SuperTrack : page de Ubisoft La Forge ; MaskedMimic : https://arxiv.org/abs/2409.14393 ;
MotionBricks : https://arxiv.org/abs/2604.24833, https://nvlabs.github.io/motionbricks/,
https://www.i-scoop.eu/nvidia-motionbricks/, https://huggingface.co/datasets/bones-studio/seed ;
CAMDM : https://aiganimation.github.io/CAMDM/ ; visages : https://huggingface.co/nvidia/Audio2Face-3D-v3.0,
https://github.com/NVIDIA/Audio2Face-3D-SDK, https://github.com/DanielSWolf/rhubarb-lip-sync,
https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker ; déformation :
https://users.cs.utah.edu/~ladislav/dq/index.html, https://arxiv.org/abs/2105.02451 ; reciblage :
https://arxiv.org/abs/2005.05732 ; foules : https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch02.html,
https://arxiv.org/abs/2505.06703 ; motion matching dans O3DE :
https://docs.o3de.org/blog/posts/blog-motionmatching/ ; coût mesuré (forum) :
https://forums.unrealengine.com/t/state-machine-vs-motion-matching-demo-performance-analysis-share/2721152
