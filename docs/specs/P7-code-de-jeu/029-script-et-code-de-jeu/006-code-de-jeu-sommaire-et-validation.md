# Design — Le code de jeu : systèmes en Rust, temps de jeu, rechargement, mods WebAssembly, sentinelle, mécaniques prêtes

| | |
|---|---|
| **Chantier** | P7 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (réponses du mainteneur DEC-203 à DEC-206, DEC-300, DEC-343, DEC-350, DEC-352, DEC-353, DEC-359, DEC-360 et DEC-361 appliquées à la lettre) |
| **Specs d'entrée** | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/001-etude-reference.md` (en entier, §14 à §18 compris) ; études du même dossier : `002-…` à `004-…` (2026-11-18) et `005-…` (mise à jour du 2026-12-18) ; brief `docs/specs/P7-code-de-jeu/000-presentation-du-chantier/001-chantier-code-de-jeu.md`. Ce design est à la fois le `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` et le `mecaniques-de-jeu.md` que le brief attend (DEC-205) ; `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` est le design voisin `023-jeu-livre-au-joueur/025-…` |
| **Crates concernées** | existantes et vides : `t3dd_game` (module `game`), `t3dd_hot_reload` (module `code_reload`), `t3dd_wasm_host` (module `mods`) ; neuves, aux noms imposés par `MECHANIC_CRATES` : `t3dd_camera`, `t3dd_save`, `t3dd_inventory`, `t3dd_ability`, `t3dd_dialogue`, `t3dd_quest` ; neuves : `t3dd_mod_guest` (bibliothèque de l'auteur de mod), `t3dd_code_patch_bridge` (crate-frontière minimale, accordée par DEC-359) ; lignes de couture dans `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_tasks`, `t3dd_input`, `t3dd_project`, `t3dd_editor` (partie 014, §14) |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§3.2, §3.16 points 5 à 7) et `…/163-reglages-sommaire-et-validation.md` ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.12, §3.17 points 5 et 6) ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§3.6, §3.9, §3.10, §3.17, §3.18, §3.22.6) ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (§3.24) ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.5, §3.9, §3.13, §3.22) ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§3.4.1 `persist`, §3.16, §3.18) ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (§3.10, §3.11). Brouillons ou relus voisins : `023-jeu-livre-au-joueur/025-…` (jeu livré, dossier des mods, veilleur de plantage) ; `docs/specs/P5-physique/027-physique/009-…` (personnages, requêtes, événements, rejeu) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-…` ; `…/016-interface-en-jeu/039-…` ; `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/` (demande D-8) |

Sources de ce design, lues le 2026-12-18 : la spec et les quatre études du dossier, en entier ; le brief
de P7 ; les décisions DEC-010, DEC-016, DEC-101, DEC-132, DEC-136, DEC-137, DEC-148, DEC-172, DEC-190,
DEC-203 à DEC-206, DEC-209, DEC-300, DEC-313, DEC-322 à DEC-353 (« Choix du mainteneur » des specs ; texte
complet de DEC-323 et suivantes à la fin de les specs) ; les règles
`docs/regles/02` à `05` et `07` à `11` ; les designs listés ci-dessus aux sections citées ; dans
`crates/` : `t3dd_ecs/src/stage/need.rs` (`WakeAt`), `t3dd_ecs/src/event/`, `t3dd_ecs/src/rollback/`,
`t3dd_frame/src/service/swap.rs` (`CodeSwap`), `t3dd_tasks/src/timer.rs`, `t3dd_module/src/contract.rs`,
`t3dd_input/src/lib.rs`, les trois crates vides de P7, `tools/crates.tsv`, `Cargo.toml` (`wasmtime = "50"`),
`deny.toml`, `rust-toolchain.toml` (1.100.0), `tools/conformity/src/maintainer_rules.rs`
(`MECHANIC_CRATES`). Vérifié sur internet le 2026-12-18 (DEC-313) : versions et licences par l'API de
crates.io (`wasmtime` 51.0.2, `subsecond` 0.7.10 et 0.8.0-alpha.4, `wasmi` 2.0.6, `wit-bindgen` 0.64.1,
`wasmparser` 0.264.0, `dioxus-devtools` 0.7.10 et ses dépendances, `dioxus-cli` 0.7.12) ; la doc de
`subsecond` 0.7.10 (docs.rs) ; la doc de `dioxus-devtools` ; la page « Deterministic Execution » de
Wasmtime ; la page de Holden sur les ressorts ; l'article de Varghese et Lauck. **Rien ici ne vient du
source de l'app de référence** : les constats sur elle sont ceux de la spec (`SCR-F#`, `CL-#`, §4 à §18
de `001-…`).

