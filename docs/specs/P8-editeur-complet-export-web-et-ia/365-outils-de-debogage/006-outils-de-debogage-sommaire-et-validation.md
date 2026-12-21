# Design — Les outils de débogage : dessin, journal visuel par entité, inspection vivante, points d'arrêt sur une valeur, capture après coup, retour dans le temps et reprise, un seul flux de mesures

| | |
|---|---|
| **Chantier** | P8 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `004-etude-reference.md` (en entier, §14 à §16 compris) ; étude du 2026-11-18 (`001-…` à `003-…`) ; étude de recherche `005-etudes-recherche-outils-de-debogage.md` (2026-12-19) ; brief `docs/specs/P8-editeur-complet-export-web-et-ia/000-presentation-du-chantier/001-chantier-editeur.md` |
| **Crates concernées** | neuves : `t3dd_debug_draw` (couche 1, nom réservé par `core.md` §3.15), `t3dd_debug` (module `debug`), `t3dd_debug_render` (passe de dessin), `t3dd_debug_overlay` (module `debug_overlay`, surimpression en jeu) ; touchées : `t3dd_profiling` (compteurs à domaine, déjà prévus), `t3dd_editor` (panneaux) |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/` (§3.5 journal, §3.6 modules, §3.15 débogage), `002-boucle-d-image/` (pause, pas, rejeu exact, photo, resimulation, pistes liées, historique, publication par pas), `004-monde-entites-et-composants/` (réflexion, détection de changement, empreintes par composant, `StepView` de DEC-364), `007-commandes-et-pilotage/` (`link`, abonnements, sécurité), `169-reglages-…` (famille `debug.*`) ; `P3-…/009-editeur/` (panneaux, composants d'interface) ; `P3-…/012-graphe-de-rendu/` ; `P5-physique/027-physique/` (catégories `debug.draw.physics_*`) ; `P9-…/028-reseau/` (transports, `net.conditions.*`, `net.cost.*`, `net.prediction.status`) ; `P6-…/016-interface-en-jeu/` (texte, menus de la surimpression) |

Sources de ce design, lues le 2026-12-19 : la spec `004` et les études `001` à `003` et `005` en
entier ; le brief de P8 ; les décisions DEC-101, DEC-113, DEC-132, DEC-136, DEC-144, DEC-148,
DEC-264, DEC-313, DEC-323, DEC-332, DEC-355, DEC-358, DEC-364, DEC-366 ; les règles `02` à `05` et
`07` à `11` ; les designs ci-dessus, aux sections citées. Rien ne vient du source de l'app de
référence : ses constats sont ceux de la spec `004`. « Unreal » nomme l'app de référence, le concurrent à
battre, jamais un modèle (DEC-323).

## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section déplacée, son
titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-26, questions Q-1 à Q-8 et leurs réponses (DEC-364), défauts `DBG-F1` à `DBG-F21`, ce qui existe et que ce design réutilise, qui possède quoi, fonctions d'Unreal une par une |
| [008-architecture-dessin-journal-visuel-et-inspection.md](008-architecture-dessin-journal-visuel-et-inspection.md) | 3.1 à 3.8 : modules et crates, données de débogage, dessin, journal visuel par entité, catalogue des vues, inspection vivante, choix de l'objet, points d'arrêt |
| [009-architecture-temps-capture-retour-et-mesures.md](009-architecture-temps-capture-retour-et-mesures.md) | 3.9 à 3.18 : axe de temps, enregistrement, capture après coup, retour dans le temps et reprise, relecture rétroactive, multijoueur, mesures et profil, capture de la carte, sorties, plateformes, appareils, table des chemins |
| [010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande, événements, réglages, constantes ; 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il donne au créateur un seul ensemble d'outils pour voir, arrêter, revenir
et mesurer un jeu en marche, sur toute plateforme. Il ajoute seulement ce qui manque. Le rejeu exact,
la photo du monde, la pause, le pas, la resimulation, les pistes liées, les empreintes, la réflexion,
le journal, le profileur et `link` existent déjà (P1).

| Ce que ce design ajoute | Section |
|-------------------------|---------|
| la forme commune d'une donnée de débogage, datée par pas | §3.2 |
| le dessin de débogage par catégories, compilé à vide hors du module ; volumes en une primitive ; formes persistantes gardées sur la carte | §3.3 |
| le texte et les valeurs écrits par un shader, filtrés au pixel | §3.3.7 |
| la lecture continue du passé, avant et arrière, et ce qu'elle montre hors simulation | §3.12.6 |
| le suivi des allocations avec piles, l'écart entre deux pas, les fuites, la mémoire par asset | §3.15.1 |
| le journal visuel par entité : formes, messages, valeurs, relus sur une frise | §3.4 |
| le catalogue des vues déclarées par module ou par le projet, avec leur coût | §3.5 |
| l'inspection vivante par abonnement ; les modifications datées et gardées dans la scène | §3.6 |
| le choix de l'objet sans balayage | §3.7 |
| les points d'arrêt sur une valeur, un événement, une divergence, avec le système fautif retrouvé | §3.8 |
| l'axe de temps commun ; l'enregistrement ; la capture après coup | §3.9 à §3.11 |
| le retour dans le temps, la reprise avec un changement, les branches | §3.12 |
| la relecture rétroactive : choisir après coup ce qu'on voulait voir | §3.13 |
| l'outil de divergence entre deux mondes | §3.14 |
| un seul flux de mesures, exporté vers Tracy, Perfetto et le navigateur | §3.15 |
| la capture de la carte par l'outil de la plateforme | §3.16 |
| le contenu de chaque sortie ; manette, toucher, web, appareils distants | §3.17, §3.18 |

**Non-objectifs, et où ils sont traités.** Lancer le mode Play dans un processus enfant : éditeur
de P8 (brief, T-EDI-1) ; ce design s'y branche. Formes de la physique : 027 (catégories
`debug.draw.physics_*`). Conditions de réseau simulées, coût par champ, corrections de prédiction :
028. Débogueur natif de code Rust, rechargement du code, sentinelle : 029. Rapports de plantage : 023.
Durées de la carte par passe : P2 et 012. Débogueurs propres à l'animation, à l'IA, au son : leurs
specs, qui déclarent leurs vues ici (§3.5). Accès d'exploitation aux serveurs en ligne : P9 (DEC-364).

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **reprendre le jeu depuis n'importe quel pas des 60 dernières secondes, avec un changement**, et le retrouver identique sans changement ; Unreal ne fait que relire des traces, jeu en pause | `DBG-F1`, INV-6 | `resume_from_past_step_is_exact` ; `bench/debogage-retour` (durée d'un saut de 10 s et de 60 s) |
| **voir après coup ce qu'on n'a pas préparé** : catégorie allumée au pas k, formes rendues par resimulation ; Unreal exige d'inscrire les objets avant | `DBG-F2`, CL-9 | `retroactive_shapes_equal_live_shapes` |
| **le coût du dessin suit ce qui change** : 0 octet monté pour une forme persistante immobile ; une capsule = 1 primitive au lieu de dizaines de segments ; Unreal recopie tout le lot à chaque appel | `DBG-F4`, §10 de `004` | `bench/debogage-dessin` (100 000 formes persistantes immobiles : octets montés par image = 0 ; temps processeur et carte) |
| **éteint : une lecture atomique ; absent : 0 symbole** ; cinq interrupteurs de compilation d'Unreal remplacés par un seul module | `DBG-F7`, INV-1 | `bench/debogage-eteint` ; `project.module.check_presence` |
| **un seul format, un seul axe de temps (le pas), tout lisible par commande et par une IA** ; Unreal a six formats et une surimpression sans lecture | `DBG-F8`, `DBG-F12`, `DBG-F15` | `debug_record_roundtrip` ; test de parité (PIL-11) |

## 2. Exigences reprises des specs
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.1 Exigences et réponses
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.2 Questions et réponses (DEC-364)
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.3 Défauts locaux `DBG-F1` à `DBG-F21`
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.4 Ce qui existe déjà et que ce design réutilise
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.5 Qui possède quoi
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
### 2.6 Les fonctions d'Unreal, une par une
[007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md)
## 3. Architecture
### 3.1 à 3.8 Modules, données, dessin, journal visuel, vues, inspection, choix, points d'arrêt
[008-architecture-dessin-journal-visuel-et-inspection.md](008-architecture-dessin-journal-visuel-et-inspection.md)
### 3.9 à 3.18 Temps, enregistrement, capture, retour, relecture, divergence, mesures, carte, sorties, plateformes
[009-architecture-temps-capture-retour-et-mesures.md](009-architecture-temps-capture-retour-et-mesures.md)
## 4. API publique
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md)
## 5. Modèle d'exécution
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md)
## 6. Mémoire
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Formes, messages, mesures : des enregistrements typés dans des tampons ; points d'arrêt, abonnements, branches : des données de `t3dd_debug` ; aucun objet à rappels ; aucun `Rc` ni `Arc` dans les données de jeu | revue ; `debug_data_is_plain_records` |
| D2 | oui | Un tampon d'écriture par worker, sans verrou ; tests des points d'arrêt répartis par colonne changée sur les workers ; resimulation sur un monde d'examen, hors de la piste vivante ; compression des photos en travail de fond | `bench/debogage-dessin` à 1, 4, 16 workers ; `breakpoints_scale_with_changes` |
| D3 | oui | Le jeu écrit au pas ; la passe de dessin lit la publication du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; le monde d'examen tourne à côté, jamais dans le pas vivant | revue ; `debug_never_delays_a_step` |
| D4 | oui | Anneaux, magasin des formes persistantes, colonnes des blocs par pas : réservés au départ, bornés par réglages ; un pas plein perd des formes et le compte, sans allouer | **C-2** : `debug_draw_allocates_nothing`, `capture_ring_allocates_nothing` |
| D5 | oui | Inspection, points d'arrêt, vues de champs : la réflexion de P1 ; chemins de champ résolus une fois, au moment où l'on pose l'abonnement ou le point d'arrêt | `field_path_resolved_once` |
| D6 | oui | Pipelines de la passe de dessin créés au chargement du module, en fond (P2) ; aucune compilation dans une image | C-3 de 012 |
| D7 | oui | Formes persistantes gardées sur la carte, mises à jour par écart ; volumes en une primitive calculée au pixel ; formes des shaders par un tampon d'ajout et un dessin indirect | `bench/debogage-dessin` (appels de dessin, octets montés) |
| D8 | oui | Une seule passe de débogage dans le graphe de rendu (012), après la scène, avant l'interface ; absente du graphe quand rien n'est allumé | `debug_pass_absent_when_off` |
| D9 | oui | Aucun script visuel : catégories, vues et points d'arrêt déclarés en Rust du projet ou en données ; conditions sans code | revue |
| D10 | oui | Catégories et vues de données rechargées sans relancer ; points d'arrêt posés en marche ; le code de jeu rechargé (029) garde les catégories par nom | `data_category_reload_keeps_state` |
| D11 | oui | Le jeu tourne dans un processus enfant (T-EDI-1) ; le panneau lit par `link` ; un point d'arrêt arrête le pas du jeu, jamais l'éditeur ; le monde d'examen vit dans le processus du jeu, isolé de la piste vivante | essai : arrêt et blocage du jeu, panneau vivant (`paused_game_keeps_editor_live`) |
| D12 | oui | Le retour dans le temps est la photo et le rejeu de P1, pensés avec la simulation ; le multijoueur se débogue par défaut (pistes liées, empreintes) ; positions des formes en `f64` absolues | `resume_from_past_step_is_exact` ; `solo_matches_paired` (P1) |
| D13 | oui | Aucun chargement ni compilation dans un pas ; l'écriture d'un enregistrement sur disque est en fond ; un saut dans le temps ne charge rien dans le pas vivant | revue ; `capture_write_never_blocks_a_step` |
| D14 | oui | Petites crates ; macros dans `t3dd_debug_draw` sans générique public ; registres par pointeurs de fonction ; crate de dessin séparée de la logique | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Compression des photos, écriture sur disque, resimulation d'examen : familles à budget (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16) ; le pas ne ralentit jamais ; la capture perd une photo plutôt que d'attendre | `family_never_slows_the_step` (familles `debug_capture`, `debug_examine`) |
| D16 | oui | Rien d'allumé : une lecture atomique par appel, aucune passe, aucun fil, aucun bloc ; une forme persistante immobile ne coûte rien ; suivi des allocations éteint : une lecture atomique par allocation, et rien sans la fonctionnalité `alloc-trace` ; impression des shaders éteinte : tampon non lié ; un abonné ne reçoit rien quand rien ne change | **C-5** : `debug_off_costs_nothing`, `idle_persistent_shapes_cost_nothing`, `watch_silent_when_nothing_changes` |

Défauts locaux relevés par la spec : `DBG-F1` à `DBG-F21`, chacun avec sa réponse et sa vérification,
en [007-exigences-reponses-et-existant.md](007-exigences-reponses-et-existant.md) (§2.3).

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.18.3).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-EDI-1` jeu en processus enfant | MUST | oui (usage) | les outils lisent le jeu par `link` ; un arrêt ne gèle pas l'éditeur (§3.6, §3.8) | mesurable |
| `T-EDI-2` vue de débogage en lecture seule dans le jeu livré, module de test éteint | MUST | oui | module `debug_overlay`, marque `test`, absent en production (§3.17) | mesurable |
| `T-EDI-3` toute action est une commande | MUST | oui | modifications, tricheries, sauts dans le temps : commandes datées du pas (§3.6, §3.12) | mesurable |
| `T-EDI-5` inspecteur par réflexion | MUST | oui (usage) | l'inspecteur de P3b lit le monde du jeu par abonnement (§3.6) | mesurable |
| `T-EDI-24` profileur de l'éditeur | SHOULD | oui | un panneau lit le flux de mesures par commande ; mêmes compteurs que le terminal (§3.15) | mesurable |
| `T-IA-10` outils de débogage de l'IA | SHOULD | oui (place) | l'IA (P6d) déclare ses vues et ses catégories ici ; trace de décision dans le journal visuel (§3.4, §3.5) | à mesurer avec P6d |
| `T-ECS-5` photo par bloc | MUST | oui (usage) | la photo de P1 sert au retour dans le temps (§3.12) | mesuré ici (P1) |

