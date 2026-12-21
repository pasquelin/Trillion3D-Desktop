# code de jeu — 3.14 à 3.27 : rechargement en trois couches, correctif binaire, relance avec état gardé, iPhone, pannes, sentinelle, débogage, table des chemins, machines
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

### 3.14 Les trois couches d'itération (DEC-203, T-JEU-1, T-JEU-7)

| Couche | Ce qui change | Où | Comment | Délai visé (machine de mesure, exemple de la règle) |
|--------|---------------|----|---------|-----------------------------------------------------|
| 1. données | valeurs, modèles, cartes d'entrées, graphes de dialogue et de quête, courbes, scènes | **partout**, jeu livré compris pour les correctifs de données signés (023) | rechargement par poignées à la frontière d'image (T-IO-11, P4 ; DEC-328 « poignées qui suivent le rechargement ») | une image après la fin de la cuisson de l'asset (P4) |
| 2. code Rust du jeu | corps de fonctions, systèmes ajoutés, types ajoutés | **poste de développement** : Windows, Linux, macOS, x86-64 et ARM64 | correctif binaire `subsecond`, appliqué entre deux pas (§3.15) | médiane ≤ 2 s, 95e centile ≤ 5 s (C-1 en plancher) |
| 2 bis. disposition changée | un champ ajouté, retiré, retypé dans un composant existant | poste de développement | relance du processus avec l'état gardé dans le monde et migré (§3.17) | médiane ≤ 8 s, état gardé à 100 % des champs `saved` |
| 2 ter. appareil sans compilation à la volée | systèmes du projet marqués | iPhone, iPad en développement (DEC-353) ; consoles conçues | systèmes compilés en WebAssembly, interprétés, même interface que les mods (§3.19) | médiane ≤ 5 s, poussée comprise |
| 3. code de tiers | mods | partout où l'hôte des mods est pris | module WebAssembly remplacé entre deux pas (partie 010, §3.36) | un pas après la validation du module |

Le **jeu livré est statique** : le module `code_reload` a la marque `development`, absente des deux
sorties de 023 (`dev.shipped_build.check` le prouve). Rien de la couche 2 n'existe dans un jeu livré
(T-NON-42).

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| correctif binaire par un produit fermé, Windows x86-64 seulement, éteint par défaut ; rechargement historique fragile ailleurs ; aucune durée de cycle écrite (`SCR-F9`, §18.2 de `001-…`) | correctif par un outil libre sur les trois systèmes de bureau et les deux architectures ; seuils écrits et mesurés | itération du code sur macOS et Linux, où Unreal n'en offre aucune ; délai publié | `bench/iteration-code-de-jeu` (le banc du brief) |

### 3.15 Le correctif binaire, entre deux pas (T-JEU-2, T-JEU-6)

**L'outil.** `subsecond` 0.7.10 (MIT OR Apache-2.0, crates.io lu le 2026-12-18) route les appels par
une **table de sauts** ; un outil externe compile ce qui a changé, le lie aux adresses du programme en
marche et envoie la nouvelle table (doc de la crate, « How it works », lue le 2026-12-18). L'outil
externe est la ligne de commande de Dioxus (`dioxus-cli` 0.7.12, MIT OR Apache-2.0) : l'édition de
liens « ThinLink » n'existe pas hors d'elle (même doc, « ThinLink »). C'est un **outil de
développement**, lancé comme Cargo, jamais lié.

**Le chemin, dans l'ordre.**

1. `code_reload.launch` (outil `t3dd` ou éditeur ; verbe `launch` : lancer un processus) bâtit l'**hôte de développement monolithique** (§3.16) et
   le lance par `dx serve --hotpatch` (processus enfant, `t3dd_process_transport`).
2. Dans le processus du jeu, le module `code_reload` reçoit la table de sauts sur un fil de service
   (`spawn_dedicated`, classe `Economy` de `DedicatedClass`) et la **garde** : il pose `pending` (un atomique). Rien n'est
   appliqué à ce moment.
