# Séquenceur et film — 10. Stack et dépendances ; 13. Écarts, risques, demandes, questions ; 14. Lots (partie 6)
Index : [Sommaire et validation](006-sequenceur-et-film-sommaire-et-validation.md)

## 10. Stack et dépendances

**Dans un jeu livré** (module `sequence` seul) : aucune dépendance tierce nouvelle. `t3dd_sequence`
s'appuie sur `t3dd_base`, `t3dd_math`, `t3dd_collections`, `t3dd_reflect`, `t3dd_ecs`, `t3dd_scene`,
`t3dd_command`, `t3dd_frame`, `t3dd_module`, déjà dans le dépôt.

**Dans l'hôte `film`** : `exr` et `png` (Rust pur), et une crate-frontière d'encodeur par plateforme.

### 10.1 Choix entre candidates (DEC-102)

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| écrire un EXR multicouche, ZIP, PIZ, DWAB (P6) | `exr` 1.74.3 : **offert** (ZIP, PIZ, PXR24, B44 ; DWAA et DWAB écrits depuis 1.74.2) ; Rust sans `unsafe` selon son dépôt | OpenEXR (C++, BSD-3-Clause) par crate-frontière : **offert**, HTJ2K compris | HTJ2K manque à A : sans objet tant qu'un banc ne le demande ; B coûterait une crate-frontière C++ et un `unsafe` que A évite (DEC-083) |
| écrire un PNG 8 et 16 bits (P6) | `png` 0.18.1 : **offert** | `image` : offert, mais tire beaucoup de formats inutiles | rien |
| encodeur vidéo du système sur Apple (P6) | liaisons `objc2-video-toolbox` 0.3.2 et `objc2-av-foundation` 0.3.2 : **offert** (appels `unsafe`, dans une crate-frontière) | `gpu-video` 0.5.0 (Software Mansion, MIT, 2026-11-10) : **offert**, mais tire `wgpu`, `vk-mem` et son propre accès à la carte | B doublerait la couche graphique du moteur ; A se limite aux appels de l'encodeur |
| encodeur du système sous Windows (P6) | `windows` 0.101.0 (Media Foundation) : **offert** | — | — |
| encodeur sous Linux (P6) | `ash` (Vulkan Video) : **offert** pour H.264 et H.265 ; AV1 selon la version des en-têtes `[non vérifié]` | VAAPI (`libva`, C) : offert, une crate-frontière de plus | **rejetée** (DEC-360) : Vulkan Video seul ; sans encodage du pilote, la suite d'images reste |
| encodeur sous Android (P6) | `ndk` 0.9.0 (MediaCodec, MediaMuxer) : **offert** | — | — |
| conteneur Matroska (P6) | écrit par nous, RFC 9559 : **absent** aujourd'hui | `muxide` 0.5.0 (MP4, MIT OR Apache-2.0) : offert pour MP4, tire `tokio`, `clap`, `serde_json` | A : quelques centaines de lignes de Rust sûr, essai contre un lecteur publié |
| échange OpenTimelineIO (P6) | écrit par nous (`T-EDI-17`) | `quercus-otio` 0.7.2 (Rust pur, 2026-11-14) : **non jugé** | A : lecteur et écrivain JSON d'un schéma connu |

### 10.2 Licences, sur toute la chaîne (DEC-061)

