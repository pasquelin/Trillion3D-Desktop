# code de jeu — 2. Exigences reprises, réponses aux questions, existant réutilisé, propriétaires, demandes, brevets
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

## 2. Exigences reprises des specs

Les exigences vont de EX-1 à EX-33, les questions de Q-1 à Q-15. Chaque ligne renvoie à la section de ce design qui y répond. Les
réponses du mainteneur s'appliquent à la lettre : DEC-010, DEC-203 à DEC-206, DEC-300, DEC-343,
DEC-350, DEC-352, DEC-353.

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` logique d'événements sans toucher au moteur | exigence du sujet | un système Rust du jeu, déclaré par le module du jeu (`071-modules-module-propre-au-jeu`), lit les événements de l'ECS (`EventInbox`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10), les contacts de la physique (027 §3.9), les commandes d'entrée (P2 §3.10) et les naissances de lignes (`RowsAdded`) ; aucun point d'insertion à écrire dans le moteur ; partie 008, §3.3 |
| `EX-2` colle de gameplay, appel proche d'un appel direct | exigence du sujet | la colle est du Rust compilé : un appel du moteur est un appel de fonction Rust (aucune souche, aucune réflexion sur le chemin) ; partie 008, §3.4 ; banc `bench/code-de-jeu-appels` |
| `EX-3` composition sans logique, héritage et surcharge | exigence du sujet | les **modèles d'objets** sont les compositions de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9 (instance, variante, surcharge champ par champ), lues à la création en jeu par `game.instance.create` ; aucune compilation ; partie 008, §3.7 |
| `EX-4` calcul à la création, création contrôlée pendant ce calcul | exigence du sujet | la **passe de construction** : des systèmes déclarés `construction` lisent `RowsAdded<T>` au même pas ; une création demandée pendant la passe part au point d'application suivant, bornée par la profondeur de chaîne `game.construction.max_depth` ; partie 008, §3.8 |
| `EX-5` s'arrêter pour reprendre, sans bloquer, annulé à la disparition | exigence du sujet | les **reprises** (`ResumeKey`, charge de 16 octets) portées par les minuteries de pas : une fonction Rust enregistrée et une charge `Copy` ; reprises dans l'autorité, rejouées, sauvées ; annulées quand l'entité meurt ; partie 008, §3.6 |
| `EX-6` minuteries par poignée, par objet, pausables, rattrapage défini, rien en pause | exigence du sujet | `GameTimer` : poignée à génération, roue de temps par pas, annulation par entité, pause par entité et par monde, rattrapage écrit (§3.5) ; aucune échéance tant que la piste est en pause (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; partie 008, §3.5 |
| `EX-7` chronologies pilotées par courbes | exigence du sujet | les courbes à clés vivent dans `t3dd_scene` (DEC-349) ; une chronologie de jeu est une courbe lue par un système à la date du pas, ses dates clés sont des minuteries de pas ; aucune crate neuve ; partie 008, §3.5 |
| `EX-8` écrans en données, liaisons sans coût par image inchangée | exigence du sujet | renvoi : `016-interface-en-jeu` (liaisons typées, T-UI-1) ; ce design n'ajoute rien |
| `EX-9` logique de niveau, sans classe | exigence du sujet | un niveau est un document de scène ; sa logique est un système du module du jeu filtré par la marque du document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.15, origine de lot) ; partie 008, §3.3 |
| `EX-10` appel par contrat, comportement défini sans contrat | exigence du sujet | un contrat est un type d'événement ciblé ou une commande ; une entité sans le composant qui l'écoute ne le lit jamais, et le moteur compte l'envoi sans lecteur (`game.contract_unread`) ; partie 008, §3.9 |
| `EX-11` travail long, reprise sur l'autorité, plafond, durée de vie | exigence du sujet | `GameJob` : tâche de la bande de fond de l'ordonnanceur ; son résultat rentre comme **commande datée** (DEC-132) ; plafond `game.job.max_in_flight` ; annulée avec son module ; partie 008, §3.10 |
| `EX-12` services à portée, créés seuls, dépendances, filtre | exigence du sujet | portée moteur : état du module (`RunningModule`) ; portée monde : ressource ECS déclarée par le module ; portée joueur : `PlayerScoped<T>` ; dépendances par `requires`, filtre par hôte et par faits (`needs`) du contrat des modules ; partie 008, §3.11 |
| `EX-13` découpage des responsabilités sans réécrire le moteur | exigence du sujet | aucune hiérarchie imposée : session = hôte et pistes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), règles = systèmes du jeu, état partagé = autorité, joueur = `play.player.*` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16), personnage = entité ; partie 008, §3.12 |
| `EX-14` unités de code, phase, plateformes, découverte sans parcours | exigence du sujet | le module du jeu se déclare dans son manifeste (`[package.metadata.t3dd.module]`, lot `projet-module-du-jeu` fait) ; la liste des modules est générée à la compilation ; aucun parcours au démarrage ; partie 008, §3.2 |
| `EX-15` frontière explicite moteur / jeu | exigence du sujet | le **catalogue de l'API de jeu** (`GameApiCatalog`) : les crates que le jeu lie, et ce qu'il ne peut pas faire (écrire hors autorité, ouvrir un fil, lire l'horloge du système) ; contrôlé par `dev.crate_graph.check` et `clippy` ; partie 008, §3.4 |
| `EX-16` itération bornée, au moins tous les systèmes de bureau | exigence du sujet | trois couches (DEC-203) ; correctif binaire sur Windows, Linux, macOS ; relance avec l'état gardé quand une disposition change ; seuils au §12 de la partie 014 ; partie 009, §3.14 à §3.20 |
| `EX-17` points d'arrêt, pas à pas, inspection, trace, saut vers la source | exigence du sujet | le débogueur natif de la plateforme (code compilé) ; pas à pas de la simulation par les commandes de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; inspection par `entity.*` et `component.*` ; trace par le profilage ; faute rattachée à sa source ; partie 009, §3.25 |
| `EX-18` erreur détectée, signalée, bornée, y compris livrée | exigence du sujet | panique attrapée par système (DEC-204, existant) ; **sentinelle** par système (DEC-352) ; carburant des mods (DEC-353) ; partie 009, §3.21 à §3.24 |
| `EX-19` l'éditeur survit ; mod aux droits restreints | exigence du sujet | « Jouer » en processus enfant (P8, DEC-340) ; mods en WebAssembly, droits = classes d'effet des commandes (aucun troisième système, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 6) ; partie 010 |
| `EX-20` pas de fil unique, contrat de partage explicite | exigence du sujet | systèmes parallèles par défaut, accès déclarés (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) ; un mod est un nœud du graphe avec les accès de son manifeste ; partie 008, §3.3, partie 010, §3.33 |
| `EX-21` aucune allocation par appel, aucune recherche par nom, rien sans événement | exigence du sujet | poignées typées, tables par rang ; minuteries qui dorment par `WakeAt` ; essais d'allocation (C-2) ; partie 008, §3.5, §3.6 |
| `EX-22` tout observable et déclenchable par commande | exigence du sujet | partie 013, §9 : minuteries, reprises, services, travaux, sentinelle, rechargement, mods, mécaniques |
| `EX-23` sauvegarde jamais détruite, en fond | exigence du sujet | écriture durable de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13 et §3.22.6 (existant) ; emplacements et commandes `save.*` ; partie 011, §3.48 |
| `EX-24` version du jeu et chemin de migration | exigence du sujet | en-tête `[save]` (version du jeu, version du format) ; migrations de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.5 ; squelette généré (DEC-353) ; partie 011, §3.50 |
| `EX-25` actions nommées, états lisibles, jamais une touche | exigence du sujet | la carte d'entrées de P2 (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.10, validé) : la commande d'entrée **est** l'action ; ce design n'en ajoute pas ; partie 011, §3.40 |
| `EX-26` remappage qui survit à une mise à jour | exigence du sujet | lignes du joueur dans un réglage de portée `user` (P2 §3.10) ; une ligne vers une commande disparue est gardée, non appliquée, signalée ; partie 011, §3.41 |
| `EX-27` portée arrêtable : quotas, temps, mémoire, auteur, arrêt en une fois | exigence du sujet | `ModHost` : trois plafonds (DEC-352), carburant (DEC-353), nom de l'auteur dans chaque faute, `mods.stop` arrête tout le mod, nettoyage avec `normal` ou non ; partie 010, §3.30 à §3.32 |
| `EX-28` frontière déclarée, typée, avec paramètres | exigence du sujet | interface en composants WebAssembly (WIT, DEC-353) : le mod déclare ses lectures, écritures, événements et commandes ; paramètres typés ; partie 010, §3.28, §3.29 |
| `EX-29` rechargement multi-plateforme, aucun produit fermé | exigence du sujet | `subsecond` (MIT OR Apache-2.0) sur Windows, Linux, macOS (x86-64 et ARM64) ; partie 009, §3.14 |
| `EX-30` comportements qui dorment, cadence propre | exigence du sujet | un système peut dormir par `WakeAt` (ECS, existant) ; une quête, un dialogue, un effet n'ont aucun coût sans événement ni échéance ; partie 012 |
| `EX-31` ordre de calcul déclaré, effets par échéance, tout rejoué | exigence du sujet | étages déclarés par attribut, drapeau sale ; effets durables et périodiques par minuteries de pas ; tout dans l'autorité, rejoué par le retour en arrière (DEC-136) ; partie 012, §3.57 à §3.59 |
| `EX-32` pilotage à distance fermé par défaut | exigence du sujet | déjà tenu par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (prise locale, `mcp.grants = observe`, DEC-210, DEC-216) ; rien à ajouter |
| `EX-33` remappage durable comme la partie | exigence du sujet | les réglages `user` s'écrivent par `persist` (fichier à côté, renommage, copie gardée : `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, partie 168) ; partie 011, §3.41 |

