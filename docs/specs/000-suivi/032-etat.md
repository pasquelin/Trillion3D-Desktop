# État du projet

> À lire avant toute action. À mettre à jour à la fin de chaque étape, par un seul agent à
> la fois. Dernière mise à jour : 2026-11-27 (lots) ; 2026-11-19 (**P1 : les huit designs sont VALIDÉS par le
> mainteneur (DEC-225), sans attendre leurs bancs (DEC-223, DEC-224) ; le code de P1 démarre
> après la série de mesures de nuit, lancée par l'agent ; la conduite se fait dans Claude Code, et l'agent
> qui conduit lance lui-même la relecture complète** ; **P0 accepté par le mainteneur, porte
> STOP-P0 franchie, DEC-091** ; branche `develop` pour le développement, `main` pour la CI,
> DEC-089 ; en l'absence du mainteneur, pas de question, DEC-090 ; relecture complète de
> chaque livraison, DEC-078 ; agent conducteur autonome, DEC-079 ; performances prioritaires
> dans la relecture, DEC-080 ; `unsafe` seulement si l'on ne peut pas faire autrement, après
> recherche sur le web, DEC-083 ; modèles des sous-agents, DEC-084 ; tout gain compte, plus
> de seuil entre deux options mesurées, DEC-130 ; rien ne traîne sur la machine, DEC-131 ;
> la machine du mainteneur n'est pas une référence, DEC-148).

> **L'ordre de travail est `docs/specs/A-FAIRE-DANS-L-ORDRE.md`** (règle du mainteneur du 2026-12-18) : la première case non cochée d'abord, rien d'autre.

## Où en est le projet, en bref (mis en tête le 2026-12-15)

Résumé de lecture rapide, écrit le 2026-12-15 à partir des entrées intactes citées (elles sont dans les parties de la table plus bas) ; en cas de doute, c'est l'entrée qui fait foi. **Quand ce résumé ne dit plus le vrai, le refaire en tête, ne pas empiler.**

- **Où l'on code** : P1 (cœur) est en code, ses huit designs sont validés (DEC-225) ; le chemin de la première fenêtre (P2) est sorti (`exemple-L1`, `presentation-L1`, `fenetre-L1`) ; P3 est ouvert (DEC-316, le moteur 3D dans l'éditeur au plus vite ; `renderer.md` validé, DEC-317 ; premier lot de code du rendu 3D, `geometrie-L1`, fusionné) ; `shaders-et-pipelines.md` est validé par délégation (DEC-318).
- **Fusionnés dans `develop` le 2026-12-15** : `taches-pret-de-preparation`, `core-lancements-ponctuels`, `gpu-L6`, `P1-audit-macros` (aucun écart de build mesuré au repos), `pont-cout-ouverture`, `travail-de-fond-etat-apres-arret`, `core-porte-de-chargement`, `docs/doc-technique` (le manuel est `docs/help/en`), la série `doublons-*` ; amendements validés et versés : `commandes.md` 97, `reglages.md` 64, `render-graph.md` 3, `core.md` 100. Détail : `ETAT-archive/00-sortie-2026-12-15-p*.md`.
- **Ce qui part ensuite** (ordres écrits dans les entrées) : le lot de code de `commandes.md` 97 (après `commandes-L8`, `taches-pret-de-preparation`, `gpu-L6`, `calibreur-apercu`) ; `shader-L1` ; `preparation-estimation-gardee` ; `pont-ensembles-projection` ; `stockage-reponse-differee` ; `vulkan-L2`.
- **Défauts connus à corriger** (relevés au contrôle complet, hors des lots qui les ont vus) : `t3dd_tasks` `tests/switch.rs` `node_counters_allocate_nothing` (une allocation sous charge, lot `taches-allocation-sous-charge`), `t3dd_cli` `tests/terminal.rs` `ctrl_c_stops_the_tree_of_a_federated_call` (instable sous charge), `upload.rs` `a_failed_retire_never_refuses_a_reopening` (instable).
- **Règles vivantes** : le mainteneur s'absente par moments (DEC-090 : quand il est absent, pas de question, chaque choix est consigné) ; **aucune branche ni arbre inactif** (règle du mainteneur du 2026-12-15) ; la priorité est au code utilisable (ordre du 2026-12-13) ; chaque écart suivi reste dans « Où on en est » jusqu'à sa fermeture (DEC-266).
- **À faire par le mainteneur** : voir « En attente du mainteneur » (`ETAT/04-…`) et les choix de l'absence à relire (`ETAT/05-…`).