Lu sur crates.io le 2026-12-18. Le lot qui ajoute une dépendance relance `cargo deny` avec les options
retenues (`tools/check.sh deny`).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `exr` | 1.74.3 | sans `rayon` (aucun fil hors de l'ordonnanceur) | BSD-3-Clause | `bit_field`, `half`, `multiversion`, `multiversion-macros`, `target-features`, `zune-inflate`, `miniz_oxide` (MIT, Apache-2.0, Zlib en choix) ; `lebe` (BSD-3-Clause) ; `smallvec` (MIT) ; macros : `proc-macro2`, `quote`, `syn`, `rustversion` (MIT OR Apache-2.0) | admise |
| `png` | 0.18.1 | défaut | MIT OR Apache-2.0 | `bitflags`, `crc32fast`, `fdeflate`, `flate2`, `miniz_oxide` (MIT, Apache-2.0, Zlib en choix) | admise |
| `objc2-video-toolbox` | 0.3.2 | les classes de compression | Zlib OR Apache-2.0 OR MIT | `objc2`, `objc2-core-foundation`, `objc2-core-media`, `objc2-core-video` (même famille) `[chaîne complète à relire au lot]` | admise sous réserve |
| `objc2-av-foundation` | 0.3.2 | l'écrivain d'assets | Zlib OR Apache-2.0 OR MIT | même famille | admise sous réserve |
| `windows` | 0.101.0 | Media Foundation | MIT OR Apache-2.0 | crates `windows-*` (même licence) `[à relire au lot]` | admise sous réserve |
| `ash` | 0.38.0 | sans chargement dynamique si la crate de P2 charge déjà Vulkan | MIT OR Apache-2.0 | `libloading` (ISC) si chargement | admise |
| `ndk` | 0.9.0 | médias | MIT OR Apache-2.0 | `ndk-sys`, `jni-sys`, `num_enum`, `thiserror` `[à relire au lot]` | admise sous réserve |

**Refusées** : `ffmpeg-next` 9.1.0 (WTFPL, hors de la liste blanche, et FFmpeg sous LGPL ou GPL) ;
`rav1e` et SVT-AV1 (encodeur AV1 dans le moteur, DEC-358) ; `openh264` (codeur H.264 dans le moteur ;
la licence de brevets de Cisco ne couvre que ses binaires `[non vérifié]`).

### 10.3 Frontières non Rust

Règle : `docs/regles/07-conventions-rust.md`, « Code propre » ; DEC-083, DEC-086. Recherche faite le
2026-12-18 : « safe Rust VideoToolbox encoder », « Rust Media Foundation encoder safe », « Rust Vulkan
Video encode crate », « pure Rust H.264 HEVC encoder », sur crates.io et GitHub.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_film_video_apple` | VideoToolbox, AVFoundation (écrivain d'assets), Core Media, Core Video | crates.io : `objc2-video-toolbox` 0.3.2 (liaisons générées, appels `unsafe`) ; `gpu-video` 0.5.0 (https://github.com/software-mansion/smelter, `unsafe` interne, tire `wgpu`) ; lus le 2026-12-18 | aucune enveloppe sûre de l'encodeur seul ; un codeur en Rust pur serait un codec dans le moteur (DEC-358, brevets) | créer une session de compression, lui donner un tampon de pixels et son instant, vider, finir ; créer l'écrivain, ajouter une piste, écrire les échantillons, finir |
| `t3dd_film_video_windows` | Media Foundation (transformation d'encodage, écrivain de fichier) | crate `windows` 0.101.0 (liaisons, appels `unsafe`) ; aucune enveloppe sûre de Media Foundation trouvée | idem | énumérer les transformations d'encodage ; configurer les types de média ; donner un échantillon ; écrire le MP4 |
| `t3dd_film_video_vulkan` | Vulkan Video (encodage) | `ash` (liaisons, appels `unsafe`) ; `gpu-video` 0.5.0 (même remarque) | idem ; la couche graphique du moteur (P2) ne doit pas être doublée | file d'encodage, session, paramètres, tampon de flux ; seulement ce qui manque au chemin Vulkan de P2 |
| `t3dd_film_video_android` | MediaCodec, MediaMuxer (NDK) | `ndk` 0.9.0 (enveloppes, une part `unsafe`) | idem | créer le codec, donner une image, lire le flux, ranger dans le muxeur |

Chaque crate est **dédiée** à ses appels ; elle expose `VideoEncoder` (§4) et rien d'autre. Elle
n'entre dans `tools/frontieres-autorisees.txt` que par l'agent qui conduit, avec ce dossier (DEC-086).
Les crates tierces qui contiennent de l'`unsafe` : `exr` n'en a pas selon son dépôt ; `png` et
`miniz_oxide` en ont peu, publiées et testées par la communauté depuis des années **[inférence]**.

### 10.4 Ce que toucherait un changement de bibliothèque

| Bibliothèque | Où elle est appelée | Ce qu'un changement toucherait |
|--------------|---------------------|--------------------------------|
| `exr` | `F/src/output/exr.rs` seul | un fichier ; l'essai `exr_round_trip_identical` tient le comportement |
| `png` | `F/src/output/png.rs` seul | un fichier |
| encodeurs du système | une crate-frontière par plateforme, derrière `VideoEncoder` | la crate de la plateforme ; aucune ligne de `t3dd_film` |
| Matroska | `F/src/encode/matroska.rs` | un fichier |
| OpenTimelineIO | `t3dd_sequence_exchange` | la crate d'outil ; rien dans un jeu |

**Pourquoi aucune bibliothèque de séquenceur n'est prise.** Aucune crate Rust publiée ne porte un
temps rationnel exact, une évaluation sur un monde ECS et des commandes datées ; les séquenceurs
publiés sont liés à leur moteur. Le modèle de pistes est déjà celui de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| le brief demande un conseil en brevets **avant** le premier design (DEC-184) | aucun conseil n'a encore lu ; risque résiduel sur les revendications 2 et suivantes | DEC-332 : la spec lit la revendication 1 et prend une voie hors d'elle (§2.9) ; la liste des brevets va au conseil de DEC-172 |
| le brief et `T-FILM-8` citent « AV1 (encodeur logiciel ou matériel du système) » et « l'encodage logiciel prend le relais » | sans encodeur du système, pas de vidéo : les images restent | DEC-358 : aucun encodeur AV1 dans le moteur ; un encodeur logiciel **du système** reste permis s'il existe |
| export USD de l'animation (`T-FILM-4`, SHOULD) | absent de ce design | un seul chemin d'import et d'export, en P4 (DEC-328) |
| débruitage (`T-FILM-6`, SHOULD) | absent | P10 ; l'accumulation converge sans lui |
| APV (`film_apv`) | module déclaré, éteint, non écrit | DEC-358 : après la lecture de ses brevets |
| gestion des couleurs (`T-FILM-10`, MUST) | portée par 024 §3.63 et le design « sorties et couleur » du chantier | aucun doublon (DEC-323) ; ce design écrit l'espace de travail déclaré |
| passes de composition (`T-FILM-9`, MUST) | portées par 014 §3.19 | idem |
| ferme de calcul (`T-FILM-11`, SHOULD) | ce design donne le contrat des plages et la reprise ; le coordinateur est à P9 | brief |

### 13.2 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| la photo complète d'un grand monde est lourde | points de contrôle gros et lents | `prep-film-points-de-controle` ; K plus grand ; photo restreinte aux composants des systèmes `checkpointed` |
| le chemin réfléchi est lent sur beaucoup de canaux | budget du pas dépassé | chemin typé pour les composants courants ; `reflected_writes` lisible ; `bench/sequenceur-pistes` |
| un module oublie un régime d'état | travail refusé | le refus est voulu (DEC-358) ; l'essai à blanc le dit avant tout rendu |
| un pilote Vulkan sans encodage | pas de vidéo sous Linux | suite d'images ; repli dit (DEC-360 : aucun second chemin) |
| durabilité sous Windows (`persist`) | reprise non promise après une coupure de courant | dit dans `film.status` ; la reprise après l'arrêt du processus reste |
| film dans le processus de l'application sur iOS, iPadOS et Android (DEC-360) | un plantage du film emporte l'application ; la mémoire du film et celle de l'application se partagent | risque dit par `film.status` et par l'essai à blanc ; monde isolé gardé ; budget mémoire lu au démarrage et refus `film.gpu_memory_short` avant tout rendu |
| mémoire de la carte à 8K | travail refusé | `film.gpu_memory_short` à l'essai à blanc ; définition admise dite |
| écart FLIP entre familles de cartes au-delà de l'attendu | vérification ailleurs que sur la machine de rendu en échec | borne publiée par banc ; vérifier sur le même appareil |

### 13.3 Demandes aux autres designs

Chaque demande est petite ; elle s'écrit dans le texte du design visé, sur la branche de son lot
(DEC-322). Aucune ne retire une promesse.

| Design | Demande | Pourquoi |
|--------|---------|----------|
| `014-rendu-de-la-scene` (validé) | (a) en film, le mode de référence prend sa gigue par `JitterPlan::offset_for_key` de 032 (forme pure **accordée** par 032, partie 009 §3.11 et partie 017 §13.3 bis) avec la `SampleKey` et la graine du travail ; (b) l'accumulateur s'expose en **somme et poids**, et se reprend depuis une somme et un poids lus (affinage) ; (c) le module `render` cède le sous-domaine `render.job` au module `film` | §3.12, §9 |
| `024-ombres-ciel-et-image` | **toutes accordées** (024, partie 019 §13.2 ter) : (a) `Shutter::FrameFraction { open, length }` ; (b) point de pupille et instant d'obturateur tirés de la `SampleKey` (`R-OCI-16`, lot L19) ; (c) `capture(view, stage, path, profile)` avec profil de sortie nommé (lot L18) ; (d) `CameraLens` porte `#[derive(Animatable)]` (lot L19) ; (e) `WeatherState` déclare son régime d'état (lot L11) | §3.12, §3.16, §3.5, §3.11 |
| `019-animation` (relue) | **accordées** (019, partie 020 §13.3) : (a) `evaluate_curve(curve, at_ticks, part)` reçoit un tick entier et une part dans `[0, 1)` (019 §4.10) ; (b) `reduce_keys`, fonction commune de `t3dd_scene`, métrique passée par l'appelant ; (c) chaque système à état déclare son régime : autorité `checkpointed`, état de classe B rangé sous `cosmetic` ; **reste demandé** : écrire, à côté de `cosmetic`, le régime de film `checkpointed` et la liste des composants copiés (§3.11) | §3.4, §3.9, §3.11 |
| `026-particules` | **accordée** (026, partie 019, partie 014 §3.21 bis, partie 018 §4.2) : le régime de chaque système d'effet ; `EffectsFilmCheckpoint`, `EffectsGridFilmCheckpoint`, `EffectsFluidFilmCheckpoint` | §3.11 |
| `027-physique` | le régime `checkpointed` de ses systèmes (`SolverState` est déjà dans la photo) ; le passage d'un corps en cinématique et retour par commande, pour une séquence | §3.5, §3.11 |
| `017-chargement` | **accordée** (017, partie 014 §9, partie 015) : `stream.view.settled {view}`, lot `stream-residence`, essai `view_settles_when_all_wanted_levels_are_resident` | §3.13 |
| `015-eclairage-et-matieres` | la surcharge de matière d'un objet et les champs des lumières se déclarent animables (chemin typé) | §3.5 |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (P1, validé) | la photo complète (`capture_full`) s'écrit en octets et se relit dans un monde neuf de même catalogue, pour un point de contrôle sur disque ; précision au texte si la forme actuelle est seulement en mémoire `[à vérifier au lot]` | §3.11 |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (P1, validé) | une ligne `("render.job", "film")` dans `CEDED_SUBDOMAINS` | §9 |
| `029-script-et-code-de-jeu` | la couche `shot` lit `ViewClaims` ; le module d'entrées offre la suspension d'une couche d'entrées du joueur, pour `blocks_player_input` | §3.8, §3.7 |
| `020-audio` | rien de neuf : la piste de son et le rendu hors temps réel suffisent ; une source d'enregistrement « micro » est bienvenue (`RecordingSource`) | §3.9 |
| P9 (ferme, régie) | le coordinateur de la ferme lit les fiches d'image ; la piste LTC | §3.15 |
| spec de navigation (chantier des PNJ) | reprendre `NAV-R1` à `NAV-R6`, EX-17 à EX-23, Q-10, Q-11 | DEC-357 |

### 13.4 Ce qui n'a pas pu être vérifié

- La présence de l'extension d'encodage AV1 dans la version d'`ash` que P2 emploiera ; la présence des
  transformations AV1 de Media Foundation sur une machine donnée.
- La couverture de l'encodage ProRes par `objc2-video-toolbox` (classes et constantes).
- La chaîne complète des licences d'`objc2-*`, de `windows` et de `ndk`, options comprises (relue au
  lot).
