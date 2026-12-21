# Étude des assets, de la cuisson, de la compression et du streaming (état de l'art au 18 novembre 2026) — partie 2/2
Index : [etude-assets-streaming.md](002-etudes-etude-assets-streaming.md)

## 5. Ce que les specs et designs doivent prévoir

**`assets-registre-et-cook.md`**

| Point | État de l'art | Recommandation |
|---|---|---|
| Identité (Q-1, Q-2, EX-1) | accompagnement + cache hors dépôt [S51, S52] | 128 bits aléatoires à côté de l'asset ; index reconstruit ; aucun redirecteur |
| Fraîcheur (EX-4, EX-20) | MD5 de la source (Godot) [S52] | BLAKE3 de la source dans l'accompagnement |
| Cache (EX-10, Q-5) | CAS + carte d'actions [S53] | HTTP simple, compatible plus tard |
| Hermétisme (EX-9, EX-12, Q-4) | lecture non déclarée = erreur | mode « vérifié » |
| Déterminisme (EX-13, Q-8) | idem | banc ARM/x86 |
| Unité de cuisson (Q-3) | — | l'**action** (un asset ou un lot), sorties multiples déclarées |
| Format dev / livré (Q-6, Q-7) | Godot : cache à part | **un seul format**, avec des vues ; pas de copie « optimisée » |
| Service de cache (Q-12) | serveur à part (Zen) [S55] | **intégré** en P4, serveur séparé possible par la même interface |

**`assets-chargement-et-streaming.md`**

| Point | Recommandation |
|---|---|
| Unité (Q-1) | bloc de 64 Kio ; un paquet = un répertoire de blocs |
| Clôture (Q-2, EX-5) | calculée au cook, dans l'en-tête ; une référence souple découverte à l'exécution est une **nouvelle requête**, jamais bloquante |
| Budget de temps (Q-3) | tranche en ms, bornée par un réglage et par une part de l'image mesurée |
| macOS (Q-4) | Metal IO pour les blocs ; LZ4 ou zlib en natif Apple, zstd si notre décodeur CPU gagne (banc 1) |
| Rechargement (Q-5) | construire à côté, permuter à la frontière d'image |
| Visibilité (Q-6) | mixte (§2.9) |
| Éparse ou niveaux (Q-7) | éparse si déclarée, sinon mips entiers ; **même gestionnaire** |
| Budget unifié (Q-8) | un seul gestionnaire |
| Cause d'un blocage (Q-9) | chaque lecture porte son demandeur ; un chargement bloquant hors vidage est une **erreur journalisée** |
| Format de propriétés (Q-10) | cuit = schéma fixé ; l'évolutif reste dans la source texte |

**`docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md`**

| Défaut ou question | Recommandation |
|---|---|
| F1, F2 (coût au repos) | détecteur de stabilité ; aucune passe ni balayage au repos |
| F3 (mise à jour aléatoire) | suivi **par version** des zones sales (Q-12) |
| F4, F5 | listes persistantes préallouées ; aucune attente sur l'image, lecture à une image de retard |
| F6 (flou) | prédiction + racines résidentes + biais de mip dégradé progressivement |
| F7, F8 | budget **en ms** (Q-6) ; compteurs, réduction de résolution au lieu de perte |
| F9 (verrou global) | analyse parallèle par fil, fusion à l'image suivante (Q-7) |
| F11 (variantes de shader) | un seul échantillonneur ; l'éparse matérielle supprime la table de pages là où elle existe |
| F12 (reconstruction au changement de réglage) | réglages de pool changeables sans recréer ; tuile cuite indépendante |
| F13 (bruit) | trilinéaire **explicite** par défaut ; bruit + lissage en option (Q-9) |
| F14 (bordure 13 %) | aucune bordure avec l'éparse ; 4 texels pour le repli, anisotropie limitée et **dite** |
| Q-3, Q-4, Q-5 | deux chemins sous une interface ; aucun plafond en dur, adressage de pages 64 bits ; **tuile = 64 Kio** |
| Q-10, Q-11 | production par rendu = variante du même producteur (EX-14) ; racines dans le paquet de démarrage |

**`P4-assets.md`, `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md`** : ajouter la table DEC-142 (§4.2), la section
« Par plateforme » (§4.1), l'empreinte du cuiseur, le mode hermétique, le conteneur à blocs, le codec
neuronal réservé ; faire dépendre P4 des capacités de P2 (éparse, retour d'échantillonnage, file de
copie, matrices coopératives, décompression mémoire). Licences : aucune nouvelle ligne pour
`deny.toml` ; à vérifier : `intel_tex_2` (bibliothèques jointes), liaison Rust d'astc-encoder.

---

## 6. Où le reste se range dans le plan