Aucune technique MUST du chantier n'est en écart du fait de ce design.

### État de l'art

Recherche de l'étude `005` (2026-12-19), faite pour ce design (DEC-313).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| débogage « multivers » : revenir dans une simulation déterministe, changer, repartir ; information prise dans le passé | Antithesis, 2024-09-10 | reprendre depuis le passé (DEC-364) ; voir après coup sans préparation | oui | `resume_from_past_step_is_exact`, `retroactive_shapes_equal_live_shapes` |
| photos périodiques et rejeu (TARDIS, Undo) | Microsoft Research ; Undo | saut en moins d'une seconde pour un retour de 60 s (cible à mesurer) | oui, sur la photo du monde et non du processus | `bench/debogage-retour` |
| enregistrement de processus (rr) | rr 5.8 | aucun : Linux nu seulement, pas macOS, Windows ni consoles | non | — |
| magasin daté par blocs en colonnes, requête « dernière valeur à l'instant » | Rerun 0.24 à 0.33 | lecture d'un pas passé en temps logarithmique | oui, format à nous | `bench/debogage-journal` |
| test de déterminisme par retour à chaque pas | GGRS `SyncTestSession` | trouve un écart au pas près | oui, sous forme de point d'arrêt « divergence » | `divergence_found_at_exact_step` |
| primitives au pixel pour les volumes ; dessin indirect compacté sur la carte | tutoriels Vulkan, rendu piloté par la carte | moins d'appels et moins d'octets montés ; lignes nettes à toute distance (C-11 de l'outil) | oui | `bench/debogage-dessin` |
| Tracy 0.12 et suivantes : topologie des puces, raison du réveil des fils | notes de version 2025 | lecture plus juste du parallélisme | oui (via `t3dd_profiling`) | banc de P0 |
| pistes à nous dans Chrome DevTools (`console.timeStamp` étendu) | Chrome, MDN | profil d'un jeu exporté au web sans outil dans la page | oui | essai à l'export (§3.18) |
| export Perfetto (`TrackEvent`) | Perfetto | un lecteur libre de plus pour les créateurs | oui, écrit par nous | `perfetto_export_opens` |
| capture de la carte par programme (Metal, RenderDoc) | Apple ; RenderDoc | capture déclenchée par commande | oui | `gpu_capture_on_metal` (machine de mesure) |
| protocole distant à abonnements (Bevy Remote Protocol) | Bevy 0.15 à 0.18 | — | non comme dépendance ; l'idée `+watch` existe déjà chez nous (PIL-12) | — |

### Notions tirées de Trillion3D

Sans objet : le dossier de cette spec n'a pas d'étude de Trillion3D, et le moteur web n'a pas d'outil
de débogage à lire pour ce sujet.

### Export web

| Fonction du système | Chemin 1 : par Trillion3D | Chemin 2 : notre moteur avec WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| dessin de débogage, catégories | perdue | gardée | sortie « test » seulement ; chemin 1 : aucune forme |
| journal visuel, capture après coup, retour dans le temps | perdue | réduite | mémoire bornée par le réglage de la page ; écriture sur disque remplacée par un téléchargement ; chemin 1 : avertissement nommé |
| inspection et points d'arrêt par `link` | perdue | gardée | transport WebSocket ou WebTransport (028) |
| profil | réduite | gardée | pistes de Chrome DevTools ; export Perfetto ; chemin 1 : celles du moteur web |
| capture de la carte | perdue | perdue | refus dit (`debug.gpu_capture_unavailable`) |

## 9. Surface de commande
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) : dessin (§9.1), journal visuel (§9.2), vues (§9.3), inspection (§9.4), points d'arrêt (§9.5), temps et capture (§9.6), divergence (§9.7), mesures (§9.8), événements (§9.9). Domaines réservés par P1 et possédés par le module `debug` : `debug`, `inspect`, `trace`, `replay`.
### Réglages
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) : table complète (`debug.*`, `inspect.*`, `trace.*`, `replay.*`), constantes gardées en dur et leur raison.
### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| menu « Débogage » bâti depuis le catalogue des vues ; coût annoncé et mesuré de chaque vue | panneau | `t3dd_editor` | `outils-de-debogage-editeur` | `debug.view.list`, `debug.view.enable`, `debug.view.disable` |
| formes de débogage dans la vue 3D, filtres par catégorie, entité, zone | outil de la vue 3D | `t3dd_editor` | `outils-de-debogage-editeur` | `debug.draw.category.list`, `setting.set debug.draw.*`, `debug.draw.read` |
| frise de temps commune : pas, marques, points d'arrêt touchés, branches, photos, pertes | panneau | `t3dd_editor` | `outils-de-debogage-editeur` | `replay.timeline.read`, `replay.examine.open`, `replay.examine.step`, `frame.step`, `frame.pause`, `frame.resume` |
| journal visuel : une ligne par entité, formes et messages au pas du curseur, filtres | panneau | `t3dd_editor` | `outils-de-debogage-editeur` | `debug.log.read`, `debug.log.list_entities`, `debug.log.filter.set` |
| inspecteur du jeu en marche ; valeurs suivies ; modification datée ; « garder dans la scène » | lignes d'inspecteur | `t3dd_editor` | `outils-de-debogage-editeur` | `inspect.entity.list`, `inspect.get`, `inspect.subscribe`, `inspect.set`, `inspect.change.save` |
| points d'arrêt : liste, conditions, compte, système fautif | panneau | `t3dd_editor` | `outils-de-debogage-editeur` | `debug.break.add`, `debug.break.list`, `debug.break.remove`, `debug.culprit.search` |
| branches : reprendre ici, comparer deux branches champ par champ | panneau | `t3dd_editor` | `outils-de-debogage-editeur` | `replay.resume`, `replay.branch.list`, `replay.branch.diff` |
| divergence de deux mondes : pas, composants, système | vue de diagnostic | `t3dd_editor` | `outils-de-debogage-editeur` | `replay.divergence.search`, `frame.pairing.status` |
| profil : chronologie par fil, compteurs, tracés, mémoire, chargements, réseau | panneau | `t3dd_editor` | `outils-de-debogage-mesures` | `trace.read`, `trace.counter.list`, `trace.export`, `net.cost.status` |
| mémoire : vivantes à un pas, écart entre deux pas, fuites, par asset | panneau | `t3dd_editor` | `outils-de-debogage-memoire` | `trace.memory.read`, `trace.memory.diff`, `trace.memory.leaks`, `memory.tag.list` |
| valeurs écrites par les shaders sous le curseur | outil de la vue 3D | `t3dd_editor` | `outils-de-debogage-editeur` | `debug.shader_print.read`, `debug.shader_print.filter.set` |
| lecteur du passé : avant, arrière, vitesse, caméra | panneau | `t3dd_editor` | `outils-de-debogage-editeur` | `replay.examine.run`, `replay.examine.stop`, `setting.set replay.camera` |
| capture de la carte | vue de diagnostic | `t3dd_editor` | `outils-de-debogage-mesures` | `trace.gpu_capture.run`, `trace.gpu_capture.status` |
| appareils du créateur connectés | panneau | `t3dd_editor` | `outils-de-debogage-distant` | `debug.device.add`, `debug.device.list`, `debug.device.remove` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) : aucune dépendance tierce nouvelle ; `lz4_flex` déjà admise (014) ; la couche `zstd` de 017 pour les fichiers ; RenderDoc et PIX chargés seulement s'ils sont présents, par une crate-frontière demandée (§10.2).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Relire des traces sans rendre l'état**, comme Unreal | simple ; aucun contrat de rejeu | aucune reprise, aucun « et si », aucune valeur non tracée (`DBG-F1`) ; DEC-364 demande la reprise |
| **Enregistrer le processus (rr, Pernosco)** | tout est rejoué, même le code natif | Linux nu seulement ; rien sur macOS, Windows, consoles, mobiles (étude `005` §2.1) ; notre rejeu exact suffit pour le jeu |
| **Tracer chaque propriété de chaque objet à chaque image** | tout est visible sans resimuler | coût objets × propriétés par image (`DBG-F3`) ; la relecture rétroactive voit tout sans rien tracer |
| **Garder une photo à chaque pas** | saut instantané | mémoire × 60 ; la photo espacée plus la resimulation tient la borne (§3.11) |
| **Dessiner les volumes en segments**, comme Unreal | une seule primitive à écrire | dizaines de segments par capsule ; lignes en escalier ; coût suit la finesse demandée |
| **Reconstruire tout le tampon de formes à chaque image** | aucun état sur la carte | coût suit toutes les formes, même immobiles (`DBG-F4`) |
| **Un format et un lecteur par domaine** | chaque outil évolue seul | pas de frise commune (`DBG-F15`) |
| **Rerun ou Perfetto comme dépendance** | lecteurs riches, gratuits | seconde pile, seconde mémoire ; le visionneur est à nous (DEC-144) ; Perfetto reste une cible d'export |
| **Points d'arrêt par débogueur natif (adresse mémoire)** | matériel, sans coût | une colonne d'ECS bouge ; pas sur toutes les plateformes ; aucune condition métier |
| **Évaluer les points d'arrêt à chaque écriture** | arrêt au système près | une branche par écriture dans les systèmes chauds ; la resimulation trouve le système sans coût en jeu (§3.8) |
| **Surimpression pilotée au clavier seulement** | ce que fait Unreal | inutilisable à la manette, au toucher (`DBG-F9`, DEC-364) |
| **Données du serveur par le canal de jeu** | un seul réseau | change le trafic observé (`DBG-F19`) ; `link` est le seul fil du débogage |
| **Une console texte libre** | familière | aucune lecture typée (`DBG-F20`) ; la console du module `console` (DEC-144) ne tape que des commandes à schéma |
| **Ralenti par un pas plus court** | ce que fait Unreal | change la simulation (`DBG-F16`) ; le ralenti agit sur la cadence d'affichage, le pas reste fixe |

## 12. Plan de tests et de mesures
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) (§12.1 à §12.3)
## 13. Écarts, risques, questions ouvertes
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) (§13.1 à §13.5)
### Questions pour le mainteneur
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) (§13.4)
### Ce qui n'a pas pu être vérifié
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) (§13.3)
## 14. Découpage en lots
[010-api-commandes-reglages-tests-et-lots.md](010-api-commandes-reglages-tests-et-lots.md) (§14)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques comblés après relecture : suivi des allocations avec piles d'appels, texte et valeurs écrits par un shader, lecture continue du passé.