- La forme exacte de `capture_full` (en mémoire seulement, ou en octets) dans l'ECS.
- La plus grande profondeur d'un chemin de champ dans les composants du moteur (borne de 8).
- Points encore à lire : la liste des pistes d'une ligne de temps publiée, la page de Burley (Owen sur Sobol),
  OpenEXR 3.5, la norme ST 12-3, la licence d'OpenTrackIO, DNxHR, les brevets d'OpenAPV, les échéances
  des brevets H.264 et HEVC.
- Aucun chiffre de ce design n'est mesuré : les gains sont des cibles, sauf les calculs marqués.

### 13.5 Réponses aux questions du film

| Question | Réponse |
|-------------------|---------|
| Q-A encodeur AV1 dans le moteur | non (DEC-358) : §3.17 |
| Q-B effet sans régime d'état | refusé en film (DEC-358) : §3.11 |
| Q-C OpenAPV | module éteint, après lecture des brevets (DEC-358) : §3.17, §13.1 |
| Q-D compression EXR | ZIP, DWAB pour les aperçus (DEC-358) : §3.16 |

### 13.6 Questions pour le mainteneur

La recommandation vient en premier (DEC-088).

Aucune. Les quatre questions de la passe précédente sont tranchées par **DEC-360** (2026-12-18, toutes
les recommandations prises) et écrites à leur place :

