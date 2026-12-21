# Design — Le séquenceur et le rendu de film : pistes, évaluation pure à l'instant, temps exact, plans et vues, film sur monde isolé, accumulation, sorties, reprise à l'image

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 |
| **Specs d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/004-etude-reference.md` (en entier, §14 à §16 compris) ; étude `005-etudes-etude-sequenceur-et-film.md` (2026-12-18) ; étude de Trillion3D `001-…` à `003-…` ; brief `docs/specs/P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/005-chantier-sequenceur-et-film.md` |
| **Crates concernées** | neuves : `t3dd_sequence` (module `sequence`), `t3dd_film` (module `film`), `t3dd_sequence_exchange` (outil), crates-frontière `t3dd_film_video_apple`, `t3dd_film_video_windows`, `t3dd_film_video_vulkan`, `t3dd_film_video_android` ; lignes partagées listées au §14.3 |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§3.13), `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.16), `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§3.17.2), `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.20, §3.22.3), `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§3.4.1, §3.7.1, §3.16), `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (§3.19) ; relus ou brouillons : `019-animation/009-animation-sommaire-et-validation.md` (RELUE), `020-audio/010-audio-sommaire-et-validation.md`, `024-ombres-ciel-et-image/008-…`, `032-image-temporelle-et-montee-en-resolution/007-…`, `026-particules/011-…`, `027-physique/009-…`, `017-chargement-des-assets-en-continu/007-…`, `029-script-et-code-de-jeu/` |

Sources de ce design, lues le 2026-12-18 : la spec `004` et l'étude `005` en entier ; l'étude de Trillion3D
en entier ; le brief du chantier ; les décisions DEC-181, DEC-182, DEC-201, DEC-313, DEC-323 à DEC-360
(texte complet de les specs, surtout DEC-335, DEC-349, DEC-357,
DEC-358, DEC-360) ; les règles `02` à `05` et `07` à `11` ; les designs ci-dessus, aux sections citées ; le code de
`t3dd_base` (`Rate`), `t3dd_command` (`TimeBase`, `persist`), `t3dd_ecs` (accès réfléchi),
`t3dd_reflect` ; crates.io et la RFC 9559, lus le 2026-12-18 (DEC-313). Rien ne vient du source de l'app
de référence : ses constats sont ceux de la spec et de l'étude. « Unreal » nomme l'app de référence, le
concurrent à battre, jamais un modèle (DEC-323). **La navigation n'est pas ici** (DEC-357).

## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section déplacée, son
titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-24 de `004`, questions Q-1 à Q-11, exigences de Trillion3D et de 019, décisions, ce qui existe déjà et que ce design réutilise, qui possède quoi, face à Unreal choix par choix, brevets, défauts locaux, difficultés S1 à S22 |
| [008-architecture-document-pistes-et-evaluation.md](008-architecture-document-pistes-et-evaluation.md) | 3.1 à 3.9 : modules, document de séquence, genres de piste et de section, compilation, temps, évaluation et écriture, copie d'évaluation, événements, transport, réseau, son, plans et vues, enregistrement, table des chemins |
| [009-film-monde-isole-etats-et-accumulation.md](009-film-monde-isole-etats-et-accumulation.md) | 3.10 à 3.15 : travail de film, monde isolé, régimes d'état, passe d'état, échantillons purs, accumulation et affinage, résidence, recette, reprise à l'image, plages |
| [010-sorties-api-execution-et-memoire.md](010-sorties-api-execution-et-memoire.md) | 3.16 à 3.18 : sorties d'image, vidéo par le système, Matroska ; 4. API publique et codes d'erreur ; 5. Modèle d'exécution ; 6. Mémoire |
| [011-commandes-reglages-tests-et-bancs.md](011-commandes-reglages-tests-et-bancs.md) | 9. Surface de commande, événements, réglages, constantes ; 12. Tests, bancs et fiches |
| [012-dependances-ecarts-questions-et-lots.md](012-dependances-ecarts-questions-et-lots.md) | 10. Stack, licences, frontières non Rust ; 13. Écarts, risques, demandes aux autres designs, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il donne au moteur un séquenceur à pistes qui joue en jeu, en réseau et dans
l'éditeur, et un rendu de film image par image hors du temps réel. Il ajoute seulement ce qui manque :
le format des pistes (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), l'évaluateur de courbes (019, DEC-349), le temps rationnel
(`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), l'horloge image par image (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), les travaux reprenables et l'écriture sûre
(`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), le mode de référence du rendu (014) et la caméra physique (024) existent déjà.