## Où écrire (règle de cet état)

Une entrée neuve s'écrit **ici, sous « Maintenant »** (en tête, une ligne par fait, avec le commit) ; ce qui est ouvert et déjà long se range dans `ETAT/01-maintenant-ouvert.md`, un écart suivi dans `ETAT/02-ou-on-en-est-ouvert.md` ; **une entrée close (lot fusionné, amendement validé et versé, écart fermé) se déplace, mot pour mot, dans la première partie de `docs/specs/000-suivi/ETAT-archive/`** et sa ligne disparaît de l'index ci-dessous. Rien ne se supprime : on déplace.

## Maintenant

(entrées neuves ici ; les entrées ouvertes plus anciennes sont dans `ETAT/01-maintenant-ouvert.md`)
- 2026-12-18, `gpu-pipelines-vie` **FUSIONNÉ** : la vie des pipelines natifs — la table pleine attend, et n'échoue que quand rien ne peut rendre de place ; réglage neuf `shader.prepare.retry_ms`, `shader.prepare.poll_ms` retiré ; dépendance `t3dd_shader` → `t3dd_tasks` acceptée ; relecture complète (cinq tours), conformité et `tools/check.sh` passés ; amendements gpu 78, gpu 80 et shaders-et-pipelines 004 validés par l'agent qui conduit (DEC-233). **Ouvert, BLOQUANT pour tout hôte qui installe `shader`** : le lot `porte-chargement-modules` (l'hôte appelle `mark_loading_done`, `renderer.md` amendement 4-3 ligne 5), à lancer.
- 2026-12-17, `ecs-L8c` **FUSIONNÉ** : le monde bouge — la démonstration de l'exemple devient un module du jeu, avec naissances et morts à chaque pas ; relecture complète (trois tours), conformité et `tools/check.sh` passés ; amendement ecs 83 validé par l'agent qui conduit (DEC-233). Exceptions de fichiers acceptées : `src/lib.rs` et le manifeste de l'exemple, `tests/world_demo.rs`, `crates/t3dd_project/src/generate.rs`, `crates/t3dd_ecs/src/commands/play.rs` (`holds`). Lots nommés, à inscrire au plan : **réglages d'un module en paramètre** (retire `demo.take_rules`) ; **destruction par liste hors nœud** ; **`PlayWorld::holds` mis en commun avec `World::has`**, après `ecs-L10a`. Ouvert : la question de l'arrêt local d'un monde `remote`. Le point 4 de l'amendement 83 (allocations pendant l'image sous naissances et morts) se ferme avec `frame-publication-sans-allocation`, prêt pour son contrôle complet.
- 2026-12-17, `scene-L5` **FUSIONNÉ** : les éditions de scène (documents, identités, plans et projections d'une édition, valeurs gardées) ; au contrôle complet, 12 littéraux nommés (`1dff1cce1`), et l'aide d'essai `wait_done` de `t3dd_metal_bridge` qui attend aussi le plancher des retours (essai `autoreleased_objects_end_with_their_call` instable sous charge depuis `gpu-L5`, signalé par la session des doublons, `a26bb75eb`) ; relecture complète, conformité et `tools/check.sh` passés ; amendements scene 29, ecs 80, commandes 114, 115 et 116 validés par l'agent qui conduit (DEC-233). **Écart suivi** : aucun essai du `HalfDone` d'un geste qui continue (aucun double possible sur `Document` sans aide d'essai dans le livré) ; porteurs `scene-L5b` (après `commandes-L14`, fusionné) et `scene-L7` ; `commandes-reprise-lue` reste au plan (commandes 113 point 6).
- 2026-12-17, `frame-L6b` **FUSIONNÉ** : le contrôle de la boucle d'images (pause, pas à pas et reprise d'une piste et d'un groupe), l'historique des images et des pas (et des quotas), les attentes sur un sujet, les réglages restants ; au contrôle complet, 33 littéraux nommés ou rattachés à leur réglage (`a56db5d06`) ; relecture complète, conformité et `tools/check.sh` passés ; amendements frame 65, 66, 67, 69, commandes 112, 118, 119, 120 et core 115 validés par l'agent qui conduit (DEC-233). **Lots inscrits** : `facade-groupes-de-pistes` (frame 69 point 14 : la variante S0 posée par la façade, la pause de l'hôte par la table ; `t3dd_engine/src/run/source.rs`, `t3dd_frame` `cycle/hold.rs`, `track/table.rs`) ; `frame-images-sautees` (P3, `frame.image_skipped`). **Écarts suivis** : `CpuInterpolation::read_track_copy` n'a pas encore d'appelant (seul lecteur de `snap_distance_m`) : porteur, l'hôte d'interpolation des images (`frame-calage-images`) ; le conducteur relance sans fin, à chaque cycle, un lot de service principal qui échoue à chaque fois (vu par l'essai B3) : à corriger par `facade-groupes-de-pistes`. `frame-L7` peut reprendre quand le monde de l'exemple bouge (`ecs-L8b-valeurs`) et l'amendement 70 tranché.
- 2026-12-17, `frame-L7` **arrêté avant le code** (ordre du mainteneur du jour : deux agents qui codent en permanence, quatre pendant une relecture complète) : `frame.md` amendement 70 en brouillon, versé dans `develop` (`972fda2f4`), à valider par l'agent qui conduit. Trois blocages : l'étage de sortie d'essai n'a aucun chemin vers le programme ni vers ses essais (proposition : le module du jeu de l'exemple, `core.md` amendement 56, et une bibliothèque pour l'exemple ; fichiers de `core-L7b`) ; le lot attend `frame-L6b` (rejeu des valeurs de pas, `frame.fingerprint.every_ticks`) ; le monde de l'exemple est vide jusqu'à `ecs-L8b-valeurs` (`world_demo`, `entity.move`). Reprise depuis `develop` une fois ces points réglés ; branche et arbre supprimés. Remplacé par `ecs-L10a` (V20, chaîne de la boucle d'image).
- 2026-12-17, `gpu-L5` **FUSIONNÉ** : le vérificateur strict — le suivi s'allume à une limite d'image, ses réservations suivent l'usage (pages données à l'écriture, `t3dd_alloc::zeroed_u32` au socle) au lieu de la capacité, et un refus de mémoire rend ce qu'il avait pris (état `refused` dans `gpu.validate.status`) ; au contrôle complet, une phrase donnée à chacun des rangs fixes des faits d'un emplacement (`882da3419`) ; relecture complète, conformité et `tools/check.sh` passés ; amendements gpu 76, 77, 79 et core 116 validés par l'agent qui conduit (DEC-233).

- 2026-12-17, `shader-L1` **FUSIONNÉ** : le module des shaders (préparation des pipelines au chargement, paquets signés, inventaire, pipelines imprévus, rechargement) ; au contrôle complet, ses réglages `shader.*` rangés sur la page « Rendu » de la fenêtre de configuration et un lien de documentation vers un élément privé retiré (`8b8c8b7b4`) ; relecture complète, conformité et `tools/check.sh` passés ; amendements shaders 3, gpu 78, core 112 et 114 validés par l'agent qui conduit (DEC-233). **Lots inscrits** : `gpu-pipelines-vie` (gpu 78 : réveil à la fin d'une création, destruction d'un pipeline), `shader-portees` (shaders 3 point 30 (d) : la portée `reconfigure`, après la scène du rendu), `module-dossier-du-projet` (core 114, P2, le socle des modules), puis `shader-dossier-du-projet` (core 114 : `shader.package.dir` vide lu dans la sortie de la préparation du projet ; dépend du précédent). **Choix DEC-090** (mainteneur absent) : une création de pipeline après le chargement (`creates_after_load`) n'est admise que sur un hôte de développement, ou sous la politique `background` ou `wait_offline` ; ailleurs, `shader.prepare.run` est refusé par son nom (`shader.prepare_after_load`) et une demande imprévue reçoit la dernière matière neutre faite de son emplacement, sans création — la règle des moteurs qui préparent tout au chargement pour ne jamais saccader en jeu. Suite : réunir dans le socle l'histogramme log-linéaire en double de `t3dd_shader/src/durations.rs` et `t3dd_frame/src/conductor/waiter.rs`.
- 2026-12-17, `commandes-L14` **FUSIONNÉ** : l'état du propriétaire de la frontière, la réponse gardée par un gestionnaire, l'attente sur des sujets ; essai mis à jour pour core 111 point 1 (`e976c2495`) et essai de l7b_host rendu indépendant de la charge (`db77dbcae`) ; relecture complète, conformité et `tools/check.sh` passés ; amendement commandes 111 validé par l'agent qui conduit (DEC-233). `frame-L6b`, qui le contient, peut recevoir develop et passer son contrôle complet.
- 2026-12-17, `gpu-L5` : l'étape `bridge-alloc` refusait l'ouverture (41 ms contre 6 ms aux réglages bas : l'état du vérificateur strict, 368 Mo écrits d'avance aux défauts) ; corrigé sur la branche (`b02c09fa3`, mémoire demandée à zéro, prise à la première vue d'un objet : 6,6 ms) ; la correction passe sa relecture, puis `bridge-alloc` se refait.
- 2026-12-17, `gpu-L7` **FUSIONNÉ** : le temps de la carte (étalonnage sur l'horloge du moteur, historiques des temps de présentation et des portées, `gpu.timing.get` par pages bornées par `command.list_limit` — décision DEC-090 de l'agent qui conduit, mainteneur absent —, `history_ms` et `history_images` pris aussitôt) ; amendements gpu 75, frame 68 et core 111 validés par l'agent qui conduit (DEC-233) ; `tools/check.sh` complet passé (l'étape `clippy-all-features`, coupée par un arrêt extérieur, refaite seule ; verrous des bancs réécrits). Restent ailleurs : `gpu.surface.final_copy` et les trois réglages `upload_ring` attendent un rechargement jamais dit (lot gpu à nommer) ; `presenter.rs` de l'éditeur garde 128 places en dur au lieu de `gpu.timing.history_images`.
- 2026-12-17, `ecs-L8b` (premier temps) **FUSIONNÉ** : la table des règles des liens, ce qu'écrit une piste en pause est dit, `world.status` et `world.event.list`, `ChangedSincePrepared` ; contrôle des valeurs en dur corrigé (constante nommée) et essai de la fenêtre tardive rendu indépendant de la machine (`5ea986fd2`, 60 sur 60 sous charge) ; amendement ecs 79 validé par l'agent qui conduit (DEC-233) ; `tools/check.sh` complet passé.
- 2026-12-17, nuit : le dossier du conducteur dans le scratchpad a été effacé vers 05:50 (cause non trouvée ; les agents disent ne pas l'avoir fait) ; ses notes vivent maintenant hors du dépôt, dans le dossier de projet de Claude ; le journal du premier contrôle complet de `commandes-L14` est perdu (échec, étape inconnue, probablement les essais) : contrôle relancé.
- 2026-12-16, `editeur-lien` **FUSIONNÉ** (`0f38ab3df`) : le pas 3 de l'éditeur, le moteur dans le processus de l'éditeur (registre partagé, piste principale tenue par la fenêtre, lignes des modules de lien montrées appliquées, rafales bornées par `editor.engine_host.close_boundaries`) ; relecture complète, conformité et `tools/check.sh` passés ; amendements editeur 28 et core 110 validés par l'agent qui conduit (DEC-233). Le pas 4 (`editeur-sans-fenetre`) peut partir ; `editeur-lien-suite` porte ce que 28 point 8 reporte.
- 2026-12-16 soir, ordre du mainteneur : « pourquoi je vois pas d'agent avancer sur les autres sujets ? » ; lancés en parallèle : `commandes-L14` (en relecture), `frame-L6b` (sur la branche de `commandes-L14`), `gpu-L5`, `gpu-L7`, `shader-L1`, `scene-L5`, `scene-L6` ; grille : estompe à 4 et 2 points (« petites grilles dans les moyens, moyennes dans les très grandes »).
- 2026-12-16, `frame-L5b` **FUSIONNÉ** : une piste dort jusqu'à l'échéance de ses systèmes dans chaque mode d'horloge (temps réel, au plus vite, source externe, pas variable, lockstep) ; `frame.idle.verify` dit pourquoi une partie n'a pas pu dormir (structure, événement, ressource écrite hors des systèmes) ; relecture complète (quatre tours), conformité et `tools/check.sh` passés ; amendements frame 63 et ecs 77 validés par l'agent qui conduit (DEC-233).
- 2026-12-16, `commandes-L13` **FUSIONNÉ** (`2227cd281`) : le changement de joueurs daté d'un groupe (dépôt sans allocation ni verrou, une ouverture de piste attend les dépôts et les prises en vol), la réponse gardée par `GateHost` ; relecture complète (cinq tours), conformité et `tools/check.sh` passés ; amendement commandes 108 validé par l'agent qui conduit (DEC-233). L'obligation de `frame-L9` (son crochet passe sa propre piste) est inscrite dans sa ligne du plan.
- 2026-12-16, vu par `frame-L5b`, à corriger par le lot des familles de `frame` : une piste qui a un système de famille ne dort jamais (`StepQuota` lit une ressource qui change à chaque pas) ; le pas de réouverture (ecs 77 point 7) est prêt pour ce jour-là.
- 2026-12-16, `commandes` 110 (b) : porté par `frame-L6b`, première étape.
- 2026-12-16, `graphe-compilation-de-fond` **FUSIONNÉ** (`d1424f796`) : le graphe de rendu compile ses formes en travail de fond, jamais dans une image (amendement render-graph 4) ; relecture complète, conformité et `tools/check.sh` passés. Deux défauts vus, à corriger par leurs lots : (1) `t3dd_gpu/src/pipeline/mod.rs:339`, `refused_post` tient `job_table_full` pour définitif alors que ce refus est temporaire (reprise après `retry_after_ms`) : lot du GPU ; (2) `t3dd_render_graph/src/graphs.rs:1553` (préexistant), `retried` recompile la forme en place après le refus d'une autre forme (compilation inutile) : prochain lot du graphe.
- 2026-12-16, défaut vu par `frame-L5b`, à corriger par le premier lot qui lie une rafale pour de vrai : `STEP_GRAPH` (`t3dd_ecs`), une seule table d'échéances pour toutes les variantes du modèle de pas d'un monde ; lier deux graphes de pas au même monde remplace la table du premier.
- 2026-12-15, `essais-sous-charge` **FUSIONNÉ** (`3f03d292a`) : les essais instables sous charge corrigés à leur cause (le transport par processus refuse un mot vers un fil de lecture parti ; un fil quitte la liste avant que sa place se lise libre ; à l'arrêt, chaque fournisseur est fermé puis attendu, `Registry::close_providers`, l'outil `t3dd` borné par ce qui reste de `cli.call_timeout_ms`) ; les fenêtres sans allocation seules dans leur programme (`harness = false`, `libtest-mimic`, le lanceur dans `t3dd_base`). `commandes.md` amendement 105 et `ordonnanceur.md` amendement 77 validés (DEC-233). Trois tours de relecture complète, conformité, contrôle complet vert sur develop repris avec `doublons-56`. Le compilateur Metal d'Apple (Metal Toolchain), disparu de Xcode, réinstallé ce jour (`xcodebuild -downloadComponent MetalToolchain`) : sans lui, le scellement des shaders d'essai échoue. Reste : l'essai `a_helper_never_raises_its_priority` (`l4_preparation`), qui échoue aussi sur develop sous forte charge (3 sur 20) — prochain lot du moteur ; le transport de fournisseur de l'éditeur, quand il existera, appellera `Registry::close_providers` à l'arrêt.
- 2026-12-15, `editeur-fichiers` (DEC-321) **FUSIONNÉ** (`2f6a72b52`) : l'éditeur ouvre un projet du disque, liste ses scènes, en ouvre une (Organiseur, vue provisoire), marque l'état modifié (onglet, en-tête, bouton rouge de macOS), enregistre hors des images par un fichier écrit à côté puis renommé (Cmd+S, Enregistrer sous, la question avant de fermer avec Enregistrer par défaut ; `ask_on_close` éteint enregistre, comme macOS), garde ce qu'il ne montre pas, et recharge le même monde ; un fichier hors du projet est refusé (`editor.outside_project`, spec §20.5). Commandes `editor.scene.open/.save/.save_as/.get`, `discard` ; réglages `editor.scene_file.*`. `editeur.md` amendement 27 validé (DEC-233). Trois tours de relecture complète, conformité et retouches, contrôle complet vert, essayé par le conducteur sur une vraie scène. Écart relevé : `scene-L6` et `scene-L7` ne sont pas sur develop, contrairement à DEC-321 ; l'éditeur passera aux commandes `scene.*` quand elles existeront, et `t3dd_scene` devra offrir de poser l'identité d'un document (amendement 27 point 11). Restent au pas 11 : sélection par la carte, manipulateurs, inspecteur tiré de la réflexion, enregistrement automatique et restauration, dernier niveau mémorisé, progression de l'écriture, nom de la scène dans le titre du système.
- 2026-12-16, `preparation-sous-charge` **FUSIONNÉ** (`1e3c5011b`) : la famine des fils de préparation sous charge corrigée à la cause : le jeu renouvelé naît sur un worker de service (par le fil qui part quand il n'y en a aucun), une seule naissance déposée à la fois, une demande gardée tant qu'une place manque ; un pas laissé à des fils plus bas que le service reçoit le service à la fin de chaque passe d'image, un seul mot lu quand rien n'est dû. `a_helper_never_raises_its_priority` ne tombe plus sous charge (0 sur 65, contre 3 sur 20). `ordonnanceur.md` amendement 81 validé (DEC-233). Quatre tours de relecture, conformité et retouches, contrôle complet vert. L'essai `t3dd_module` `depot_full_gives_the_value_back` trouvé bloqué 28 h : un reste d'un arbre ancien, non reproduit sur develop (30 passages).
- 2026-12-15, `editeur-grille-sans-bruit` **FUSIONNÉ** (`3c947c272`) : la grille du sol de la vue provisoire filtrée par un noyau doux (triangle de Quilez ; le cubique mesuré et écarté, +47 % de coût), le seuil ôté sans marche, la teinte moyenne écrite et éteinte par défaut ; bruit dans le temps −15/−31/−25 % (proche/moyen/loin), dans l'espace −51 % proche ; `editeur.md` amendement 26 validé (DEC-233). Reste : **la mesure du coût du sol au calme** (commande dans l'amendement 26 point 6), à faire par le conducteur ; un surcoût réel se corrige.
- 2026-12-15 : l'index des specs régénéré sur develop (`e2af13cc5`), périmé depuis la spec de l'herbe.

## Les ouvertes, en une ligne chacune (le texte entier est dans la partie dite)


**Maintenant** → [ETAT/01-maintenant-ouvert.md](033-etat-01-maintenant-ouvert.md)

- En cours :
- Doublons (ordre du mainteneur du 2026-12-07 : « je veux pas de doublons c'est une regles et si y a un doute on le verifie un agent doit …
- 2026-12-14, suivi de core-travail-de-fond (amendement 88 point 1, laissé faible) : refuser à la pose un travail indivisible quand il …
- 2026-12-14, à reprendre (signalé par la session des doublons) : (1) graphe-L1 déclare OutputEventWords (render_graph.event_words, …
- 2026-12-14, graphe-L1 après sa conformité (tête cc45ddc56) : à reprendre (G1 point 11 avec l'entrée Interactive et le lot …
- 2026-12-14, calibreur-apercu (tête e11ef86b1) : conformité reprise (vues qui attendent leur fenêtre dites et ramenables, segments tous …
- 2026-12-14 nuit, correction du conducteur sur la porte de P1 : la seconde conformité de renderer.md rappelle qu'une porte reste au …
- 2026-12-13 soir, ordre du mainteneur : « je veux que tu priorise le codage. je veux que le code avance le moteur et l'editeur qu'on puisse …
- 2026-12-13, promesse écrite et non codée relevée par l'architecte de l'amendement 94 : la copie sur disque du relevé des appels …
- 2026-12-13, décision du conducteur (DEC-090) sur la fédération : la promesse de B5 (commandes.md amendement 87) « le relevé des appels et …
- 2026-12-13, question pour le mainteneur à son retour (dépendance neuve) : sous Windows, lire les dossiers de la personne par l'interface du …
- 2026-12-13, défaut à fermer (relevé à la relecture de core-piste-du-programme) : un module qui déclare deux fois son propre code d'erreur …
- 2026-12-13, suivi du manuel de l'outillage (docs/help/en/tools/workspace-tools.md, tenu par outils-reglages-dev et lot/P1-audit-macros) : …
- 2026-12-13, suivi pour tools/hors-livre.tsv (étape shipped-build de lot/doublons-33-preuve-livre, autre session) : à la fusion du second de …
- 2026-12-13, défaut à fermer relevé par l'architecte des copies par projet : le fichier de réglages de la personne d'un hôte de …
- 2026-12-13, deux défauts relevés par l'architecte des demandes Q et R, à fermer : (1) copies gardées mêlées entre projets : le moteur range …
- 2026-12-13, écarts suivis venus de lot/commandes-appel-local (amendement 85 de commandes.md, brouillon) : (1) point 15 : le refus de …
- 2026-12-11 vers 8 h 05, lot/tasks-interrupteur-systemes FUSIONNÉ (6a805f291) : contrôle complet passé. Reste ouvert : (1) …
- 2026-12-10, vu par exemple-L1 (en relecture), à reprendre : (1) ImageSubmitted rempli entier (presentation.md amendement 18 accord 12) : le …
- Points ouverts, suite de doublons-14 (2026-12-11) : (1) un banc doit chiffrer le réveil perdu (ordonnanceur.md 58 point 9) : un cas de …
- ETAT archivé le 2026-12-07 (ordre du mainteneur : moins de tokens, aucune perte) : 568 Ko → 179 Ko, l'histoire close dans …
- Ouvert : écarts suivis des entrées ci-dessous (marqués « ouvert ») ; les 14 lots de l'audit (P1-audit-*, P2-audit-*) dont l'ordre est un …
- Règle des aides d'essai (levée d'un doute de lecture) : c'est celle des deux barrières, cfg(any(test, all(feature = "test-support", …

**Où on en est (écarts suivis)** → [ETAT/02-ou-on-en-est-ouvert.md](034-etat-02-ou-on-en-est-ouvert.md)

- 2026-12-05 : écart suivi, ouvert (core.md amendement 35 point 8 (e), M8 de sa conformité) : examples/p2-image-d-essai assemble ses parties …
- 2026-12-05 : écart suivi, ouvert (commandes.md §3.8, amendement 47 point 3 (c)) : les tranches d'une fin qui continue (again), placées …
- 2026-12-05 : écart suivi, ouvert (M2 de la conformité de metal-pont-copies) : les chiffres demandés au compte rendu par gpu.md amendement …
- 2026-12-05 : écart suivi, ouvert (récrit par gpu.md amendement 24 ligne 3) : gpu.adapter.name_bytes (gpu.md §9) non écrit et sans objet : …
- 2026-12-05 : écart suivi, ouvert : sous sa règle, une valeur de gpu.pools.max_per_queue réglée à la main réduit d'abord la borne des cases …
- 2026-12-04 nuit : écart suivi, ouvert (vitesse, DEC-080) : l'auto-essai de l'éditeur (apercu/finition) montre une image de 1 009 ms juste …
- Le 2026-12-03 : un écart suivi (DEC-266), issu de gpu.md amendement 10 ligne 223 (en cours). Quand le dernier à tenir l'appareil de la …
- Le 2026-12-01, 5 h 44 : un écart ouvert, de sécurité, hors du point 88 : une écriture par chemin peut atteindre un fichier qu'un autre …
- Le 2026-12-01, 5 h 44 : un écart ouvert, mineur : persist.backup_dir et job.checkpoint_dir ne bougent pas à chaud. commandes.md §9.4 leur …
- Le 2026-12-01, 9 h 55 : un écart ouvert, suivi jusqu'à la fusion du lot commandes-plan-de-confirmation. À la porte, le plan d'un appel …
- Le 2026-12-01, vers 9 h 30 : un écart ouvert de l'aperçu examples/p2-apercu (branche apercu/texte, pas dans develop) à presentation.md. …
- Le 2026-12-01, vers 3 h 50 : un écart ouvert, de sécurité, à suivre jusqu'à sa fermeture (DEC-266). Le second tour de la relecture complète …
- Le 2026-12-01, 4 h 43 : un écart ouvert, mineur, deux commandes qui décrivent un appareil fermé. gpu.adapter.list (opened) et …
- Le 2026-12-01, 4 h 32 : un écart ouvert, mineur, un doublon d'outils d'essai. crates/t3dd_module/tests/cases/common.rs garde sa copie de …
- Le 2026-12-01, vers 3 h 05 : un écart ouvert, à suivre jusqu'à sa fermeture (DEC-266). L'auteur de commandes-reprise-panique relève, et …
- Le 2026-12-01, vers 3 h : un écart ouvert, à suivre jusqu'à sa fermeture (DEC-266). Un essai du premier temps de commandes-L3, déjà …
- Le 2026-12-01, vers 2 h 25 : un écart ouvert, à suivre jusqu'à sa fermeture (DEC-266). L'auteur du second temps de commandes-L3 relève, et …
- Le 2026-12-01, vers 1 h 50 : un écart ouvert, à suivre jusqu'à sa fermeture (DEC-266). La conformité finale de frame-L6a relève qu'aucun …
- Le 2026-12-01, vers 1 h 35 : un écart ouvert, à suivre jusqu'à sa fermeture (DEC-266). La conformité des accords du second tour de …
- Le 2026-12-01, vers 1 h : un écart ouvert, à suivre jusqu'à sa fermeture (DEC-266). Le second tour de la relecture complète de …
- Entrées archivées qui mentionnent un reste ou un écart ouvert (probablement clos depuis ; à relire dans docs/specs/000-suivi/001-etat-archive.md au …

**En attente du mainteneur** → [ETAT/04-en-attente-du-mainteneur.md](036-etat-04-en-attente-du-mainteneur.md)

- Remplir le bloc « Validation » de docs/specs/000-suivi/RAPPORT-P0.md : son accord est donné
- Les 27 choix faits en son absence : relus le 2026-11-17, 25 gardés, deux changés (règle
- Quand il le veut : ouvrir tracy-profiler, lancer l'exemple
- Question à lui poser par questionnaire (DEC-088), 2026-12-05 : retirer ou non la promesse
- À relire et valider, 2026-12-05 : la section 16 de docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-sommaire-et-validation.md. Cette section
- Lectures des architectes à confirmer à la représentation de leur design (report des
- Points ouverts, écrits, à régler dans les lots : le lot L0 de core.md remplace, et ne
- À la porte de chaque chantier : relire les crates-frontière que l'agent a inscrites
- Plus tard : la mesure d'écart et la mesure de stabilité de l'image (O-18), à la porte
- Dans Trillion3D : terminer la correction et le renommage de ce qu'il tient de l'app de référence,
- À retirer par le mainteneur (DEC-131) : bench/resultats/P1/lieurs-1.100.txt, un essai de
- Le dossier de build de 456 Mo (bench/prep-commandes-mcp-liste/timed/target/), entré dans

## Les parties de cet état

| Partie | Lignes | Contenu |
|---|---|---|
| [01-maintenant-ouvert.md](033-etat-01-maintenant-ouvert.md) | 52 | Maintenant : ce qui est ouvert ou en cours (entrées intactes) |
| [02-ou-on-en-est-ouvert.md](034-etat-02-ou-on-en-est-ouvert.md) | 102 | Où on en est : les écarts suivis jusqu'à leur fermeture (DEC-266), et les pointeurs vers l'archive |
| [03-portes-chantiers-designs-criteres.md](035-etat-03-portes-chantiers-designs-criteres.md) | 146 | Les portes, la table des chantiers, la table des designs, les critères, les lectures à compléter |
| [04-en-attente-du-mainteneur.md](036-etat-04-en-attente-du-mainteneur.md) | 100 | Ce qui attend le mainteneur, et ce que les décisions laissent à faire |
| [05-choix-faits-en-l-absence.md](037-etat-05-choix-faits-en-l-absence.md) | 32 | Les choix faits en l'absence du mainteneur, à relire par lui (DEC-090) |

L'histoire close (lots fusionnés, amendements validés et versés, décisions prises, journaux) est dans [ETAT-archive.md](001-etat-archive.md) ; les sorties du 2026-12-15 sont ses parties `00-sortie-2026-12-15-p*.md`.

## Journal

## Journal
Le journal (2026-11-16 à 2026-11-24) est dans `docs/specs/000-suivi/001-etat-archive.md`, section « Journal ». Les événements récents sont dans « Où on en est ».