| Question tranchée | Réponse de DEC-360 | Où c'est écrit |
|-------------------|--------------------|----------------|
| module `sequence` dans un nouveau projet | actif par défaut | §3.1 |
| vidéo sous Linux | Vulkan Video seul ; VAAPI rejeté | §3.17, §10.1, §11 de la tête |
| film sur iOS, iPadOS et Android | permis dans le processus de l'application ; la perte de la protection contre un plantage est dite | §3.15.2, §5, §13.2 |
| commandes du film | `render.job.*`, sous-domaine cédé par le module `render` | §9 |

### 13.7 Ce qui se tranche par la mesure (défaut, banc, règle)

Le défaut se code sans attendre le banc (DEC-223) ; le banc change la valeur, jamais la forme.

| Point | Défaut | Banc | Règle |
|-------|--------|------|-------|
| TM-SQ1 taille d'un bloc de canaux | 256 | `bench/sequenceur-pistes` | la plus rapide au-delà du bruit, sur 1 et N workers |
| TM-SQ2 naissance du monde d'évaluation | projection complète des objets visibles | `bench/sequenceur-copie` | sous une seconde sur la scène d'essai, sinon projection différée par défaut |
| TM-SQ3 avance du préchargement | 2 s | `bench/sequenceur-prechargement` | plus petite avance sans retard, plus 50 % |
| TM-FI1 intervalle des points de contrôle | une seconde de film | `prep-film-points-de-controle` | rejeu moyen sous 10 % du rendu d'une image |
| TM-FI3 nombre d'échantillons par défaut | 8 × 4 | `bench/film-accumulation` | erreur FLIP sous un seuil publié contre la référence, sur la scène du banc |
| TM-FI4 compression EXR | ZIP (DEC-358) | `prep-film-exr` | publié seulement ; le défaut est une décision |
| TM-FI5 mode de calcul Metal en film | le même binaire qu'en jeu | `prep-film-math-sure` | le mode sûr seulement si deux lancements diffèrent |
| TM-FI6 vérification à la reprise | `hash` | `bench/film-reprise` | `size` seulement si `hash` coûte plus de 5 % du rendu |