3. Au lot de service suivant, `CodeReloader::has_pending` (une lecture) rend vrai ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` appelle
   `CodeReloader::swap` (crochet `ServiceHook::CodeSwap`, existant), quand aucun système ne tourne :
   - (a) photo de rechargement (photo complète, option `full-photo` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ;
   - (b) **contrôle de disposition** : pour chaque type réfléchi du module du jeu, la fonction
     d'empreinte de forme (une fonction, donc corrigée par la table) est comparée à l'empreinte gelée ;
     une différence ⇒ la table n'est **pas** appliquée, le chemin 2 bis est pris (§3.17) ;
   - (c) application de la table (`subsecond::apply_patch`, §10 de la partie 014, frontière) ; la table
     d'avant est gardée ;
   - (d) `stop`, `declare`, `prepare`, `install` du module du jeu (`core.md` §3.16 point 5) : ses
     systèmes, commandes et types ajoutés arrivent ; des types neufs ⇒ `World::rekey` puis
     `ModuleHost::types_changed` (reçu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, report de `core-L7b`) ;
   - (e) reprise des pas.
4. **Retour sur faute** : si un système du jeu panique dans les `code_reload.revert_window_steps` pas qui
   suivent, la table d'avant est réappliquée au lot de service suivant, la photo restaurée, et
   `code_reload.reverted` le dit avec la panique. Le développeur garde son jeu tel qu'avant la faute.

**Pourquoi ce routage.** Un appel n'est corrigé que s'il passe par la table (`subsecond::call`). Chaque
corps de système du jeu passe donc par `t3dd_ecs::__support::hot_call` sous l'option `hot` de
`t3dd_ecs` (demande D-1) ; sans l'option, l'appel est direct et le code est le même qu'en livraison.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| sans remplacement d'instances, un changement de structure donne des plantages (étude `005-…` §4.2) ; le remplacement parcourt tous les objets du processus (`CL-18`) | aucune réinstanciation : l'état est dans le monde ; une disposition changée est **détectée avant** d'appliquer, puis prise par la relance (§3.17) | aucun plantage par structure changée ; coût indépendant du nombre d'objets | essai `layout_change_never_applies_a_patch` ; `bench/iteration-code-de-jeu`, scénario « disposition » |
| un échec de rechargement laisse un état parfois corrompu (`SCR-F9`) | table d'avant réappliquée et photo restaurée sur faute | le développeur ne perd jamais sa partie | essai `panic_after_patch_reverts_table_and_photo` |

**Brevet US 11,847,433** (partie 007) : ce chemin ne dépend d'aucun débogueur ni d'un état de
suspension ; une seule version du code vit à la fois.

**Les cas limites de l'échange**, chacun avec sa règle et son essai :

| Cas | Règle | Essai |
|-----|-------|-------|
| deux tables reçues avant le lot de service | seule la dernière est gardée ; la précédente est jetée sans être appliquée (chaque table est complète) | `two_patches_keep_the_last` |
| table reçue pendant une écriture de sauvegarde | l'échange attend la fin de la photo ; l'écriture de fond continue avec ses octets déjà copiés | `patch_waits_for_the_save_photo` |
| fenêtre de retour en arrière ouverte (monde qui prédit) | `World::rekey` refuse tant que la fenêtre n'est pas close (`ecs.md` précision 82.14) : un correctif **sans type neuf** s'applique ; un correctif avec types neufs attend, puis s'applique au premier lot de service où la fenêtre est close | `patch_with_new_types_waits_for_the_window` |
| empreinte de chargement différente (version du compilateur, options) | refus `code_reload.refused {fingerprint_mismatch}`, le champ nommé (`core.md` §3.16) ; rien n'est appliqué | `fingerprint_mismatch_is_refused_readably` |
| échec de compilation | l'outil ne produit pas de table ; `code_reload.refused {build_failed}` avec la sortie de `rustc` ; le jeu continue sur l'ancien code | `build_failure_keeps_the_game_running` |
| système retiré par le correctif | son nœud sort du graphe à l'`install` rejoué ; ses entités restent ; ses commandes sont retirées (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.4) | `removed_system_leaves_its_entities` |
| la pause dépasse `frame.reload.max_pause_steps` | le pas reprend en retard, `frame.reload_overran` le dit (existant) | repris de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| la piste est en pause (le développeur a arrêté le temps) | l'échange se fait quand même au lot de service ; aucun pas n'est joué | `patch_applies_on_a_paused_track` |

### 3.16 L'hôte de développement monolithique

**La limite écrite.** `subsecond` 0.7.10 ne corrige que la crate « de tête », celle du `main` ; une crate
dont le `main.rs` importe son `lib.rs` « ne se corrige pas sensément » (doc, « Workspace support »). Le
mode des espaces de travail existe en `0.8.0-alpha.4` (2026-11-27) mais un ticket ouvert le fait
planter sous Windows MSVC (étude `005-…` §4.1, ticket 6099).

**La réponse.** En développement à chaud, l'outil génère une crate binaire à part,
`.t3dd/local/hot/<projet>/` (jamais versionnée, jamais livrée), dont le `main.rs` inclut les sources
du module du jeu par `#[path]` (`mod game;` qui pointe vers `src/lib.rs` du projet) et appelle la
façade comme le `main` généré du projet (`t3dd_project::generate`). Le code du jeu fait alors partie de
la crate de tête : il se corrige. Les dépendances du projet sont recopiées du manifeste ; les crates du
moteur restent des dépendances, liées dynamiquement en développement (lot `build-liaison-dynamique`
de P1, `t3dd_dev_dylib`). Quand le mode des espaces de travail de `subsecond` passera le banc sur les
trois systèmes, ce détour s'éteint par le réglage `code_reload.host_shape = workspace` (défaut
`monolithic`).

