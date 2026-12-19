# Design — Niveaux de rendu : cinq niveaux communs, groupes, une seule table, départ par faits lus, enveloppe de mémoire, bascule sans saccade, adaptation par petits pas

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/001-etude-reference.md` (en entier, §11 à §16 compris) ; études `002-etudes-etude-niveaux-de-rendu.md` (2026-12-18) et `003-etude-recherche-niveaux-de-rendu-complements.md` (2026-12-19) ; brief `docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/001-chantier-renderer.md` |
| **Crates concernées** | `t3dd_render_levels` (existe, vide ; module `render_levels`, socle du rendu) ; lignes partagées listées au §14.3 de la partie 009 |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§3.3 à §3.7, §3.10) ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (faits `gpu.*`, comptes de mémoire, pression) ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (période, `present.cap_hz`) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (inventaire des variantes, §3.6) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` (§3.37 à §3.43) ; `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/` (budget unique, §3.26) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/006-sequenceur-et-film-sommaire-et-validation.md` (film au niveau sans plafond) |

Sources de ce design, lues le 2026-12-19 : la spec `001` et les études `002` et `003` en entier ; les
décisions DEC-105, DEC-141, DEC-142, DEC-146, DEC-148, DEC-155, DEC-264, DEC-313, DEC-323, DEC-332,
DEC-336, DEC-348, DEC-360, DEC-363 (texte complet de `docs/regles/14-decisions-texte-complet.md`) ; les
règles `02`, `03`, `07`, `09`, `10` ; les designs ci-dessus, aux sections citées ; les tables « valeur par
niveau » des specs `010`, `014`, `015`, `016`, `017`, `024`, `026`, `027`, `028`, `030`, `032`. Rien ne
vient du source de l'app de référence : ses constats sont ceux de la spec `001`. « Unreal » nomme l'app
de référence, le concurrent à battre, jamais un modèle (DEC-323).

## Parties du document

Le texte de ce design est rangé en parties. Cet index garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section déplacée, son
titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [005-exigences-reponses-et-existant.md](005-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-21, questions Q-1 à Q-13, décisions reprises, ce qui existe et que ce design réutilise, qui possède quoi, face à Unreal choix par choix, brevets, défauts locaux NDR-F1 à NDR-F15 |
| [006-architecture-niveaux-groupes-table-et-memoire.md](006-architecture-niveaux-groupes-table-et-memoire.md) | 3.1 à 3.8 : vue d'ensemble, module ou socle, les cinq niveaux, les quinze groupes, la seule table (déclaration à côté du réglage), le niveau sans plafond, l'enveloppe de mémoire, très petite et très grosse machine, table des chemins |
| [007-depart-bascule-adaptation-et-film.md](007-depart-bascule-adaptation-et-film.md) | 3.9 à 3.16 : départ par faits lus et table de politique, raisons, réévaluation, bascule sans saccade, adaptation par petits pas, couche d'énergie et de chaleur, proposition de niveau plus bas, film, aperçu d'une autre machine, export web |
| [008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) | 4. API publique et codes d'erreur ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande, événements, réglages, constantes |
| [009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes aux autres designs, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il donne au moteur **un seul bouton de qualité**, commun à tous les modules,
pour le joueur, pour l'auteur et pour l'agent. Il fixe :

1. **cinq niveaux** communs (DEC-348, DEC-363) : `minimal`, `bas`, `moyen`, `haut`, `sans plafond` ;
2. **quinze groupes** de réglages, un par fonction que le joueur comprend, chacun avec son goulot
   (processeur, carte, mémoire) et son rang d'impact visuel ;
3. **une seule table** des valeurs par niveau : chaque réglage porte ses cinq valeurs dans sa
   déclaration, à côté de son défaut ; les profils livrés se construisent de là ; un nom faux ne compile
   pas ;
4. le **niveau de départ** tiré des faits lus et d'une table de politique mesurée avant la livraison ;
   `moyen` sur une machine inconnue ; aucun banc chez le joueur (DEC-363) ;
5. la **raison** de chaque choix, groupe par groupe ;
6. une **enveloppe de mémoire** en fraction du budget lu de la carte, jamais des Mo fixes ;
7. une **bascule sans saccade** : un niveau s'écrit seulement quand toutes ses variantes de pipeline sont
   prêtes, et seuls les groupes qui changent se refont ;
8. une **adaptation par petits pas** dans la bande entre le niveau choisi et celui d'en dessous, après la
   résolution dynamique de `032`, sans jamais changer le niveau en pleine partie ;
9. une **couche d'énergie et de chaleur** qui abaisse les bornes de l'adaptation et se retire exactement ;
10. la **proposition** d'un niveau plus bas quand le niveau tient mal, jamais appliquée seule ;
11. le **niveau sans plafond** pour le film et pour la machine qui le porte, sans artifice d'échelle.

**Ce qu'il ne fait pas.**

| Sujet | Où |
|---|---|
| Le mécanisme des réglages : sources, sélecteurs, profils, faits, limites, provenance | `163` (validé) ; ce design en est le premier grand utilisateur |
| La boucle de résolution dynamique, image par image | `032` §3.38 (DEC-363, Q-9) ; ses valeurs par niveau sont dans la table de `032`, seule propriétaire |
| Les valeurs de chaque réglage d'un module | la spec du module ; ce design arrête la forme de la table, les groupes et la règle de mémoire |
| La préparation des pipelines | `013` ; ce design lui donne les valeurs atteintes |
| La cadence visée, le rythme | `011` ; la cadence n'est pas une valeur de niveau (Q-8) |
| Le nombre d'échantillons d'un film | `367` |
| Le budget unique de la mémoire diffusée | `017` §3.26 |

**En quoi ce système fait mieux que l'app de référence.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une machine modeste démarre à un niveau qui tient son budget, sans geste du joueur ; Unreal démarre à Epic partout | `NDR-F1`, `NDR-F2`, CL-1 | `bench/niveaux-depart` : part des images hors budget pendant les deux premières minutes, par classe de machine ; cible au plus 1 %, contre le départ à « haut » |
| Un changement de niveau ne perd aucune image et ne compile rien ; Unreal recrée l'état de tous les composants | `NDR-F10` | `bench/niveaux-bascule` : images perdues = 0, pipelines compilés = 0 ; C-10 tenu pendant la bascule |
| Aucun dépassement de la mémoire de la carte, quel que soit le niveau ; Unreal fixe des Mo par palier | `NDR-F7` | `bench/niveaux-memoire` : allocations refusées par le pilote = 0 avec un budget abaissé à la moitié ; C-10 : temps d'image sans falaise |
| Sous une charge qui monte, moins d'images hors budget qu'avec la seule résolution dynamique ; Unreal n'adapte que la résolution, éteinte par défaut | `NDR-F3` | `bench/niveaux-adaptation` (avec B11 de `032`) : images hors budget et changements par seconde |
| Le joueur et l'agent lisent pourquoi chaque groupe est à son niveau, et ce qui masque une valeur ; Unreal ne le dit pas | `NDR-F5`, `NDR-F15` | essais `why_names_the_deciding_fact_per_group`, `masked_value_names_its_source` |

C-11 (une image plus belle) : au même temps d'image, le départ juste et l'adaptation par petits pas
gardent les groupes les plus visibles plus haut qu'une baisse globale de palier. Le banc
`bench/niveaux-adaptation` publie la qualité perçue (FLIP contre la vérité du niveau choisi) à côté du
temps.

## 2. Exigences reprises des specs

[005-exigences-reponses-et-existant.md](005-exigences-reponses-et-existant.md) : EX-1 à EX-21, Q-1 à Q-13,
décisions, existant réutilisé, propriété, face à Unreal, brevets, NDR-F1 à NDR-F15.

### 2.6 Ce qui existe déjà et que ce design réutilise

[005-exigences-reponses-et-existant.md](005-exigences-reponses-et-existant.md) (§2.6)

### 2.7 Qui possède quoi

[005-exigences-reponses-et-existant.md](005-exigences-reponses-et-existant.md) (§2.7)

## 3. Architecture

### 3.1 à 3.8 Niveaux, groupes, table, sans plafond, mémoire, machines, chemins

[006-architecture-niveaux-groupes-table-et-memoire.md](006-architecture-niveaux-groupes-table-et-memoire.md)

### 3.9 à 3.16 Départ, raisons, bascule, adaptation, énergie, proposition, film, aperçu, web

[007-depart-bascule-adaptation-et-film.md](007-depart-bascule-adaptation-et-film.md)

## 4. API publique

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§4, §4.1)

## 5. Modèle d'exécution

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§5)

## 6. Mémoire

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§6)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | L'état des niveaux est une ressource du monde (`RenderLevels`) faite de petits tableaux ; aucun objet à rappels ; aucun `Rc` ni `Arc` ; les abonnés lisent des événements | revue ; `levels_state_is_plain_data` |
| D2 | oui | Aucun travail des niveaux sur le chemin de l'image : la règle de départ et le plan de mémoire sont des fonctions pures, évaluées par le registre en tâche de service ; le régulateur d'adaptation tourne en tâche de service, une fois par période | revue ; `governor_never_runs_in_a_frame_node` |
| D3 | oui | Une bascule s'écrit à la frontière d'image par le registre (`163` §3.10) ; la simulation N+1, la préparation N et la carte N−1 ne se bloquent jamais pour elle | `level_switch_does_not_stall_the_pipeline` |
| D4 | oui | État du régulateur en tableaux fixes, taille connue au gel (nombre de groupes et de réglages adaptables) ; plan de mémoire dans un tampon réservé au gel ; aucune allocation par période | **C-2** : `governor_step_allocates_nothing`, `memory_plan_allocates_nothing` |
| D5 | oui | Les cinq valeurs se déclarent dans l'attribut du réglage (`levels(...)`), lu par la dérivation `Settings` de `163` ; aucun texte de configuration analysé pour trouver un nom | `unknown_setting_in_a_level_does_not_compile` |
| D6 | oui | Toutes les valeurs que les niveaux atteignent entrent dans l'inventaire de `013` ; une bascule attend « prêt » ; aucune compilation dans une image | **C-3** : `level_switch_compiles_nothing` ; `bench/niveaux-bascule` |
| D7 | sans objet | ce design choisit des valeurs ; le dessin est celui de `014`, piloté par la carte | — |
| D8 | sans objet | aucune passe propre ; les étendues et budgets passent par le graphe de `012` | — |
| D9 | oui | Aucune logique scriptée : la règle de départ est du Rust pur, la table de politique est une donnée | revue |
| D10 | oui | Un profil du projet se recharge à chaud (`163` §3.11) ; une table de politique se recharge par commande ; aucune relance de l'éditeur | `policy_reload_keeps_the_player_choice` |
| D11 | oui | L'aperçu d'un autre niveau vit dans le monde du mode Play ou dans le processus du film ; un plantage n'emporte pas l'éditeur | revue ; essai de `367` |
| D12 | oui | Les réglages marqués `simulation` ne s'adaptent jamais en marche ; au rejeu, leur valeur vient du relevé (`163` §3.10) ; le monde client reçoit celle du monde qui fait foi | `simulation_settings_are_never_adapted` |
| D13 | oui | Aucune lecture de fichier dans une image ; la table de politique se lit au démarrage, en tâche de service | revue |
| D14 | oui | Une crate, aucune générique publique ; les groupes et niveaux sont des énumérations fermées | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Le départ juste et l'adaptation tiennent la cadence ; une bascule ne perd aucune image ; la cadence visée vient de l'écran (`011`), jamais d'un 33,3 ms fixe | `bench/niveaux-depart`, `bench/niveaux-adaptation` |
| D16 | oui | Rien ne change : aucun calcul ; le régulateur dort quand la vue est figée (`032` §3.19) ou quand aucune image ne dépasse ; une réévaluation n'a lieu qu'à un changement de fait ou de table | **C-5** : `idle_levels_cost_nothing`, `levels_off_costs_nothing` |

Défauts locaux relevés par la spec : `NDR-F1` à `NDR-F15`, chacun avec sa réponse et sa vérification, en
[005-exigences-reponses-et-existant.md](005-exigences-reponses-et-existant.md) (§2.10).

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.8, partie 006).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-REG-2` niveaux de rendu : jeux nommés de valeurs, choix selon l'appareil, adaptation en cours de jeu | MUST | oui | cinq niveaux, quinze groupes, une table (§3.3 à §3.5) ; départ par faits (§3.9) ; adaptation par petits pas (§3.12) | conçu sans être mesuré ; bancs `bench/niveaux-*` |
| `T-RND-40` niveaux de qualité d'ombre par palier de matériel lu au démarrage, 0 « mini » à 4 « sans plafond » | SHOULD | oui | les tables de `024` entrent telles quelles dans la seule table ; le palier se choisit par faits | conçu sans être mesuré |
| `T-RND-49` résolution dynamique sans réallouer | SHOULD | par `032` | ses valeurs par niveau restent dans la table de `032` ; ce design les range dans le groupe `resolution` et lit `fraction_pinned_low_ms` | voir `032` |
| `T-GPU-12` liste de pipelines choisis par la carte | SHOULD | par `013` | les valeurs atteintes par les niveaux entrent à l'inventaire | voir `013` |