### 13.8 Ce que le relevé de Trillion3D a apporté

| Notion | Traitement |
|--------|------------|
| film à part de la façon de le jouer (version 2) | retenue (§3.2, §3.7) |
| temps entiers, jamais de secondes flottantes | dépassée : temps rationnel exact (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| arbitre de vue (dernière lecture l'emporte) | dépassée : table des plans par vue, priorité puis ordre de départ |
| fondu de caméra intégré | retenu, avec toute courbe du document |
| clé automatique en un pas d'annulation | retenue (`sequence.key.set`, transaction) |
| schéma publié des champs | retenu (`sequence.fields`) |
| garde « zéro allocation » | retenue (C-2) |
| lecteur du moteur, courbes, tolérance de 0,5 s, priorité en nombre entier, caméra de cinéma et ses valeurs | conçus ici, avec nos noms et nos valeurs |
| cadence 25, plage de 5 s, profondeur 8, plafond de 500 tours | indices de Trillion3D, à mesurer en natif (T3D-9) ; nos défauts ont leur règle (§9, « Réglages ») |

### 13.9 Ce que ce design change par rapport aux premières propositions

| Première proposition | Ce design | Pourquoi |
|-------------------------|-----------|----------|
| huit genres de piste (§4, Q-4) | quatre genres de piste à courbe et trois genres de section | l'« apparition d'un objet » est un objet du document et une piste de propriété ; le clip de squelette est un genre de section (019) ; moins de code, même couverture |
| profondeur 16, affine composée (Q-5) | retenu | — |
| clé (instant, piste, section, rang) (Q-7) | (instant, rang de piste aplatie, rang de clé) | une section est une clé de sa piste : le rang de section est déjà dans le rang de clé |
| trois régimes d'état, K = une seconde (Q-8) | retenu (DEC-358) | — |
| fichier temporaire, `fsync`, renommage, ligne de manifeste (Q-9) | `persist` de P1, puis une fiche par image | aucun second protocole d'écriture ; une ligne ajoutée à un manifeste ne se protège pas par `persist`, une fiche par image si |
| suite de points au banc (§2.6) | suite temporelle fixée : van der Corput en base 2 ; gigue spatiale : celle de la vue, par `JitterPlan::offset_for_key` (032) | la suite temporelle doit donner des instants **exacts** et **progressifs** ; la base 2 est la seule qui donne les deux avec une cadence fille sous 2³² |
| « copie à l'écriture » de la scène (§2.3) | projection partielle dans un monde secondaire | l'ECS n'a pas de copie à l'écriture ; la projection existe et se mesure (`bench/sequenceur-copie`) |
| mode `safe` de Metal pour le film (§2.5) | seulement si le banc montre un écart entre deux lancements | un même binaire est reproductible d'un lancement à l'autre **[inférence]** ; le banc tranche |
| aide « cadence fille » dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§5) | non demandée | `Rate::new(num × m, den)` suffit, avec son refus |

## 14. Découpage en lots

`S/` = `crates/t3dd_sequence/`, `F/` = `crates/t3dd_film/`, `X/` = `crates/t3dd_sequence_exchange/`,
`E/` = `crates/t3dd_editor/`. Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062).
« Lignes partagées » : les lignes qu'un lot ajoute dans un fichier qu'il ne possède pas ; elles sont
seules de leur sorte dans ce fichier, et l'agent qui conduit les fusionne.