**Unreal est le concurrent à battre, jamais un modèle** (DEC-069, DEC-323). Chaque choix porte, dans sa
partie, une table « Unreal fait ; nous faisons ; gain attendu ; banc ». Trois buts dominent :
**itération plus rapide**, **mods sûrs et rejouables**, **moins de code à écrire** ; toutes les
plateformes à égalité (DEC-148).

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [007-exigences-reponses-existant-et-brevets.md](007-exigences-reponses-existant-et-brevets.md) | 2. Exigences reprises (EX-1 à EX-33), réponses aux questions (Q-1 à Q-15), décisions appliquées, attendus des autres designs, recommandations des études, synthèse contre Unreal ; ce qui existe déjà et que ce design réutilise ; recherche des doublons ; qui possède quoi ; demandes aux autres designs (D-1 à D-9) ; brevets |
| [008-architecture-crates-frontiere-et-temps-de-jeu.md](008-architecture-crates-frontiere-et-temps-de-jeu.md) | 3.1 à 3.13 : vue d'ensemble, crates et modules, un système du jeu, frontière moteur et jeu, minuteries de pas, reprises, modèles d'objets, passe de construction, contrats, travaux longs, services à portée, responsabilités, conditions de jeu, mémoire d'intention |
| [009-rechargement-du-code-pannes-et-sentinelle.md](009-rechargement-du-code-pannes-et-sentinelle.md) | 3.14 à 3.27 : trois couches d'itération, correctif binaire entre deux pas, hôte de développement monolithique, relance avec état gardé, iPhone en développement, données, panique, sentinelle, erreurs, débogage, table des chemins, petite et grosse machine |
| [010-mods-webassembly.md](010-mods-webassembly.md) | 3.28 à 3.38 : le fichier d'un mod, son manifeste, l'interface WIT, l'encodage, un appel par pas, carburant et trois plafonds, arrêt du mod seul, parallélisme, moteurs d'exécution, mémoire, vie d'un mod, chargement, droits, sécurité |
| [011-entrees-camera-et-sauvegarde.md](011-entrees-camera-et-sauvegarde.md) | 3.39 à 3.53 : entrées (ce qui existe, ajouts, remappage durable, plancher XAG 107) ; caméra (ressort sans zone, couches, collision, une image, visée datée) ; sauvegarde (emplacements, version et migration, squelette généré, mondes ouverts, vignette, stockages) |
| [012-inventaire-capacites-dialogues-et-quetes.md](012-inventaire-capacites-dialogues-et-quetes.md) | 3.54 à 3.67 : inventaire, capacités et effets, étiquettes, dialogues, quêtes, contrôleur de jeu, trois sortes d'événements |
| [013-api-publique-commandes-et-reglages.md](013-api-publique-commandes-et-reglages.md) | 4. API publique ; 9. Surface de commande ; Réglages ; constantes ; Dans l'éditeur |
| [014-dependances-tests-ecarts-et-lots.md](014-dependances-tests-ecarts-et-lots.md) | 10. Stack et dépendances ; Frontières non Rust ; 12. Plan de tests et de mesures ; 13. Écarts, risques, questions, ce qui n'a pas pu être vérifié ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design dit comment un jeu s'écrit **en Rust seulement** (DEC-010), s'itère, s'isole et s'appuie sur des
mécaniques prêtes, pour toutes les plateformes à égalité. Il établit :

- **le code de jeu** : des systèmes de l'ECS, parallèles, aux accès déclarés ; un temps de jeu compté en
  pas (minuteries, reprises par poignées typées) ; des modèles d'objets en données, créés en jeu ; une
  passe de construction ; des services à portée ; des conditions en données typées ; une frontière
  explicite entre le moteur et le jeu (partie 008) ;
- **l'itération** en trois couches (DEC-203) : données partout ; code Rust sur le poste par correctif
  binaire, entre deux pas ; relance avec l'état gardé quand une disposition change ; essai sur iPhone en
  développement (partie 009) ;
- **les pannes** : panique attrapée par système (existant, DEC-204) et **sentinelle** par système
  (DEC-352) (partie 009) ;
- **les mods** en WebAssembly : sans état, un appel par pas, carburant déterministe, trois plafonds, arrêt
  du mod seul, droits par commande (partie 010) ;
- **les mécaniques** (DEC-205) : entrées (le module de P2, complété), caméra, sauvegarde, prises par
  défaut ; inventaire, capacités, dialogues, quêtes, éteints (parties 011 et 012) ;
- **les commandes, les événements et les réglages** de tout ce qui précède (règles n°3 et n°4).

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|---|---|
| jeu livré : commande de production, profils, dossier des mods, droit d'Apple, plantages | `023-jeu-livre-au-joueur/025-…` |
| mouvement du personnage, poupées, requêtes, événements de contact | 027 (§3.8, §3.9, §3.13) |
| interface en jeu, liaisons typées (EX-8) | `016-interface-en-jeu` |
| carte d'entrées, gestes, profils de source | `presentation.md` §3.10 (validé) |
| éditeurs de graphes de dialogue et de quête, éditeur de cartes d'entrées | P8 (`t3dd_editor_tools`, T-JEU-27) |
| IA des PNJ, navigation, dialogue à modèle de langage | P6 (DEC-170 à DEC-172, DEC-190) |
| réseau, réplication, serveurs | P9 (DEC-136, DEC-137) ; ce design ne pose que des états `predicted` |
| export web | P8 ; ce design dit ce qui en est gardé (§8, « Export web ») |
| module `ar` (T-XR-8) | design des usages hors jeu (partie 014, §13.1) |