### Réponses aux questions

| Question | Réponse | Où |
|----------|---------|----|
| `Q-1` part modifiable à chaud, cohérence d'état | DEC-203 : données partout ; code Rust sur le poste ; mods à chaud entre deux pas. L'état vit dans le monde ; il n'est jamais copié dans des objets à deux versions. Une disposition changée passe par la relance avec l'état gardé et la migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | partie 009, §3.15 à §3.18 |
| `Q-2` logique « données seules » | compositions de scène (modèles d'objets), écrans de `016`, courbes de `t3dd_scene`, graphes de dialogue et de quête en données | parties 008 (§3.7) et 012 |
| `Q-3` écrire sans programmer | DEC-010, DEC-205, DEC-206 : aucun langage ; le non-programmeur compose des modèles, règle des réglages, écrit des graphes de dialogue et de quête avec des conditions typées en données ; tout par l'éditeur et les commandes | partie 012, §3.61 |
| `Q-4` frontière d'un contenu tiers | DEC-203, DEC-352, DEC-353 : WebAssembly dans le processus, trois plafonds, carburant, arrêt du mod seul ; coût accepté : un appel par mod et par pas | partie 010 |
| `Q-5` données partagées entre logiques parallèles | oui, le même monde ; règle : accès déclarés, conflits résolus par l'ordonnanceur ; un mod suit la même règle par son manifeste | partie 008, §3.3 |
| `Q-6` reprises sans interrogation par image | roue de temps indexée par pas ; le système des minuteries dort jusqu'à la prochaine échéance (`WakeAt`) | partie 008, §3.5 |
| `Q-7` liaisons typées ; liaison cassée | DEC-352 : poignées typées ; un nom stable ne sert qu'à l'outillage et aux fichiers ; un renommage casse la compilation ; une sauvegarde qui nomme une reprise disparue est lue sans elle, et le dit | partie 008, §3.6 |
| `Q-8` erreur dans un jeu livré | DEC-204 : le système fautif est suspendu, signalé, le jeu continue ; sentinelle pour qui ne rend plus la main (DEC-352) | partie 009, §3.21 à §3.24 |
| `Q-9` forme du « prefab » | DEC-352 : données lues à la création, héritage et surcharge champ par champ, sans compilation ; ce sont les compositions de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | partie 008, §3.7 |
| `Q-10` visibilité pour l'éditeur | DEC-352 : chaque module déclare composants, commandes et réglages au registre ; l'éditeur les lit sans connaître le code | partie 013, « Dans l'éditeur » |
| `Q-11` découverte des services | DEC-352 : déclarés par le module, liste générée à la compilation, aucun parcours | partie 008, §3.11 |
| `Q-12` erreur d'un module de jeu | DEC-204 : le processus continue, le système seul est suspendu ; une boucle sans fin : la sentinelle suspend, puis arrête avec un rapport | partie 009, §3.22 |
| `Q-13` entrées et remappage : un module ou deux | DEC-352 : un seul, le module `input` de P2 | partie 011, §3.40 |
| `Q-14` sauvegarde de tous les composants marqués ou au choix | DEC-352 : seuls les composants et champs marqués (`saved`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.15) | partie 011, §3.48 |
| `Q-15` borner un système natif qui ne rend jamais la main | DEC-352 : sentinelle de fond ; elle signale, suspend au pas suivant, puis arrête avec un rapport | partie 009, §3.22 |

Questions Q1 à Q10 du 2026-11-18 et Q1 à Q7 du 2026-12-18 : toutes tranchées par DEC-203 à
DEC-206, DEC-352 et DEC-353. Ce design les applique ; il n'en rouvre aucune.

### Réponses aux attendus des autres designs

Les designs validés de P1 et P2 ont posé des attentes sur `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` et
la spec des mécaniques de jeu (à écrire) (ce design couvre les deux, comme le demande le sujet de P7). Chacune est tenue
ici, ou dite non tenue avec sa raison.

| Attendu | Source | Réponse |
|---------|--------|---------|
| recharger les types d'un monde en marche : `World::rekey`, puis `ModuleHost::types_changed`, avant le lot qui suit, par la façade ; essai `a_rekeyed_world_gets_a_recipe_with_its_new_types` | brief de P7, reçu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (report de `core-L7b`, 2026-12-04) | tenu : étape (d) de l'échange (partie 009, §3.15) ; essai au lot `code-de-jeu-rechargement-correctif` |
| le rechargeur branché au crochet du lot de service, entre deux pas, avec photo de rechargement | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 point 5 (`ServiceHook::CodeSwap`), D10 | tenu : `CodeReloader` implémente `CodeSwap` (partie 009, §3.15) |
| « la présentation tardive du jeu émet en P7 » la visée datée | `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.10 ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 point 6 | tenu : `camera.aim.set` (partie 011, §3.47) |
| créer le profil d'un joueur et le lier à lui | brief de P7 (« demandé par le design de la fenêtre ») ; `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §13.6 ; DEC-251 | tenu : `game.player.profile.set` (partie 008, §3.11) ; D-9 |
| les commandes d'un module rechargé retirées puis reposées sous le même nom ; une intention est une commande | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.4 | rien à faire : déjà tenu par le registre ; ce design n'ajoute aucune commande d'intention hors des commandes d'entrée |
| le script `t3dd.script.v1` est le seul format de test de jeu | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.5 | tenu : tous les essais de jeu de ce design sont des scripts ; banc `prep-rejeu-jeu` |
| la sauvegarde de partie : emplacements, commandes `save.*`, interface de stockage par plateforme | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6 (« ce qui reste à P7 ») | tenu : partie 011, §3.48 à §3.53 |
| le même pas de migration pour le fichier et le rechargement | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.5 | tenu : relance avec l'état gardé (partie 009, §3.17) |
| un type qui traverse un rechargement est désigné par son nom stable ; un rechargement sans changement de disposition ne perd aucune entité | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.6, T-JEU-4 | tenu : regel par `World::rekey` ; essai repris |
| photo complète sous `full-photo` comme photo de rechargement | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.6 | tenu : étape (a) de l'échange |
| le descripteur de module : `reloadable`, plateformes, empreinte de chargement | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 5 | tenu : le module du jeu est `reloadable` ; une empreinte différente refuse le correctif (`code_reload.refused {fingerprint_mismatch}`) |
| les extensions isolées de l'éditeur alignées sur les mods | DEC-209, T-EDI-18, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 6 | tenu : `IsolatedRuntime` partagé (partie 010, §3.38) |
| un module `ar` par plateforme derrière une interface commune | brief de P7 (T-XR-8, DEC-182) | **hors de ce design** : c'est un usage hors jeu, module au choix de P7 ou de P8 ; ce design ne le bloque pas (un module comme un autre) et le renvoie au design des usages hors jeu |
| jouer un son par événement nommé, jamais par fichier | brief de P7 (T-AUD-12) | tenu : les répliques de dialogue et les effets de capacités émettent des événements sonores nommés (partie 012, §3.60, §3.61) |
| liaisons typées de l'interface au code de jeu, sans script | brief de P7 (T-UI-1) | tenu par `016-interface-en-jeu` ; rien à ajouter |
| interface de code de jeu pour la physique : événements, requêtes en lots, commandes de corps | brief de P7 (T-PHY-10) | tenu par 027 (§3.8, §3.9, §3.13) ; ce design les lit (caméra, contrôleur, quêtes) |
| points d'accroche de l'IA : ordres, source de répliques, objets intelligents | brief de P7 (PNJ) | les répliques viennent des dialogues (partie 012, §3.61) ; les ordres sont des commandes de jeu ; les objets intelligents s'appuient sur l'inventaire et les capacités (P6, design des PNJ) |
| la frontière d'API en descripteurs, exposable au web ; la liste des appels du jeu au moteur pour Trillion3D | brief de P7 (DEC-041, DEC-055, T-WEB-21) | tenu : `GameApiCatalog` (partie 008, §3.4) ; le livrable `docs/references/demande-trillion3d-module-de-jeu.md` est écrit par le lot `code-de-jeu-socle-module` à partir de lui |
| le jeu est un `.wasm` séparé, sans fil nécessaire, `panic = "abort"` sur le web | brief de P7 (T-WEB-1 à T-WEB-4, T-WEB-11) | tenu : aucune API de ce design ne dépend d'une reprise après panique ; aucun fil n'est ouvert par le jeu (gabarit, partie 008, §3.4) ; la sentinelle est absente du chemin 1 |
| l'hôte des mods : Pulley par défaut sous Apple, iOS et consoles ; `mods.execution` ; cache | 023, demande D-9 | tenu, avec Wasmi 2 à la place de Pulley par DEC-361, Pulley en repli (D-6 ci-dessous) |
| une crate par mécanique, chacune un module | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (décision 005), T-JEU-26 | tenu : six crates aux noms imposés (partie 008, §3.2) |

### Les recommandations, et ce que ce design en fait

| Recommandation | Ce design |
|----------------|-----------|
| itérer par trois couches, statique en livraison | pris (partie 009, §3.14) |
| état dans le monde, noms stables, migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | pris (partie 009, §3.17) |
| correctif binaire d'abord, bibliothèque dynamique en secours, dossier d'`unsafe` après le banc | pris ; la bibliothèque dynamique n'est écrite que si `prep-recharge-code` la préfère ; la crate-frontière du correctif est accordée par DEC-359 |
| panne bornée par système, en livraison aussi | existant (ordonnanceur), réemployé |
| mesurer la boucle de compilation avant de la promettre | pris : `prep-liaison-rechargement` avant le lot du correctif |
| couche d'intentions, commandes datées, remappage, accessibilité | tenu par P2 ; complété (partie 011, §3.40 à §3.42) |
| sauvegarde par photo, écriture atomique en fond, migrations, fichiers d'or, refus du futur | existant (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) ; module `save` (partie 011) |
| capacités, effets, inventaire en composants compacts, sans clés de prédiction | pris (partie 012) |
| caméra, contrôleur, dialogues, quêtes : système en module, comportements en exemples | pris (parties 011, 012) |
| un seul format de test | existant (`t3dd.script.v1`), employé |
| mods sans état, carburant, époque en filet, travail de l'hôte facturé | pris (partie 010) |
| rechargement sur trois systèmes, sans réinstanciation | pris, avec l'hôte monolithique tant que le mode des espaces de travail n'est pas prêt |
| sentinelle par système, active par défaut | pris (partie 009, §3.22) |
| enveloppe, migration à la lecture, paresseuse par cellule, squelette généré | pris ; l'enveloppe est l'en-tête `[save]` du format de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (D-5), pas un second conteneur |
| capacités et mouvement dans un seul retour en arrière | pris (partie 012, §3.58) |
| ordre des systèmes au hasard, en option de test | **non pris ici** : c'est une option de l'ordonnanceur ; proposée à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` par son prochain lot de test, jamais dans un jeu livré |

### Ce que ce design garantit, en un tableau

Chaque ligne renvoie à la table « sujet ; nous faisons ; gain ; banc » de sa partie.

| Axe | Nous | Banc qui le prouve | Partie |
|-----|------|--------------------|--------|
| itération du code (`SCR-R9`) | correctif libre sur trois systèmes et deux architectures ; seuils publiés | `bench/iteration-code-de-jeu` | 009 |
| changement de disposition (`CL-18`) | relance avec l'état gardé, migration des fichiers | `prep-etat-recharge` | 009 |
| boucle sans fin en livraison (`SCR-R2`) | sentinelle par système, active, trois étages, rapport | `prep-sentinelle` | 009 |
| contenu tiers (`CL-17`, `SCR-R3`) | WebAssembly, carburant déterministe, arrêt du mod seul, droits par commande | `prep-mods-*` | 010 |
| temps de jeu (`SCR-R6`, `SCR-R7`) | roue par pas, système qui dort, poignées typées, rejouées | `bench/code-de-jeu-minuteries` | 008 |
| composition (`CL-12`) | compositions de scène, aucune compilation | `bench/code-de-jeu-modeles` | 008 |
| sauvegarde (`SCR-R15`, `SCR-R16`) | écriture durable, version du jeu, squelette de migration généré | `prep-sauvegarde-fond` | 011 |
| caméra | ressort critique sans zone, collision en lots, lecture au dernier instant | `prep-camera-collision` | 011 |
| capacités (`SCR-R20`) | tout dans la photo, un seul retour en arrière avec le mouvement | `solo_equals_two_linked_tracks_with_abilities_and_movement` | 012 |
| mécaniques (`SCR-R19`) | modules d'une même forme, mêmes commandes, même sauvegarde | `<module>_off_costs_nothing` | 012 |
| pilotage | tout par commande, terminal, MCP, UTCP | C-8 | 013 |

### Décisions appliquées, à la lettre

| Décision | Ce qu'elle impose | Où ce design la tient |
|----------|-------------------|-----------------------|
| DEC-010 | ni script visuel ni langage embarqué ; tout en Rust | parties 008, 012 (conditions en données typées, pas de langage) |
| DEC-136 | tout est multijoueur ; l'autorité est rejouée | minuteries, reprises, capacités, inventaire, quêtes : composants ou ressources `predicted` ; aucun test « en réseau ou non » |
| DEC-203 | trois couches ; `subsecond` ; mods WebAssembly ; jeu livré statique | parties 009 et 010 ; `code_reload` de marque `development` |
| DEC-204 | panique attrapée par système, suspendue, signalée | partie 009, §3.21 (existant dans l'ordonnanceur, réemployé) |
| DEC-205 | `entrées`, `caméra`, `sauvegarde` pris par défaut ; `inventaire`, `dialogue`, `quête`, `capacités` éteints | partie 008, §3.2 |
| DEC-206 | ressort amorti ; XAG 107 ; dialogues sans langage ; format à nous, Yarn facultatif | parties 011, 012 |
| DEC-300 | sauvegarde jamais détruite, version du jeu dans le fichier ; commandes du joueur par liste | partie 011 ; `project.bundle.player_commands` de 023 réemployé |
| DEC-343 | mods interprétés sur Mac | partie 010, §3.34 |
| DEC-350 | mods compilés à la volée : réglage éteint par défaut | partie 010, §3.34 (`mods.execution`) |
| DEC-352 | trois plafonds ; poignées typées ; modèles en données ; registre lu par l'éditeur ; un module d'entrées ; champs marqués ; sentinelle | parties 008 à 011 |
| DEC-353 | carburant, époque en filet ; aucun état propre d'un mod ; aucune zone d'écran ; interpréteur par banc (tranché par DEC-361 : Wasmi 2, Pulley en repli) ; WIT ; squelette de migration généré ; WebAssembly interprété sur iPhone en développement | parties 009, 010, 011 |
| DEC-359 | crate-frontière minimale pour le correctif (écart à T-JEU-2 accordé) ; mods actifs dans les mondes qui prédisent ; `dioxus-devtools` en développement seulement | parties 009 (§3.15), 010 (§3.33), 014 (§10) |
| DEC-360 | le domaine `camera.*` au module de jeu de ce design ; 024 passe à `camera_effects.*` | partie 011 ; plus de conflit (D-4) |
| DEC-361 | Wasmi 2 sur les cibles sans compilation à la volée ; composant WIT gardé, ABI canonique réduite sur Wasmi ; Pulley en repli ; carburant seul | partie 010, §3.31, §3.34 |

## Ce qui existe déjà et que ce design réutilise

Lu le 2026-12-18 dans les designs validés et dans `crates/`. Aucun de ces éléments n'est réécrit,
copié ni enveloppé. Ce design les appelle.

| Élément | Où il vit | Ce que ce design en fait |
|---------|-----------|--------------------------|
| systèmes, accès déclarés, graphe du pas | `t3dd_ecs` (`SystemDecl`, `SystemNeed`), `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9 | le code de jeu **est** fait de systèmes ; aucun autre modèle d'exécution |
| réveil d'un système à un pas ou après une durée | `t3dd_ecs::WakeAt` (`crates/t3dd_ecs/src/stage/need.rs`) | le système des minuteries dort jusqu'à la prochaine échéance |
| événements par pas, sans allocation | `t3dd_ecs::{Event, EventInbox, EventOutbox}`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10 | événements d'autorité de toutes les mécaniques ; aucun bus neuf |
| liens entre entités, index inverse | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.18 (`relation`, `Related<R>`) | conteneurs d'inventaire, participants d'un dialogue |
| photo de pas, retour en arrière, ressources `predicted` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2, `crates/t3dd_ecs/src/rollback/` | minuteries, reprises, attributs, effets, quêtes : rejoués sans mécanisme propre |
| empreintes d'état | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.16 (`fingerprint`) | points de contrôle des tests de jeu |
| regel des types par nom stable | `World::rekey`, `world.types.reload`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.6 | appelé par le rechargeur après un correctif qui ajoute des types |
| photo complète sous l'option `full-photo` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.6 | photo de rechargement |
| crochet d'échange du code entre deux pas | `t3dd_frame::service::{CodeSwap, ServiceHook::CodeSwap, SwapReport}`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 point 5 | `CodeReloader` l'implémente ; plafonds `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille` (existants) |
| caméra et visée lues au dernier instant | `LatePresented` (`t3dd_frame::publish`), `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12, §3.17 point 6 | la caméra de jeu y écrit ; la visée part en commande datée |
| contrat des modules : `declare` rejouable, `stop` rend tout, `reloadable`, `LoadFingerprint` | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 5, `t3dd_module` | le rechargeur s'y appuie sans rien ajouter |
| types d'extension `ExtensionApiRange`, `ExtensionTrust::IsolatedWasm` | `t3dd_base`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16 point 6 | la version de l'interface des mods et des extensions isolées de l'éditeur (DEC-209) |
| panique attrapée par lot de système, nœud suspendu | `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24 point 1, réglage `task.panic.on_system`, sujet `task.system_suspended`, commande `task.system.resume` | la réponse de DEC-204 ; la sentinelle réemploie la même suspension |
| minuteurs de l'hôte | `t3dd_tasks::{TimerSpec, TimerHandle}` (`crates/t3dd_tasks/src/timer.rs`) | réveil de la sentinelle et compteur d'époque des mods ; **jamais** pour le temps de jeu (horloge réelle, hors photo) |
| bande de fond, tâches bloquantes de service | `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24 point 3 | travaux longs du jeu, écriture des sauvegardes |
| compositions, variantes, surcharges | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9, `t3dd_scene` | les modèles d'objets (DEC-352) |
| migration par type et par version, même pas pour fichier et mémoire | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.5, §3.22.5 (`SourceTree::from_world_saved`) | relance avec état gardé ; migration des sauvegardes |
| sauvegarde de partie, format `t3dd.save.v1`, photo bornée, fichiers d'or, refus du futur | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6 | le module `save` y ajoute emplacements, en-tête, commandes, stockages |
| écriture durable et copies gardées | `t3dd_command::persist` (`replace_files`, `PersistCtx`, `backup.*`), `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 | toute écriture de ce design |
| interface de stockage | `StorageBackend`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7 ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.8 | stockages de sauvegarde par plateforme |
| commandes de jeu datées, estampillées, joueurs, liaisons | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16 (`play.*`) | toute action en jeu de ce design est une commande de ce type |
| script de test `t3dd.script.v1` avec points de contrôle | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.5 | **le** format de test de jeu ; banc `prep-rejeu-jeu` |
| commandes d'un module rechargé, `CommandRef` par nom | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.4 | rien à ajouter |
| carte d'entrées, gestes, profils de source, remappage par commandes, XAG 107 | `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.10 (validé), `t3dd_input` | le module d'entrées de DEC-352 ; ce design ne crée que le lien profil ↔ joueur que P2 lui renvoie |
| réglages du joueur, profils `setting.user.create`, écriture par `persist` | `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§3.4, partie 168) | remappage durable (EX-33) |
| personnage rapide et simulé, état prédit, une action datée par pas | 027 §3.13 (`CharacterState`, `CharacterSteer`) | le contrôleur de jeu écrit l'intention ; il ne refait pas le mouvement |
| requêtes en lots sur l'instantané publié | 027 §3.8.5 (ligne caméra, T-JEU-14) | collision de la caméra |
| événements de contact par pas, triés par paire | 027 §3.9 | déclencheurs de quêtes et de capacités |
| courbes à clés | `t3dd_scene` (DEC-349) | chronologies de jeu (EX-7) |
| liaisons typées de l'interface | `016-interface-en-jeu` (T-UI-1) | EX-8 |
| commande de production, profils `game-release` et `web-release`, dossier des mods, droit d'Apple, veilleur de plantage | 023 (`t3dd_bundle`, `t3dd_crash`) | les mods lus de `<data_folder>/mods/` ; le rapport de la sentinelle écrit par le veilleur |
| liste des modules générée, manifeste d'un module de jeu | `t3dd_project` (`generate.rs`, `game_manifest.rs`) | l'hôte de développement monolithique en est une variante (partie 009, §3.16) |
| tirage aléatoire à compteur (Philox) | `t3dd_math` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | aléa déterministe des mods et du butin |
| noms internés | `t3dd_collections` | étiquettes de jeu |
| hachage BLAKE3 | `t3dd_collections::ContentHash`, `blake3` au manifeste | empreinte d'un module de mod |
| crates de mécanique attendues | `MECHANIC_CRATES` (`tools/conformity/src/maintainer_rules.rs` ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` décision 005) | noms imposés : `t3dd_camera`, `t3dd_save`, `t3dd_inventory`, `t3dd_dialogue`, `t3dd_quest`, `t3dd_ability` |
| crates vides du plan | `t3dd_game`, `t3dd_hot_reload`, `t3dd_wasm_host` (`tools/crates.tsv`) | remplies par ce design |
| `wasmtime` au manifeste | `Cargo.toml` racine (`wasmtime = "50"`) | montée à `51` demandée (partie 014, §10) |