| Lot | Contenu | Fichiers possédés | Lignes partagées | Dépend de | Critère de fin |
|-----|---------|-------------------|------------------|-----------|----------------|
| `sequenceur-document-et-plan` | crate `t3dd_sequence` ; composants de la frise, des liaisons et du lecteur ; registre des genres de section ; compilation par piste, `SequencePlan` ; `TimeMap` ; cycles et profondeur | `S/Cargo.toml`, `S/src/lib.rs`, `S/src/document/**`, `S/src/plan/**`, `S/src/time/**`, `S/src/genres/**`, `S/tests/plan.rs` | `Cargo.toml` racine (membre) ; liste des modules du moteur (`sequence`) ; `docs/regles/16-decoupage-en-crates.md` (une ligne) | design validé ; `animation-evaluateur-de-courbes` (019) fusionné | essais de plan de §12.2 ; `tools/check.sh` |
| `sequenceur-evaluation` | système `sequence.write` ; chemins typé et réfléchi ; `PriorValues` ; événements et commandes datées ; base de temps ; transport ; tête prédite ; vérification d'écrasement | `S/src/eval/**`, `S/src/transport/**`, `S/src/events/**`, `S/src/prior/**`, `S/tests/eval.rs`, `S/tests/transport.rs` | les lignes `mod …;` de `S/src/lib.rs` ; une ligne d'inscription animable dans le module de la transformation, de la visibilité, des lumières, de la matière, de `CameraLens` (demandes §13.3) | `sequenceur-document-et-plan` | C-2, C-5 ; essais d'évaluation ; `t3d_s1`, `s4`, `s6`, `s12`, `s13`, `s15`, `s17`, `s18`, `s19` |
| `sequenceur-plans-et-vues` | genre `shot` ; `ViewClaims` ; fondus ; visée, suivi, mise au point ; branchement à la couche de 029 quand elle existe | `S/src/shot/**`, `S/src/views/**`, `S/tests/shots.rs` | les lignes `mod …;` de `S/src/lib.rs` | `sequenceur-evaluation` | `two_views_two_shots`, `shot_blend_keeps_its_curve`, `t3d_s7`, `s8`, `s9`, `s10` |
| `sequenceur-apercu-et-enregistrement` | monde d'évaluation de l'éditeur ; auto-clé ; `RecordingSource` ; outils de clés ; sous-séquences et prises | `S/src/preview/**`, `S/src/record/**`, `S/src/keys/**`, `S/tests/preview.rs` | les lignes `mod …;` de `S/src/lib.rs` | `sequenceur-evaluation` ; `reduce_keys` (019, accordée) fusionné | `evaluation_never_writes_document` ; `t3d_s2`, `s3`, `s5`, `s11` |
| `sequenceur-film-travail` | crate `t3dd_film` ; hôte `film` ; soumission, étapes, essai à blanc ; recette ; fiches ; reprise ; plages | `F/Cargo.toml`, `F/src/lib.rs`, `F/src/job/**`, `F/src/host/**`, `F/src/recipe/**`, `F/src/records/**`, `F/src/ranges/**`, `F/tests/job.rs` | `Cargo.toml` racine (membre) ; rôle d'hôte `film` dans la façade (une ligne) ; `CEDED_SUBDOMAINS` (une ligne, demande §13.3) | `sequenceur-evaluation` | `film_job_touches_no_global_setting`, `frame_without_record_is_redone`, `recipe_mismatch_refuses_resume` |
| `sequenceur-film-etats` | régimes d'état, registre, passe d'état, points de contrôle | `F/src/state/**`, `F/tests/state.rs` | les lignes `mod …;` de `F/src/lib.rs` | `sequenceur-film-travail` ; demande à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` faite | `film_frame_n_alone_equals_frame_n_in_order`, `state_regime_missing_refused` |
| `sequenceur-film-echantillons` | `SampleKey`, cadence fille, profil d'obturateur, conduite de l'accumulation, affinage | `F/src/samples/**`, `F/src/accumulate/**`, `F/tests/samples.rs` | les lignes `mod …;` de `F/src/lib.rs` | `sequenceur-film-travail` ; demandes à 014 et 024 faites | `shutter_instants_exact_on_child_rate`, `refine_equals_one_go`, `film_run_twice_same_bits` |
| `sequenceur-film-sorties` | EXR, PNG, image d'affichage, étape `encode`, Matroska, table des encodeurs | `F/src/output/**`, `F/src/encode/**`, `F/tests/output.rs` | les lignes `mod …;` de `F/src/lib.rs` ; `exr` et `png` dans `[workspace.dependencies]` | `sequenceur-film-travail` | `exr_round_trip_identical`, `encoder_fallback_is_reported`, `matroska_written_is_read_by_reference_parser` |
| `sequenceur-video-apple` | crate-frontière Apple | `crates/t3dd_film_video_apple/**` | `Cargo.toml` racine (membre, dépendances `objc2-*`) ; `tools/frontieres-autorisees.txt` (agent qui conduit seul) | `sequenceur-film-sorties` | encodage H.264, HEVC, ProRes mesuré ici |
| `sequenceur-video-windows` | crate-frontière Windows | `crates/t3dd_film_video_windows/**` | idem (dépendance `windows`) | `sequenceur-film-sorties` | compilé et essayé par la CI Windows |
| `sequenceur-video-vulkan` | crate-frontière Vulkan Video | `crates/t3dd_film_video_vulkan/**` | idem (dépendance `ash`, version de P2) | `sequenceur-film-sorties` | compilé et essayé par la CI Linux |
| `sequenceur-video-android` | crate-frontière Android | `crates/t3dd_film_video_android/**` | idem (dépendance `ndk`) | `sequenceur-film-sorties` | compilé pour la cible Android |
| `sequenceur-echange` | lecteur et écrivain OpenTimelineIO | `X/**` | `Cargo.toml` racine (membre) | `sequenceur-document-et-plan` | `otio_round_trip_public_timelines` |
| `sequenceur-editeur` | frise, courbes, file des travaux, lignes d'inspecteur | `E/src/panels/sequence_timeline.rs`, `E/src/panels/sequence_curves.rs`, `E/src/panels/film_queue.rs`, `E/tests/sequence_panels.rs` | registre des panneaux de `t3dd_editor` (trois lignes) | `sequenceur-plans-et-vues`, `sequenceur-apercu-et-enregistrement`, `sequenceur-film-travail` | parité des panneaux (chaque geste est une commande) |
| `sequenceur-bancs` | bancs de §12.3 et §12.4 | `bench/sequenceur-*/**`, `bench/film-*/**`, `bench/prep-film-*/**` | — | les bancs préparatoires d'abord ; les autres après leurs lots | fiches publiées, machine, commande, commit |

Ordre :

```
animation-evaluateur-de-courbes (019)
        └─► sequenceur-document-et-plan ─┬─► sequenceur-echange
                                         └─► sequenceur-evaluation ─┬─► sequenceur-plans-et-vues ───────┐
                                                                    ├─► sequenceur-apercu-et-enregistrement ┤
                                                                    └─► sequenceur-film-travail ─┬─► sequenceur-film-etats
                                                                                                 ├─► sequenceur-film-echantillons
                                                                                                 └─► sequenceur-film-sorties ─► sequenceur-video-*
                                                       sequenceur-editeur ◄──────────────────────────────┘
