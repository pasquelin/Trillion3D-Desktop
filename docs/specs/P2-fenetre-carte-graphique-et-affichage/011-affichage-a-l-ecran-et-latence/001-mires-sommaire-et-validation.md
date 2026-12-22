# Spec — Les mires du moteur

| | |
|---|---|
| **Chantier** | P1 pour la crate `t3dd_test_scenes` et les lots du cœur (DEC-285 (1) : l'optimisation du moteur déjà écrit) ; P2 pour les mires de la fenêtre et de la mémoire de la carte ; les familles de l'image arrivent avec P3, P3b, P3c, P4, P6 et P10, par la spec de leur chantier (§3.9, §14) |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 (première écriture le 2026-12-02 ; calibreur demandé le 2026-12-03, validé par DEC-315 le 2026-12-12 ; texte de l'amendement 1 fondu le 2026-12-19, DEC-322) |
| **Specs d'entrée** | aucune spec propre (une mire n'est pas un système étudié) ; tiennent lieu d'entrée : [`docs/regles/05-criteres-chiffres.md`](../../../regles/05-criteres-chiffres.md) et l'étude du moteur web sur les mires (retirée le 2026-12-19 à la validation ; ce qu'elle établit est recopié au §2) ; specs des systèmes jugés : [image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md), [éclairage global](../../P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md), [ombres détaillées](../../P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md), [géométrie à détail infini](../../P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md), [textures virtuelles](../../P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md), [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md), [présentation](011-presentation-sommaire-et-validation.md), [rendu de la scène](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md), [éclairage et matières](../../P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md) |
| **Crates concernées** | `t3dd_test_scenes` (neuve, couche 5, outil ; sa ligne de `tools/crates.tsv` au chantier P1, §3.9) ; le banc `bench/mires` (neuf) ; plus tard, les crates de mires des familles de l'image, créées par la spec de leur chantier (§3.9) ; la part du calibreur dans `crates/t3dd_editor` est tenue par la spec de l'éditeur (§3.14) |
| **Specs dont celle-ci dépend** | [core](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) (modules, façade), [ecs](../../P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md), [ordonnanceur](../../P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md), [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) (modes d'horloge, commandes datées, `frame.status`), [commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) (registre, terminal, MCP, UTCP, marques `test` et `development`, classes d'effet, confirmation), [reglages](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md), [workspace](../../P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md) (étapes de `tools/check.sh`, commandes `dev.*`, `bench/shared`), [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) (compteurs, `gpu.timing.get`, `gpu.memory.status`, lectures, backend de référence), [présentation](011-presentation-sommaire-et-validation.md) (fenêtres et leurs modes, marqueurs d'image, heure d'affichage, `bench/latence`, `bench/pacing`), [éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md) (la part éditeur du calibreur) |

**Noms courts.** Dans les parties, une spec se nomme par son nom court en lien : frame, ecs, gpu,
présentation… Le tableau ci-dessus donne leur chemin. Les exigences que cette spec fait aux autres sont
au fichier [009](009-mires-exigences-aux-autres-specs.md), chacune avec son identifiant (`E-ECS-1`…).

---


## Parties du document

Cette tête garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour
chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [002-mires-en-mots-de-tous-les-jours.md](002-mires-en-mots-de-tous-les-jours.md) | 0. En mots de tous les jours |
| [003-mires-architecture.md](003-mires-architecture.md) | 3.1 Les règles … 3.6 La présentation réelle et le plein écran |
| [004-mires-les-familles-de-l-image-le-cadre.md](004-mires-les-familles-de-l-image-le-cadre.md) | 3.7 Les familles de l'image … 3.13 Table des chemins, 3.15 Le panneau de mesures sur l'image |
| [005-mires-surface-de-commande.md](005-mires-surface-de-commande.md) | 9. Surface de commande, réglages, dans l'éditeur |
| [006-mires-ecarts-risques-questions-ouvertes.md](006-mires-ecarts-risques-questions-ouvertes.md) | 13. Écarts, risques, ce qui reste à trancher, questions pour le mainteneur |
| [007-mires-calibreur-dans-l-editeur.md](007-mires-calibreur-dans-l-editeur.md) | 3.14 Le calibreur de mires dans l'éditeur : demande, décisions, ce qu'on voit et quand, ensembles de réglages, ajouts au moteur |
| [008-mires-calibreur-commandes-couts-et-verifications.md](008-mires-calibreur-commandes-couts-et-verifications.md) | 3.14 suite : commandes, coûts, défauts évités, techniques, alternatives, points vérifiés |
| [009-mires-exigences-aux-autres-specs.md](009-mires-exigences-aux-autres-specs.md) | exigences aux autres specs (dont le crochet d'essai de la présentation), et le mot « mire » |
| [010-mires-decoupage-en-lots.md](010-mires-decoupage-en-lots.md) | 14. Découpage en lots, lot par lot |

## 0. En mots de tous les jours
[00-01-0-en-mots-de-tous-les-jours.md](002-mires-en-mots-de-tous-les-jours.md)
## 1. Objectifs et non-objectifs

**Objectifs.**

1. Donner à tout le moteur **un seul contrat de mire** : un monde fait par du code et sa graine,
   la bonne image connue, ce qu'elle mesure, une preuve chiffrée qui passe ou échoue, le défaut
   volontaire qui la fait virer au rouge, le niveau de qualité nommé, la résolution, l'horloge, ce
   qui la rend reproductible (§3.2).
2. Dire **comment s'articulent** une mire, un banc de `bench/` et une scène de comparaison
   `cmp-*`, sans doublon (§3.3).
3. Dresser **la liste des mires, une par phénomène**, avec pour chacune la scène, la mesure, la
   source du seuil, le chantier et le lot où elle devient jouable, et le système qui se code contre
   elle (§3.5 à §3.7).
4. Écrire **en entier la famille de l'optimisation** (repos, cadence et temps d'image, latence, lois
   d'échelle) et ce qui en tourne dès maintenant (§3.5, §3.6, §14).
5. Dire **par quoi une mire connaît la bonne image** (Q-1) et **comment elle lit la présentation
   réelle** à l'écran sans navigateur (Q-4) (§3.4, §3.6).
6. Dire **comment elles se lancent, où elles vivent, ce qu'un rapport dit en première ligne, ce qui
   s'efface** (§3.8 à §3.10).

**Non-objectifs.**

- **Les détails de chaque mire de l'image** (la géométrie exacte de chaque scène, les poses, les
  cas) : ils s'écrivent dans le design du système jugé, qui nomme sa mire et son lot (§3.7, règle
  R7). Ce design donne leur cadre, leur mesure et leur place ; leurs scènes y sont **esquissées**
  et dites « à détailler » (§13.3).
- **La comparaison avec l'app de référence** : elle reste aux bancs `cmp-*` (C-10, C-11) ; une mire n'est pas
  une scène de comparaison (§3.3).
- **La mesure d'écart et de stabilité de C-11** (question O-18) : elle se tranche dans
  [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) (P3c) ; les mires la prennent le jour où elle est arrêtée (§3.4).
- **Le nombre de niveaux de qualité** (Q-2) : [niveaux de rendu](../../P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md) (P3).
- **La règle de bascule des niveaux de détail du monde** (Q-3) : [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md) (P6) ; la mire du monde
  doit pouvoir la juger (§3.7).
- **Une mire propre au code de l'éditeur** : sa mire, `editor-cadence`, et son lot sont tenus par
  [éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md) (pas 3b, `editeur-cadence` ; §3.11).

**En quoi ce système fait mieux que le moteur étudié.** Le moteur étudié a des essais qui comparent
des captures à des images gardées, et des relevés de performance séparés de ces essais ; sa latence
ne se mesure que par un outil d'un fabricant de cartes, absent sous Metal (LAT-F8).

| Ce que le système fait mieux | Par rapport à quel constat | Mesure qui le montrera |
|------------------------------|----------------------------|------------------------|
| **Chaque phénomène a une preuve qui échoue, et la preuve est prouvée** : un défaut volontaire nommé la fait virer au rouge ; une preuve qui n'a rien lu échoue par son nom | essais par captures gardées, qui passent si la capture a dérivé avec le défaut ; mires du moteur web jugées à l'œil, faute de preuve (étude du moteur web, point 8, §2) | l'essai `every_scene_turns_red_under_its_mutant` (§12) : chaque mire de comptes et d'images du catalogue rouge sous chacun de ses mutants, verte sans ; les mires qui chronomètrent jouent leurs mutants dans `test_scenes.batch.run`, sur la machine de mesure |
| **Le coût se prouve en travail compté**, identique sur toute machine, à chaque contrôle, au lieu d'un temps relevé sur une seule machine | relevés de temps séparés des essais ; TSR-F2, LUM-F1, VSM-F4, NAN-F4, VTX-F1, WLD-F7 (travail refait quand rien ne change) | les preuves `idle-core`, `scale-core`, puis `scale-render` : `travail ≤ a · contenu + b`, 0 au repos, à l'étape `mires` de `tools/check.sh` (§12) |
| **La cadence et la latence se jugent sur l'heure d'affichage réelle**, sur chaque plateforme, Metal compris, en plein écran à la définition de l'écran | LAT-F8, LAT-F14, LAT-F16 | `cadence-under-load` : la régularité sous charge, publiée par `bench/mires` et jugée par la règle de C-6 ; `latency` : C-7, publié par `bench/latence` ; tous deux avec la machine, la commande, le commit, « plein écran : oui » |
| **Les preuves d'image sont relatives** (le jumeau, le monde frais, le mode de référence rendu sur le même appareil), donc valables d'un pilote et d'un backend à l'autre | captures gardées qui changent avec le pilote | le plancher A/A de chaque mire (deux parties du même chemin : écart nul ou sous le plancher), publié à côté de chaque chiffre |
| **Le moteur énonce, la mire vérifie** : les longueurs d'histoire, le nombre d'images pour suivre un mobile et pour oublier sont lus dans le moteur, jamais fixés dans la mire | TSR-F7, LUM-F14 (retard non borné de façon lisible) | les mires d'images fantômes lisent la valeur déclarée par chaque passe et échouent si le moteur ne la tient pas |

**C-10 et C-11.** Ce design ne rend rien : il n'apporte pas d'image par seconde. Il rend **visibles
tôt**, phénomène par phénomène, les deux critères qui ne se mesurent qu'aux bancs `cmp-*` : une
lenteur (`scale-render`, `cadence-under-load`) ou une image moins belle (familles de l'image) se voit
dans le lot qui la cause, pas au rapport de chantier. C-10 et C-11 restent mesurés par les `cmp-*`.

---

## 2. Exigences reprises

Ce design n'a pas de spec propre. Ses exigences sont celles de l'étude (propositions `EX-#` de
l'étude du moteur web, partie 4, recopiées ci-dessous) et des critères de [règle 05](../../../regles/05-criteres-chiffres.md).

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` un petit monde fait par du code, la bonne image connue, deux phrases, une preuve qui échoue ; un défaut trouvé sans mire reçoit sa mire d'abord | étude | **retenu** : §3.2 (contrat), règle R6 (§3.1) |
| `EX-2` la même mire à l'œil et par la preuve, même code | étude | **retenu** : un seul monde, deux modes (`show` et `run`), §3.8 |
| `EX-3` une mire de traînée par histoire gardée, plus une qui les mêle | étude | **retenu** : famille « images fantômes », §3.7 |
| `EX-4` zéro image de retard pour suivre un mobile ; images d'oubli lues dans le moteur | étude (ordre du mainteneur au moteur web) | **retenu en partie** : la mire lit la valeur que chaque passe déclare et vérifie qu'elle est tenue (règle R4) ; la valeur elle-même est un choix du design de la passe ([image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md) et suivants), avec la recommandation « zéro pour suivre » (§13.3) |
| `EX-5` plusieurs cadences, vitesses, résolution qui varie en plein mouvement | étude | **retenu** : régimes de §3.2 (vitesses, plafonds de cadence, résolution dynamique) |
| `EX-6` niveau de qualité nommé, jamais automatique, dit en première ligne | étude | **retenu** : règle R3 ; première ligne du rapport, §3.10 |
| `EX-7` plancher A/A ; seuils qui ne font que baisser | étude | **retenu** : §3.4.4 ; la marge de départ n'est pas celle du moteur web (5 % + 0,002) mais le bruit mesuré de la mire (DEC-103) ; relever un seuil revient au mainteneur (DEC-264), par une commande qui demande son accord (§9) |
| `EX-8` preuve de coût qui compte le travail ; rien au repos, rien sur une vue vide, rien qui grandisse plus vite que le contenu | étude | **retenu** : lois L-REPOS, L-VIDE, L-CONTENU (§3.4.2) |
| `EX-9` cadence sur la présentation réelle, paires de charges | étude | **retenu** : `cadence-under-load`, §3.6 |
| `EX-10` saut d'un niveau de détail mesuré | étude | **retenu** : `object-detail`, §3.7 |
| `EX-11` quartier à cellules colorées, coutures, intérieurs, conduite rapide | étude | **retenu** comme esquisse de `world-detail`, détaillée par [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md) |
| `EX-12` aucune mire sans sa preuve | étude | **retenu** : règle R1 ; une mire n'entre au catalogue qu'avec sa preuve et son mutant |
| `EX-13` construction des niveaux du monde à partir des objets d'origine, clé par contenu | étude | **hors de cette spec** : à [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md) et [registre et cuisson](../../P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md) ; exigence E-MONDE-1, [009](009-mires-exigences-aux-autres-specs.md) |
| `EX-14` limites du navigateur réduites à l'export seulement | étude | **retenu** : les mires ne bornent rien ; aucune limite du web ici |
| `EX-15` mire de la cadence de l'aperçu de l'éditeur en plein écran | étude | **retenu** : `editor-cadence` juge l'éditeur (l'ancien aperçu, devenu l'éditeur le 2026-12-03), en plein écran, la vue 3D qui tourne (P3b), à son lot nommé par [éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md) (pas 3b ; §3.11) |
| `EX-16` lancer le compilateur du moteur web pour donner un niveau de détail du monde à une mire | étude | **rejeté** (§11) : la mire jugerait le compilateur du moteur web, pas le nôtre ; et ses niveaux de détail du monde reprennent des noms et des valeurs que le web tient du moteur étudié (étude du moteur web, partie 3.e, §2). DEC-285 (3) en tire des notions, par lecture |
| C-2, C-3 | règle 05 | chaque partie de mire relève les allocations en régime ; les pipelines créés après le chargement, dès que `gpu-L6` est fusionné (§3.4.5) |
| C-4 | règle 05 | **non publié ici** : il reste à `bench/ecs-scaling` (`ecs-L9`) ; `scale-core` vérifie seulement que les lignes reçues et publiées ne changent pas avec le nombre de workers ; les tâches lancées en dépendent, le découpage en lots suivant le nombre de participants ([ordonnanceur](../../P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md) §3.7) (§3.5, D2) |
| C-5 | règle 05 | `idle-core`, `idle-host` ; seuils de [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md), [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) (DEC-241) et [présentation](011-presentation-sommaire-et-validation.md) ; publié par `bench/scene-immobile-cpu` et `bench/scene-immobile-gpu` (§3.3) |
| C-6, C-7 | règle 05 | **C-6** reste publié par `bench/pacing` ; `cadence-under-load` publie la **régularité sous charge**, une mesure à elle, jugée par la règle de C-6 (§3.3). **C-7** : `latency`, publiée par `bench/latence` ; seuils de la règle 05 et de [présentation](011-presentation-sommaire-et-validation.md) §12 |
| C-S1 | règle 05 | `scale-render` partage le monde du banc `bench/rendu-1m-instances` (§3.3) ; le seuil reste celui de C-S1 |
| C-10, C-11 | règle 05 | aux bancs `cmp-*` ; les mires ne les mesurent pas (§3.3) |

**Ce que l'étude du moteur web a établi** (étude 111 à 114 de ce dossier ; recopié ici pour que la spec
reste vraie sans elle). Point 1 : une traînée ne se trouve pas dans une scène lourde ; il faut isoler la
passe, puis une mire « rue » qui juge leur rencontre. Point 2 : les mouvements ne sont pas les mêmes à 12,
30 et 120 images par seconde ; il faut jouer plusieurs cadences, vitesses, et la résolution qui bouge.
Point 3 : une preuve peut ne rien lire et passer. Point 4 : une erreur sous le plancher A/A n'est pas une
mesure. Point 5 : le temps d'image ne se somme pas passe par passe. Point 6 : la cadence ne se mesure pas
avec une horloge virtuelle ; elle demande un écran. Point 7 : une preuve de coût compte le travail, pas le
temps. Point 8 : les mires « dures » du web (monde lointain, géométrie dense) n'ont pas de preuve ; elles se
jugent à l'œil. Point 9 : les teintes de rebond y sont estimées à la main. Partie 3.e : les noms, les
valeurs (couches, grille de 128 m et 256 m) et la forme des niveaux de détail du monde du web viennent de
l'app de référence ; ils ne se reprennent pas (T3D-10). Ce qui manque au web (partie 3.d) : la latence, la
présentation réelle mesurée en lot, le saut d'un niveau mesuré, les cellules en retard comptées, la teinte
de la lumière indirecte contre une référence.

**Questions de l'étude.**

| Question | Réponse |
|----------|---------|
| `Q-1` un mode de rendu de référence ? | **Oui**, trois sources de vérité, dans cet ordre : la valeur calculée à la main pour un monde simple ; le mode de référence du moteur, demandé à [renderer](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md) et [image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md) (P3), puis le tracé de chemins de T-RND-18 (P3c) pour la lumière ; le monde frais et le jumeau pour ce qui bouge. Le rendu hors temps réel de l'app de référence (DEC-075) reste à C-11 (§3.4.1) |
| `Q-2` combien de niveaux de qualité ? | à [niveaux de rendu](../../P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md) (P3). Ce design exige seulement qu'ils se listent par commande et que la mire refuse le choix automatique (règle R3) |
| `Q-3` bascule du monde par distance ou par erreur projetée ? | à [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md) (P6). La mire `world-detail` mesure le saut à la bascule en pixels, quelle que soit la règle, et peut donc les départager ; recommandation transmise : une seule règle d'erreur projetée pour tout ([009](009-mires-exigences-aux-autres-specs.md)) |
| `Q-4` mesurer le temps de présentation à l'écran sans navigateur ? | **Oui, déjà conçu** : marqueurs d'image et heure d'affichage rapportée de [présentation](011-presentation-sommaire-et-validation.md) §3.14 (Metal : heure de présentation du drawable ; Windows : statistiques de DXGI ; Vulkan : `present_timing`), lus par `present.latency.read` (§3.6) |
| `Q-5` qui écrit les mires dures avant leur preuve ? | personne : une mire n'existe dans le code qu'avec sa preuve (R1). Le design du système jugé nomme sa mire et son lot ; l'implémenteur écrit le monde et la preuve ; le mode « regarder » ne rend jamais un verdict (§3.7) |
| `Q-6` interroger l'autre session du moteur web ? | **Non** : ses seuils et ses chemins sont des indices (T3D-9), le moteur natif mesure les siens ; rien ici n'en dépend |
| `Q-7` licences des dépendances du compilateur web ? | **Sans objet** : ce design n'emploie pas ce compilateur (EX-16 rejeté) |

---

## 3. Architecture
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.1 Les règles du design
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.2 Le contrat d'une mire
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.3 Mire, banc et scène de comparaison : qui fait quoi
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.4 Les mesures
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.5 La famille de l'optimisation, en entier
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.6 La présentation réelle (Q-4) et le plein écran
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.7 Les familles de l'image : le cadre, le tableau complet
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.8 Comment elles se lancent
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.9 Où elles vivent
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.10 Le rapport d'une partie
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.11 L'éditeur : sa mire vient avec son design
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.12 Très petite et très grosse machine (DEC-105, DEC-141)
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.13 Table des chemins (DEC-142, DEC-148)
[03-01-p1-3-architecture.md](003-mires-architecture.md)
### 3.14 Le calibreur de mires dans l'éditeur
[007-mires-calibreur-dans-l-editeur.md](007-mires-calibreur-dans-l-editeur.md) · [008-mires-calibreur-commandes-couts-et-verifications.md](008-mires-calibreur-commandes-couts-et-verifications.md)
### 3.15 Le panneau de mesures sur l'image (module `debug_panel`)
[004-mires-les-familles-de-l-image-le-cadre.md](004-mires-les-familles-de-l-image-le-cadre.md)
## 4. API publique

Esquisses ; noms à nous ; aucun générique entre crates.

```rust
// t3dd_test_scenes
pub fn catalogue() -> &'static [&'static TestScene];
pub fn find(name: &str) -> Option<&'static TestScene>;

pub struct RunRequest { pub scene: SceneName, pub regime: RegimeChoice, pub quality: QualityChoice,
                        pub display: DisplayChoice, pub seed: Option<u64>, pub mutant: Option<MutantName>,
                        pub repeat: u32 }
pub struct RunReport { pub head: ReportHead, pub verdict: Verdict, pub measures: Vec<MeasuredValue>,
                       pub mutants: Vec<MutantOutcome>, pub floor: Vec<FloorValue> }
pub struct BatchRequest { pub scenes: Vec<SceneName>, pub keep_going: bool, pub repeat: Option<u32> }

pub mod measure {
    pub fn flip(reference: ImageView<'_>, test: ImageView<'_>, viewing: &Viewing) -> FlipStats;
    pub fn trail_residual(moved: ImageView<'_>, truth: ImageView<'_>, left: MaskView<'_>, block: u32) -> TrailStats;
    pub fn flicker_share(frames: &[ImageView<'_>], gaps_permille: &[u16], frame_gaps: &[u32], output_steps: u32) -> FlickerStats;
    // per category (sort × account): every byte has one, nothing moves at rest, all comes back after unloading
    pub fn memory_by_category(before: &[CategoryBytes], after: &[CategoryBytes], taken_bytes: u64) -> LawOutcome;
    pub fn display_intervals(records: &[ImageRecord]) -> IntervalStats;
    // series: (content, work), content 0 included; b read at 0, a at the smallest non-zero content,
    // judged on the others; refused by name if fewer than two points are left to judge
    pub fn law_bounded_by_content(series: &[(u64, u64)]) -> LawOutcome;
    // series: (world size, work) at fixed content; every work equal to the smallest world's
    pub fn law_independent_of_size(series: &[(u64, u64)]) -> LawOutcome;
}
```

Le module `test_scenes` suit le contrat de module de [core](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) (déclare ses commandes, ses réglages, ses
ressources ; servi au point de service ; éteint, il ne coûte rien).

---

## 5. Modèle d'exécution

- **Les systèmes d'une mire** (mouvements, charge processeur, mutants de la mire) sont des systèmes
  ordinaires de l'ECS dans la piste de simulation ; leurs accès sont déclarés ; ils lisent le temps
  simulé, jamais le temps réel (rejeu exact, [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md)).
- **La partie** est un travail de fond du registre (`job`), jamais un travail de l'image : il charge le
  monde, attend la fin du chargement (`GpuDevice::mark_loading_done`), échauffe (`test_scenes.warmup_images`),
  joue les instants, demande les lectures, puis évalue.
- **Les mesures d'image** tournent sur un travail de fond, après la relecture par l'anneau (aucune
  attente sur un fil de l'image) ; en `lockstep`, l'image suivante attend la fin de la précédente, pas
  la mesure.
- **Les mires qui chronomètrent** en `realtime` ne lisent rien pendant la fenêtre de mesure ; elles
  relisent les marqueurs à la fin (R5).
- Aucun point de synchronisation de plus que ceux de [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) et [présentation](011-presentation-sommaire-et-validation.md).

## 6. Mémoire

- Le monde d'une mire est réservé au chargement ; **zéro allocation par pas et par image** dans les
  systèmes de la mire (C-2, essai `test_scene_systems_allocate_nothing`).
- Les images relues et les résultats vivent hors de l'image ; leur mémoire se réserve au début de la
  partie selon la définition et le nombre d'instants lus, bornée par `test_scenes.max_read_share_permille` de la mémoire permise au processus, lue au démarrage ; au-delà,
  refus nommé avant de commencer.
- Les seuils et ancres se lisent une fois par partie ; rien n'est recalculé quand rien ne change : le
  module au repos ne fait rien.

---

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | les mondes des mires sont des entités de l'ECS, aucun graphe d'objets, aucun `Rc`/`Arc` dans les données de la mire | relecture ; `idle-core` compte les lignes de l'ECS |
| D2 | oui | `scale-core` juge le découpage en lots du cœur : les lignes reçues et publiées ne changent pas avec le nombre de workers ; les mesures tournent en travaux de fond ; l'accélération par worker (C-4) reste à `bench/ecs-scaling` | `scale-core` (mêmes lignes reçues et publiées de 1 worker au nombre que l'ordonnanceur donne à l'image) ; C-4 par `bench/ecs-scaling` (`ecs-L9`) |
| D3 | oui | `cadence-under-load` juge le recouvrement des étages sous charge ; une mire ne synchronise rien de plus | C-6 sous les paires de charges ; erreur d'animation publiée |
| D4 | oui | zéro allocation dans les systèmes de la mire ; chaque partie relève C-2 en régime | `test_scene_systems_allocate_nothing` ; §3.4.5 |
| D5 | non | sans objet : les descriptions de mire sont des données constantes, aucune réflexion à l'exécution | — |
| D6 | oui | chaque partie juge C-3 (aucun pipeline créé après le chargement) | §3.4.5 ; un pipeline créé pendant une mire la met au rouge |
| D7 | oui | `scale-render` juge le rendu piloté par la carte (L-CONTENU, L-VIDE) | `scale-render` (P3) |
| D8 | oui | les comptes par passe et l'isolement passent par le graphe de rendu, jamais par des synchronisations à la main ; la validation GPU est jugée à chaque partie | `gpu.validate.status` sans erreur (§3.4.5) |
| D9 | oui | aucune mire scriptée : les mires sont du Rust compilé | relecture |
| D10 | oui | les mires se compilent par crate de famille ; une mire se rejoue par commande sans relancer le moteur (`show`) | C-1 publié pour `t3dd_test_scenes` (crate feuille) |
| D11 | oui | un processus neuf par mire dans `test_scenes.batch.run` (que `bench/mires` lance) : un plantage ne coûte qu'une mire, nommée | essai `a_crashed_scene_is_named_and_the_batch_goes_on` (`mires-L3`) |
| D12 | oui | toute mire se rejoue loin de l'origine ; les comptes restent les mêmes, l'image reste sous le plancher A/A (§3.4.5) | `origin_offset_keeps_the_counts` (`mires-L3`) ; la même partie en image dès la première mire d'image (P3) ; `world-detail` (P6) |
| D13 | oui | `world-detail` juge le chargement sans blocage pendant une traversée ; les mondes par code ne se désérialisent pas | `world-detail` (P6) ; temps jusqu'à la première image complète |
| D14 | oui | une crate par famille, aucun générique dans l'API publique entre crates | carte des crates ; C-1 |
| D15 | oui | `cadence-under-load` et `latency` jugent la régularité et la latence sur l'heure d'affichage réelle, en plein écran | C-6, C-7, publiés avec « plein écran : oui » |
| D16 | oui | `idle-core`, `idle-host` et la loi L-REPOS pour chaque passe ; le module `test_scenes` au repos ne fait rien | `idle-core` dès `mires-L1a` ; `test_scenes_off_costs_nothing` |

**Défauts locaux des specs jugés par une mire** (ce design ne les corrige pas : il les rend visibles,
et le design de chaque système y répond) :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TSR-F2` travail intégral quand rien ne change | L-REPOS sur les passes de l'agrandisseur | `scale-render`, `fine-detail-flicker` vue immobile |
| `TSR-F7` invalidation de l'histoire par plusieurs signaux | une coupure lue, un saut non lu comme coupure, chacun jugé | `motion-reprojection`, `fine-detail-flicker` |
| `LUM-F1` coût de fond constant sur scène immobile | L-REPOS sur la lumière indirecte | `idle-host` étendue aux passes, `indirect-light` immobile |
| `LUM-F14` retard d'éclairage non borné de façon lisible | retard déclaré par la passe (R4), mesuré en images | `indirect-light`, `ghost-indirect` |
| `VSM-F2`, `VSM-F4` marquage et invalidation refaits à chaque image | L-REPOS et L-CONTENU sur les pages d'ombre | `shadows`, `ghost-shadow-cache` |
| `VSM-F7` dépassement de réserve sans priorité | le compte de ce qui n'a pas pu être dessiné, publié et jugé | `shadows` (charge haute) |
| `NAN-F4` aucun travail évité quand rien ne change | L-REPOS sur la sélection de la géométrie | `object-detail`, `scale-render` |
| `NAN-F8` qualité dépendante de la charge de la réserve, sans signal | recensement : ce qui n'a pas pu être dessiné, compté | `object-detail` charge haute |
| `SCN-F10` niveaux de détail sans hystérésis | allers-retours d'un niveau sur caméra immobile : 0 | `object-detail` |
| `VTX-F1`, `VTX-F2` chaîne et balayage refaits à chaque image | L-REPOS sur la texture virtuelle | `texture-detail` |
| `VTX-F6` latence de rétroaction et pages floues | images floues après l'arrivée d'une vue, comptées | `texture-detail` |
| `WLD-F3` le rattrapage du streaming gèle le jeu | C-6 tenu pendant la conduite rapide | `world-detail` |
| `WLD-F7` travail refait chaque image sans changement | L-REPOS sur le monde | `world-detail` immobile |
| `SHG-F3` rien n'est conservé d'une image à l'autre pour les lumières | L-REPOS sur la grille de lumières | `direct-light` immobile |
| `LAT-F11` image complète exécutée sans changement | `idle-host` | `idle-host` |
| `LAT-F14` cadence d'écran supposée à 60 Hz | la cadence lue figure en première ligne et pilote la mire | `cadence-under-load` sur un écran à 120 Hz |
| `LAT-F16` aucune image perdue signalée sous Metal | une image affichée deux fois sans être comptée met la mire au rouge | `cadence-under-load` |

---

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-28` banc de calibration permanent (FLIP en Rust, four, tracé de chemins) | MUST | oui | le FLIP du module `measure` est celui du banc de calibration (un seul endroit) ; le four est un cas de `direct-light` | conçu sans être mesuré |
| `T-RND-18` rendu de référence par tracé de chemins | SHOULD | plus tard (P3c) | source de vérité de la lumière (§3.4.1) | conçu sans être mesuré |
| `T-RND-41` agrandisseur, étage 1 | MUST | sa mesure | B1 de l'étude (FLIP, stabilité) se joue sur `fine-detail-flicker` et `motion-reprojection` | plus tard (P3) |
| techniques de latence et de régularité de [présentation](011-presentation-sommaire-et-validation.md) (marqueurs, heure d'affichage, erreur d'animation) | MUST (P2) | leur mesure | lues par `cadence-under-load` | à mesurer ici |

### État de l'art

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------|
| distance FLIP, perceptuelle, LDR et HDR | NVIDIA, FLIP v1.7 (dépôt consulté le 2026-12-02, licence BSD-3-Clause, copyright 2020-2025 : https://github.com/NVlabs/flip et son fichier `LICENSE`) ; articles : FLIP (2020, https://research.nvidia.com/publication/flip) et HDR-FLIP (2021, https://research.nvidia.com/publication/2021-05_HDR-FLIP) ; S44 de [étude de l'image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md) | une mesure d'écart à la vérité lisible et déjà retenue par T-RND-28 | **oui** : écrite en Rust par nous **d'après les articles** ; les valeurs de l'outil d'origine sur des paires d'essai sont gardées comme étalon ; brevets à lire avant `mires-L2` (§10) | essai `flip_matches_the_reference_values` sur des paires d'images d'essai |
| ColorVideoVDP : différence visible prédite dans le temps et la couleur, tenant compte de l'écran ; seule avec FovVideoVDP à prédire la sensibilité au scintillement dans une étude de 2025 | Mantiuk et al., SIGGRAPH 2024 (https://arxiv.org/abs/2401.11485) ; code v0.5.7 du 2026-08-02, licence **MIT** lue sur le fichier `LICENSE` du dépôt le 2026-12-02 (https://github.com/gfxdisp/ColorVideoVDP), comme S45 de [étude de l'image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md) ; étude des métriques par mesures psychophysiques, 2025 (https://arxiv.org/pdf/2503.16264) | une mesure de stabilité plus fidèle à l'œil que la part qui scintille | **plus tard** : candidate de O-18 à [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) (P3c) ; d'ici là, outil de contrôle lancé à part, jamais lié (§10) | B1 de l'étude de l'image temporelle |
| CGVQM : mesure apprise des défauts du rendu temps réel (crénelage, fantômes, scintillement), avec cartes d'erreur par pixel | Intel, High-Performance Graphics 2025 (https://arxiv.org/abs/2506.11546 ; https://www.intel.com/content/www/us/en/developer/articles/technical/cgvqm-d-computer-graphics-video-quality.html) ; code sous licence **Apache-2.0** (https://github.com/IntelLabs/CGVQM, lu le 2026-12-02) ; licence des poids appris et de la chaîne (PyTorch et suivants) **non vérifiée** | un juge proche de l'œil pour les mires de fantômes et de scintillement | **plus tard** : réseau à poids extérieurs, licence des poids non vérifiée ; outil de contrôle au mieux, jamais une preuve (une preuve doit être explicable et déterministe) | à peser par [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) |
| juger la régularité sur l'**heure d'affichage** et l'**erreur d'animation** plutôt que sur l'intervalle entre soumissions | PresentMon (Intel, licence MIT, lue le 2026-12-19) : erreur d'animation ajoutée en 2.1.0 ; version actuelle **2.6.1 du 2026-12-04** (2.6.0 du 2026-09-21 : temps de compilation des pipelines de D3D12, évènements de présentation par retournement, images montrées ou perdues ; 2.5.1 du 2026-06-29 : un seul calcul des mesures pour la console et l'interface), lu sur https://github.com/GameTechDev/PresentMon/releases le 2026-12-19 ( https://game.intel.com/intel-presentmon/ ; analyse publique : https://gamersnexus.net/gpus-cpus-deep-dive/fps-benchmarks-are-flawed-introducing-animation-error-engineering-discussion) ; outil de Windows seulement | une cadence jugée telle que le spectateur la voit | **oui**, l'idée, déjà conçue par [présentation](011-presentation-sommaire-et-validation.md) §3.14 sur toutes les plateformes, Metal compris ; l'outil lui-même n'est pas employé | `cadence-under-load` |
| juger le scintillement en comparant chaque image à celles d'**un, deux et trois pas plus tôt**, pour voir un scintillement à plusieurs fréquences | Yang, Ji, Zhu, Yang, Jin, « No-Reference Rendered Video Quality Assessment: Dataset and Metrics », arXiv 2510.13349 (2025-10-15, lu le 2026-12-19 : « image differencing for adjacent frames and for frames separated by one, two, and three intervals ») | une part qui scintille qui voit aussi un clignotement lent, qu'un seul écart laisse passer | **piste, à trancher à `mires-L2`** par l'essai `flicker_share_sees_a_slow_blink_that_one_gap_misses` ; la mesure reste la nôtre, simple et déterministe (la métrique apprise de l'article n'est pas reprise) | `fine-detail-flicker` |
| suivre la mémoire de la carte **par catégorie** (sorte de ressource, module qui l'a demandée), et la juger | l'app de référence suit la mémoire de la carte par catégorie dans ses statistiques et ses relevés, sans rien qui échoue ; `gpu.memory.status {by}` et `gpu.resource.list` du moteur (`crates/t3dd_gpu/src/commands/memory.rs`) | une fuite ou une dérive de la mémoire de la carte trouvée au contrôle, sur toute machine | **oui** : mire `gpu-memory` (§3.5), quatre lois sans nombre libre | `gpu-memory` (`mires-L8`) |
| mires faites par code, preuve qui échoue, mutant, plancher A/A, seuils qui ne font que baisser, compte du travail | le moteur web du mainteneur (étude du 2026-12-02, classe 3) | la forme des preuves | **oui**, comme notions ; ses valeurs restent des indices (T3D-9) | essai `every_scene_turns_red_under_its_mutant` |
| compter le travail en CI par le nombre d'instructions exécutées, sous un simulateur de processeur (la famille d'`iai-callgrind`, devenu `gungraun`, sur Valgrind) | `iai-callgrind` 0.16.1 (2025-07-30, Apache-2.0 OR MIT, https://crates.io/crates/iai-callgrind) ; son successeur `gungraun` 0.19 (https://docs.rs/crate/gungraun/) | un temps « sans bruit » en CI | **non** pour les preuves : un compte d'instructions dépend du compilateur, de l'architecture et des options ; Valgrind ne tourne pas sur toutes nos plateformes (ni sous Windows, ni sur les Mac ARM) ; nos comptes de travail (lignes, blocs, soumissions) sont les mêmes partout et disent **quoi** est refait. Les temps restent au banc (R5) | — |
| essais par mutation automatique : un outil change le code (une condition, un retour) et vérifie qu'un essai casse (`cargo-mutants`) | `cargo-mutants` 27.1.0 (2026-06-02, MIT, https://crates.io/crates/cargo-mutants) | savoir si les essais d'une crate voient un défaut | **plus tard, et pas ici** : il juge la force des essais d'une crate, pas un phénomène ; nos mutants (R1) sont des défauts nommés, choisis pour le phénomène, que l'outil ne produit pas. Proposé à [workspace](../../P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md) comme contrôle des essais du moteur (E-WS-3, [009](009-mires-exigences-aux-autres-specs.md)), programme lancé à part, jamais livré | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| une traînée ne se trouve pas dans une scène lourde : isolement, plus une mire « rue » | **retenu** | `ghost-*` isolées, `ghost-street` |
| les mouvements ne sont pas les mêmes à 12, 30 et 120 images par seconde ; jouer avec la résolution qui varie | **retenu** : vitesses, plafonds (12, 30 et 120 compris, sous la cadence lue), résolution dynamique et sa plage sont des régimes réglés | régimes des mires `ghost-*` |
| une preuve peut ne rien lire et passer | **retenu** : échec par son nom (§3.4.4) | essai `a_proof_that_read_nothing_fails_by_name` |
| une erreur sous le plancher A/A n'est pas une mesure | **retenu** | plancher publié à chaque chiffre |
| le temps d'image ne se somme pas passe par passe | **retenu** : les totaux d'image se comparent ; le temps par passe dit où, jamais combien | rapport de `bench/mires` |
| la cadence ne se mesure pas avec une horloge virtuelle | **retenu**, et **dépassé** : le natif lit l'heure d'affichage sans navigateur, en lot, sur la machine de mesure | `cadence-under-load` |
| une preuve de coût compte le travail, pas le temps | **retenu** | lois L-REPOS, L-VIDE, L-CONTENU |
| les mires dures du web n'ont pas de preuve | **dépassé** : aucune mire sans preuve (R1) | `every_scene_turns_red_under_its_mutant` |
| les teintes de rebond estimées à la main, preuve due | **dépassé** : la valeur à la main est une vérité de premier rang, le tracé de chemins la confirme | `indirect-light` |
| un niveau `auto` ne donne pas les mêmes niveaux d'un hôte à l'autre | **retenu** : jamais `auto` (R3) | refus `test_scenes.quality_auto_refused` |
| ancre de l'apparence et recensement | **retenu** | §3.4.6 |
| un seul banc à la fois, preuves comprises ; au plus cinq scènes par suite ; arrêt à la première mauvaise | **retenu** ; le « cinq » devient un réglage, indice | `test_scenes.batch.run`, `bench/mires` |
| seuils fixés avec une marge de 5 % relatifs plus 0,002 absolu | **non repris** : une marge choisie laisse passer en silence une régression plus petite qu'elle ; la marge est le bruit mesuré de la mire (§3.4.4, DEC-103) ; les 5 % + 0,002 ne sont publiés qu'en indice | `tighten_never_raises`, `threshold_margin_is_the_measured_noise` |
| valeurs de cadence du moteur web (21 à 55 ms de GPU sur la même carte) | **sans objet en natif** : ni cible ni plafond ; le natif doit les battre | — |
| noms, valeurs et forme des niveaux de détail du monde que le web tient du moteur étudié (étude du moteur web, partie 3.e, §2) | **non repris** | — |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| le module `test_scenes`, ses mondes, ses preuves | perdue | un module de marque `development` n'entre dans aucun export ; l'export le dit s'il est pris par le projet |

---

## 9. Surface de commande
[09-01-9-surface-de-commande.md](005-mires-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](005-mires-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](005-mires-surface-de-commande.md)
## 10. Stack et dépendances

Aucune dépendance tierce neuve. Les crates du moteur (`t3dd_ecs`, `t3dd_tasks`, `t3dd_frame`,
`t3dd_alloc` avec son option `counting` pour les essais, `t3dd_settings`, `t3dd_topology`, puis `t3dd_engine`,
`t3dd_command`, `t3dd_link`, et en P2 `t3dd_gpu`, `t3dd_present`, `t3dd_input`) entrent lot par lot
(§14), chacune avec sa ligne de `Cargo.toml` accordée au lot qui s'en sert.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `serde_json` (déjà au workspace) | celle du workspace | celles du workspace | MIT OR Apache-2.0 | déjà contrôlées par `deny` | admise |
| `bench-runner` (`bench/shared`, du dépôt, membre hors couches du workspace) | — | — | celle du projet | celles du workspace | admise, **sous réserve** que `dev.crate_graph.check` admette qu'une crate de couche 5, de marque `development`, dépende de cet outil hors couches (exigence E-WS-2, [009](009-mires-exigences-aux-autres-specs.md), bloquante pour `mires-L3`) ; prise à `mires-L3` (règle du bruit, verrou, format du résultat) |

**FLIP écrit en Rust : licence, notice, brevets.**

- **Licence** : le code de référence de NVIDIA est sous BSD-3-Clause (v1.7, « Copyright (c) 2020-2025,
  NVIDIA CORPORATION & AFFILIATES », fichier `LICENSE` lu le 2026-12-02 :
  https://github.com/NVlabs/flip/blob/main/LICENSE ; S44 de [étude de l'image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md)). BSD-3-Clause
  est dans la liste blanche de `deny.toml`. La licence ne contient aucune clause de brevet.
- **D'après les articles** : `mires-L2` écrit FLIP d'après les articles publiés (FLIP 2020, HDR-FLIP
  2021 ; §8), sans traduire le code de référence. **Si l'implémenteur en reprend quoi que ce soit** (une
  table, une constante, une suite d'étapes recopiée), il joint la notice BSD-3 de NVIDIA à la crate
  (`crates/t3dd_test_scenes/licenses/flip-BSD-3-Clause.txt`, son texte entier, avec la ligne de
  copyright) et la cite en tête du fichier qui reprend ; son compte rendu le dit. BSD-3 l'exige pour
  toute redistribution d'un code dérivé, source ou binaire.
- **Brevets** : une recherche générale sur le web le 2026-12-02 (le nom de la mesure, ses auteurs, son
  titulaire ; voir le compte rendu) n'a trouvé **aucun brevet** sur FLIP ; cela ne prouve rien. DEC-146
  demande de lire les brevets avant de reprendre une technique de rendu ; une mesure n'est pas une
  technique de rendu, mais elle est écrite et employée par nous, et un outil de développement jamais
  livré n'est pas pour autant hors d'un brevet (l'usage compte aussi). **À vérifier avant `mires-L2`** :
  une recherche dans les bases de brevets (titulaire NVIDIA, inventeurs des deux articles, mots « carte
  d'erreur perçue », « images alternées »), écrite par un agent de recherche dans
  `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` ; `mires-L2` en dépend (§14). Si un brevet couvre la mesure,
  `mires-L2` écrit une mesure à nous qui l'évite, et le dit.
- **L'étalon sans l'outil en CI** : les valeurs de l'outil d'origine (v1.7) sur les paires d'essai sont
  gardées dans la crate (`crates/t3dd_test_scenes/tests/data/flip_reference.ron`), avec la version de
  l'outil et la commande qui les a produites ; l'essai `flip_matches_the_reference_values` les lit et
  tourne partout, CI comprise. L'outil ne tourne que pour refaire ces valeurs, à la main.

**Les outils tiers de contrôle** (FLIP d'origine pour l'étalon ; plus tard, peut-être ColorVideoVDP,
licence MIT lue le 2026-12-02 ; CGVQM, code Apache-2.0, poids non vérifiés ; §8) suivent **une règle
propre à ce design** : des programmes tiers lancés comme programmes séparés, jamais liés, jamais livrés,
jamais dans la CI, sur la machine de mesure, pour produire ou recouper un étalon. Ce n'est pas DEC-077
(qui ne parle que du compilateur du moteur web lancé par l'export) : c'est un écart à « tout en Rust »,
qui couvre aussi les outils, porté au §13.1. Avant le lot qui lance l'un d'eux, sa licence et celle de
ce qu'il tire (pour CGVQM : ses poids et sa chaîne) sont relues ; ce lot en dépend.

### Frontières non Rust

Aucune.

---

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| des mires en fichiers d'assets (scènes importées) | des scènes riches tout de suite | l'import et la cuisson n'arrivent qu'en P4 ; un fichier dérive sans que le code le voie ; un monde par code est exact, à graine, relu comme du code |
| juger les mires lourdes à l'œil, preuve plus tard | plus rapide à écrire | c'est le retard du moteur web (étude du moteur web, point 8, §2) : une mire sans preuve ne casse aucun contrôle (R1, EX-12) |
| prouver un coût par un temps en millisecondes, en CI | le chiffre parle | un temps dépend de la machine (DEC-148) et du bruit ; un compte est exact partout : les comptes en CI, les temps au banc (R5) |
| comparer à des images gardées pixel pour pixel | simple | elles changent avec le pilote et le backend ; nos preuves sont relatives (jumeau, monde frais, référence rendue sur le même appareil) ; l'ancre ne garde qu'une grille grossière, contre le changement de sujet |
| reprendre le banc, les seuils ou les scènes du moteur web | gagner du temps | ses valeurs sont des indices (T3D-9), une part de ses noms et de ses niveaux de détail du monde vient du moteur étudié (T3D-10) ; on reprend des notions, pas du code |
| lancer le compilateur du moteur web pour donner des niveaux du monde aux mires (EX-16) | une mire du monde avant P6 | la mire jugerait le compilateur du moteur web, pas le nôtre ; et ses niveaux de détail du monde reprennent des noms et des valeurs que le web tient du moteur étudié (étude du moteur web, partie 3.e, §2 ; T3D-10). DEC-285 (3) en tire des notions, par lecture ; la mire du monde attend [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md). (Sa licence, PolyForm Noncommercial, ne serait pas la raison : lancé comme programme séparé, il ne change rien, DEC-077, étude §2.6.) |
| mettre les mires dans la crate de chaque système (`#[cfg(test)]`) | près du code | une mire a besoin du moteur assemblé ; les mires « rue » croisent plusieurs systèmes ; le contrat, les mesures et le banc seraient écrits plusieurs fois |
| une seule crate pour toutes les mires | simple | elle dépendrait de tout le rendu et se reconstruirait à chaque changement (D14) |
| mesurer la cadence dans une petite fenêtre | plus commode pendant le travail | règle du mainteneur (DEC-285) ; une petite fenêtre coûte moins en pixels et passe par un autre chemin de composition : le chiffre ne vaut pas pour le plein écran |
| prendre le rendu hors temps réel de l'app de référence comme vérité des mires | une seule référence | il faudrait refaire chaque mire dans l'app de référence ; DEC-075 le réserve à C-11 ; une mire doit tourner en CI |
| une horloge virtuelle pour juger la cadence | rejouable | une cadence n'existe que sur un écran (étude du moteur web, point 6, §2) ; l'horloge virtuelle sert aux preuves d'image et de compte |
| un script extérieur pour enchaîner les mires | rapide à écrire | tout en Rust ; tout passe par des commandes (règles n°1 et n°3) : la série est `test_scenes.batch.run` |
| une marge fixe pour les seuils mesurés (les 5 % plus 0,002 du moteur web) | simple, déjà éprouvée sur le web | un nombre choisi, qui laisse passer en silence une régression plus petite que lui (R2) ; le bruit mesuré de la mire (A/A, DEC-103) suffit, et il est nul pour un compte (§3.4.4) |
| laisser l'agent qui conduit relever un seuil, raison écrite | plus rapide | relever un seuil retire une promesse : DEC-264 le réserve au mainteneur ; DEC-080 : un défaut de performance se corrige, il ne se fige pas ; la commande exige donc sa décision (§9) |
| refaire chaque mire dans l'app de référence pour comparer phénomène par phénomène | une comparaison plus fine que trois scènes | la règle 05 fixe la comparaison aux trois scènes `cmp-*` (CMP-1 à CMP-3), avec C-10 et C-11 (DEC-069, DEC-074, DEC-075) ; un coût que personne n'a demandé ; une mire juge notre image contre la bonne image, pas contre l'app de référence |

---

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 côté processeur (comptes) | `idle-core`, temps simulé | essai `idle_core_proof` (étape `mires`) | 0 pas, 0 image, 0 allocation ([frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) §3.10) |
| C-5 (réveils, temps) | `idle-core` et `idle-host` en temps réel | `bench/mires` les juge ; C-5 est **publié** par `bench/scene-immobile-cpu` et `bench/scene-immobile-gpu` de leurs designs, sur le monde de la mire | seuils de [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md), [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) (DEC-241), [présentation](011-presentation-sommaire-et-validation.md) |
| lois du cœur | `scale-core`, série du monde et série du contenu | essai `scale_core_proof` ; `bench/mires` (exposants, publiés par lui) | L-CONTENU ; lignes reçues et publiées égales à celles du plus petit monde ; tâches lancées publiées sans seuil |
| C-4 | — | `bench/ecs-scaling` (`ecs-L9`), pas ici | celui de la règle 05 |
| régularité sous charge | `cadence-under-load`, plein écran sans bord | `bench/mires` la publie (une mesure à lui) | la règle de C-6 pour les paires qui tiennent dans la période ; LAT-F16 pour les autres ; l'attente du GPU à mesurer |
| C-6 | le monde de `cadence-under-load` sans charge | `bench/pacing` ([présentation](011-presentation-sommaire-et-validation.md)), qui le publie | règle 05 |
| C-7 | `latency` | `bench/latence` ([présentation](011-presentation-sommaire-et-validation.md)), qui le publie | règle 05 |
| C-2 | à chaque partie, allocateur qui compte | §3.4.5 | 0 |
| C-3 | à chaque partie, dès `gpu-L6` | §3.4.5 | 0 |
| C-1 | build incrémental de `t3dd_test_scenes` | `bench/temps-de-build` | < 5 s |
| mémoire de la carte | `gpu-memory`, par catégorie | essai `gpu_memory_proof` (étape `mires`, backend de référence) | les quatre lois du §3.5 : 0 octet sans catégorie, 0 au repos, retour à l'octet près, L-CONTENU |
| C-8, C-9 | parité des commandes `test_scenes.*`, couverture des réglages | essais du socle | 100 % |
| C-10, C-11 | aux `cmp-*` | — | — |

**Essais.**

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `scene_world_is_a_pure_function_of_seed_and_load` | même graine, même charge : même monde, octet pour octet | `mires-L1a` |
| `motion_is_a_pure_function_of_sim_time` | les poses ne lisent que le temps simulé | `mires-L1a` |
| `idle_core_proof`, `idle_core_red_under_idle_writer`, `idle_core_red_under_idle_timer` | la preuve du repos du cœur sur les comptes qui existent, et ses deux mutants | `mires-L1a` |
| `idle_core_ends_on_its_dated_step` | la partie en `as_fast_as_possible` finit sur sa commande datée, le pas qu'elle réveille hors du compte | `mires-L1a` |
| `scale_core_proof`, `scale_core_red_under_scan_all` | les deux séries de `scale-core` sur les comptes qui existent, et son mutant | `mires-L1a` |
| `scale_core_rows_do_not_change_with_workers` | mêmes lignes reçues et publiées de 1 worker au nombre que l'ordonnanceur donne à l'image ; les tâches lancées publiées par nombre de workers (D2) | `mires-L1a` |
| `law_bounded_by_content_reads_b_at_rest_and_a_on_the_smallest_content`, `law_needs_two_contents_to_judge`, `law_independent_of_size_holds_exactly` | les lois n'ont aucun nombre libre ; une série trop courte est refusée par son nom | `mires-L1a` |
| `a_proof_that_read_nothing_fails_by_name` | une preuve sans lecture échoue | `mires-L1a` |
| `test_scene_systems_allocate_nothing` | zéro allocation dans les systèmes de la mire | `mires-L1a` |
| `scale_core_reads_no_row_in_an_unchanged_block`, `idle_core_runs_no_system` | les comptes par système de l'ECS (statistiques de nœud) : aucune ligne lue hors des blocs qui ont changé ; aucun système exécuté au repos | `mires-L1b` |
| `flip_matches_the_reference_values` | notre FLIP rend les valeurs gardées de l'outil d'origine sur des paires d'essai (tolérance de l'arrondi, dite) ; tourne en CI, sans l'outil | `mires-L2` |
| `trail_residual_sees_a_painted_trail`, `discovery_memory_sees_a_slow_fade`, `flicker_share_counts_a_blinking_pixel`, `detail_jump_ignores_pure_motion` | les mesures d'image, sur des images synthétiques | `mires-L2` |
| `anchor_stops_a_changed_subject`, `census_change_stops_the_run` | une ancre qui a bougé, ou un mot du recensement qui a changé, arrête la partie par son nom (sur des recensements synthétiques ; le vrai recensement vient avec le rendu) | `mires-L2` |
| `every_scene_turns_red_under_its_mutant` | chaque mire de comptes et d'images du catalogue, rouge sous chacun de ses mutants, verte sans ; les mires qui chronomètrent jouent leurs mutants dans `test_scenes.batch.run` (`mutants`), sur la machine de mesure | `mires-L3`, puis chaque lot qui ajoute une mire |
| `tighten_never_raises`, `threshold_write_refuses_an_existing_file`, `threshold_write_needs_red_mutants`, `threshold_raise_needs_a_decision`, `threshold_margin_is_the_measured_noise` | les règles des seuils (R2, §3.4.4) | `mires-L3` |
| `quality_auto_is_refused`, `test_scenes_off_costs_nothing`, `test_scenes_absent_from_a_production_output` | R3 ; DEC-101 : éteint, rien ; absent d'une sortie « production » (`project.module.check_presence`) | `mires-L3` |
| `a_crashed_scene_is_named_and_the_batch_goes_on`, `batch_stops_at_the_first_red` | un processus par mire ; l'arrêt à la première rouge, sauf `keep_going` | `mires-L3` |
| `origin_offset_keeps_the_counts` | D12 : les mêmes comptes loin de l'origine | `mires-L3` |
| `result_clear_keeps_a_copy_and_restores_by_group` | DEC-131, R9 ; rien ne part sans copie, `backup.restore {group}` remet ce qui est parti ensemble | `mires-L3` |
| `a_scene_writes_at_its_stable_path` | deux parties de la même mire et du même chemin : la seconde remplace la première ; après plus de `persist.backups_kept` parties, la réserve n'en garde que `persist.backups_kept` versions par chemin (elle reste bornée) | `mires-L3` |
| `report_head_says_fullscreen_and_the_display_read` | la première ligne | `mires-L4` |
| `idle_host_proof`, `idle_host_red_under_redraw_always` | le repos de l'hôte fenêtré, en comptes | `mires-L5` |
| `cadence_reads_display_times_not_submit_times`, `cadence_red_under_jitter_load`, `fullscreen_is_borderless_by_default` | la cadence lue sur l'écran, son mutant, le plein écran qui compte | `mires-L6` |
| `latency_red_under_late_read` | le défaut volontaire de `latency` la met au rouge, par le crochet d'essai de la présentation (E-PRS-1) | `mires-L7` |
| `every_scene_names_what_it_concerns` | chaque mire nomme les domaines de réglages qu'elle juge (§3.14) | `mires-L1a` |
| `every_concerned_domain_is_one_the_registry_declares`, `show_with_a_mutant_shows_the_defect_and_never_judges`, `readings_cost_nothing_when_nobody_reads`, `a_setting_set_on_a_showing_host_reaches_the_scene_at_its_boundary`, `show_from_the_command_line_opens_the_named_scene`, `a_shown_scene_stops_when_its_link_closes`, `too_many_shown_is_refused_by_name` | la part moteur du calibreur (§3.14.5) | `mires-L3` |
| `flicker_share_sees_a_slow_blink_that_one_gap_misses` | la piste des écarts d'un, deux et trois pas (§3.4.3) | `mires-L2` |
| `gpu_memory_every_byte_has_a_category`, `gpu_memory_proof`, `gpu_memory_red_under_leak_on_unload`, `gpu_memory_red_under_churn_at_rest` | la mémoire de la carte par catégorie, ses quatre lois et ses deux mutants | `mires-L8` |
| essais de la part éditeur du calibreur (`the_debug_menu_lists_every_test_scene_of_the_catalogue_by_family` et les suivants, §3.14) | le menu, l'onglet, les volets, les enfants, la fenêtre Réglages | lots du calibreur de la spec de l'éditeur, et `calibreur-temps-0b` (§14) |
| essais du panneau de mesures (§3.15), dans `t3dd_debug_panel` : `images_without_a_display_time_give_a_rate`, `a_freeze_longer_than_the_window_is_told`, `the_thread_asks_no_image_for_a_figure_and_one_after_a_refusal`, `the_command_holds_until_the_setting_changes`, `a_window_without_a_panel_is_said_once`, `a_picture_the_ring_refuses_loses_no_image`, `a_picture_lost_then_refused_is_copied_blank`, `a_sending_that_left_before_an_image_without_one_is_known`, `the_passes_allocate_nothing`, `a_refusal_allocates_nothing` | les chiffres, le repos, la demande d'image, l'envoi des pixels, le coût | `panneau-L1` |
| `an_image_presented_is_known_and_told_one_lost_is_not`, `an_image_of_another_stage_is_not_presented`, `no_wake_of_a_follower_is_lost`, `a_follower_replaced_never_takes_the_place_again`, dans `t3dd_present` | ce que la présentation dit au panneau | `panneau-L1` |

**Le module au choix** : `test_scenes_off_costs_nothing` (éteint, rien) ; ce qu'il pèse dans un jeu livré :
rien, il n'y entre pas (`test_scenes_absent_from_a_production_output`, par `project.module.check_presence`
en sortie « production »).

**Exemple exécutable dans `examples/`** : sans objet ; le programme `t3dd-test-scenes` de la crate en
tient lieu (il se lance seul, sans fenêtre, et chaque commande du §9 s'y joue).

---

## 13. Écarts, risques, questions ouvertes
[13-01-13-ecarts-risques-questions-ouvertes.md](006-mires-ecarts-risques-questions-ouvertes.md)
### 13.1 Écarts
[13-01-13-ecarts-risques-questions-ouvertes.md](006-mires-ecarts-risques-questions-ouvertes.md)
### 13.2 Risques
[13-01-13-ecarts-risques-questions-ouvertes.md](006-mires-ecarts-risques-questions-ouvertes.md)
### 13.3 Ce qui reste à détailler
[13-01-13-ecarts-risques-questions-ouvertes.md](006-mires-ecarts-risques-questions-ouvertes.md)
### 13.4 Questions pour le mainteneur
[13-01-13-ecarts-risques-questions-ouvertes.md](006-mires-ecarts-risques-questions-ouvertes.md)
## 14. Découpage en lots
[010-mires-decoupage-en-lots.md](010-mires-decoupage-en-lots.md) : chaque lot, ses fichiers, ses essais, ce
qu'il attend, quand il est fini.

| Lot | En une ligne | Attend (exigence bloquante en gras) |
|-----|--------------|-------------------------------------|
| `mires-L1a` | le contrat (`concerns` compris), le constructeur, les lois, `idle-core` et `scale-core` sur les comptes qui existent | la validation de cette spec |
| `mires-L1b` | les comptes par système de l'ECS ; aucune ligne lue dans un bloc inchangé | `mires-L1a` ; **E-ECS-1** |
| `mires-L2` | les mesures d'image (FLIP, traînée, découverte, scintillement, saut, ancre, recensement) | `mires-L1a` ; la recherche des brevets de FLIP |
| `mires-L3` | le module, l'hôte `t3dd-test-scenes`, la série, l'étape `mires`, la part moteur du calibreur | `mires-L1a` ; **E-CORE-1**, **E-WS-1**, **E-WS-2** |
| `mires-L4` | le banc `bench/mires` | `mires-L3` |
| `mires-L5` | `idle-host` en comptes | `mires-L3` ; la porte de P1 |
| `mires-L6` | `cadence-under-load` en plein écran ; le repos chronométré | `mires-L4`, `mires-L5`, `presentation-L3` ; **E-PRS-2** |
| `mires-L7` | `latency` et son défaut volontaire | `mires-L5`, `bancs-L1` ; **E-PRS-1** |
| `mires-L8` | `gpu-memory`, la mémoire de la carte par catégorie | `mires-L3` ; **E-GPU-4** |
| `calibreur-temps-0b` | la fenêtre Réglages qui applique aussitôt (lot de l'éditeur) | `calibreur-apercu` (fusionné) |
| `panneau-L1` | le panneau de mesures sur l'image, module `debug_panel` (§3.15) | la présentation et le graphe de rendu (fusionnés) ; la première image de `render` (spec 336) |

---

## 15. Amendements

Aucun. Le texte de l'ancien amendement 1 (le calibreur de mires, ses demandes aux autres specs, l'accord du
2026-12-03) est fondu dans les sections de cette spec le 2026-12-19 (DEC-322) : §3.2 (`concerns`), §3.8,
§3.14 (fichiers 007 et 008), §9, §12, §14 et le fichier 009. Rien n'est retiré (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Spec des mires (parties 001 à 010) : la relecture du 2026-12-19 a trouvé l'amendement 1 non fondu, des liens et noms de specs périmés, un double sens du mot « mire », un crochet d'essai de latence absent de la présentation, des lots non décrits et aucune mire de la mémoire de la carte ; le rédacteur a fondu l'amendement (§3.2, §3.8, §3.14, §9, §12, §14), réécrit liens et lots (010), écrit les exigences aux autres specs (009, dont E-PRS-1 bloquante pour mires-L7) et ajouté la mire gpu-memory (mires-L8). D1 à D16 traités ; FLIP gardé (rien de mieux trouvé en 2025-2026) ; PresentMon 2.6.1 vérifié. Restent ouverts : brevets de FLIP avant mires-L2 ; question §13.4 n° 1 (quand une série prend l'écran entier), recommandation (a) prise par défaut (DEC-090). Les études 111 à 114 sont retirées, leur contenu recopié au §2.