**En quoi ce système fait mieux que l'app de référence.** Ce chantier ne change pas l'image (DEC-074) :
C-10 et C-11 se lisent aux chantiers du rendu. Il apporte à C-10 une logique de jeu parallèle, compilée et
sans coût au repos ; il n'enlève rien à C-11. La caméra relue au dernier instant et sans saccade de seuil
sert la régularité perçue (C-6, C-7).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Code de jeu rechargé sur Windows, Linux **et** macOS, x86-64 et ARM64, par un outil libre ; médiane ≤ 2 s pour un corps de fonction, état gardé à 100 % quand une disposition change | `SCR-F9` ; §18.2 (correctif réservé à Windows x86-64, produit fermé) | `bench/iteration-code-de-jeu` ; `prep-recharge-code` |
| Un système qui ne rend plus la main est **nommé**, suspendu, puis le jeu s'arrête avec un rapport, **en jeu livré** ; coût ≤ 0,5 % d'un pas | `SCR-F2`, `CL-1` ; détecteur éteint par défaut | `prep-sentinelle` ; `watch_names_the_looping_system` |
| Mods rejouables et rembobinables : arrêt au même pas sur le serveur et le client, aucun gel d'image, aucun droit de fichier ni de réseau | `SCR-F3`, `CL-17` (9 s en temps réel, contenu tiers seul isolé) | `prep-mods-*` ; `mod_stop_is_the_same_step_on_server_and_client` |
| Temps de jeu sans coût au repos : 10⁵ minuteries armées, zéro travail sans échéance ; reprises sans allocation ni recherche par nom | `SCR-F6`, `SCR-F7`, `CL-9` | `bench/code-de-jeu-minuteries` ; `idle_timers_plan_nothing` (C-5) |
| Sauvegarde jamais détruite, en fond, version du jeu dans le fichier, squelette de migration généré : moins de code de migration | `SCR-F15`, `SCR-F16` | `prep-sauvegarde-fond` ; `generated_skeleton_copies_unchanged_fields` |