```

Deux lots ne possèdent jamais le même fichier. Les lignes `mod …;` de `S/src/lib.rs` et de `F/src/lib.rs`
sont les seules lignes partagées dans une crate de ce design.

### 14.1 Ce que chaque lot lit avant de coder

DEC-260 : la consigne d'un lot porte la spec et le design du sujet.

| Lot | Lit en plus de ce design |
|-----|--------------------------|
| `sequenceur-document-et-plan` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, §3.22.3 ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13 ; 019 §3.36, §3.41 |
| `sequenceur-evaluation` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, §3.16 ; `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16 (dates) ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (accès réfléchi) ; 027 (cibles cinématiques) |
| `sequenceur-plans-et-vues` | 014 §3.8 (vues), 024 §3.67 et API §4.6 (`CameraLens`) ; 029 §3.44, §3.45 |
| `sequenceur-apercu-et-enregistrement` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.15 (projections) ; 019 §3.37 (réduction) ; lots P1 des mondes secondaires |
| `sequenceur-film-travail` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 (`persist`), §3.7.1 (travaux reprenables) ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13 (hôte sans fenêtre) |
| `sequenceur-film-etats` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 ; 026 §3.16, §3.20, §3.21 ; 027 (photo) |
| `sequenceur-film-echantillons` | 014 §3.19 ; 024 §3.66, §3.67 ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 2 (Philox) |
| `sequenceur-film-sorties` | 024 API §4.6 (`capture`) ; 020 §3.49 (WAV) ; RFC 9559 |
| `sequenceur-video-*` | §10.3 ; la documentation du système, relue au lot |
| `sequenceur-echange` | schéma JSON d'OpenTimelineIO 0.18.1 |
| `sequenceur-editeur` | DEC-063, DEC-265 (composants) ; §9 « Dans l'éditeur » de la tête |