| Chantier | Ce qui s'y range |
|---|---|
| **P1** | lien « document → asset » par identifiant 128 bits (à décider avec P4, DEC-145) ; poignée générationnelle d'asset dans l'ECS ; `project.create` met le cache hors de git |
| **P2** | capacités dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (éparse, retour d'échantillonnage, file de copie, matrices coopératives, décompression mémoire) ; interface de lecture de fichiers de la plateforme |
| **P3** | échantillonneur virtuel unique ; biais de mip ; trilinéaire explicite |
| **P4** | registre, cuisson hermétique, conteneur, E/S, gestionnaire de résidence, texture virtuelle disque, rechargement à chaud, paquet de démarrage, listes de pipelines |
| **P6, P6** | texture virtuelle de terrain (production par rendu), HLOD : même producteur |
| **P8, P8** | navigateur d'assets, état du cache, commandes `cook.*` et `asset.*` ; export web (format universel) |
| **P10** | pages de géométrie de 64 Kio ; neuronal « à l'échantillon » si le banc le permet ; `T-RND-14` de NICE à SHOULD si les bancs 2 et 3 le justifient |

---

## 7. Les dix recommandations

1. **Identité** : 128 bits aléatoires en fichier d'accompagnement, index reconstruit, liens par
   identifiant, collision testée à la création (P1 puis P4).
2. **Cuisson hermétique vérifiée** : empreinte BLAKE3 sur sources, réglages canonisés, plateforme et
   code du cuiseur ; lecture non déclarée = erreur ; déterminisme ARM/x86 (P4).
3. **Cache à deux niveaux** : local + HTTP simple (CAS + carte d'actions) rempli par la CI,
   compatible plus tard avec les serveurs du commerce (P4).
4. **Conteneur à blocs de 64 Kio, un codec par bloc** (aucun, LZ4, zstd, GDeflate) ; `zerocopy` pour
   le chaud, `rkyv` validé pour le riche ; même bloc pour textures, géométrie, sons (P4).
5. **Textures natives par plateforme avec RDO réglé par codec** ; universel Basis pour le web ;
   encodeurs sous licence admise (astc-encoder, ISPC forké ou `intel_tex_2`, Basis) (P4).
6. **Neuronal** : réserver le codec, lire les brevets, écrire « à la charge » d'abord ; « à
   l'échantillon » bloqué par banc (P4, puis après P10).
7. **Interface de lecture unique** (file profonde, priorités, annulation) remplie par chaque
   interface native avec le repli en fil ; `unsafe` en crate-frontière, après recherche d'une
   dépendance qui le porte (DEC-083) (P4).
8. **Un gestionnaire de résidence** (textures, pages, géométrie, sons) à budget **en ms** ; éparse
   matérielle sinon table logicielle (P4 ; capacités en P2).
9. **Rétroaction à zéro coût au repos**, mixte, racines résidentes, aucune perte silencieuse (P4).
10. **Rechargement à chaud** par poignées et permutation à la frontière d'image, contrôle par
    empreinte, libération par compte d'images GPU ; liste de pipelines écrite au cook (P4).

---

## 8. Bancs de préparation (machine de mesure du moment : M2 Max)

Un banc ne vaut que pour sa machine (DEC-148) ; DirectStorage, io_uring, Vulkan et D3D12 sont
« conçus sans être mesurés ».

| Banc | Mesure | Décide |
|---|---|---|
| `prep-codecs-blocs` | débit et taille de zstd, LZ4, zlib, LZFSE (Metal IO) sur blocs de 64 Kio de BC7, ASTC, géométrie, son ; par type de cœur | codec par bloc et plateforme (R4) |
| `prep-textures-qualite` | taille disque et erreur (FLIP, PSNR) à qualité égale : BC7/ASTC sans et avec RDO (lambdas, par codec), XUASTC ; 20 jeux de matières | RDO, universel (R5) |
| `prep-neuronal-charge` | temps de transcodage « à la charge » et coût par image « à l'échantillon » ; taille contre BC7+RDO+zstd ; tenseurs Metal 4, calcul sans matrices | R6 ; après lecture des brevets |
| `prep-es-lecture` | Metal IO, `pread`, mappage ; profondeur 1 à 64 ; blocs 16, 64, 256 Kio ; cache vidé ; lectures pendant le rendu à 120 Hz | interface d'E/S, taille de bloc (R7) |
| `prep-eparse-contre-table` | coût de mise à jour (éparse Metal) et d'échantillonnage (table logicielle) à 120 Hz ; tuiles 16/64/256 Kio | deux chemins (R8) |
| `prep-retroaction` | coût GPU/CPU, retard en images, **zéro coût au repos**, reprise ; compteurs Metal contre shader | R9 |
| `prep-streaming-coupure` | trajet de caméra scripté, textures 8K ; **99,9e centile du temps d'image**, streaming allumé contre éteint, 120 Hz | critère « sans à-coup », budget en ms |
| `prep-cuisson-cache` | débit BLAKE3 ; recuisson après un réglage ; taux de succès du cache ; déterminisme ARM/x86 | R2, R3 |
| `prep-conteneur-structures` | lecture d'une structure chaude : `zerocopy`, `rkyv` validé, non validé | format des structures (R4) |
| `prep-rechargement` | délai « fichier enregistré → écran » ; absence de blocage d'image | R10 |

---

## 9. Questions pour le mainteneur (recommandation en premier)

1. **Compression neuronale des textures.** *Recommandation : réserver le codec dans le conteneur,
   lire les brevets (méthode DEC-146), puis écrire « à la charge » ; « à l'échantillon » bloqué par
   banc.* Autres : tout écarter ; attendre les kits (NVIDIA fermé).
2. **Compression générale : zstd + LZ4 + GDeflate, sans Oodle.** *Recommandation : oui.* Autre :
   acheter Oodle (hors liste blanche) si un banc montre un gain net.
3. **Textures natives par plateforme avec RDO, universel seulement pour le web.** *Recommandation :
   oui.* Autre : un seul fichier universel partout (plus simple, qualité moindre).
4. **Cache partagé : notre petit protocole HTTP, compatible plus tard avec les serveurs du
   commerce.** *Recommandation : oui.* Autre : exiger dès P4 un serveur Bazel-compatible (plus de
   travail ; NativeLink sous licence FSL, hors liste).
5. **Texture virtuelle à deux chemins dès P4.** *Recommandation : oui (DEC-142).* Autre : table
   logicielle seule d'abord (plus simple, mais refuse le gain matériel et garde la bordure de 13 %).
6. **Brevets du texturage éparse et du retour d'échantillonnage** : *les lire avant de valider la
   rétroaction, comme ReSTIR.* Autre : ne rien changer.
7. **Licence de l'audio** (`symphonia` en MPL-2.0) : *l'étude audio cherche un décodeur sous licence
   admise ou on en écrit un ; pas d'exception.* Autre : ajouter MPL-2.0 à la liste blanche (au
   mainteneur seul).

---

## 10. Ce qui n'est pas vérifié

- **Recherche par mots-clés** impossible après une douzaine de requêtes (budget partagé épuisé) ;
  aucun exposé de GDC ou SIGGRAPH sur le streaming de jeux récents n'a été lu.
- **Brevets** : aucun brevet sur la compression neuronale trouvé, mais **aucune base de brevets lue** ;
  les trois brevets du texturage éparse sont cités par leur **titre** ; titulaire et revendication de
  la demande 18/661 448 inconnus.
- **Aucun débit publié** pour DirectStorage ni Metal IO ; les chiffres d'E/S viennent de NVIDIA
  (≈ 3 et 7 Go/s), de Microsoft (Xbox, 2020) et de l'auteur d'io_uring (matériel non nommé).
- **Licences non lues** : bc7enc_rdo, Compressonator, Betsy, KTX-Software, GDeflate (sous-dossier),
  DGF, bibliothèques jointes à `intel_tex_2`, bazel-remote, Buildbarn.
- **Apple** : tenseurs dans un shader ; liaison Rust des files d'E/S ; décompression de Metal IO sur
  GPU ou bloc matériel ; BC sur tous les Mac.
- **Android** : filtrage d'io_uring, éparse Vulkan, ASTC/ETC2 par appareil. **PlayStation** : tout.
  **Web** : éparse, décompression, formats. **Unity** : identité par `.meta`.
- **Filtrage matériel et neuronal « à l'échantillon »** : affirmation de presse non relue.
- **Surcoût de 26 à 35 %** du chemin sûr de `lz4_flex` : mon calcul, ancien compilateur.
- **Tous les chiffres sont publiés par d'autres, sur d'autres machines ; aucun n'est une mesure de
  notre moteur.**

---

## Sources

Pages vivantes lues le 18 novembre 2026, sauf mention. [S0] : specs et études du dépôt.

- [S1] Dépôt GitHub NVIDIA-RTX/RTXNTC (v0.10.1 bêta).
- [S2] NVIDIA Research, « Random-Access Neural Compression of Material Textures », SIGGRAPH 2023,
  research.nvidia.com/labs/rtr/neural_texture_compression/
- [S3] NVIDIA Developer Blog, présentation du SDK, 6 février 2025, developer.nvidia.com/blog/?p=95850
- [S4] TweakTown, « NVIDIA's Neural Texture Compression cuts VRAM usage from 6.5GB down to 970MB »,
  5 avril 2026.
- [S5] Wccftech, « Intel Presents Its Own Texture Set Neural Compression SDK » (GDC 2026).
- [S6] arXiv 2506.06040, « Hardware Accelerated Neural Block Texture Compression with Cooperative Vectors ».
- [S7] « Neural Texture Compression using Hypernetworks », Hugging Face papers/2606.26913 (page du 24 août 2026).
- [S8] Apple, « Metal Feature Set Tables » (PDF), 23 octobre 2026.
- [S9] Apple, WWDC22 session 10104, « Load resources faster with Metal 3 ».
- [S10] Apple, documentation `MTLIOCompressionMethod`.
- [S11] Apple, documentation « Resource loading ».
- [S12] Apple, documentation `MTLResourceStateCommandEncoder`.
- [S13] Apple, documentation `MTL4MachineLearningCommandEncoder`.
- [S14] Dépôt microsoft/DirectStorage (MIT).
- [S15] Microsoft DirectX Developer Blog, « DirectStorage API downloads » (1.4.0-preview1-2603.504).
- [S16] Microsoft, guide du développeur DirectStorage (dépôt).
- [S17] NVIDIA Developer Blog, « Accelerating Load Times for DirectX Games and Apps with GDeflate for DirectStorage ».
- [S18] Dépôt microsoft/DirectStorage, dossier GDeflate.
- [S19] Vulkan Docs, `VK_EXT_memory_decompression`.
- [S20] Vulkan reference pages, `VK_NV_memory_decompression`.
- [S21] Microsoft Learn, API `ioringapi` (Windows build 22000).
- [S22] Jens Axboe, « Efficient IO with io_uring » (PDF), kernel.dk/io_uring.pdf
- [S23] Dépôt tokio-rs/io-uring (Apache-2.0 ou MIT).
- [S24] lib.rs, `compio` (MIT).
- [S25] Xbox Wire, « A Closer Look at Xbox Velocity Architecture », 14 juillet 2020.
- [S26] Microsoft DirectX-Specs, « Sampler Feedback ».
- [S27] Microsoft DirectX Developer Blog, « Coming to DirectX 12 — Sampler Feedback ».
- [S28] Vulkan reference pages, `VK_NV_shader_image_footprint` (2018).
- [S29] Vulkan specification, « Sparse Resources ».
- [S30] J.M.P. van Waveren, « Software Virtual Textures », id Software, 25 février 2012.
- [S31] Sean Barrett, « Sparse Virtual Textures », GDC 2008, silverspaceship.com/src/svt/
- [S32] l'éditeur de l'app de référence, documentation « Streaming Virtual Texturing ».
- [S33] Unity, documentation « Streaming Virtual Texturing » (Unity 6.6).
- [S34] Dépôt facebook/zstd.
- [S35] Dépôt lz4/lz4 (lzbench v2.4.1).
- [S36] RAD Game Tools, « Oodle compressors ».
- [S37] RAD Game Tools, « Oodle Texture ».
- [S38] lib.rs, `lz4_flex`.
- [S39] lib.rs, `ruzstd`.
- [S40] lib.rs, `zstd`.
- [S41] Dépôt BinomialLLC/basis_universal (v2.5).
- [S42] Dépôt ARM-software/astc-encoder.
- [S43] Dépôt richgel999/bc7enc_rdo.
- [S44] Dépôt GameTechDev/ISPCTextureCompressor (archivé).
- [S45] lib.rs, `intel_tex_2`.
- [S46] lib.rs, `basis-universal`.
- [S47] Dépôt darksylinc/betsy.
- [S48] Dépôt GPUOpen-Tools/compressonator.
- [S49] Dépôt KhronosGroup/KTX-Software.
- [S50] lib.rs, `ktx2`.
- [S51] docs.rs, `bevy_asset` 0.20.1.
- [S52] Godot, « Import process ».
- [S53] Bazel, « Remote caching ».
- [S54] Dépôt NativeLink/nativelink.
- [S55] l'éditeur de l'app de référence, « Zen Storage Server » (la version 5.9 de l'app de référence).
- [S56] lib.rs, `blake3`.
- [S57] lib.rs, `rkyv`.
- [S58] lib.rs, `zerocopy`.
- [S59] lib.rs, `memmap2`.
- [S60] lib.rs, `notify`.
- [S61] lib.rs, `meshopt`.
- [S62] GPUOpen, « Dense Geometry Format (DGF) ».
- [S63] Dépôt ValveSoftware/Fossilize (MIT).
- [S64] Vulkan Hardware Database (Sascha Willems), fonctions de base, filtre « récent 1 an ».
- [S65] IETF, RFC 9562, mai 2024.
- [S66] lib.rs, `symphonia`.
- [S67] lib.rs, `lewton`.
- [S68] lib.rs, `objc2-metal`.
- [S69] Résultats de recherche (titres seulement) : US 10 388 058, US 12 106 418, US 12 412 332, demande
  18/661 448 ; **textes non lus**.