## 2. Exigences reprises des specs
[007-exigences-reponses-existant-et-brevets.md](007-exigences-reponses-existant-et-brevets.md)
### Ce qui existe déjà et que ce design réutilise
[007-exigences-reponses-existant-et-brevets.md](007-exigences-reponses-existant-et-brevets.md)
### Qui possède quoi
[007-exigences-reponses-existant-et-brevets.md](007-exigences-reponses-existant-et-brevets.md)
### Demandes aux autres designs
[007-exigences-reponses-existant-et-brevets.md](007-exigences-reponses-existant-et-brevets.md)
## 3. Architecture
[008-architecture-crates-frontiere-et-temps-de-jeu.md](008-architecture-crates-frontiere-et-temps-de-jeu.md)
### 3.1 à 3.13 Crates, systèmes du jeu, frontière, temps de jeu, modèles, services, conditions
[008-architecture-crates-frontiere-et-temps-de-jeu.md](008-architecture-crates-frontiere-et-temps-de-jeu.md)
### 3.14 à 3.27 Rechargement, pannes, sentinelle, débogage, table des chemins
[009-rechargement-du-code-pannes-et-sentinelle.md](009-rechargement-du-code-pannes-et-sentinelle.md)
### 3.28 à 3.38 Mods WebAssembly
[010-mods-webassembly.md](010-mods-webassembly.md)
### 3.39 à 3.53 Entrées, caméra, sauvegarde
[011-entrees-camera-et-sauvegarde.md](011-entrees-camera-et-sauvegarde.md)
### 3.54 à 3.67 Inventaire, capacités, dialogues, quêtes, contrôleur, événements
[012-inventaire-capacites-dialogues-et-quetes.md](012-inventaire-capacites-dialogues-et-quetes.md)
## 4. API publique
[013-api-publique-commandes-et-reglages.md](013-api-publique-commandes-et-reglages.md)

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| systèmes du jeu et des mécaniques | nœuds du graphe du pas, workers de frame (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | à chaque pas, ou au pas demandé par `WakeAt` | accès déclarés ; ordre des écritures par la clé des changements différés (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) |
| minuteries de pas | un nœud `game.timers` | seulement au pas d'une échéance ou après un armement | ressource `predicted`, événements `ResumeFired` |
| systèmes des mods | un nœud par système de mod, `Store` neuf par appel sur le worker | à chaque pas, s'il est `Running` | accès de son manifeste ; sorties posées au point d'application, tout ou rien |
| caméra | présentation tardive (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12) au début de l'image, relue avant la soumission (P2 §3.11) | à chaque image | état publié du pas ; aucune écriture dans l'autorité, sauf la visée datée |
| sonde de la caméra | système non prédit, requêtes en lots de 027 | à chaque pas | instantané publié du pas précédent |
| travaux longs du jeu | bande de fond de l'ordonnanceur | à la demande | résultat en commande datée |
| écriture d'une sauvegarde | tâche bloquante de la famille de service (`ordonnanceur.md` §3.24 point 3) | à la demande | photo à la frontière, bornée ; file par emplacement |
| sentinelle | rappel d'un minuteur de l'hôte (`t3dd_tasks`), armé seulement pendant les pas | toutes les `game.watch.period_ms` | lecture atomique des cases de veille, sans verrou |
| échange du code | crochet `ServiceHook::CodeSwap` du lot de service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | entre deux pas, quand une table attend | aucun système ne tourne |
| réception d'une table de correctif | fil de service (`spawn_dedicated`, classe `Economy` de `DedicatedClass`) | à l'arrivée | un atomique `pending` ; rien n'est appliqué hors du lot de service |
| préparation d'un mod | tâche de fond (validation, compilation ou interpréteur, cache) | au chargement | entrée au point de service suivant |

**Place dans l'enchaînement simulation, rendu, carte (D3).** Le code de jeu est dans la simulation du pas
N + 1 pendant que l'image N se prépare : rien de ce design ne lie les deux, sauf la caméra, lue sur l'état
publié et relue au dernier instant.

## 6. Mémoire

- **Minuteries** : une table de `game.timer.capacity` entrées de 48 octets, réservée à l'installation ;
  dans la photo (`predicted`) ; aucune allocation pour armer, annuler, échoir (C-2).
- **Reprises** : aucune mémoire propre ; une charge de 16 octets dans l'entrée de minuterie.
- **Mods** : tampons de colonnes gardés par worker, agrandis au premier pas d'une taille neuve ; mémoire
  linéaire bornée **par appel** (`caps.memory_bytes`), rendue à la fin de l'appel ; réserve d'instances
  si l'espace d'adresses le permet (partie 010, §3.35) ; compte `mods`.
- **Mécaniques** : composants de taille fixe (`IntentMemory`, `GameAttributes`, `ModifierStack`,
  `ActiveEffects`, `DialogueRun`, `QuestProgress`), plafonds en réglages ; définitions en assets ; aucune
  allocation par opération en régime.
- **Sentinelle** : une case de 16 octets par worker de frame (dans l'ordonnanceur) ; l'étage atteint par
  case dans sa mémoire à elle.
- **Rechargement** (développement seulement) : la photo complète (`full-photo`) et la table d'avant.
- **Comptes** : `game`, `mods`, `save` (`MemoryAccount`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), lus par `memory.status`.
- **Rien ne change** : aucune minuterie ne tombe, aucun événement, aucune entrée : aucun nœud de ce design
  n'est planifié, et la sentinelle ne se réveille pas (C-5, D16).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun objet de jeu à pointeurs : entités, composants, liens ECS ; poignées à génération pour les minuteries, les travaux, les mods ; aucun `Rc` ni `Arc` dans les données de jeu ; les mods n'ont aucun état propre | revue ; `dev.crate_graph.check` ; essai `mod_has_no_state_between_calls` |
| D2 | oui | Systèmes du jeu, des mécaniques et des mods parallèles par défaut, accès déclarés ; aucune logique sur un fil unique | `bench/code-de-jeu-appels` (série sur 1 à N workers, C-4) |
| D3 | oui | Le code de jeu tourne dans la simulation du pas ; la caméra lit l'état publié ; aucune attente entre simulation et rendu | revue ; repris de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| D4 | oui | Aucune allocation dans les systèmes chauds : minuteries, reprises, conditions, caméra, attributs, inventaire, quêtes, appel d'un mod en régime | essais d'allocation par module (C-2) : `waiting_allocates_nothing`, `condition_eval_allocates_nothing`, `stable_attribute_costs_nothing` |
| D5 | oui | Réflexion à la compilation seulement ; le catalogue de l'API de jeu est une vue des registres ; aucune génération de code pour le natif ; la génération des vues des mods vit côté auteur de mod | revue ; `mods_interface_generate_is_stable` |
| D6 | non | Sans objet : ce design ne compile aucun pipeline ; la caméra n'en ajoute aucun | — |
| D7 | non | Sans objet : ce design ne dessine pas | — |
| D8 | non | Sans objet : aucune synchronisation de la carte | — |
| D9 | oui | La logique de jeu est du Rust compilé ; seuls les mods (WebAssembly, DEC-203) et les systèmes marqués sur iPhone en développement (DEC-353) sont interprétés, jamais la logique du jeu livré natif | revue ; `dev.shipped_build.check` |
| D10 | oui | Trois couches d'itération ; correctif binaire sur trois systèmes ; relance avec état gardé ; délai publié | `bench/iteration-code-de-jeu` |
| D11 | oui | « Jouer » en processus enfant (P8) ; une panique d'un système suspend ce système ; un mod fautif s'arrête seul ; une boucle sans fin est nommée et le processus du jeu s'arrête avec un rapport, sans toucher l'éditeur | `mod_out_of_fuel_stops_alone`, `watch_reports_then_stops` |
| D12 | oui | Tout l'état d'autorité des mécaniques est `predicted` et `saved` : aucun mécanisme réseau propre, aucune clé de prédiction ; le code de jeu ne teste jamais « en réseau ou non » | `solo_equals_two_linked_tracks_with_abilities_and_movement` ; `mod_stop_is_the_same_step_on_server_and_client` |
| D13 | oui | Mods, sauvegardes, modèles et graphes lus en tâche de fond ; un mod entre au point de service ; une sauvegarde se migre avant d'entrer dans le monde, par cellule pour un monde ouvert | `save_load_migrates_before_the_world` ; `prep-migration-sauvegarde` |
| D14 | oui | Une crate par mécanique, petites, sans générique entre crates sauf les paramètres de système à la forme d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; l'hôte monolithique ne recompile que le jeu | C-1 ; `prep-liaison-rechargement` |
| D15 | oui | Caméra lue au début de l'image et relue avant la soumission ; visée datée du pas montré ; sauvegarde hors du chemin de l'image (photo bornée) | `bench/latence` de P2 avec la caméra de jeu ; `prep-sauvegarde-fond` |
| D16 | oui | Minuteries qui dorment, quêtes et dialogues conduits par événements, attributs recalculés sur drapeau sale, sentinelle désarmée au repos, visée envoyée seulement si elle change | C-5 : `idle_timers_plan_nothing`, `quest_costs_nothing_without_event`, `watch_sleeps_with_the_loop` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `SCR-F1` interpréteur à code d'octets | Rust compilé ; appel d'une fonction du moteur = appel Rust | `bench/code-de-jeu-appels` |
| `SCR-F2` aucune protection en livraison ni en test | sentinelle active en jeu livré ; panique attrapée ; carburant des mods | `prep-sentinelle` ; essais de la sentinelle |
| `SCR-F3` aucune isolation | mods WebAssembly, droits par commande, jamais `persist`, `destroy`, `external` | `mod_never_gets_persist_destroy_external` |
| `SCR-F4` script lié au fil de jeu | systèmes parallèles, mods compris | `bench/code-de-jeu-appels` |
| `SCR-F5` cadre persistant par instance sur le tas | aucun cadre : état dans des composants, reprise de 16 octets | `waiting_allocates_nothing` |
| `SCR-F6` actions différées interrogées à chaque image | roue par pas, système qui dort | `idle_timers_plan_nothing` |
| `SCR-F7` liaisons par nom de chaîne | poignées typées, rangs au gel ; noms pour l'outillage seulement | `resume_kind_rename_breaks_build` |
| `SCR-F8` module natif dans le processus de l'éditeur | « Jouer » en processus enfant (P8, DEC-340) ; le rechargeur n'existe que dans le processus de jeu | revue ; P8 |
| `SCR-F9` itération lente, correctif limité à Windows x86-64 | trois couches, trois systèmes, deux architectures | `bench/iteration-code-de-jeu` |
| `SCR-F10` erreurs silencieuses, zéro et poursuite | `Option`, `Result`, fautes comptées et datées en livraison aussi | `a_missing_entity_is_an_error_not_a_zero` |
| `SCR-F11` nœuds purs recalculés par consommateur | conditions compilées en programme plat | `bench/code-de-jeu-conditions` |
| `SCR-F12` éditeur et build livré différents | mêmes messages, mêmes gardes partout ; aucune instruction de débogage propre à l'éditeur | revue ; essais joués dans les deux sorties |
| `SCR-F13` interface liée à des fonctions de script interrogées | renvoi : liaisons typées de `016-interface-en-jeu` | renvoi |
| `SCR-F14` cadre imposé par héritage, découverte par parcours | modules déclarés, liste générée, services par type | `service_list_matches_modules` |
| `SCR-F15` sauvegarde écrite sur place | écriture durable de `persist` (existant) | `save_written_atomically` (repris) |
| `SCR-F16` aucune migration du jeu | version du jeu dans `[save]`, migrations par type, squelette généré, fichiers d'or | `generated_skeleton_copies_unchanged_fields` |
| `SCR-F17` entrées à assembler à la main | la commande est l'action (P2) ; cartes d'exemple livrées | `xag107_every_input_command_remaps` |
| `SCR-F18` pilotage à distance ouvert par défaut | renvoi : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (prise locale, lecture seule par défaut, DEC-210, DEC-216) | renvoi |
| `SCR-F19` mécaniques en greffons éteints, chacune son modèle | modules d'une même forme, mêmes commandes, même retour en arrière, même sauvegarde | `<module>_off_costs_nothing` |
| `SCR-F20` effets périodiques et retraits non prédits | tout dans la photo, rejoué par le retour en arrière | `periodic_effect_replays_after_correction` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (partie 009, §3.26).
Identifiants de `docs/regles/03-techniques-de-pointe/00-sommaire.md`.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-JEU-1` trois couches, jeu livré statique | MUST | oui | partie 009, §3.14 ; `code_reload` de marque `development` | mesurable |
| `T-JEU-2` correctif binaire d'abord, dossier d'`unsafe` après le banc | MUST | oui, avec l'écart accordé par DEC-359 | `subsecond` ; crate-frontière `t3dd_code_patch_bridge` | mesuré par `prep-recharge-code` |
| `T-JEU-3` frontière par descripteurs, empreinte de chargement | MUST | oui | catalogue, `LoadFingerprint` (existant) | mesurable |
| `T-JEU-4` nom stable, jamais `TypeId` | MUST | oui (existant) | `World::rekey` | mesurable |
| `T-JEU-5` disposition changée : champs `saved`, migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | MUST | oui | relance avec état gardé | mesuré par `prep-etat-recharge` |
| `T-JEU-6` échange entre deux pas, plafonné, après photo | MUST | oui | `CodeSwap` (existant) ; table appliquée par la crate-frontière (DEC-359) | mesurable |
| `T-JEU-7` une réponse par plateforme | MUST | oui | table du §3.26 de la partie 009 | macOS mesuré ; le reste conçu |
| `T-JEU-8` panique attrapée par système | MUST | oui (existant) | `ordonnanceur.md` §3.24 | `prep-panne-systeme` |
| `T-JEU-9` boucle de compilation mesurée | SHOULD | oui | `prep-liaison-rechargement` | mesurable |
| `T-JEU-10` mods par WebAssembly, limites lisibles | MUST | oui | partie 010 | mesurable |
| `T-JEU-11` couche d'intentions | MUST | oui (P2, existant) | la commande d'entrée est l'action | mesuré par P2 (B10) |
| `T-JEU-12` remappage et XAG 107 | MUST | oui | P2 et partie 011, §3.42 | mesurable |
| `T-JEU-13` échantillon au dernier instant | SHOULD | oui (P2, existant) | caméra relue avant la soumission | mesuré par P2 |
| `T-JEU-14` caméra : couches, collision en lots, ressort | MUST | oui | partie 011, §3.44 à §3.46 | `prep-camera-collision` |
| `T-JEU-15` scénarios de caméra | SHOULD | oui | cinq scripts | mesurable |
| `T-JEU-16` contrôleur : état compact, transition pure, tampon, grâce | MUST | oui | `IntentMemory`, minuteries, exemple ; mouvement de 027 | mesurable |
| `T-JEU-17` sauvegarde : photo, écriture de fond | MUST | oui (existant + module) | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6, partie 011 | `prep-sauvegarde-fond` |
| `T-JEU-18` migrations déclarées, fichiers d'or, futur refusé | MUST | oui | squelette généré en plus | mesurable |
| `T-JEU-19` stockage par plateforme | SHOULD | oui (local) ; plus tard (iCloud, consoles) | `StorageBackend` | macOS mesuré |
| `T-JEU-20` inventaire | MUST | oui | partie 012, §3.54 à §3.56 | mesurable |
| `T-JEU-21` attributs, étages, drapeau sale, sans clés | MUST | oui | partie 012, §3.57 | `prep-effets-jeu` |
| `T-JEU-22` effets par échéancier, étiquettes internées | MUST | oui | minuteries de pas, `GameTag` | mesurable |
| `T-JEU-23` trois sortes d'événements | MUST | oui (existant) | partie 012, §3.67 | mesurable |
| `T-JEU-24` dialogues et quêtes en données, conditions typées | MUST | oui | parties 008 (§3.13) et 012 | mesurable |
| `T-JEU-25` un seul format de test | MUST | oui (existant) | `t3dd.script.v1` | `prep-rejeu-jeu` |
| `T-JEU-26` une crate par mécanique, défauts de DEC-205 | MUST | oui | partie 008, §3.2 | mesurable |
| `T-JEU-27` dans l'éditeur | SHOULD | oui (panneau) ; plus tard (graphes : P8) | partie 013, « Dans l'éditeur » | mesurable |
| `T-NON-42` rechargeur livré, code chargé sur iOS ou console livrés | — | tenu | marque `development` ; sur appareil, seulement en développement | `dev.shipped_build.check` |
| `T-NON-43` mods autrement qu'en WebAssembly | — | tenu | — | revue |
| `T-NON-44` `TypeId` à travers un rechargement ; second chemin de migration | — | tenu | — | `reload_same_layout_loses_no_entity` |
| `T-NON-45` zone double de caméra | — | tenu, élargi : **aucune** zone d'écran (DEC-353) | — | `camera_has_no_screen_zone` |
| `T-NON-46` IA d'intention des entrées | — | tenu | — | revue |
| `T-NON-47` découpage de la couche d'entrées étudiée | — | tenu (P2) | — | revue |
| `T-NON-48` langage embarqué ; dialogue génératif livré | — | tenu | — | revue |
| `T-NON-49` procédés brevetés du code de jeu | — | tenu | voies autres, par brevet (partie 007) | revue |
| `T-NON-50` clés de prédiction ; effet qui blesse dans un effet visuel | — | tenu | — | revue |
| `T-NON-51` licence non vérifiée | — | tenu | partie 014, §10 | `tools/check.sh deny` |
| `T-WEB-1` à `T-WEB-4`, `T-WEB-11`, `T-WEB-21` | MUST, SHOULD | oui (sa part) | gabarit sans fil, horloge ni fichier ; aucune reprise après panique requise ; catalogue pour Trillion3D | P8 |
| `T-IO-11` rechargement par poignées | SHOULD | oui (par P4) | données des mécaniques | P4 |
| `T-PHY-10` requêtes en lots | MUST | oui (par 027) | sonde de la caméra | 027 |
| `T-AUD-12` jouer par événement nommé | MUST | oui | voix des dialogues, sons des effets | P6 |
| `T-UI-1` liaisons typées | MUST | oui (par 016) | EX-8 | 016 |
| `T-EDI-18` extensions à deux étages, une interface | MUST | oui (sa part) | `IsolatedRuntime` partagé | P8 |
| `T-XR-8` module `ar` | SHOULD | plus tard (design des usages hors jeu) | — | — |
| `T-BUILD-1` `panic = "unwind"` pour le jeu livré | MUST | oui (par 023) | — | 023 |

### État de l'art

Règle : DEC-070, DEC-313. L'étude `005-…` a fait la recherche le 2026-12-18 ; ce design la reprend, la
recoupe et l'a complétée le même jour (points neufs marqués ★).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Correctif binaire par table de sauts, « ThinLink » | doc de `subsecond` 0.7.10 (docs.rs, lue le 2026-12-18) ★ ; `dx serve` corrige par défaut depuis 0.7.9 (étude `005-…` §2) | itération du code sans redémarrer ; aucun coût en livraison (actif seulement sous `debug_assertions`, même doc) | oui | `prep-recharge-code` |
| ★ Protocole de l'outil : `connect` et `connect_subsecond` de `dioxus-devtools` 0.7.10 | docs.rs, lue le 2026-12-18 | moins de code de protocole | oui, en développement seulement (DEC-359) | `prep-recharge-code` |
| Mode des espaces de travail de `subsecond` | 0.8.0-alpha.4 (crates.io, 2026-11-27) ; ticket 6099 (étude `005-…` §4.1) | un jeu en plusieurs crates corrigé | plus tard (après banc vert sur trois systèmes) | `prep-recharge-code` |
| Carburant à coût par opérateur ; facturation des copies en bloc | notes de version de Wasmtime 43, 46, 49 (étude `005-…` §5.1) | plafond de temps déterministe | oui | `prep-mods-moteurs` |
| ★ Exécution déterministe : carburant plutôt qu'époque, NaN canoniques, SIMD relâché déterministe, croissance bornée, copie à l'écriture éteinte | docs.wasmtime.dev, « Deterministic Execution », <https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html>, lue le 2026-12-18 | mods rejouables | oui | `prep-mods-determinisme` |
| Mods sans état, écritures appliquées après l'appel, tout ou rien | doc d'Oxeon (étude `005-…` §5.4) ; Factorio, « Data lifecycle » | retour en arrière sans photographier la mémoire du mod | oui | `mod_has_no_state_between_calls` |
| Facturation du travail de l'hôte en carburant | doc d'Oxeon (étude `005-…` §5.5) | plafond d'objets réel | oui | `prep-mods-appel` |
| Composants WebAssembly, WASI 0.3 ratifié | Bytecode Alliance (2026-06-11) ; `wit-bindgen` 0.64.1 (crates.io, 2026-12-11) | liaisons générées : moins de code | oui (WIT à nous, **sans** WASI) | `prep-mods-appel` |
| Wasmi 2 (carburant stable, appel reprenable) | notes de version (2026-12-11) ; CoreMark 2,4 fois Pulley (étude `005-…` §5.2) | mods plus rapides sous Apple, iOS et consoles ; démarrage 40 à 1 000 fois plus rapide que Pulley (blog Wasmi 2.0, 2026-09-01, DEC-361) | oui, sur les cibles sans compilation à la volée (DEC-361) ; Pulley en repli | `prep-mods-moteurs` |
| Sentinelle par battement, rapport hors processus | Sentry (2026-12-03), moteur « mowo » (2026-12-13), étude `005-…` §7.1 | un blocage nommé sans vidage | oui, par système et non par fil | `prep-sentinelle` |
| ★ Roue de temps hiérarchique | Varghese et Lauck, SOSP 1987 (lu le 2026-12-18) | minuteries en O(1) par armement, O(échéances) par pas | oui | `bench/code-de-jeu-minuteries` |
| ★ Ressort amorti critique en forme fermée | Holden, « Spring-It-On », 2021 (lu le 2026-12-18) ; Lowe, *Game Programming Gems 4*, 2004 | caméra stable pour tout pas d'image, sans dépassement | oui | `prep-camera-collision` |
| Migration à la lecture, paresseuse par morceau, schémas par version | DataFixerUpper (MIT) ; Factorio ; `upsave` 0.1.0 (2026-12-18) (étude `005-…` §8) | moins de code de migration ; aucune saccade d'ouverture | oui (squelette généré, D-7) | `prep-migration-sauvegarde` |
| Scènes comme correctifs, relations de première classe | Bevy 0.19, BSN (2026-06-19, étude `005-…` §9.5) | — | déjà couvert par les compositions de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, lues depuis un fichier | — |
| Paniques des systèmes en erreurs | Bevy 0.20 (2026-10-08, étude `005-…` §7.1) | — | déjà couvert (DEC-204, existant) | — |
| Interpréteur sur appareil, sous-ensemble du langage | Unity 6.7, MethodReload (2026-10-22, étude `005-…` §4.2) | itération sur appareil | dépassé : Rust complet borné par l'interface des mods (DEC-353) | `prep-recharge-appareil` |

### Notions tirées de Trillion3D

Le dossier de cette spec n'a aucune étude de Trillion3D. L'étude voisine
`023-jeu-livre-au-joueur/019-etudes-trillion3d-export-web-la-logique-de-jeu.md` décrit la logique de jeu
de Trillion3D (lue le 2026-12-18) ; ce design en tire quatre notions, sans plafond ni nom.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| un script n'importe qu'un seul module de jeu ; tout autre import est refusé à la compilation | retenu, dépassé : le gabarit refuse fils, horloge, fichiers et `unsafe` ; un mod ne voit que son monde WIT | `game_template_denies_threads_clock_and_files` ; `invalid_module_is_refused_before_load` |
| un script désarmé après trois échecs, le jeu continue | dépassé : un système natif est suspendu dès sa première panique, un mod dès sa première faute, avec la raison ; la relance est une commande | `mod_out_of_fuel_stops_alone` |
| une poignée d'acteur rend une cible détruite inerte | retenu : poignées à génération ; une minuterie meurt avec son entité | `timer_dies_with_its_entity` |
| les scripts tournent sur le fil de la page, sans bac à sable | dépassé en natif (systèmes parallèles, mods isolés) ; à l'export, l'isolation des mods est une décision de P8 | — |

### Export web

Le moteur natif n'est jamais bridé : c'est l'export qui réduit.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| systèmes du jeu | gardée | le jeu est compilé en WebAssembly (DEC-041) ; sans fil, le graphe tourne en tranches (T-WEB-3) |
| minuteries, reprises, conditions, services | gardée | aucune dépendance au fil ni à l'horloge du système |
| rechargement du code | perdue (dans le jeu exporté) | le rechargement d'un `.wasm` entier reste un outil du développement web (P8) |
| panique attrapée | réduite | `panic = "abort"` (T-WEB-2) : la panique arrête le module de jeu, et c'est dit |
| sentinelle | réduite | chemin 2 : sur un Worker ; chemin 1 : sans objet (l'hôte est Trillion3D) |
| mods | réduite | même interface ; le carburant se fait par réécriture du module ou la promesse est réduite (décision de P8) |
| caméra | gardée | — |
| sauvegarde | réduite | `WebStorage` ; même format |
| mécaniques éteintes | gardées | — |

## 9. Surface de commande
[013-api-publique-commandes-et-reglages.md](013-api-publique-commandes-et-reglages.md)
### Réglages
[013-api-publique-commandes-et-reglages.md](013-api-publique-commandes-et-reglages.md)
### Dans l'éditeur
[013-api-publique-commandes-et-reglages.md](013-api-publique-commandes-et-reglages.md)
## 10. Stack et dépendances
[014-dependances-tests-ecarts-et-lots.md](014-dependances-tests-ecarts-et-lots.md)

| Dépendance | Version | Licence | Détail |
|---|---|---|---|
| `wasmtime` | `=51.0.2` (montée depuis `50` au manifeste racine) | Apache-2.0 WITH LLVM-exception | options, chaîne et montée : partie 014, §10 |

### Frontières non Rust
[014-dependances-tests-ecarts-et-lots.md](014-dependances-tests-ecarts-et-lots.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Un langage embarqué (Luau, Lua par `mlua`) pour la logique ou les conditions | itération rapide, connu des concepteurs | DEC-010, DEC-206, T-NON-48 ; un second modèle d'exécution et un pont réfléchi (`SCR-F1`) |
| Un graphe de logique visuel compilé en WebAssembly (le brief d'origine) | accessible aux non-programmeurs | DEC-010 l'abandonne ; les conditions en données typées et les graphes de dialogue et de quête couvrent le besoin |
| Bibliothèque dynamique rechargée par défaut (`hot-lib-reloader`, `libloading`) | marche avec plusieurs crates | `unsafe` à nous, `TypeId` qui changent, symboles nombreux (étude `003-…` §3.1) ; DEC-203 la garde en secours seulement |
| Réinstancier les objets à chaque rechargement (copier l'état dans de nouveaux objets) | ce que font les moteurs à objets | l'état vit dans le monde : rien à réinstancier ; la relance avec migration couvre la disposition changée |
| Sérialiser l'état du module avant le rechargement, le restaurer après (Godot, Fyrox) | simple | second chemin de migration (T-NON-44) ; le nôtre est celui des fichiers |
| Code de jeu dans un processus à part, état échangé à chaque pas | isolation forte | copie à 120 Hz ou mémoire partagée (`unsafe`) ; « Jouer » en processus enfant suffit à protéger l'éditeur |
| Mods en bibliothèques natives sur poste | plus rapides | T-NON-43 ; campagnes de mods malveillants (étude `005-…` §6) |
| Extism comme hôte des mods | prêt | plafond par époque non récupérable, aucune notion de monde ni de carburant (étude `005-…` §5.8) ; refait nos plafonds en moins précis |
| Plafond de temps des mods en temps réel (époque seule) | plus rapide de 10 points | non déterministe : désaccorde serveur et client (DEC-353) |
| État propre des mods dans leur mémoire, photographié à chaque pas | plus libre pour l'auteur | coût de la taille plafond à chaque pas de retour en arrière ; DEC-353 |
| Modules de base et interface binaire à nous pour les mods | 27 ns par appel contre 55 à 670 ns | DEC-353 : composants ; un appel par pas rend la différence négligeable |
| Une seconde forme de « prefab » propre au jeu | séparée de la scène | doublon des compositions de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| Minuteries sur l'horloge de l'hôte (`t3dd_tasks`) | existent déjà | hors de la photo, temps réel : ni rejouables ni identiques sur deux machines |
| Coroutines asynchrones de Rust pour les reprises | écriture naturelle | état de pile non sérialisable, non rejouable, non sauvable ; allocation par attente |
| Fonctions de reprise appelées par pointeur depuis le système des minuteries | une étape de moins | accès non déclarés, un seul fil ; nos reprises sont des événements lus par des systèmes aux accès déclarés |
| Détecteur de blocage par battement du fil principal | simple | ne nomme pas le système ; DEC-352 veut le système |
| Tuer le fil d'un système bloqué | arrêt immédiat | aucun moyen sûr en Rust (référence de Rust, « Panic ») |
| Zone morte ou zone douce de cadrage | classique | revendication 1 de US 11,508,116 B2 ; DEC-353 |
| Bascule automatique de vue quand la visée recouvre le personnage | pratique en visée | revendication 1 de US 9,327,191 B2 |
| Vignettes de parties posées sur le jeu qui tourne | rapide pour le joueur | revendication 1 de US 8,517,839 B2 |
| Formule fixe d'agrégation des attributs | simple | une règle de jeu se contourne par du code ; nos étages déclarés couvrent la formule fixe et ses variantes |
| Clés de prédiction propres aux capacités | prédiction fine | T-NON-50 ; le retour en arrière du moteur couvre tout, retraits et périodiques compris |
| Langage de Yarn comme format natif des dialogues | outils existants | DEC-206 : format à nous ; licence du langage non lue ; convertisseur facultatif seulement |
| Un second module d'entrées pour le remappage | séparation | DEC-352 : un seul module ; P2 porte déjà le remappage |
| Une enveloppe binaire de sauvegarde (marque, longueur, somme, codec) en plus du format de scène | détection de coupure | l'écriture durable de `persist` ne laisse jamais de fichier coupé ; un second conteneur serait un doublon ; l'en-tête `[save]` porte les versions |

## 12. Plan de tests et de mesures
[014-dependances-tests-ecarts-et-lots.md](014-dependances-tests-ecarts-et-lots.md)
## 13. Écarts, risques, questions ouvertes
[014-dependances-tests-ecarts-et-lots.md](014-dependances-tests-ecarts-et-lots.md)
## 14. Découpage en lots
[014-dependances-tests-ecarts-et-lots.md](014-dependances-tests-ecarts-et-lots.md)

## 15. Précisions après validation

Aucune à ce jour. Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de
promesse repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet ; aucun point grave.