### État de l'art

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Détection du matériel et réglages par défaut appliqués au premier lancement, bibliothèque de réglages par classe de matériel | Microsoft, GDK 2610, consoles portables (`003` R1) ; NVIDIA, profils par classe (`002` S18, S19) | C-10 dès la première image, sans banc chez le joueur | oui (§3.9) | `bench/niveaux-depart` |
| Budget de mémoire vidéo lu du système, réservation d'un plancher, événement au changement | Khronos `VK_EXT_memory_budget` ; Microsoft DXGI 1.4 ; Apple `recommendedMaxWorkingSetSize` (`002` S29, S33 à S37) | aucune falaise de temps quand la mémoire manque | oui (§3.7) | `bench/niveaux-memoire` |
| Adaptation par petits pas, un réglage à la fois, par goulot et impact visuel, avec option pour la couper | Android ADPF, bonnes pratiques (`003` R4) ; Unity « Adaptive Performance » 7000.0 (`002` S51) | moins d'images hors budget qu'une seule boucle de résolution ; groupes visibles gardés hauts (C-11) | oui (§3.12) | `bench/niveaux-adaptation` |
| Signaux de chaleur et d'énergie de chaque plateforme | Android `getThermalHeadroom` ; Apple état thermique et mode économie ; Windows mode d'énergie effectif (`002` S44 à S50) | cadence tenue après 15 minutes de charge | oui (§3.13) | `bench/niveaux-chaleur` (15 minutes au moins, `003` R4) |
| Préparation de toutes les variantes atteignables avant une bascule | Epic, préparation des pipelines : filtre sur les valeurs **courantes**, saccade si le pipeline manque (`003` R2, R3) | bascule sans saccade (D6) | oui, par `013` (§3.11) | `bench/niveaux-bascule` |
| Accumulation et définition interne au-delà de la sortie pour la qualité de film | Epic, qualité du rendu de film (`003` R5) ; Blender, échantillons de vue et de rendu séparés (`003` R6) | C-11 au niveau sans plafond, sans variable changée à la main | oui (§3.6, §3.14) | banc de film de `367` |
| Mesure de la différence visible dans le temps (vision spatio-temporelle et couleur), en unités de différence juste gênante | Mantiuk et coll., ColorVideoVDP, SIGGRAPH 2024, DOI 10.1145/3658144 (`003` R10) | C-11 : un pas d'adaptation qui ne scintille pas | oui, comme outil externe du banc, jamais lié au moteur | `bench/niveaux-adaptation` |
| Contenu présent et branches de matière selon le niveau | Unreal : mode de détail par objet, choix de qualité de matière (`001` §13) | C-10 sur petite machine sans retirer le contenu des autres | oui (§3.5.1, §3.5.2), par `014`, `015`, `018`, `013` | `bench/niveaux-cout`, `bench/niveaux-bascule` |
| Prédiction de la cadence par apprentissage sur des mesures d'utilisateurs | Peeters et coll. 2021 ; télémétrie fédérée, arXiv 2412.08950 (`002` S65, S66) | table plus fine | non : erreur médiane de 10 à 19 %, au-dessus du bruit de mesure ; demande une télémétrie que DEC-363 n'a pas ouverte | — |
| Banc court chez le joueur | Unreal (`001` §4.2) ; jeux qui « essaient » des réglages | — | non : DEC-363 ; brevet US 11,413,542 (`002` §3.8) | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Trillion3D mesure vite le processeur et la carte au premier lancement et garde le résultat par appareil (brief de P3) | **dépassé** : aucun banc chez le joueur (DEC-363) ; faits lus et table mesurée avant la livraison | `bench/niveaux-inconnus` |
| Trillion3D garde le niveau fixe en pleine partie ; seules la résolution et la pression mémoire s'adaptent (brief de P3) | **retenu pour le niveau** : le sélecteur ne change jamais seul en pleine partie ; **dépassé** : des réglages continus glissent par petits pas dans la bande sous le niveau (§3.12, question A au §13.6) | `level_selector_never_changes_during_play` |
| Les noms de niveaux de Trillion3D vus aux tables de preuve (classe 2 selon son étude) | **sans objet** : nos noms viennent de `024`, `030` et DEC-363 ; aucun nom repris | revue |
| Résolution par seizièmes, remontée lente | **déjà dépassé** par `032` (§3.37, §3.38) | B11 |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| cinq niveaux, quinze groupes, table | gardée | les mêmes profils ; une valeur que le web ne porte pas prend le chemin bloqué de son module, dit |
| départ par faits | réduite | le navigateur cache ou regroupe des faits (`002` S40, S41) : le départ ne dépasse jamais `render.levels.web_start_max` (défaut `moyen`) |
| enveloppe de mémoire | réduite | budget lu des limites de WebGPU et de `device.class = browser` ; aucune réservation au système |
| adaptation par petits pas | gardée | même régulateur ; mesures de temps de la carte selon la précision que le navigateur donne ; sinon bloquée et dite |
| couche d'énergie et de chaleur | perdue | aucun signal dans le navigateur ; la couche est inactive, et `render.level.status` le dit |
| niveau sans plafond | gardée | permis par choix explicite, avec le coût affiché ; jamais au départ |