**Le banc qui tranche** : `prep-recharge-code` (DEC-203) mesure les deux formes, sur macOS ici,
Windows et Linux conçus. Tant qu'il n'a pas rendu, le défaut reste `monolithic`.

### 3.16 bis La forme de l'hôte de développement

| Fichier généré sous `.t3dd/local/hot/<projet>/` | Contenu | Règle |
|------------------------------------------------|---------|-------|
| `Cargo.toml` | paquet binaire `<projet>-hot`, profil `dev` du dépôt ; dépendances : celles du projet, recopiées avec leurs versions et options, plus `t3dd_hot_reload` | régénéré quand le manifeste du projet change (empreinte) ; jamais versionné (`.t3dd/local/` est ignoré) |
| `src/main.rs` | `#[path = "<chemin absolu>/src/lib.rs"] mod game;` puis l'appel de la façade comme le `main` généré du projet, avec le module `code_reload` pris | une seule source du `main` : la fonction de génération de `t3dd_project`, appelée avec l'option « hôte à chaud » (une ligne de couture) |
| `build.rs` | aucun, sauf celui que le projet déclare, recopié | — |

Les chemins inclus sont absolus, écrits au moment de la génération ; un projet déplacé régénère son hôte.
Les macros du projet qui nomment leur propre crate par `crate::` restent justes, puisque le module est à
la racine de la crate de tête ; celles qui la nomment par son nom de paquet (`::mon_jeu::`) ne le sont
pas : le banc `prep-recharge-code` le vérifie sur l'exemple, et l'outil refuse un projet qui en a, en le
disant (`code_reload.host_unsupported`, avec la ligne).

### 3.17 La relance avec l'état gardé (chemin 2 bis, T-JEU-5)

Quand une disposition change, ou quand le correctif échoue, l'outil relance le jeu sans perdre la
partie :

1. le module `code_reload` sérialise en mémoire les **champs `saved`** de l'autorité
   (`SourceTree::from_world_saved`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.5) et les écrit par `persist` dans
   `.t3dd/local/reload/<session>.save.toml` (le format `t3dd.save.v1`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6) ; il y ajoute
   le pas, les joueurs et leurs liaisons, la caméra active ;