| Ce que ce design ajoute | Section |
|-------------------------|---------|
| le document de séquence en composants, sans clé de format neuve ; liaisons ; lecteurs | §3.2 |
| le registre des genres de section, où 019 inscrit le clip de squelette | §3.2 |
| la compilation par piste touchée, tête gardée | §3.3 |
| l'application de temps affine rationnelle des sous-séquences | §3.4 |
| le point d'écriture déclaré, l'état d'avant, la copie d'évaluation de l'éditeur | §3.5 |
| l'ordre total des événements | §3.6 |
| la tête prédite et répliquée ; le transport | §3.7 |
| la table des plans par vue ; fondus, visée, suivi, mise au point | §3.8 |
| le travail de film sur un monde isolé ; régimes d'état ; passe d'état ; points de contrôle | §3.10, §3.11 |
| les échantillons purs, la cadence fille, l'accumulation en somme et poids, l'affinage | §3.12 |
| la recette ; la fiche par image ; la reprise à l'image | §3.13, §3.14 |
| les sorties EXR et PNG ; la vidéo par l'encodeur du système ; Matroska | §3.16, §3.17 |

**Non-objectifs, et où ils sont traités.** Navigation, maillage, foules : spec de navigation du
chantier des PNJ (DEC-357). Courbes, squelettes, clips : 019. Caméra physique et effets de caméra : 024.
Passes de composition : 014. Gestion des couleurs : 024 §3.63 et le design « sorties et couleur ». Ferme
de calcul et régie : P9. Débruitage : P10. Export USD : P4. Détail : §2.13.

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **image N recalculée seule**, aucun réchauffage : 0 image jetée par plan, contre jusqu'à 32 images de rendu jetées par défaut ; 25,6 % de rendus en moins sur un plan de 96 images **[calcul]** (C-10 du film) | `SEQ-F1`, CL-12, `004` §4.2 | `prep-film-evaluation-pure` (mêmes octets), `bench/film-reprise` (temps par plan) |
| **temps exact** : aucune image perdue ni déplacée sur 24 h à toute cadence d'EX-1, instants d'obturateur compris ; aucune limite à 24,8 h | `SEQ-F3`, CL-1, CL-2 | `prep-temps-rationnel` (P1), `prep-film-temps-sous-echantillons` |
| **reprise à l'image** : une coupure ne coûte que l'image en cours ; une image se vérifie en la refaisant | `004` §4.2 (aucune reprise lue) | `bench/film-reprise` (100 coupures, mêmes octets) |
| **image plus belle à coût égal** (C-11) : flou de mouvement et profondeur de champ exacts par échantillon, accumulés sur la carte en somme et poids, affinables sans refaire ; un échantillon ne coûte pas un pas du monde | `004` §4.2 points 4 et 5 | `bench/film-accumulation` (erreur contre la référence, temps par échantillon) |
| **même film sur toute plateforme à carte graphique**, vidéo par l'encodeur du système, repli dit ; ordre d'événements stable ; plusieurs vues | `SEQ-F9`, CL-5, CL-9 | `bench/film-export`, `prep-film-ordre-evenements`, `two_views_two_shots` |