## 9. Surface de commande

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) :
lectures (§9.1), essais à blanc et politique (§9.2), propositions (§9.3), outil de mesure de la politique
(§9.4), événements (§9.5), exemples d'appels (§9.6). Choisir un niveau **est** écrire un réglage
(`setting.set {name: "render.level", value: "medium"}`, `163` §3.5) : aucune commande à part.

### Réglages

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) :
table complète (`render.level`, `render.level.<groupe>`, `render.levels.*`), défauts et origines,
constantes gardées en dur et leur raison.

### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9. La page « Niveaux » des réglages (`009-editeur`, lot L8) est la
porte d'entrée ; ce design y ajoute les lignes ci-dessous.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| niveau global, niveau de chaque groupe, source de chaque choix, raison du départ, état « en attente » d'une bascule | panneau (page « Niveaux ») | `t3dd_editor` | `niveaux-de-rendu-editeur` | `render.level.status`, `render.level.why`, `setting.set` |
| table complète : réglage, groupe, cinq valeurs, valeur effective et sa source, écart au niveau | panneau | `t3dd_editor` | `niveaux-de-rendu-editeur` | `render.level.table`, `setting.profile.diff` |
| coût publié par niveau et par classe de machine, « non mesuré » dit | lignes d'inspecteur | `t3dd_editor` | `niveaux-de-rendu-editeur` | `render.level.cost` |
| enveloppe de mémoire : demandé, plafonné, plancher, budget lu | vue de diagnostic | `t3dd_editor` | `niveaux-de-rendu-editeur` | `render.level.memory` |
| adaptation : position de chaque groupe dans sa bande, dernière action et sa raison, couche d'énergie | vue de diagnostic | `t3dd_editor` | `niveaux-de-rendu-editeur` | `render.level.status`, `render.level.adapt.history` |
| « Voir sur une autre machine » : choix de départ et raisons pour un fichier de faits | panneau | `t3dd_editor` | `niveaux-de-rendu-editeur` | `render.level.explain` |
| propositions d'un niveau plus bas, avec accepter ou écarter | bandeau de la vue 3D | `t3dd_editor` | `niveaux-de-rendu-editeur` | `render.level.proposal.list`, `setting.set`, `render.level.proposal.dismiss` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§10) :
aucune dépendance tierce nouvelle ; aucune crate-frontière.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Sections de paliers en texte, une variable par ligne**, comme Unreal | lisible, éditable sans compiler | un nom faux devient un fantôme (`NDR-F11`, CL-14) ; deux définitions à tenir ; la déclaration à côté du réglage donne la même lecture par `render.level.table` |
| **Un fichier de table unique livré, à côté du code** | une seule vue d'ensemble | une seconde source des valeurs ; un module ajouté oublie sa ligne ; la vue d'ensemble se génère des déclarations |
| **Banc court chez le joueur au premier lancement** (Unreal, Trillion3D) | mesure la vraie machine | DEC-363 ; un banc chaud ou froid trompe (`002` S73) ; brevet US 11,413,542 ; délai au premier lancement |
| **Un seul score par machine** | simple | ignore cœurs, mémoire, écran (`NDR-F2`, CL-3) ; un fait par goulot est plus juste |
| **Tables par nom d'appareil** | exactes pour les appareils connus | un appareil neuf n'y est pas (`NDR-F14`) ; nous rangeons par classe de faits |
| **Changer le niveau entier en pleine partie selon la cadence** | une seule action | recrée des états, change l'image d'un coup ; brief de P3 ; brevet US 9,811,874 sur la cadence moyenne |
| **Budget d'image global en ms réparti entre modules** | contrat clair par module | aucun modèle de coût par passe n'est prouvé (`002` Q-7) ; chaque module tient son budget de niveau, l'arbitre choisit seulement l'ordre |
| **Réserves de mémoire en Mo fixes par niveau** | simple, prévisible | dépasse sur petite carte, gaspille sur grosse (`NDR-F7`) |
| **Sauvegarder les paliers puis les restaurer pour un film** (Unreal) | le film voit le palier le plus haut | état global touché ; deux films en même temps impossibles ; le film rend son monde isolé avec ses valeurs (`367`) |
| **Un sixième niveau « film » au-dessus du cinquième** | sépare film et temps réel | DEC-363 Q-1 : cinq niveaux, le cinquième est le sans plafond |
| **Défaut `haut` sur une machine inconnue** | belle première image | DEC-363 Q-2 : `moyen` |
| **Régulation par la cadence moyenne en images par seconde** | courante | brevet US 9,811,874 ; une moyenne cache les pointes ; nous lisons le temps de la carte et le temps du processeur par image |
| **Adapter les réglages qui changent la simulation** | plus de latitude | casse le rejeu et le réseau (D12) |

## 12. Plan de tests et de mesures

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§12.1 à §12.4)

## 13. Écarts, risques, questions ouvertes

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.1 à §13.5)

### Questions pour le mainteneur

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.6)

### Ce qui n'a pas pu être vérifié

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.5)

## 14. Découpage en lots

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§14 à §14.3)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques comblés après relecture : contenu présent selon le niveau, branches de matière par niveau, valeurs de résolution laissées à 032, choix refait au branchement d'un portable.