2. l'outil rebâtit l'hôte de développement et relance le processus (`dx serve` redémarre l'enfant) ;
3. le jeu relancé lit ce fichier au lieu de sa scène d'ouverture, **par le pas de migration de
   `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`** (le même que pour un fichier : aucun second chemin, T-NON-44) ; un champ ajouté prend
   son défaut, un champ retiré est gardé non lu, un champ retypé passe par sa migration déclarée ;
4. les champs non `saved` se recalculent (`derived`) ou repartent de leur défaut (`runtime`) : c'est la
   frontière écrite de l'état rechargé.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| un changement de disposition passe par le remplacement des instances dans tout le graphe d'objets (§4.4 de `001-…`) ; Godot et Fyrox sérialisent l'état de leurs objets avant et le restaurent après (étude `005-…` §4.1) | l'état d'autorité vit déjà dans le monde ; la relance relit les champs `saved` par la migration des fichiers | une seule logique pour le fichier et le rechargement, testée par les mêmes fichiers d'or | essai repris de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` : `migration_same_from_file_and_memory` ; essai `restart_keeps_every_saved_field` (10⁵ entités, mêmes empreintes `content` avant et après, hors champs du type changé) |

### 3.18 Ce que l'outil montre

Le rechargeur publie `code_reload.status` : chemin pris (`patch`, `restart`, `refused`), durée de
chaque étape (compilation, édition de liens, attente du lot de service, photo, application,
installation), types ajoutés, systèmes ajoutés et retirés, disposition changée et par quel type,
retour sur faute. Sujets : `code_reload.applied`, `code_reload.refused` (avec la raison :
`fingerprint_mismatch`, `layout_changed`, `build_failed` et la sortie de `rustc`), `code_reload.reverted`,
`code_reload.restarted`.

### 3.19 L'iPhone et l'iPad en développement (DEC-353, T-JEU-7)

`subsecond` ne corrige pas sur un appareil iOS : la signature du code l'empêche (doc, « Platform
support »). DEC-353 prend un **essai** : en développement, des systèmes du projet tournent en
WebAssembly interprété sur l'appareil ; le jeu livré reste natif.

- **Quels systèmes** : ceux que le module du jeu marque `#[system(device_reload)]` ; ils n'emploient
  que l'interface des mods (partie 010, §3.29) : lectures et écritures déclarées, commandes, événements.
- **Comment** : `code_reload.launch {target: "ios-device"}` compile ces systèmes en composant
  WebAssembly (`wasm32-unknown-unknown` puis composant, partie 010, §3.28) et les pousse par la liaison
  externe (`t3dd_link`) ; l'hôte des mods du jeu sur l'appareil les exécute par Wasmi 2 (DEC-361 ; aucun droit de
  mémoire exécutable). Un système marqué existe aussi en natif : il est éteint tant que sa version
  WebAssembly est chargée.
- **Ce qui n'est pas promis** : la vitesse (un interpréteur reste plus lent que le natif ; Wasmi 2
  va environ 2 à 2,5 fois plus vite que Pulley, DEC-361) ; l'accès au reste de l'API. Le banc `prep-recharge-appareil`
  dit si l'essai sert ; sinon, sur l'appareil, seules les données se rechargent (DEC-203).