Recherche de doublons faite le 2026-12-18 : chaque nom neuf de ce design a été cherché dans
`crates/` et `docs/specs/` (`grep -rlw`, hors du dossier de ce design). Seul `AttributeSet` existait déjà
(dans `t3dd_geometry`) : ce design nomme donc le sien `GameAttributes`. Le domaine de commandes `camera`
appartient au module de jeu de ce design ; DEC-360 l'a tranché, et 024 a pris `camera_effects.*` pour ses
effets d'objectif : aucun conflit ne reste. Le nom `TimerHandle` existe dans `t3dd_tasks` (minuteurs de l'hôte) : la poignée de jeu
s'appelle donc `GameTimer`, et le §3.5 de la partie 008 dit pourquoi les deux ne se confondent pas.
Quatre autres noms d'abord choisis existaient : `Models` (trait de `t3dd_controls`), `OnStop` (type de
`t3dd_cli`), `LayerKind` (design de l'animation, 019) et `Container` (mot des designs du GPU) ; ce
design prend donc `ModelSpawner`, `ModStopRule`, `CameraLayerKind` et `ItemContainer`. Trois autres
existent aussi : `TimerSpec` (`crates/t3dd_tasks/src/timer.rs`), `PreparedModule`
(`crates/t3dd_module/src/contract.rs`) et `SaveError` (`crates/t3dd_scene/src/save/error.rs`) ; ce design
prend `StepTimerSpec`, `PreparedMod` et `SlotError` (qui enveloppe `SaveError` sans le redéfinir).

| Nom neuf | Sorte | Résultat de la recherche |
|----------|-------|--------------------------|
| `GameTimer`, `GameTimerTable`, `StepTimers`, `StepTimerSpec`, `CatchUp` | types de `t3dd_game` | absents |
| `ResumeKey`, `ResumeDecl`, `ResumeId`, `ResumeBytes`, `Resumes`, `Resumed`, `ResumeFired`, `resume_key!` | types et macro de `t3dd_game` | absents |
| `ModelRef`, `ModelSpawner`, `PendingInstance`, `ConstructionDepth` | types de `t3dd_game` | absents |
| `GameJobs`, `GameJobDecl`, `GameJobHandle`, `PlayerScoped` | types de `t3dd_game` | absents |
| `ConditionProgram`, `ConditionSourceDecl`, `PredicateDecl`, `ConditionView` | types de `t3dd_game` | absents |
| `IntentMemory`, `SystemWatch`, `WatchStage`, `WatchSlot`, `GameApiCatalog`, `GameError` | types de `t3dd_game` et de `t3dd_tasks` (D-2) | absents |
| `CodeReloader`, `ReloadPath`, `ReloadReport`, `RestartSnapshot` | types de `t3dd_hot_reload` | absents |
| `PreparedMod`, `IsolatedRuntime`, `ModHost`, `ModManifest`, `ModCaps`, `ModId`, `ModState`, `ModStopReason`, `ModOwned`, `ModStopRule`, `ModExecution`, `ModInterpreter` | types de `t3dd_wasm_host` | absents |
| `CameraRig`, `CameraLayer`, `CameraLayerKind`, `DampedSpring` | types de `t3dd_camera` | absents |
| `SaveSlot`, `SaveHeader`, `SaveStore`, `SlotError` | types de `t3dd_save` | absents |
| `ItemDef`, `ItemStack`, `ItemContainer`, `InContainer` | types de `t3dd_inventory` | absents ; `Container` seul paraît dans des designs du GPU, d'où `ItemContainer` |
| `GameAttributes`, `AttributeDecl`, `StageOp`, `ModifierStack`, `ActiveEffects`, `EffectDef`, `AbilityDef`, `GameTag`, `GameTagSet` | types de `t3dd_ability` | absents |
| `DialogueGraph`, `DialogueRun`, `QuestGraph`, `QuestProgress` | types de `t3dd_dialogue`, `t3dd_quest` | absents |
| `t3dd_mod_guest`, `t3dd_code_patch_bridge` | crates neuves | absentes de `crates/` et de `tools/crates.tsv` |
| `t3dd_camera`, `t3dd_save`, `t3dd_inventory`, `t3dd_ability`, `t3dd_dialogue`, `t3dd_quest` | crates neuves | **noms imposés** par `MECHANIC_CRATES` ; aucune crate de ce nom n'existe encore |
| modules `game`, `mods` | modules | absents de l'annuaire ; `game` n'est employé que comme préfixe de noms stables d'essai dans `t3dd_ecs/tests` (`game.health`), sans module : aucun conflit de domaine |
| modules `camera`, `save`, `inventory`, `dialogue`, `quest`, `ability`, `code_reload` | modules | **réservés** à ce design par `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 |
| domaines `game.*`, `code_reload.*`, `mods.*`, `save.*`, `inventory.*`, `ability.*`, `dialogue.*`, `quest.*` | commandes, réglages, sujets | aucune commande ni aucun réglage de ces domaines n'existe |
| domaine `camera.*` | commandes, réglages | au module `camera` de ce design (DEC-360) ; les effets d'objectif de 024 sont sous `camera_effects.*` |
| `game.instance.create` | commande | absente ; `scene.instance.*` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) vise une instance dans un **document**, pas une création en jeu : les deux ne se recouvrent pas |

## Qui possède quoi

| Sujet | Propriétaire | Ce design |
|-------|--------------|-----------|
| systèmes, événements, liens, photo, retour en arrière, empreintes, regel | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`t3dd_ecs`) | l'emploie ; une demande D-1 |
| crochet d'échange, plafonds de la pause, présentation tardive | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`t3dd_frame`) | l'emploie |
| panique d'un système, suspension, bande de fond, minuteurs de l'hôte | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`t3dd_tasks`) | l'emploie ; une demande D-2 (cases de veille) |
| contrat des modules, empreinte de chargement, types d'extension | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`t3dd_module`, `t3dd_base`) | l'emploie |
| commandes, `persist`, stockage, script de test, joueurs | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`t3dd_command`) | l'emploie |
| format des scènes et des sauvegardes, migrations, compositions | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`t3dd_scene`) | l'emploie ; une demande D-5 (en-tête `[save]`) |
| carte d'entrées, gestes, remappage | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (`t3dd_input`) | l'emploie ; possède le lien profil ↔ joueur que P2 lui renvoie |
| mouvement du personnage | 027 (`t3dd_physics_character`) | l'emploie |
| écrans et liaisons | 016 (`t3dd_ui`) | renvoi |
| jeu livré, dossier des mods, veilleur de plantage | 023 (`t3dd_bundle`, `t3dd_crash`) | l'emploie ; `report_hang` déjà accordé par 023 (D-3) |
| **API de jeu** : minuteries, reprises, services par joueur, modèles en jeu, passe de construction, travaux, contrats, conditions, sentinelle, lien profil ↔ joueur, mémoire d'intention, catalogue | **ce design** | `t3dd_game`, module `game` |
| **rechargement du code** | **ce design** | `t3dd_hot_reload`, module `code_reload` |
| **mods** | **ce design** | `t3dd_wasm_host` (module `mods`), `t3dd_mod_guest` (côté auteur de mod) |
| **caméra de jeu** | **ce design** | `t3dd_camera`, module `camera` |
| **sauvegarde** : emplacements, en-tête, stockages, squelette de migration | **ce design** | `t3dd_save`, module `save` |
| **inventaire, capacités, dialogues, quêtes** | **ce design** | `t3dd_inventory`, `t3dd_ability`, `t3dd_dialogue`, `t3dd_quest` |
| effets de caméra (objectif, flou, grain) | 024 (`t3dd_camera_effects`) | aucun ; domaines séparés par DEC-360 (`camera.*` ici, `camera_effects.*` à 024) |

## Demandes aux autres designs

Chaque demande s'écrit comme une précision dans le texte du design visé, par le lot nommé, sans
retirer de promesse (DEC-264, DEC-322).

| # | Design visé | Demande | Pourquoi | Lot qui la porte |
|---|-------------|---------|----------|------------------|
| D-1 | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§3.9, `t3dd_ecs_macros`) | sous l'option `hot` de `t3dd_ecs` (jamais dans un jeu livré : `dev.shipped_build.check`), l'expansion de `#[system]` passe l'appel du corps par `t3dd_ecs::__support::hot_call(|| corps)`, qui appelle `subsecond::call` ; sans l'option, l'appel est direct et le code identique | un correctif binaire ne s'applique qu'aux appels routés par la table de sauts (doc de `subsecond` 0.7.10, « How it works ») | `code-de-jeu-rechargement-correctif` |
| D-2 | `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (§3.24) | une **case de veille** par worker de frame (`WatchSlot` : rang du nœud, pas, instant de début du lot, 16 octets alignés), écrite par deux écritures atomiques au début et à la fin de chaque lot de système ; lecture `Scheduler::watch_slots()` sans verrou ; `Scheduler::suspend_node(rank)` qui prend le chemin de la suspension d'une panique ; un drapeau de déclaration `SystemDecl::long_running` (dans `crates/t3dd_ecs/src/stage/decl.rs`, donc une précision aussi au texte d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) | la sentinelle nomme le système, pas le fil (DEC-352) ; aucun battement par fil (T-NON-11 vise l'ordonnancement par battement) | `code-de-jeu-sentinelle` |
| D-3 | 023 (`t3dd_crash`) | **renvoi, déjà accordé** : `t3dd_crash::report_hang(&HangContext) -> Result<ReportId, EngineError>` (023, partie 026, table des demandes reçues ; partie 031, §4.2) : minidump de tous les fils sans arrêter le jeu, avec système, pas, dernières commandes | rapport de l'étage 3 de la sentinelle, écrit par un autre processus | lot `jeu-livre-plantage` de 023 ; appelé par `code-de-jeu-sentinelle` |
| D-4 | 024 (`t3dd_camera_effects`) | **tenue, rien à demander** : DEC-360 donne `camera.*` au module de jeu de ce design ; 024 a pris `camera_effects.*` | « le domaine d'un module est son nom » (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3) | — |
| D-5 | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.22.6) | la table d'en-tête réservée `[save]` du format `t3dd.save.v1` : `game_version` (texte), `game_build` (empreinte de construction), `slot` (texte), `step` (u64), `play_time_ms` (u64), `migrations` (liste des versions de schéma traversées) ; gardée par un lecteur qui ne la connaît pas | DEC-300 point 4 ; EX-24 ; le format appartient à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `code-de-jeu-sauvegarde` |
| D-6 | 023 (`t3dd_wasm_host` cité en D-9 de 023) | **accordée, précisée par DEC-361** : D-9 de 023 est tenue ici (interprétation par défaut sous Apple, iOS et consoles, par Wasmi 2, Pulley en repli ; `mods.execution` ; cache en `<cache>/<data_folder>/mods/`) | réponse | `code-de-jeu-mods-hote` |
| D-7 | P6 (le module `world` et ses écarts de cellule) | la lecture d'un écart de cellule passe par le pas de migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` **à son premier chargement** (migration paresseuse par cellule) | technique publique (DataFixerUpper, MIT) : morceau converti à son premier chargement | lot du module `world` |
| D-8 | 018 (registre et préparation des assets) | une sorte d'asset cuit `model` : la forme résolue d'une composition (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.17), aplatie en colonnes par type, avec l'identifiant d'origine de chaque objet, prête pour un lot de création ; recette, empreinte et rechargement par poignée comme les autres sortes | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9 laisse « composition cuite » à P4 ; la création en jeu d'un jeu livré n'a pas de document (partie 008, §3.7) | `code-de-jeu-modeles-construction` (chemin livré) ; lot de 018 qui écrit les sortes |
| D-9 | `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (§3.10, `t3dd_input`) | (a) une fonction publique `InputModule::link_profile(player, profile)` que le module `game` appelle, qui remplace la règle provisoire « un seul joueur, un seul profil » ; (b) au chargement, une ligne du joueur qui vise une commande disparue ou d'un autre genre est **gardée** dans le réglage, non appliquée, listée (`input.row.list {orphaned: true}`) et signalée, au lieu d'être refusée avec la carte effective | P2 renvoie le lien au module des joueurs de P7 ; EX-26 (le remappage survit à une mise à jour) | `code-de-jeu-travaux-services` (a) ; `code-de-jeu-entrees` (b) |

## Brevets

DEC-332 : on n'emploie jamais une technique brevetée ; on peut s'en inspirer pour faire mieux par
une autre voie. Les revendications 1 ci-dessous ont été lues sur Google Patents (le
2026-12-18). Aucun avis juridique : la colonne « notre voie » dit ce que nous faisons, pas un verdict.

| Brevet | Revendication 1, en mots simples | Notre voie, autre | Où |
|--------|----------------------------------|-------------------|----|
| US 11,508,116 B2 (caméra) | une zone douce autour d'une zone cible à l'écran ; hors d'elle, une vitesse de suivi qui dépend de la distance | **aucune zone d'écran** ; un ressort amorti critique agit sur l'écart dans l'espace du monde, sans bande ni seuil (DEC-353) ; le cadrage ne lit jamais une position à l'écran | partie 011, §3.44 |
| CA 3056269 C, US 2018/0276874 A1 | zone douce et zone dure, temps de suivi selon l'écart | même voie | idem |
| US 11,468,626 B2 (même famille) | **non lu** (page sans réponse) | même voie, qui n'emploie aucune zone : elle ne dépend pas de ce texte | idem |
| US 9,327,191 B2 | bascule **automatique** entre deux vues quand le repère de visée recouvre le personnage | aucune bascule automatique de vue ; une couche de caméra change par un geste du joueur ou une règle écrite du jeu ; le moteur ne teste jamais un recouvrement à l'écran | partie 011, §3.45 |
| US 11,847,433 B2 (rechargement) | sous débogueur, choix du mode selon l'état de suspension ; affichage de l'état de deux versions | le rechargement ne dépend d'aucun débogueur ni d'un état de suspension ; une seule version vit (l'état est dans le monde) ; aucun outil ne montre deux versions | partie 009, §3.15 |
| US 11,249,879 B2 | instantanés de conteneurs, service de capture | aucun conteneur ; la photo de pas de l'ECS | partie 009 |
| US 8,517,839 B2 (sauvegarde) | captures liées à l'état, **affichées avec l'écran du jeu pendant l'exécution** | la vignette d'un emplacement n'est jamais posée sur le jeu qui tourne ; le choix d'une partie se fait dans un écran qui remplace la vue du jeu (pause de la piste) | partie 011, §3.52 |
| US 2021/0038983 A1 (jeu en nuage) | état pris à un point non prévu d'une instance de jeu hébergée | aucune prise d'état à un point non prévu : une sauvegarde est la photo d'une frontière de pas ; aucun service de jeu hébergé ici (DEC-137) | partie 011, §3.48 |
| US 9,700,796 B2 (progression de capacités) | non lu | le module de capacités n'a **aucune** progression ; un projet qui en veut une l'écrit, après lecture | partie 012, §3.57 |
| familles « attributs de personnage » (US 8,172,656…) | tables statiques, dynamiques et « méta », avec entraînement | attribut = valeur de base + étages déclarés ; aucune table méta ni entraînement | partie 012, §3.57 |
| US 6,811,490 B2, US 5,971,856 A, US 7,470,195 B1 | **expirés** | libres | — |

Rien n'a été trouvé sur les modificateurs d'effets ni sur le rejeu de tests (une recherche ne prouve
pas l'absence). La relecture par un conseil reste demandée par DEC-206 avant
toute vente ; elle ne bloque aucun lot de ce design, aucune voie retenue ne suivant une
revendication lue.

| Sujet | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| Caméra | ressort amorti dans le monde, couches sans bascule automatique | aucune voie de brevet empruntée ; un cadrage lisse sans seuil visible | `prep-camera-collision` ; `camera_has_no_screen_zone` |