## 2. Exigences reprises des specs
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.6 Ce qui existe déjà et que ce design réutilise
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.7 Qui possède quoi
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
## 3. Architecture
[008-architecture-document-pistes-et-evaluation.md](008-architecture-document-pistes-et-evaluation.md)
### 3.1 à 3.9 Document, compilation, temps, évaluation, événements, transport, plans
[008-architecture-document-pistes-et-evaluation.md](008-architecture-document-pistes-et-evaluation.md)
### 3.10 à 3.15 Film, monde isolé, régimes d'état, échantillons, accumulation, reprise
[009-film-monde-isole-etats-et-accumulation.md](009-film-monde-isole-etats-et-accumulation.md)
### 3.16 à 3.18 Sorties d'image et vidéo
[010-sorties-api-execution-et-memoire.md](010-sorties-api-execution-et-memoire.md)
## 4. API publique
[010-sorties-api-execution-et-memoire.md](010-sorties-api-execution-et-memoire.md)
## 5. Modèle d'exécution
[010-sorties-api-execution-et-memoire.md](010-sorties-api-execution-et-memoire.md)
## 6. Mémoire
[010-sorties-api-execution-et-memoire.md](010-sorties-api-execution-et-memoire.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Lecteurs, têtes, liaisons : des composants ; plan compilé en colonnes ; événements en messages ; aucun objet à rappels ; aucun `Rc` ni `Arc` dans les données | revue ; `events_are_messages` |
| D2 | oui | Évaluation des canaux par blocs sur les workers ; écritures typées en systèmes parallèles ; compilation en travail de fond ; images du film réparties sur plusieurs processus | `bench/sequenceur-pistes` (C-4) ; `bench/film-ferme` |
| D3 | oui | En jeu, la séquence écrit dans le pas, le rendu lit la publication ; en film, l'image n s'écrit pendant que n + 1 se rend | revue ; `film.images_in_flight` |
| D4 | oui | Plan, colonne de valeurs, `PriorValues`, anneau d'événements réservés au départ ; boucle des échantillons sans allocation | **C-2** : `sequence_write_allocates_nothing`, `film_sample_loop_allocates_nothing` |
| D5 | oui | Composants réfléchis par les macros d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; chemins de champ résolus une fois, à la compilation | revue |
| D6 | oui | Aucun pipeline propre au séquenceur ; le film attend les pipelines (`wait_offline`), aucune compilation dans une image | C-3 de 014 |
| D7 | sans objet | le séquenceur écrit des valeurs ; le rendu est celui de 014, piloté par la carte | — |
| D8 | sans objet | aucune passe à nous : l'accumulation est le mode de référence de 014, dans son graphe | — |
| D9 | oui | Aucun script visuel : commandes datées et événements nommés ; programmes en Rust | revue |
| D10 | oui | Compilation par piste touchée, échangée entre deux pas, tête gardée ; séquence rechargée sans relancer l'éditeur | `t3d_s1_edit_keeps_head`, `compile_touches_only_changed_tracks` |
| D11 | oui | Le film tourne dans un processus `film` sans fenêtre ; un plantage n'emporte pas l'éditeur ; l'aperçu vit dans un monde à part | essai de plantage de l'hôte `film` ; `film.status` |
| D12 | oui | Tête prédite et répliquée ; temps pur ; positions en `f64` ; plans écrits dans le repère du monde | `head_is_a_pure_function_of_state_and_step` |
| D13 | oui | Aucune compilation ni chargement dans un pas ; objets apportés par la projection sous budget ; préchargement en avance ; en film, attente de résidence hors temps réel | `sequence.asset_late` ; revue |
| D14 | oui | Petites crates ; registres par pointeurs de fonction et objets de trait, aucune générique publique entre crates ; crates-frontière dédiées | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Séquences secondaires en famille à budget (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9) ; rien de bloquant dans un pas ; le pas ne ralentit jamais | `family_never_slows_the_step` avec la famille `sequence_secondary` |
| D16 | oui | Aucun lecteur actif : aucun nœud ; en pause : une comparaison ; une piste sans clé qui change n'écrit rien de neuf ; monde d'évaluation seulement si l'aperçu est ouvert | **C-5** : `idle_sequence_costs_nothing`, `sequence_off_costs_nothing` |

Défauts locaux relevés par la spec : `SEQ-F1` à `SEQ-F9`, chacun avec sa réponse et sa vérification, en
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md) (§2.10). `NAV-F1` à
`NAV-F6` vont à la spec de navigation (DEC-357).

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent des tables des chemins (§3.9.1, §3.15.2, §3.17).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-FILM-1` temps du cinéma | MUST | oui (de P1) | `RationalTime` partout ; cadence fille des instants d'obturateur (§3.4, §3.12) | mesurable |
| `T-FILM-2` image par image, extraction à un instant | MUST | oui | `lockstep` et `sample_at` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; évaluation pure à l'instant (§3.10, §3.11) | mesurable |
| `T-FILM-3` séquenceur à pistes | MUST | oui | §3.2 à §3.8 | mesurable |
| `T-FILM-4` échange OpenTimelineIO et USD | SHOULD | OpenTimelineIO : oui ; USD : plus tard (P4, DEC-328) | §3.9 | mesurable |
| `T-FILM-5` accumulation, repère de convergence | MUST | oui | §3.12 ; référence à 4 096 échantillons | mesurable |
| `T-FILM-6` débruitage de film | SHOULD | plus tard (P10) | — | — |
| `T-FILM-7` EXR multicouche, suites d'images | MUST | oui | `exr` 1.74.3 (§3.16) | mesurable |
| `T-FILM-8` vidéo par les codecs du système | SHOULD | oui, **sans encodeur AV1 dans le moteur** (DEC-358) | §3.17 | macOS mesurable ; le reste conçu |
| `T-FILM-9` passes de composition | MUST | par 014 §3.19 | couches EXR (§3.16.1) | mesurable |
| `T-FILM-10` gestion des couleurs | MUST | par 024 §3.63 et le design « sorties et couleur » | espace de travail écrit dans l'en-tête | — |
| `T-FILM-11` file de rendu reprenable, ferme | SHOULD | oui (file, reprise, plages) ; ferme : P9 | §3.10, §3.14, §3.15 | mesurable sur une machine |
| `T-FILM-12` caméra de cinéma physique | SHOULD | par 024 (`CameraLens`) ; animée par pistes ; obturateur rationnel demandé | §3.8, §13.3 | mesurable |
| `T-EDI-15` évaluation sans état, table compilée, identité stable | MUST | oui | §3.3, §3.5 ; le banc de 10⁴ pistes et du saut quelconque est une scène de `bench/sequenceur-pistes` | mesurable |
| `T-EDI-16` pré-roulement et cache des choses à état ; aperçu et rendu final de même évaluation | SHOULD | oui | régimes d'état (§3.11) ; dans l'aperçu, un saut sur un effet à état passe par le saut des effets de 026 (`effects.advance`) et son coût s'affiche (`sequence.status`, `seek_cost_ms`) | mesurable |
| `T-EDI-17` OpenTimelineIO écrit par nous | SHOULD | oui | `t3dd_sequence_exchange` | mesurable |
| `T-EFX-26` film des effets identique au bit près | MUST | oui (avec 026) | ordre stable, Philox, régimes d'état | mesurable |
| `T-AUD-4`, `T-AUD-15` son daté, hors temps réel | MUST, SHOULD | par 020 | piste de son ; étape `audio` | selon 020 |
| `T-JEU-14` le plan est une couche de la caméra de jeu | MUST | oui | §3.8 : couche `shot` de 029 quand le module `camera` est pris | à P7 |
| `T-NON-19` aucun codec propriétaire écrit par nous | interdit | respecté | §3.17 | revue |
| `T-NON-21`, `T-NON-56` séquenceur à paires de clés ; édition dans une ligne de temps | interdit | respecté : clés de valeurs, aucune unité persistante (§2.9) ; US 7,805,678 B1 (Apple), revendication 1 lue le 2026-12-18 : la frise montre toutes les pistes de la séquence, **jamais** selon la sélection dans la vue 3D (§2.9) | §2.9, §3.9 | revue ; `timeline_never_follows_viewport_selection` |
| `T-NON-41` identité à l'octet entre familles de cartes | interdit | respecté : tolérance FLIP publiée | §3.13 | — |

Aucune technique MUST du chantier n'est en écart du fait de ce design : `T-FILM-9` et `T-FILM-10` sont
tenues par leurs propriétaires (§13.1).

### État de l'art

Recherche de l'étude `005` (2026-12-18), reprise et vérifiée le 2026-12-18 pour ce design (DEC-313 :
crates.io pour `exr`, `png`, `objc2-*`, `windows`, `ndk`, `ash`, `gpu-video`, `muxide` ; RFC 9559 ; PyPI
pour OpenTimelineIO).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| évaluation sur une copie des données, graphe propre au rendu | Blender, documentation du graphe de dépendances (lue par `005` §2.3, 2026-12-18) | image N seule ; éditeur libre pendant le rendu | **oui** (projection dans un monde secondaire) | `prep-film-evaluation-pure`, `bench/sequenceur-copie` |
| points de contrôle de simulation, reprise depuis le dernier valide | Houdini, nœud `dopnet` (lu par `005` §2.7) | saut exact pour les effets à état | **oui** | `prep-film-points-de-controle` |
| arrêt et reprise d'un rendu progressif | Houdini `husk` (`005` §2.3, §2.6) | affinage sans refaire | **oui** (somme et poids, suite progressive) | `refine_equals_one_go` |
| profil d'obturateur en courbe de poids | Unity Recorder 5.1.8 (2026-11-09, `005` §2.6) | flou plus juste | **oui** | `bench/film-accumulation` |
| obturateur en temps relatif à l'image | OpenUSD, `UsdGeomCamera` (`005` §2.4) | instants exacts | **oui** (fraction rationnelle, demande à 024) | `shutter_instants_exact_on_child_rate` |
| temps en « flicks » (1/705 600 000 s) | Facebook, dépôt archivé (`005` §2.1) | — | **non** : faux à 165 Hz et pour la demi-image **[calcul de `005`]** ; `RationalTime` fait mieux | — |
| HTJ2K dans OpenEXR 3.4 | ASWF, notes 3.4.0 (2025-09-05) ; mesures Pranckevičius (2025-07-08), Valgaeren (2026-02-02) | fichiers un peu plus petits, décodage plus lent | **non** pour le défaut (DEC-358) ; banc possible | `prep-film-exr` |
| DWAA et DWAB écrits en Rust pur | crate `exr` 1.74.2 (2026-07-10) et 1.74.3 (2026-11-09, transformée DWA plus rapide sur NEON) | aperçus légers | **oui** (DEC-358) | `prep-film-exr` |
| encodage AV1 par Vulkan Video | `VK_KHR_video_encode_av1`, ratifiée le 2024-09-23 (registre Khronos, `005` §2.9) | vidéo sous Linux | **oui, par le pilote seulement** (DEC-358) | conçu sans être mesuré |
| ProRes par l'encodeur du système | ASWF, guide ProRes : 1 à 3,4 dB de PSNR de plus que `prores_ks` (`005` §2.9) | qualité vidéo | **oui** | `prep-film-codecs-systeme` |
| Matroska normalisé | RFC 9559, IETF, octobre 2024 (lue le 2026-12-18) | conteneur ouvert partout | **oui** | `matroska_written_is_read_by_reference_parser` |
| écriture synchronisée sur Apple | page `fsync(2)` d'Apple ; SQLite `PRAGMA fullfsync` (`005` §2.10) | reprise sûre | **oui**, par `persist` de P1 | `prep-film-ecriture-atomique` |
| graphe de rendu « prêt pour la production », profondeur de champ par accumulation | Unreal 5.8, notes de version (2026-06-17, `005` §2.6) | — | **dépassé** : accumulation sur la carte, instants exacts, affinage | `bench/film-accumulation` |
| suites à faible écart pour la gigue (Halton 2-3, R2) | 032 (`JitterSequence`, partie 009 §3.11, état de l'art de son étude) | moins d'échantillons pour une erreur donnée | **oui, par 032** : `JitterPlan::offset_for_key` (accordée) ; aucune suite propre au film | `jitter_for_a_key_is_pure` (032), `prep-film-accumulation` |

### Notions tirées de Trillion3D

Règle : `docs/regles/11-trillion3d.md` ; notions, pas plafond. Ce que T3D tient du tiers ne se reprend pas
(T3D §10.1). Détail : §2.11 et §13.8.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| le film et sa façon de jouer sont séparés (version 2) | **retenu** : document sans réglage de lecture ; `sequence.player@1` | `t3d_s22_document_has_no_playback_setting` |
| temps en microsecondes entières | **dépassé** : temps rationnel exact | `prep-temps-rationnel` |
| recompilation entière à chaque modification (S1) | **dépassé** : compilation par piste, tête gardée | `t3d_s1_edit_keeps_head` |
| séquence jouée avant scripts et rig, réécrite après (S6) | **dépassé** : point d'écriture déclaré, écrasement vu | `t3d_s6_late_write_reported` |
| arbitre de vue (S10) | **dépassé** : table des plans par vue | `t3d_s10_two_players_one_view` |
| dérive du son (S16) | **dépassé** : son daté (020) | essais de 020 |
| 200 pistes en 22 à 43 µs (indice) | **retenu comme cas de banc** | `bench/sequenceur-pistes` |
| zéro allocation prouvée | **retenu** | C-2 |
| lecture des courbes par promesse (S23), ramasse-miettes (S24) | **sans objet en natif** | — |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D | Chemin 2 : notre moteur avec WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| pistes de propriété, événements, son, plans | réduite | gardée | chemin 1 : le document se convertit au format de séquence de la cible ; temps rationnel ramené à ses microsecondes entières, l'écart dit par image |
| sous-séquences, prises, déformation du temps | réduite | gardée | chemin 1 : sous-séquences aplaties à l'export ; ce qui ne passe pas est listé |
| commandes datées | perdue (chemin 1) | gardée | avertissement nommé |
| tête prédite, réseau | réduite | gardée | selon l'export du réseau |
| aperçu sur monde d'évaluation | sans objet | sans objet | outil d'éditeur |
| rendu de film, vidéo | perdue | perdue | pas de film dans le navigateur ; refus dit (`film.no_host`) |

## 9. Surface de commande
[011-commandes-reglages-tests-et-bancs.md](011-commandes-reglages-tests-et-bancs.md) : lectures (§9.1), transport (§9.2), édition (§9.3), film (§9.4), événements (§9.5), exemples d'appels (§9.6). Le brief demande au minimum : créer, charger, lire, arrêter, se placer, lister pistes et plans (`sequence.create`, `sequence.get`, `sequence.play`, `sequence.stop`, `sequence.seek`) ; ajouter une piste, poser, déplacer, effacer une clé (`sequence.track.add`, `sequence.key.set`, `.move`, `.remove`) ; régler la caméra d'un plan (`sequence.shot.add`, pistes de `CameraLens`) ; soumettre, suivre, annuler, reprendre un travail (`render.job.submit`, `job.status`, `job.cancel`, `job.resume`) ; lister passes et sorties (`render.job.outputs`, `render.job.plan`) ; échange (`sequence.exchange.import_otio`, `.export_otio`). Couleurs : au design qui les possède (§2.7).
### Réglages
[011-commandes-reglages-tests-et-bancs.md](011-commandes-reglages-tests-et-bancs.md) : table complète (`sequence.*`, `film.*`), défauts des champs de composant, constantes gardées en dur et leur raison.
### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| frise : toutes les liaisons et pistes, jamais filtrées par la sélection de la vue 3D (§2.9) ; sections, plans, repères, tête, bornes ; fil des sous-séquences | panneau | `t3dd_editor` | `sequenceur-editeur` | `sequence.get`, `sequence.track.add`, `sequence.section.*`, `sequence.shot.add`, `sequence.seek`, `sequence.play` |
| courbes : un seul panneau pour tous les documents ; clés, pentes, poignées ; vues absolue, empilée, normalisée | panneau | `t3dd_editor` | `sequenceur-editeur` | `sequence.key.*`, `sequence.keys.*`, `sequence.buffer.*` |
| aperçu : vue 3D sur le monde d'évaluation ; marque « animé » sur les champs pilotés ; cadres et bandes de format | outil de la vue 3D, lignes d'inspecteur | `t3dd_editor` | `sequenceur-editeur` | `sequence.preview.open`, `sequence.fields`, `sequence.status` |
| auto-clé et sa portée | lignes d'inspecteur | `t3dd_editor` | `sequenceur-editeur` | réglages `sequence.autokey.*`, `sequence.key.set` |
| enregistrement : sources, compte à rebours, prises | panneau | `t3dd_editor` | `sequenceur-editeur` | `sequence.record.*`, `sequence.take.*` |
| lecteur d'une scène (`sequence.player@1`) | lignes d'inspecteur | `t3dd_editor` | `sequenceur-editeur` | `scene.*` (édition du composant), `sequence.status` |
| file des travaux : progression par image, étape, avertissements, reprise, affinage, vérification | panneau | `t3dd_editor` | `sequenceur-editeur` | `render.job.plan`, `render.job.submit`, `job.*`, `render.job.refine`, `render.job.verify_frame`, `render.job.frames` |
| encodeurs de la machine, hôtes `film` | vue de diagnostic | `t3dd_editor` | `sequenceur-editeur` | `film.encoders.list`, `film.status` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances
[012-dependances-ecarts-questions-et-lots.md](012-dependances-ecarts-questions-et-lots.md) : aucune dépendance tierce nouvelle dans un jeu livré ; `exr` et `png` dans l'hôte `film` ; quatre crates-frontière d'encodeurs du système demandées, avec leur recherche (§10.3).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Rejouer le jeu pour rendre un film**, comme Unreal | une seule simulation, aucun contrat d'état | image N non refaisable seule ; réchauffe jetée ; aucune reprise ; plages impossibles (`SEQ-F1`) |
| **Évaluer sur la scène vivante de l'éditeur** | aucune copie, aucune mémoire de plus | l'état animé peut entrer dans le document (019 `ANI-F24`) ; DEC-335 et DEC-357 tranchent pour la copie |
| **Un format de document de séquence à part** (JSON à nous) | libre de forme | un second lecteur, un second écrivain, une seconde fusion ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` réserve déjà pistes, courbes, décalage et échelle |
| **Plus de quarante genres de piste** | parité de surface avec Unreal | chaque genre est du code à tester ; la piste de propriété couvre tout champ réfléchi (`005` Q-4) |
| **Biais hiérarchique entier** | familier | DEC-335 Q-27 : priorité par ordre des pistes ; une règle de moins |
| **Temps en flicks, ou en ticks fixes à 24 000 par seconde** | entiers simples | faux à 165 Hz et pour la demi-image ; 29,97 non entier (`005` §2.1, `004` CL-1) |
| **Sous-trame en flottant** | simple | pas de 7,8 ms à 24 h en `f32` **[calcul de `005`]** |
| **Instants d'obturateur à `(k + ½) / K`** | stratification parfaite à K connu | ajouter des échantillons déplace les premiers : aucun affinage ; van der Corput est exact et progressif |
| **Accumulation sur le processeur** | simple à écrire | une lecture de la carte par échantillon (`004` §4.2) |
| **Copie à l'écriture de la scène** | mémoire minimale | l'ECS n'en a pas ; la projection partielle existe déjà |
| **Fichiers vides pour réserver une image** (Blender) | aucune coordination | un fichier vide passe pour une image faite après un plantage (`005` §2.10) |
| **Un manifeste unique, ligne ajoutée par image** | un seul fichier | un ajout ne se protège pas par `persist` ; une fiche par image si |
| **Encodeur AV1 livré (`rav1e`, SVT-AV1)** | AV1 partout, même sans matériel | DEC-358 ; pool de brevets (`005` §2.9) |
| **FFmpeg par `ffmpeg-next`** | tous les codecs et conteneurs | WTFPL hors de la liste blanche ; FFmpeg sous LGPL ou GPL (DEC-061) ; codecs dans le moteur |
| **`gpu-video` pour l'encodage matériel** | Vulkan Video et VideoToolbox d'un coup | tire `wgpu` et `vk-mem` : une seconde couche graphique à côté de celle du moteur |
| **Rendre la vidéo en flux pendant les images** | aucune image d'affichage écrite | un flux ne se reprend pas au milieu ; plages sur plusieurs processus impossibles |
| **Mode de calcul sûr de Metal par défaut** | arithmétique IEEE stricte | coût inconnu ; un même binaire est déjà reproductible d'un lancement à l'autre **[inférence]** ; le banc tranche |
| **VAAPI sous Linux** (`libva`, C) | encode là où le pilote Vulkan n'encode pas | DEC-360 : Vulkan Video seul ; une seconde crate-frontière pour un repli que la suite d'images couvre déjà |
| **Une suite de gigue propre au film** | libre choix de la suite | la gigue appartient à 032 (`JitterSequence`) ; une seconde suite serait un doublon (DEC-323) |
| **Tuiles pour les grandes définitions** | tient dans une petite mémoire | Unreal y perd le bloom et des effets d'écran (`004` CL-13) ; nous refusons à l'essai à blanc avec la définition admise |

## 12. Plan de tests et de mesures
[011-commandes-reglages-tests-et-bancs.md](011-commandes-reglages-tests-et-bancs.md) (§12.1 à §12.5)
## 13. Écarts, risques, questions ouvertes
[012-dependances-ecarts-questions-et-lots.md](012-dependances-ecarts-questions-et-lots.md) (§13.1 à §13.9)
### Questions pour le mainteneur
[012-dependances-ecarts-questions-et-lots.md](012-dependances-ecarts-questions-et-lots.md) (§13.6)
### Ce qui n'a pas pu être vérifié
[012-dependances-ecarts-questions-et-lots.md](012-dependances-ecarts-questions-et-lots.md) (§13.4)
## 14. Découpage en lots
[012-dependances-ecarts-questions-et-lots.md](012-dependances-ecarts-questions-et-lots.md) (§14 à §14.4)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet ; aucun point grave.