| Unity fait (pour comparer ; Unreal n'offre rien sur appareil) | Nous faisons | Gain attendu | Banc |
|--------------------------------------------------------------|--------------|--------------|------|
| un interpréteur sur appareil, un sous-ensemble de C#, aucun champ ni classe nouveaux (étude `005-…` §4.2) | du Rust complet compilé en WebAssembly, borné par l'interface des mods | itération sur appareil sans droit de mémoire exécutable | `prep-recharge-appareil` (conçu ; appareil requis) |

### 3.20 Les données, première couche

Rien n'est neuf ici : le rechargement des assets par poignées est à P4 (T-IO-11). Ce design en donne
la liste pour le code de jeu : modèles (`model`), graphes de dialogue et de quête, définitions d'objets,
de capacités et d'effets, carte d'entrées, comportements de caméra, courbes. Chaque mécanique
**relit** son asset à l'événement de rechargement de P4, au point de service, et le dit par
`ModuleOpener::say_reloaded` (lot `modules-ressources-rechargees`, fait).

| Asset rechargé | Ce qui change dans le monde | Ce qui ne change pas |
|----------------|-----------------------------|----------------------|
| définition d'objet, d'effet, de capacité | les rangs restent ; les valeurs lues au pas suivant ; les attributs touchés sont marqués sales | les piles et les effets actifs (leur état est dans l'autorité) |
| graphe de dialogue ou de quête | les exécutions en cours gardent leur nœud si son identifiant existe encore, sinon elles vont au nœud de fin et le disent | la progression sauvée |
| modèle | les créations suivantes | les entités déjà créées (aucune reprojection en jeu) |
| comportement de caméra | la pose voulue à l'image suivante | la pose affichée (le ressort la suit) |

### 3.21 La panique d'un système (DEC-204, T-JEU-8)

Existant et réemployé tel quel : `ordonnanceur.md` §3.24 point 1. Chaque lot de système passe par
`catch_unwind` ; un système qui panique est suspendu au pas suivant, `task.system_suspended` est émis
une fois, `task.status` le liste, `task.system.resume` le relance ; profil `game-release` avec
`panic = "unwind"` (023). Ce design ajoute seulement : le module `game` rattache la panique à son
module de jeu et à son fichier source (le message de panique porte le fichier et la ligne ; le symbole
est lu par 023 en développement), et l'éditeur l'affiche (partie 013, « Dans l'éditeur »).

**Le surcoût** se mesure par `prep-panne-systeme` (DEC-204) : taille de l'exécutable, vitesse d'un
graphe de systèmes, durée de récupération ; dans le bruit, la règle tient ; sinon, le choix revient au
mainteneur avec la mesure. Les essais de panique tournent sous LLVM : Cranelift ne déroule pas sur
macOS ni Windows (README de `rustc_codegen_cranelift`, étude `005-…` §4.4).

### 3.22 La sentinelle des systèmes (DEC-352, Q-15)

**Le besoin.** Une panique se rattrape ; une boucle sans fin, non. Rust n'offre aucun moyen sûr de tuer
un fil (référence de Rust, « Panic » ; étude `005-…` §7.1). Il faut donc voir le système qui ne rend
plus la main, le nommer, empêcher qu'il reprenne, et arrêter proprement s'il ne rend jamais la main.

**La donnée.** Une case de veille par worker de frame (`WatchSlot`, demande D-2 à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) :
rang du nœud, pas, instant de début du lot (horloge monotone de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Le worker l'écrit au début
et à la fin de chaque lot de système : deux écritures atomiques de 64 bits, sans verrou, sur une ligne
de cache à lui. **Par système, pas par fil** : la case dit **quel** système tourne depuis quand.

**La garde.** `SystemWatch` vit dans le module `game` ; elle est réveillée par un minuteur de l'hôte
(`t3dd_tasks`, `arm_timer`) de période `game.watch.period_ms`, **armé seulement pendant que la boucle
fait des pas** : quand la boucle dort (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, sommeil au repos), le minuteur est désarmé, et rien
ne se réveille (D16). À chaque réveil, elle lit les cases et mesure la durée de chaque lot en cours.

| Étage | Seuil (réglage) | Ce que fait la sentinelle |
|-------|-----------------|---------------------------|
| 1. signale | `game.watch.warn_steps` pas nominaux | sujet `game.watch.overran` (système, module, pas, durée), journal au niveau `warn`, une fois par lot |
| 2. suspend | `game.watch.suspend_steps` pas nominaux | `Scheduler::suspend_node(rang)` : le système ne reprendra pas au pas suivant **s'il rend la main** ; sujet `game.watch.suspended` ; la sentinelle dit que la suspension n'agit qu'au retour |
| 3. arrête | `game.watch.stop_ms` millisecondes (temps réel) | rapport puis arrêt : `t3dd_crash::report_hang` (accordé par 023, D-3 : le veilleur écrit les piles de tous les fils, le système, le pas, les dernières commandes, les empreintes) ; à défaut du module `crash`, un rapport texte par `persist` ; puis arrêt ordonné `game.stopped_on_hang` |

**Exceptions déclarées** : un système déclaré `long_running` (demande D-2) a ses propres seuils
(`game.watch.long_running_factor`) ; un chargement en cours et une compilation de pipelines bloquent
leur propre fil, pas un système ; le débogueur attaché (`debugger_attached()` de la crate-frontière de 023, lu par le
module `crash` quand il est pris) met la sentinelle en veille (`game.watch.pause_when_debugged`).

**Mods : aucune sentinelle.** Le carburant les arrête déjà, à une instruction rejouable (DEC-353,
partie 010, §3.31).

**La lecture d'une case sans verrou.** Une case tient deux mots de 64 bits : `start_ns` et
`rank_step` (rang du nœud sur 16 bits, pas sur 48 bits). Au début d'un lot, le worker écrit `rank_step`,
puis `start_ns` (ordre `Release`) ; à la fin, il écrit `start_ns = 0` (« libre »). La sentinelle lit
`start_ns`, puis `rank_step`, puis `start_ns` de nouveau (ordre `Acquire`) : si les deux lectures de
`start_ns` diffèrent, le lot a changé pendant la lecture et la case est relue au réveil suivant. Aucune
lecture déchirée ne nomme donc un mauvais système. Un même lot est suivi par son `start_ns` : l'étage
atteint est gardé par case dans la mémoire de la sentinelle (pas dans la case), et remis à zéro quand
`start_ns` change.

**Ce que chaque étage fait des autres mécanismes.**

| Situation | Panique attrapée (§3.21) | Sentinelle | Carburant des mods |
|-----------|--------------------------|------------|--------------------|
| un système natif panique | suspend au pas suivant, `task.system_suspended` | rien : le lot a rendu la main | — |
| un système natif tourne trop longtemps, puis rend la main | — | étage 1, puis 2 s'il a passé `suspend_steps` : suspendu au pas suivant | — |
| un système natif ne rend jamais la main | — | étages 1, 2, puis 3 : rapport, arrêt ordonné | — |
| un mod boucle | — | aucune (ses lots sont bornés par le carburant) | trappe, arrêt du mod seul |
| un mod est bloqué dans un appel de l'hôte | — | aucun appel de l'hôte d'un mod ne bloque (tous sont des écritures de tampon) | époque en filet |

**Le coût** : deux écritures atomiques par lot ; un réveil par période **pendant** les pas ; une lecture
de N cases par réveil (N = workers de frame). Banc `prep-sentinelle` : surcoût pour 10² et 10³ systèmes,
retard de détection, lecture des piles sur macOS arm64.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| détecteur de blocage par battement du fil de jeu, éteint par défaut, au moins 5 s, absent de l'éditeur (étude `005-…` §7.1, de seconde main) ; garde-fous de boucle et de récursion absents en livraison et en test (`SCR-F2`, `CL-1`) | sentinelle active par défaut, en jeu livré, par **système**, trois étages, rapport par un autre processus | un blocage nomme le système fautif sans lecture de vidage ; un système bloqué ne reprend pas | `prep-sentinelle` ; essais `watch_names_the_looping_system`, `watch_suspends_on_return`, `watch_reports_then_stops`, `watch_sleeps_with_the_loop` |

### 3.23 Les erreurs des mods et du code isolé

Toutes les erreurs d'un mod (carburant épuisé, mémoire refusée, trappe, sortie refusée, droit absent)
arrêtent **le mod seul** (DEC-352) : partie 010, §3.32.

### 3.24 Ce qu'une erreur dit, partout

Chaque faute porte : le système ou le mod, son module ou son auteur, le pas, la piste, la source (fichier
et ligne pour du natif, nom du mod et fonction pour un mod), et la commande qui la relance. Le même texte
sort en développement et en livraison : aucune instruction de débogage n'existe en plus dans l'éditeur
(`SCR-F12`, `INV-10` de la spec). Plafond par source : `game.fault.max_reports_per_source` par minute,
puis un compte.

### 3.25 Le débogage (EX-17)

| Besoin | Réponse | Vérification |
|--------|---------|--------------|
| point d'arrêt, pas à pas dans le code | le débogueur natif de la plateforme (LLDB, GDB, débogueur de Visual Studio) sur du Rust compilé ; la sentinelle se met en veille (§3.22) | essai `watch_pauses_when_debugger_attached` (fait simulé) |
| pas à pas de la simulation | commandes de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (pause de la piste, un pas) ; le jeu en pause ne corrompt rien : aucun pas, aucune échéance | existant |
| inspection | `entity.get`, `component.get`, `world.get_fingerprint` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; `game.timer.list`, `game.service.list`, `game.job.list` | partie 013, §9 |
| trace des appels | profilage (`t3dd_profiling`) ; un zone par système, existant | existant |
| saut vers la source fautive | la faute porte fichier et ligne (§3.24) ; l'éditeur ouvre l'éditeur de texte de la personne | partie 013, « Dans l'éditeur » |
| revenir en arrière pour voir | le retour en arrière de la boucle (`094-boucle-d-image-retour-en-arriere`) et le rejeu d'un script `t3dd.script.v1` | existant |

Brevet US 11,249,879 (partie 007) : aucun voyage dans le temps bâti sur des instantanés de conteneurs ;
le retour en arrière est la photo de pas de l'ECS.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| points d'arrêt, pas à pas, valeurs et trace **seulement dans l'éditeur** ; minuteries, actions différées et sous-systèmes non interrogeables par commande (trous du §16 de `001-…`) | débogueur natif, et tout état de jeu par commande, dans tout build qui ouvre la commande | une IA ou un outil inspecte une partie sans interface graphique | essai de parité C-8 sur les commandes `game.*` |

### 3.26 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS et iPadOS | PlayStation | Autres (Switch, web) | Chemin de repli | État |
|-------------------|-----------------|------------------|----------------------|-------------|----------------------|-----------------|------|
| correctif binaire du code de jeu | Windows x86-64 et ARM64 : `subsecond` (doc, « Platform support ») ; Xbox : aucun (kit sous accord, non lu) | Linux x86-64 et aarch64 ; Android : listé par la doc, non promis (T-JEU-7) | macOS x86-64 et aarch64 ; iOS : simulateur seulement | aucun (kit sous accord) | web : module WebAssembly remplacé (export, P8) | relance avec état gardé (§3.17) ; sur appareil : données seules | macOS mesuré par `prep-recharge-code` ; Windows, Linux conçus sans être mesurés |
| relance avec état gardé | oui | oui | oui | oui (kit) | oui | — | conçu partout ; macOS mesuré |
| systèmes interprétés sur appareil | Xbox : Wasmi 2, conçu | Android : natif ou Wasmi 2, conçu | iOS et iPadOS : Wasmi 2 (DEC-353, DEC-361) | Wasmi 2, conçu | — | données seules | conçu sans être mesuré (appareil requis) |
| panique attrapée | `panic = "unwind"` | idem | idem | idem (kit) | web : `panic = "abort"` (T-WEB-2), dit | arrêt du processus avec rapport | mesuré ici par `prep-panne-systeme` |
| sentinelle : lecture des cases | atomiques de la bibliothèque standard, partout | idem | idem | idem | web chemin 2 : sur un Worker ; chemin 1 : sans objet (l'hôte est Trillion3D) | — | mesuré ici |
| sentinelle : piles des fils au rapport | veilleur de 023 (`MiniDumpWriteDump`, crate-frontière de 023 pour ARM64) | veilleur de 023 (`minidump-writer`) | veilleur de 023 | kit | web : perdu, dit | rapport texte sans piles | conçu ; macOS mesuré par `prep-sentinelle` |
| mods | partie 010, §3.34 | idem | idem | idem | idem | idem | idem |

### 3.27 Très petite et très grosse machine (DEC-105, DEC-141)

| Point | Très petite machine (1 à 4 cœurs, un niveau de cœurs, pages de 4 Kio, peu de mémoire) | Très grosse machine (beaucoup de cœurs, plusieurs nœuds mémoire) | Règle |
|-------|---------------------------------------------------------------------------------------|----------------------------------------------------------------|-------|
| systèmes du jeu | moins de parallélisme ; même résultat (ordre déterministe) | montent avec les workers de frame (C-4) | ordonnanceur (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), rien de propre ici |
| minuteries | une table de `game.timer.capacity` entrées, 48 octets chacune | idem ; le système des minuteries reste un seul nœud (un pas en traite peu) | capacité réglée par le projet |
| sentinelle | N cases = workers de frame (1 à 4) | N grand ; lecture O(N) par réveil, N ≤ quelques centaines | aucune hypothèse sur N : lu au démarrage par l'ordonnanceur |
| mods | instances à la demande si l'espace d'adresses manque (pas de réserve de 4 Gio par mémoire) ; partie 010, §3.35 | réserve d'instances (« pooling ») | règle lue au démarrage : bits d'adresse virtuelle et mémoire du système |
| rechargement | une compilation plus longue ; le délai publié le dit | idem, plus court | aucun seuil ne suppose une machine ; les seuils du §3.14 valent pour la machine de mesure et se republient par machine |