### 14.2 Ce que la relecture complète vérifie en plus (DEC-078)

- aucun doublon : aucun second évaluateur de courbes, aucune écriture de fichier hors de `persist`,
  aucun verbe de travail hors de `job.*`, aucune caméra hors de `CameraLens` ;
- aucun nom d'un produit tiers dans le code, les commandes, les réglages ;
- chaque refus a son code de §4.1 et ses détails ;
- chaque réglage de §9 est déclaré, avec sa source ;
- les essais `t3d_s*` existent pour chaque difficulté de §2.11.

### 14.3 Toutes les lignes partagées, en un endroit

| Fichier (non possédé par ce design) | Ligne ajoutée | Lot |
|-------------------------------------|---------------|-----|
| `Cargo.toml` racine | membres `t3dd_sequence`, `t3dd_film`, `t3dd_sequence_exchange`, `t3dd_film_video_*` ; `exr`, `png`, `objc2-video-toolbox`, `objc2-av-foundation`, `windows` (fonctions de Media Foundation), `ndk` dans `[workspace.dependencies]` | lots qui créent chaque crate |
| liste des modules du moteur | `sequence`, `film` | `sequenceur-document-et-plan`, `sequenceur-film-travail` |
| façade de l'hôte | rôle d'hôte `film` | `sequenceur-film-travail` |
| `crates/t3dd_command/src/grammar.rs` | `("render.job", "film")` dans `CEDED_SUBDOMAINS` | `sequenceur-film-travail` |
| modules des composants animables | une inscription `register_animatable` chacun | `sequenceur-evaluation` |
| registre des panneaux de `t3dd_editor` | trois panneaux | `sequenceur-editeur` |
| `tools/frontieres-autorisees.txt` | quatre crates-frontière | l'agent qui conduit seul, dossier fait (DEC-086) |
| `docs/regles/16-decoupage-en-crates.md` | les crates neuves | `sequenceur-document-et-plan` |

### 14.4 Quand ce design est livré

Les cases du brief du chantier qui tiennent à ce design :

- une séquence se joue en jeu, en réseau et dans l'aperçu de l'éditeur, sur une copie, sans écrire le
  document ;
- une séquence se rend image par image sans saut, et s'exporte en EXR et en vidéo par l'encodeur du
  système de la machine de mesure ;
- le rendu d'un même instant donne la même image au bit près à chaque lancement
  (`film_run_twice_same_bits`) ;
- un travail se reprend après une coupure (`bench/film-reprise`) ;
- tout se pilote par commandes ; les chemins bloqués sont visibles (`film.encoders.list`,
  `film.status`) ;
- les bancs de §12 sont publiés avec machine, commande et commit ;
- les fichiers de travail, points de contrôle et sorties d'essai sont effacés (DEC-131).
