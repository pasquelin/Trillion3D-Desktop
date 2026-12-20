# À FAIRE DANS L'ORDRE

> **Règle (mainteneur, 2026-12-18)** : l'agent qui conduit prend **toujours la première case non cochée**, dans l'ordre de cette page, et rien d'autre. Un lot pris hors de cet ordre est d'abord justifié ici, en une ligne, et dit au mainteneur. Un lot créé en cours de route est d'abord placé dans cette liste, jamais lancé directement. La vérification ne change pas (relecture complète, conformité, `tools/check.sh`). Une case se coche à la fusion dans `develop`.

> Ordre des étapes : celui du mainteneur du 2026-12-16 (le socle d'abord : boucle d'image → rendu de base → scènes → éditeur sur le moteur → pas 11 ; aucun module en plus avant l'étape 5). Dans une étape, l'ordre est celui des cases ci-dessous : cette page est la seule liste d'ordre. Ce que chaque lot est (contenu, fichiers, dépendances, critère de fin), sans ordre : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` pour P1, `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md` pour P2. Une case par dossier de spec ; un dossier `NNN-…` coché a sa spec écrite (design `VALIDÉ`) ou son lot fusionné.

## Étape 1 — finir la boucle d'image
- [x] [`frame-L7`](P1-coeur-du-moteur/092-boucle-d-image-piste-principale-et-rejeu) — piste principale, rejeu exact, C-2 des transitions — fusionné le 2026-12-18
- [x] [`frame-publication-sans-allocation`](P1-coeur-du-moteur/341-boucle-d-image-publication-sans-allocation) — zéro allocation pendant l'image sous naissances et morts — fusionné le 2026-12-18
- [x] [`ecs-vidage-sans-colonnes`](P1-coeur-du-moteur/059-monde-vidage-sans-reparcours) — le vidage de S5 ne reparcourt pas ce que les nœuds des magasins ont vidé : World::trim gag — fait par `ecs-vidage-sans-colonnes`, fusionné le 2026-12-19
- [x] [`frame-L7-suite`](P1-coeur-du-moteur/343-boucle-d-image-reste-de-la-piste-principale) — ce que frame-L7 laisse : `frame.output.rate_hz`, étage d'essai, lockstep, B6, `every_ticks`, StepValues, deux allocations C-2 (créé le 2026-12-17 ; contenu : spec 343) — fusionné le 2026-12-19 (b8555d103) ; corrige aussi deux réveils pour rien (anneau des empreintes réservé à l'ouverture de la frontière, A72.7 ; première fenêtre de chargement sans réveil du point de service)
- [x] Écart vu par `frame-L7-suite` (spec 343, point 6 a) : `script.run` ne date pas ses lignes au pas relevé (`t3dd_command/src/record.rs:1604`, sans `.at(...)` ; `scripts.rs:950-981` donne les lignes en retard). À corriger dans `t3dd_command` (ajouté le 2026-12-18) — fait par `commandes-script-exact-au-pas`, fusionné le 2026-12-19
- [x] Écart vu par `frame-L7-suite` (spec 343, point 6 b) : `ScriptRun` prend pour résultat d'une ligne le premier `pending` sans travail (`record.rs:1622-1636`, `1707-1722`) ; il doit attendre la réponse finale d'un appel tenu (ajouté le 2026-12-18) — fait par `commandes-script-exact-au-pas`, fusionné le 2026-12-19
- [x] Écart vu par `frame-L7-suite` : une ligne `demo.move` datée pendant les pas d'un `frame.step` (pas 3 010) bloque le rejeu au pas 3 030, jusqu'à l'abandon (ajouté le 2026-12-18) — fait par `commandes-script-exact-au-pas`, fusionné le 2026-12-19
- [x] Écart vu par `frame-L7-suite` : l'essai `a_due_at_rest_is_served_on_time` (`t3dd_engine/tests/l7b_host.rs:2121`) échoue sous la charge du contrôle complet (87 ms de retard) et passe seul ; à rendre sûr sans relâcher sa borne (ajouté le 2026-12-19) — fait par `frame-echeance-au-repos-sure`, fusionné le 2026-12-19
- [x] Écart vu par `frame-L7-suite` (spec 343, point 7) : les 640 octets de `frame.step.boundary` viennent de l'enveloppe de `hold_its_answer` (`t3dd_command/src/boundary.rs:1133`) ; une réserve d'enveloppes dans `t3dd_command` les retire (ajouté le 2026-12-18) — fait par `commandes-reserve-d-enveloppes`, fusionné le 2026-12-19
- [ ] `commandes-rejeu-sans-blocage` (inscrit le 2026-12-19, bug vu par la relecture de `commandes-script-exact-au-pas`, prioritaire : choix du mainteneur) — (1) une pause posée par une passe de la boucle qui ne joue pas de pas peut laisser une ligne de reprise jamais due : le rejeu bloque ; corriger, avec un essai qui bloque sans la correction ; (2) l'hôte d'essai de `examples/p1-simulation/tests/replay.rs` calcule le pas suivant à la main (`+2` après une pause) : il doit lire le pas de la boucle, pas recopier son détail interne. Part de `develop` après la fusion de `commandes-script-exact-au-pas`.

### Bugs vus par les relectures (inscrit le 2026-12-19, choix du mainteneur : « bugs d'abord »)

**Seulement les bugs pour le moment (mainteneur, 2026-12-20).** Un doublon de code compte comme un bug. Aucun lot qui n'est pas un bug ne part avant la fin de cette liste. Ordre, après les lots en vérification :
1. `frame-canaux-des-modules-sans-reserve`, `frame-retards-qui-se-suivent`, `commandes-rejeu-sans-blocage` (prioritaires).
2. `mcp-second-hote-reveille`, `editeur-preferences-ecrites-surement`, `reglages-defaut-affiche`, `reglages-fils-par-coeur`, `fichiers-un-seul-nom`, `bancs-enfants-de-cargo`, `reflexion-erreur-de-cle-de-cellule`.
3. Doublons : `socle-verrou-de-fichier-commun`, `socle-noms-bornes`.
4. Promesses de la spec sans code : `frame-limite-des-pistes-en-marche`, `commandes-rejeu-date-par-piste`.
5. `renvois-vers-les-specs`, en dernier. `metal-transaction-implicite` se vérifie à la passe finale en fenêtre.

Attendent la fin des bugs : `frame-rejeu-attend-son-action`, `frame-attente-mesure`, `frame-attente-precise`, et le reste de l'étape 1.

Les relectures complètes notaient depuis le 2026-12-10 des « cas rares » sans les corriger (1 513). Une passe a relu le code de chacun : 436 bugs réels, listés par crate dans `.claude/bugs-a-corriger/` (hors de git). Règle du mainteneur : un bug vu passe en priorité, jamais de côté. Chaque lot corrige tous les bugs de sa liste, chacun avec un essai qui échoue sans la correction ; une fonction publique sans appelant qu'un module pourrait mal appeler devient privée, ou part si c'est du code mort. Jusqu'à 6 lots à la fois ; l'étape 1 reprend après.

- [x] `frame-rejeu-premiers-pas` — bug vu le 2026-12-19, prioritaire : sous forte charge, l'essai `replay_is_exact_across_rates` (mode `as_fast_as_possible`) n'a pas vu les pas 0 à 7 ; chercher la cause, dans l'essai ou dans le moteur, et la corriger (P1 cœur) — fait par `frame-rejeu-premiers-pas`, fusionné le 2026-12-19
- [x] `reglages-bugs-vus` — `t3dd_settings` (38) et `t3dd_settings_macros` (5) ; liste : `.claude/bugs-a-corriger/crates_t3dd_settings.md`, `crates_t3dd_settings_macros.md`. Fait, fusionné le 2026-12-20.
- [x] `taches-bugs-vus` — `t3dd_tasks` (18) ; liste : `.claude/bugs-a-corriger/crates_t3dd_tasks.md`. Fait, fusionné le 2026-12-20.
- [x] `scene-bugs-vus` — `t3dd_scene` (47) ; liste : `.claude/bugs-a-corriger/crates_t3dd_scene.md`. Fait, fusionné le 2026-12-20.
- [x] `editeur-bugs-vus` — `t3dd_editor` (16), `t3dd_controls` (1), `t3dd_platform` (1) ; liste : `.claude/bugs-a-corriger/crates_t3dd_editor.md`, `crates_t3dd_controls.md`, `crates_t3dd_platform.md`. Fait, fusionné le 2026-12-20.
- [x] `gpu-bugs-vus` — `t3dd_gpu` (13), `t3dd_metal_bridge` (8), `t3dd_gpu_metal` (1), `t3dd_render_graph` (1) ; liste : `.claude/bugs-a-corriger/crates_t3dd_gpu.md`, `crates_t3dd_metal_bridge.md`, `crates_t3dd_gpu_metal.md`, `crates_t3dd_render_graph.md`. Fait, fusionné le 2026-12-20.
- [x] `reflexion-bugs-vus` — `t3dd_reflect` (14), `t3dd_command_macros` (7) ; liste : `.claude/bugs-a-corriger/crates_t3dd_reflect.md`, `crates_t3dd_command_macros.md`. Fait, fusionné le 2026-12-20. Choix consigné (DEC-277, après étude de l'app de référence et des pratiques publiques, à la demande du mainteneur) : un tableau de taille fixe dont un élément est faux garde son ancienne valeur entière, jamais un mélange.
- [x] `socle-bugs-vus` — `t3dd_base` (9), `t3dd_alloc` (5), `t3dd_math` (3), `t3dd_topology` (3), `t3dd_journal` (2), `t3dd_process_transport` (2), `t3dd_collections`, `t3dd_link`, `t3dd_utcp` (1 chacun) ; liste : `.claude/bugs-a-corriger/crates_t3dd_base.md` et les fichiers de ces crates. Fait, fusionné le 2026-12-20.
- [x] `moteur-bugs-vus` — `t3dd_engine` (7), `t3dd_project` (5), `t3dd_mcp` (4), `t3dd_module` (2) ; liste : `.claude/bugs-a-corriger/crates_t3dd_engine.md`, `crates_t3dd_project.md`, `crates_t3dd_mcp.md`, `crates_t3dd_module.md`. Fait, fusionné le 2026-12-20. Aucun essai de `t3dd_project` n'a encore tourné sous Windows : à faire sur une machine équipée. Deux entrées finissent ailleurs : `reglages-fils-par-coeur` ci-dessous, et le second hôte de `t3dd_mcp`, à brancher quand `commandes-bugs-vus` donne le retrait du réveil.
- [ ] `commandes-bugs-vus` — `t3dd_command` (58), après la fusion des lots de l'étape 1 en cours ; liste : `.claude/bugs-a-corriger/crates_t3dd_command.md`. État (2026-12-20) : codé, relecture complète et conformité faites (tête f2da5e08e, quatre défauts de plus corrigés) ; deux bugs vus à cette relecture en correction dans le même lot (un lot de commandes refusé laisse une annulation commencée ; une commande sur un document en cours d'annulation est refusée au lieu d'attendre) ; puis le contrôle complet.
- [x] `ecs-bugs-vus` — `t3dd_ecs` (30), après la fusion de `ecs-vidage-sans-colonnes` ; liste : `.claude/bugs-a-corriger/crates_t3dd_ecs.md`. Fait, fusionné le 2026-12-20. Un bug de la liste finit dans `reglages-origine-de-la-valeur` ci-dessous.
- [ ] `frame-bugs-vus` — `t3dd_frame` (20), après la fusion des lots de l'étape 1 en cours ; liste : `.claude/bugs-a-corriger/crates_t3dd_frame.md`. État (2026-12-20) : codé, relecture complète et conformité faites ; reprises codées et relues (tête c4fa0ce57, nouveau réglage `frame.output.names_limit`, six défauts de plus corrigés) ; dernier bug corrigé (tête 1119beea7) : un `frame.step` sans réponse quand l'ordonnanceur refuse le graphe de pas, et six défauts voisins ; dernière relecture faite, trois points restants et un bug du moteur corrigés (`task.workers.changed` parfois jamais annoncé au repos ; tête 78ec09186) ; conformité faite, ses reprises codées (tête b2912f67b : une demande reçoit toujours sa réponse, même si chaque lot de service échoue) , relues et lues (tête 6f2a9422d ; la place d'une piste retirée est de nouveau libre aussitôt) ; **prêt**, reste le contrôle complet. Deux bugs de la liste étaient déjà corrigés avant le lot : la file datée qui grossit (A13.79, essai `full_dated_queue_leaves_the_rest_in_the_mailbox`) et le service retardé par un refus du graphe (essai `steps_refused_for_their_graph_never_hold_the_service_back`).
- [x] `outils-bugs-vus` — `xtask` (43), `tools/conformity` (7), `tools/check.sh` (4), `docs` (1) ; liste : `.claude/bugs-a-corriger/xtask.md`, `tools_conformity.md`, `tools_check.sh.md`, `docs.md`. Fait, fusionné le 2026-12-20.
- [ ] `bancs-bugs-vus` — `bench/` (54) et `examples/p0-profilage` (4) ; liste : `.claude/bugs-a-corriger/bench_*.md`, `examples_p0-profilage.md`. Bug de plus (vu le 2026-12-20) : `hold_machine` (`xtask/src/build_time/layout.rs`) prend le verrou de la machine sans écrire qui le tient, et double `MachineLock` de `bench/shared` : une seule écriture, employée par les deux. État (2026-12-20) : codé, relecture complète faite (tête cfd6b0265), aucun banc à refaire ; conformité faite ; reprises codées et relues (tête 351ac55c5) ; **prêt**, reste le contrôle complet.
- [ ] `mcp-second-hote-reveille` (inscrit le 2026-12-20, bug vu) — un hôte de `t3dd_mcp` qui se ferme laisse son réveil en place dans le registre (`gate_host.rs`, `set_waker`) : l'hôte suivant est refusé. Employer `hold_waker`, garder la prise dans l'hôte, avec un essai : un premier hôte fermé, puis un second accepté. Après la fusion de `commandes-bugs-vus`.
- [ ] `editeur-copie-de-secours` (inscrit le 2026-12-19, choix du mainteneur) — après la fusion de `editeur-bugs-vus`. (1) Panne de l'affichage : l'éditeur écrit une copie de secours de la scène avant de se fermer, et propose de la reprendre au lancement suivant ; si une seule fenêtre secondaire tombe en panne, il ferme seulement cette fenêtre. (2) Fermeture pendant un enregistrement quand le disque ne répond plus : l'attente a une limite, un réglage déclaré (30 s par défaut) ; ensuite l'éditeur se ferme et l'écrit dans son journal, et l'ancien fichier reste entier. Écrire d'abord la précision dans la spec de l'éditeur. État (2026-12-20) : codé, relecture complète et conformité faites, six défauts corrigés, dont une perte de données (tête 6fcaf7151) ; **prêt**, attend le contrôle complet.
- [ ] `editeur-preferences-ecrites-surement` (inscrit le 2026-12-20, bug vu) — les fichiers de préférences de l'éditeur sont remplacés sans synchroniser le disque (`write_whole`, `kept_files.rs`) : une coupure de courant peut laisser un fichier vide. Employer l'écriture sûre commune, hors des images, une seule écriture pour tous. Après la fusion de `editeur-copie-de-secours`, avec `socle-verrou-de-fichier-commun`.
- [ ] `taches-service-sous-charge` (inscrit le 2026-12-19, bug vu par `taches-bugs-vus`) — sous macOS, les fils de service ont la classe la plus basse : sur une machine chargée longtemps, une écriture de réglage ou l'arrêt attend tant que dure la charge. Leur donner la classe « utilitaire » du système, avec la précision dans la spec de l'ordonnanceur (`005-ordonnanceur-de-taches`, §3.4) ; après la fusion de `taches-bugs-vus`. État (2026-12-20) : codé, avec `taches-limite-service-au-lancement` dans le même lot (tête 00b33c5a1) ; sous macOS la classe était déjà corrigée, un essai la garde ; sous Windows trois fils attendus par une personne passent à la priorité normale ; relecture complète faite (tête 51de0f905), la limite de Windows est levée : les fils de service y ont la priorité normale par défaut ; conformité faite, reprises codées et lues (tête 5f1768701 : aucun réglage permis ne fait plus perdre un fil sous Windows, textes accordés) ; le mainteneur accepte les deux choix (DEC-369, DEC-370) ; **prêt**, reste le contrôle complet.
- [ ] `image-allocation-par-moments` (inscrit le 2026-12-20, bug vu, **prioritaire**) — une image en régime établi alloue parfois de 2 à 130 Kio : l'essai `an_image_in_steady_state_allocates_nothing` de `examples/p1-simulation` échoue 21 fois sur 140, déjà avant les lots de bugs. Trouver la cause, corriger le moteur sans affaiblir l'essai. État (2026-12-20) : recodé après la conformité (tête 4200f30c9) : la réserve commune couvre chaque emplacement, et le conducteur ne touche plus à cette mémoire ; les deux essais passent 100 fois sur 100 ; relecture complète et conformité faites, trois défauts corrigés ; réuni avec `frame-bugs-vus` ; **prêt**, contrôle complet en cours.
- [ ] `frame-canaux-des-modules-sans-reserve` (inscrit le 2026-12-20, bug vu, **prioritaire**) — les canaux des modules (`publish/channel.rs`, `channel_out.rs` de `t3dd_frame`) échangent leurs tampons sans réserve : un module qui écrit un canal sous retard peut allouer pendant une image. Leur donner la réserve de voies, avec un essai qui force le cas, et fermer le point A71.6 de la spec de la boucle d'image. Après la fusion de `frame-bugs-vus` et de `image-allocation-par-moments`. État (2026-12-20) : en cours, les deux bugs de réserve dans un seul lot (`lot/frame-reserves-de-publication`).
- [ ] `frame-retards-qui-se-suivent` (inscrit le 2026-12-20, bug vu, **prioritaire**) — la réserve de la publication couvre un seul retard maximal : plusieurs grands retards de suite la vident, et un pas alloue, alors que la spec (A71.4) et l'aide promettent qu'aucun retard n'alloue. Vu dans un essai forcé (5 allocations), jamais dans l'exemple. Tenir la promesse au plus faible coût de mémoire. Après la fusion de `image-allocation-par-moments`. État (2026-12-20) : en cours, les deux bugs de réserve dans un seul lot (`lot/frame-reserves-de-publication`).
- [ ] `reglages-origine-de-la-valeur` (inscrit le 2026-12-20, bug vu, **prioritaire**) — une taille de bloc écrite par une personne s'affiche « à la règle » quand elle égale celle de la règle : le registre des réglages ne publie rien quand seule l'origine de la valeur change. Publier cette origine dans les copies (`registry/types.rs`, `engine.rs`, `publish.rs`, `mod.rs` de `t3dd_settings`), puis la lire dans `rules_of_copies` de `t3dd_ecs`, avec la spec. Dès la fusion de `reglages-bugs-vus` et de `ecs-bugs-vus`. État (2026-12-20) : codé, relecture complète et conformité faites, quatre défauts corrigés (tête 021350cd7) ; un bug voisin en correction dans le même lot (l'état de la préparation des tâches affiche « défaut » pour une valeur écrite égale au défaut) ; reste le contrôle complet.
- [ ] `reglages-defaut-affiche` (inscrit le 2026-12-19, bug vu) — un réglage fixé à la compilation affiche son défaut déclaré, même si le binaire a été compilé avec une autre valeur (`t3dd_gpu`, et les mêmes cas dans `t3dd_ecs` et `t3dd_scene`). L'éditeur montre la valeur compilée, en lecture seule. Après la fusion de `gpu-bugs-vus`, `ecs-bugs-vus`, `scene-bugs-vus` et `reglages-bugs-vus`.
- [ ] `socle-verrou-de-fichier-commun` (inscrit le 2026-12-19, doublon vu) — la vérification « ce fichier ouvert porte encore ce nom » est écrite dans `t3dd_editor` et dans `t3dd_project` : une seule écriture, dans le socle, employée par les deux ; le verrou de l'éditeur sous Windows suit la même voie. Après la fusion de `editeur-bugs-vus` et de `socle-bugs-vus`.
- [ ] `taches-limite-service-au-lancement` (inscrit le 2026-12-19, cas limite sans exemple réel) — un service demandé par un module au lancement peut tourner après beaucoup de pas : dire la limite dans la spec, ou la lever si la correction est simple. Après la fusion de `taches-bugs-vus`.
- [ ] `metal-transaction-implicite` (inscrit le 2026-12-19, doute à lever sur écran) — `t3dd_metal_bridge`, `surface.rs` : une transaction implicite du système pourrait retenir une image. Vérifier à la passe finale en fenêtre, corriger si le cas existe.
- [ ] `frame-limite-des-pistes-en-marche` (inscrit le 2026-12-20, promesse sans code) — la spec de la boucle d'image dit que `frame.tracks.limit` se recharge en marche : écrire ce rechargement, et donner la limite aux tables de la façade. Après la fusion de `frame-bugs-vus`.
- [ ] `reglages-fils-par-coeur` (inscrit le 2026-12-20, bug vu) — quand une personne donne les niveaux de processeur (`cpu.levels`), elle ne peut pas dire le nombre de fils par cœur, et le moteur compte mal les cœurs : ajouter `threads_per_core` à `CpuLevel` (`t3dd_settings`), puis l'employer dans `t3dd_tasks` (`topology_of_facts`) et `t3dd_engine`. Après la fusion de `reglages-bugs-vus`, `taches-bugs-vus` et `moteur-bugs-vus`.
- [ ] `socle-noms-bornes` (inscrit le 2026-12-20, doublon vu) — la boucle d'image borne les noms des étages, et le moteur ceux des pistes, chacun avec son compteur. Écrire ce compteur une seule fois dans `t3dd_collections`, à côté de `intern` et `find_name` ; les deux réglages restent séparés. Après la fusion de `frame-bugs-vus` et de `moteur-bugs-vus`.
- [ ] `bancs-enfants-de-cargo` (inscrit le 2026-12-20, bug vu) — un banc suit les processus que lance Cargo par leur parent (`tree_below`, `bench/shared/src/lib.rs`). Un processus dont le parent finit avant lui est repris par le système et sort du compte. Suivre un groupe de processus à part, et fermer ce point dans les précisions 041 et 042 de la spec de l'outillage. Après la fusion de `bancs-bugs-vus`.
- [ ] `fichiers-un-seul-nom` (inscrit le 2026-12-20, bugs vus) — un même fichier sous deux écritures de son chemin. (1) `setting.file.migrate` et `setting.file.reload` (`t3dd_settings`) ne reconnaissent pas un fichier connu écrit avec une autre casse, sur un disque qui ignore la casse. (2) `setting.platform.remove` : si le fichier de la plateforme est supprimé puis que la synchronisation de son dossier échoue, le projet liste encore la plateforme et la réponse ne nomme pas la copie gardée (`remove_unchanged`) : remettre les deux, ou nommer la copie. Après la fusion de `reglages-bugs-vus` et de `commandes-bugs-vus`.
- [ ] `reflexion-erreur-de-cle-de-cellule` (inscrit le 2026-12-20, doute à lever) — le code d'erreur précis d'une clé de cellule se perdrait dans une liste ou une option (`from_reflected` rend une option). Écrire l'essai, corriger si le cas existe. Après la fusion de `reflexion-bugs-vus` et de `ecs-bugs-vus`.
- [ ] `renvois-vers-les-specs` (bug vu le 2026-12-19) — 1 058 fichiers de code (`crates/`, `examples/`, `bench/`, `xtask/`, `tools/`) citent encore `docs/design/<sujet>.md §…`, un dossier qui n'existe plus. Chaque renvoi pointe vers le fichier de spec qui porte la section citée. Travail par script, commentaires seulement ; il part de `develop` après la fusion des lots de bugs, pour ne gêner aucun lot en cours. Le même lot corrige aussi 63 lignes (textes et code) qui citent `docs/specs/000-etudes/`, un dossier supprimé (vu le 2026-12-19) : chaque renvoi pointe vers la spec qui a repris le contenu, ou dit ce contenu en une phrase.

- [ ] `frame-rejeu-attend-son-action` (créé le 2026-12-19, choix du mainteneur) — pendant un rejeu, la piste principale ne joue pas un pas tant que la ligne datée de ce pas n'est pas arrivée : rejeu exact même au plus vite, même machine en retard ; reste vu par `commandes-script-exact-au-pas`. Spec : précision à écrire dans la spec de la boucle d'image (`002-boucle-d-image`) et dans celle des commandes (`007-commandes-et-pilotage`), avant le code
- [ ] [`frame-attente-mesure`](P1-coeur-du-moteur/002-boucle-d-image) (inscrit le 2026-12-19, choix du mainteneur) — mesurer le retard du réveil du conducteur (A22.6, `014-decoupage-en-lots.md`) ; vu par `frame-echeance-au-repos-sure` : jusqu'à 100 ms de retard sous la charge de fils de même classe
- [ ] [`frame-attente-precise`](P1-coeur-du-moteur/002-boucle-d-image) (inscrit le 2026-12-19, choix du mainteneur) — le réveil précis du conducteur (A22.7, `014-decoupage-en-lots.md`), après `frame-attente-mesure`
- [ ] `commandes-rejeu-date-par-piste` (inscrit le 2026-12-19, choix du mainteneur) — tenir sur toutes les pistes la promesse de la spec des commandes (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, vers la ligne 545 : chaque appel rejoué va dans la file datée de sa piste, à son pas) : l'export compte les pas de chaque piste depuis le premier pas de cette piste (`crates/t3dd_command/src/record.rs`, vers la ligne 983) ; le rejeu règle chaque ligne sur les pas de sa propre piste (date, réveil, pauses). `commandes-script-exact-au-pas` ne le tient que pour la piste principale.

## Étape 2 — le rendu de base (jusqu'à la première image 3D)
- [x] [`graphe-L1`](P3-rendu-3d-editeur-et-personnages/325-graphe-de-rendu-passes-et-pipelines) — les passes déclarées, la liste des pipelines de chaque forme
- [x] `graphe-compilation-de-fond` — le graphe de rendu compile ses formes en fond, jamais pendant une image
- [x] [`core-travail-de-fond`](P3-rendu-3d-editeur-et-personnages/326-socle-travail-de-fond-des-modules) — le travail de fond d'un module (lecture des paquets de shaders, tables refaites) ; le cham
- [x] [`core-lancements-ponctuels`](P3-rendu-3d-editeur-et-personnages/327-socle-lancements-ponctuels) — les compilateurs lancés sans attente, arbres arrêtés ; une seule recherche d'un programme
- [x] [`core-porte-de-chargement`](P3-rendu-3d-editeur-et-personnages/328-socle-porte-de-chargement) — la fenêtre de chargement de la façade et son dépôt
- [x] [`gpu-L6`](P3-rendu-3d-editeur-et-personnages/329-carte-graphique-pipelines-creation-en-fond) — les types d'un pipeline, sa création en fond, le sceau vérifié par le moteur de référence
- [x] [`shader-L1`](P3-rendu-3d-editeur-et-personnages/330-shaders-pipelines-au-chargement) — les pipelines demandés au chargement, jamais pendant le jeu
- [x] [`gpu-pipelines-vie`](P3-rendu-3d-editeur-et-personnages/344-carte-graphique-vie-des-pipelines) — vie des pipelines natifs
- [x] [`porte-chargement-modules`](P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement) — la liste de chaque forme remise à shader, la porte attendue avant mark_loading_done — fusionné le 2026-12-18
- [x] [`metal-dessin`](P3-rendu-3d-editeur-et-personnages/331-carte-graphique-metal-dessin-et-calcul) — les dessins et lancements encodés sous Metal — fusionné le 2026-12-19
- [ ] Écart mineur vu par `metal-dessin` : `depth_rank` (`t3dd_gpu_metal/src/pipeline.rs:68`) dépend de l'ordre de déclaration de `CompareOp` (`t3dd_gpu_words`) ; revenir à une correspondance écrite cas par cas (ajouté le 2026-12-19)
- [ ] Écart mineur vu par `metal-dessin` : tailles écrites en chiffres dans des essais (`t3dd_gpu_metal/src/tests/draw.rs:578`, `t3dd_gpu/src/reference/execute/tests.rs:468`, `:495`) ; employer `DRAW_ARGS_BYTES` (ajouté le 2026-12-19)
- [ ] Écart mineur vu par `metal-dessin` : `gpu.table_full` donne la place entière mais nomme `gpu.validate.declared_per_pass` ; le dire dans la page d'aide (ajouté le 2026-12-19)
- [ ] Vu par `metal-dessin` : traduire une coupure dans une passe de rendu sous Metal (règle de frontière et dossier de l'`unsafe`) ; aujourd'hui elle est sautée (ajouté le 2026-12-19)
- [ ] Vu par `metal-dessin` : `record_pass` (`t3dd_render_graph/src/nodes.rs:852`) avale les erreurs de `recorder.ok()?` ; l'assemblage du graphe doit aussi contrôler `declared_per_pass` (ajouté le 2026-12-19)
- [ ] Vu par `metal-dessin` : `sealed_required_crates` est encore nommé dans `013-shaders-et-pipelines/007-plan-de-tests-et-de-mesures.md` point 3 et dans les textes de shader-L1 ; liens morts vers `docs/design/gpu.md` dans `write_args.slang`, `depth_pair.slang`, `triangle.slang` et d'autres fichiers de `t3dd_gpu_metal` (ajouté le 2026-12-19)
- [ ] [`bench-prep-shaders-metal`](P3-rendu-3d-editeur-et-personnages/324-shaders-banc-chaine-vers-metal) — le choix mesuré de la chaîne vers Metal, parmi les chaînes admises
- [ ] [`shader-build-L1`](P3-rendu-3d-editeur-et-personnages/332-shaders-slang-compiles-pour-metal) — les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine
- [ ] [`graphe-sortie`](P3-rendu-3d-editeur-et-personnages/345-graphe-de-rendu-sortie) — la sortie du graphe de rendu (attendue par present-passe-finale)
- [ ] [`present-passe-finale`](P3-rendu-3d-editeur-et-personnages/335-affichage-passe-finale-en-sdr) — la passe finale jouée dans l'image et copiée, en SDR
- [ ] [`rendu-L1`](P3-rendu-3d-editeur-et-personnages/336-rendu-premiere-image-3d) — **LA PREMIÈRE IMAGE 3D**
- [ ] [`noyaux-L1`](P3-rendu-3d-editeur-et-personnages/333-carte-graphique-noyaux-somme-prefixe-et-tri) — somme préfixe, tri, encodage des arguments (pour rendu-L2, pas pour la première image)
- [ ] [`rendu-L2`](P3-rendu-3d-editeur-et-personnages/346-rendu-de-base-deuxieme-partie) — le rendu de base, suite (`renderer.md`)

## Étape 3 — les scènes enregistrées par le moteur
- [x] [`scene-L6`](P1-coeur-du-moteur/118-scenes-enregistrement) — enregistrement ; troisième passe (demandes d'ecs.md, scene.md, commandes.md, reglages.md) — fusionné le 2026-12-18
- [ ] [`scene-L7`](P1-coeur-du-moteur/119-scenes-commandes-et-module) — commandes (dont scene.get_fingerprint, DEC-136), réglages, module (dont la liste ModulesNo

## Étape 4 — l'éditeur sur le vrai moteur (vue provisoire retirée)
- [x] [`editeur-lien`](P3-rendu-3d-editeur-et-personnages/350-editeur-lien-avec-le-moteur) — pas 3 : le moteur dans la fenêtre de l'éditeur
- [ ] [`editeur-fenetre`](P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale) — pas 8 : la fenêtre système
- [ ] [`editeur-boutons-systeme`](P3-rendu-3d-editeur-et-personnages/357-editeur-boutons-du-systeme) — pas 8a
- [ ] [`editeur-services-systeme`](P3-rendu-3d-editeur-et-personnages/358-editeur-services-du-systeme) — pas 8b
- [ ] [`editeur-affichage`](P3-rendu-3d-editeur-et-personnages/359-editeur-affichage) — pas 9
- [ ] [`editeur-vue-rendu`](P3-rendu-3d-editeur-et-personnages/360-editeur-vue-du-rendu) — pas 10 : la vue par le vrai rendu

## Étape 5 — sélection, manipulateurs, inspecteur
- [ ] [`editeur`](P3-rendu-3d-editeur-et-personnages/009-editeur) pas 11 — sélection, manipulateurs, inspecteur
- [ ] [`editeur-selection-et-inspecteur`](P3-rendu-3d-editeur-et-personnages/361-editeur-selection-et-inspecteur) — le lot du pas 11 (lien avec le moteur déjà fait ; sélection, manipulateurs, inspecteur ; rien d'écrit)

## Écrits hors de l'ordre (passent seulement leur contrôle complet, aucune nouvelle place)
- [x] [`ecs-L10a`](P1-coeur-du-moteur/340-monde-retour-en-arriere-exact-du-monde) — retour en arrière exact du monde — fusionné le 2026-12-18
- [x] [`facade-pour-le-monde`](P1-coeur-du-moteur/070-socle-facade-pour-le-monde) — points 1, 3 et 5 de core.md amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) : t3dd_ecs::commands::SET s'inscrit dans un hôte — fusionné le 2026-12-18
- [x] [`frame-joueur-zero`](P1-coeur-du-moteur/342-boucle-d-image-joueur-zero) — joueur 0 de la piste principale — fusionné le 2026-12-18
- [x] [`editeur-grille-propre`](P3-rendu-3d-editeur-et-personnages/364-editeur-grille-propre) — grille de la vue provisoire — **abandonné** le 2026-12-18 : branche supprimée, la vraie grille passe par la carte graphique

## Après l'étape 5 — le reste de P1, P2, P3, dans l'ordre du plan (pas encore trié en vagues)
### P1 cœur
- [ ] [`ecs-L8b-valeurs`](P1-coeur-du-moteur/067-monde-valeurs-des-commandes-du-monde) — le point 1 de `004-monde-entites-et-composants` 52.1 (les valeurs des commandes du monde en ValueText : enti
- [ ] [`commandes-pour-le-monde`](P1-coeur-du-moteur/069-commandes-pour-le-monde) — points 1 à 7 de commandes.md [`004-commandes-la-declaration-d-une-commande.md` §3.3.1](P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md) : ValueText (les valeurs d'un type nommé à l'ex
- [ ] [`ecs-L12`](P1-coeur-du-moteur/077-monde-fenetre-de-rangs) — la fenêtre de rangs : un paramètre restreint, à son plan, la première requête de son nœud
- [ ] [`frame-L9`](P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere) — frame-L6b ; de tout ecs-L10, ecs-L10a et ecs-L10b seulement (`002-boucle-d-image` A62 point
- [ ] [`frame-L11`](P1-coeur-du-moteur/096-boucle-d-image-noeud-parallele) — un nœud de famille redevient parallèle : la part d'un nœud est une fenêtre de rangs de sa
- [ ] [`frame-systemes`](P1-coeur-du-moteur/097-boucle-d-image-table-des-systemes) — point 1 de `002-boucle-d-image` A40 : la table des systèmes d'une piste (StepSystems) et les
- [ ] [`frame-mondes-pretes`](P1-coeur-du-moteur/098-boucle-d-image-mondes-pretes) — points 2 et 3 de `002-boucle-d-image` A40 : les mondes prêtés d'un passage (ServiceLent impl
- [ ] [`frame-regel`](P1-coeur-du-moteur/099-boucle-d-image-regel-des-types) — point 4 de `002-boucle-d-image` A40 (`004-monde-entites-et-composants` 44.1 (b)) : world.types.reload
- [ ] [`frame-etalonnage-photo`](P1-coeur-du-moteur/100-boucle-d-image-etalonnage-de-la-photo) — l'appel de l'étalonnage de la photo du monde (t3dd_ecs::rollback, écrit par ecs-L10c) au m
- [ ] [`reglages-L6`](P1-coeur-du-moteur/107-socle-reglages-integration-sur-l-exemple) — intégration sur l'exemple : réglages du projet (dont ceux de frame-L7), test de bout en bo
- [ ] [`scene-L4b`](P1-coeur-du-moteur/116-scenes-projection-incrementale) — ce que scene-L4 laisse, avec un porteur : (a) la projection incrémentale et les paquets ve
- [ ] [`scene-L10`](P1-coeur-du-moteur/122-scenes-fusion-a-trois-voies) — seconde passe (DEC-143) : fusion à trois voies champ par champ (scene.merge), son algorith
- [ ] [`tasks-destructeurs-panique`](P1-coeur-du-moteur/166-ordonnanceur-destructeurs-en-panique) — un destructeur de l'application qui panique ne laisse rien tenu : (3) la libération des co
- [ ] [`demarrage-etalonnage`](P1-coeur-du-moteur/172-socle-etalonnage-du-chronometre-hors-demarrage) — l'étalonnage du chronomètre sort du chemin de démarrage : environ 210 ms observés sur 450
- [ ] [`essais-communs`](P1-coeur-du-moteur/185-outillage-faits-d-essai-communs) — les faits d'essai écrits une fois entre crates : les faits d'essai de l'hôte (fn host() ->
- [ ] [`commandes-destruction-annulable`](P1-coeur-du-moteur/186-commandes-destruction-annulable) — une commande destructrice dit son retour (way_back) ou porte la marque « ne peut pas être
- [ ] [`reglages-retours`](P1-coeur-du-moteur/187-socle-reglages-retours-des-commandes) — les retours des commandes setting. (la valeur d'avant, backup.restore), setting.fact.simul
- [ ] [`arret-garde-travail`](P1-coeur-du-moteur/188-commandes-arret-garde-le-travail-non-enregistre) — engine.stop garde d'abord les changements non enregistrés (le trait UnsavedKeeper du contr
- [ ] [`socle-commandes-memoire`](P1-coeur-du-moteur/189-socle-commandes-de-memoire) — les quatre commandes du socle que core-L7b n'écrit pas, chacune telle que le §9 de core.md
- [ ] [`frame-service-par-piste`](P1-coeur-du-moteur/191-boucle-d-image-service-par-piste) — une poignée par laquelle un travail hors d'un lot (le gardien de l'arrêt, un travail de fo
- [ ] [`profilage-traces`](P1-coeur-du-moteur/192-socle-profilage-enregistreur-de-traces) — l'enregistreur de traces de t3dd_profiling et les dix commandes profiling.trace., leurs ré
- [ ] [`build-liaison-dynamique`](P1-coeur-du-moteur/193-outillage-build-liaison-dynamique) — la liaison dynamique en développement : t3dd_dev_dylib, l'option dev-dynamic d'un jeu, le
- [ ] [`outils-dependances-publiques`](P1-coeur-du-moteur/195-outillage-controle-dependances-publiques) — le contrôle des dépendances publiques dans les deux sens (public-dep-undeclared, public-de
- [ ] [`copies-modules`](P1-coeur-du-moteur/211-modules-copies-des-modules) — core-L6, core-L6b
- [ ] [`horloge-comptee`](P1-coeur-du-moteur/212-socle-horloge-comptee) — neuf le 2026-11-30 (core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 223 (4)) : un compteur des lectures de Mon
- [ ] [`reglages-borne-fait`](P1-coeur-du-moteur/215-socle-reglages-borne-lue-sur-l-appareil) — une borne de réglage qui lit un fait est une limite de l'appareil : #[setting(fact_limit(m
- [ ] [`core-LT`](P1-coeur-du-moteur/218-outillage-sept-passes) — outillage, sept passes (table ci-dessous)
- [ ] [`core-LT6`](P1-coeur-du-moteur/223-outillage-etape-presence-des-modules) — étape module-presence sur p1-simulation (dont, DEC-136, la marque de l'exemple sans option
- [ ] [`core-LT7`](P1-coeur-du-moteur/224-outillage-etape-options-multijoueur) — DEC-136 : étape multiplayer-options : t3dd_command, t3dd_ecs, t3dd_frame construits et tes
- [ ] [`commandes-plan-de-confirmation`](P1-coeur-du-moteur/229-commandes-plan-de-confirmation) — le plan qu'une personne voit avant de confirmer l'appel d'une commande globale est celui d
- [ ] [`commandes-L7`](P1-coeur-du-moteur/239-commandes-parite-des-outils) — parité de l'outillage fédéré
- [ ] [`commandes-L8`](P1-coeur-du-moteur/240-commandes-essai-de-bout-en-bout) — bout en bout sur l'exemple ; seconde passe : entiers de 64 bits et untrusted de bout en bo
- [ ] [`ecs-L10b`](P1-coeur-du-moteur/249-monde-retour-en-arriere-ordre-des-lots) — d'abord ecs-L10b et ecs-L8c ensemble ; puis frame-L9, ecs-L10c et ecs-L8b-valeurs ensemble
- [ ] [`core-L7`](P1-coeur-du-moteur/251-socle-ordonnanceur-et-conducteur) — ordonnanceur et conducteur dans core-L7
- [ ] [`xarch-identity`](P1-coeur-du-moteur/254-outillage-identite-entre-architectures) — étape de CI xarch-identity (demande d'ecs.md, B5) à core-LT7 : arm64, x86-64, wasm32-wasip
- [ ] [`cell-key-128`](P1-coeur-du-moteur/255-monde-cle-de-cellule-sur-128-bits) — table de l'autre moitié reprise (tests de ecs, scene, commandes, reglages) ; options cell-
- [ ] [`ecs-L6`](P1-coeur-du-moteur/256-monde-systemes-et-acces) — §1.4, §1.5, §2.2, §2.3, §3.1, §5.4
- [x] [`statut-amende-retire`](P1-coeur-du-moteur/368-outillage-statut-amende-retire) — retirer le statut `AMENDÉ` de l'outil de contrôle (DEC-322)
### P2 fenêtre (GPU, présentation)
- [x] [`affichage-a-l-ecran-et-latence`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence) — spec des mires (011, parties 001 à 010) finie le 2026-12-19 : amendement fondu, liens et lots réécrits ; ses lots ci-dessous en dépendent — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [ ] [`metal-pont-memoire`](P2-fenetre-carte-graphique-et-affichage/262-carte-graphique-pont-metal-memoire-gpu) — P2
- [ ] [`calibreur-temps-0b`](P2-fenetre-carte-graphique-et-affichage/287-affichage-calibreur-reglages-appliques-aussitot) — la fenêtre Réglages qui applique chaque valeur aussitôt (A1.2 F de mires.md) : plus d'Appl
- [ ] [`mires-L1a`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — le contrat (`concerns` compris), le constructeur, les lois, `idle-core` et `scale-core` sur les comptes qui existent ; comprend les anciens « ajouts » du dossier 288
- [ ] [`mires-L1b`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — les comptes par système de l'ECS ; aucune ligne lue dans un bloc inchangé — attend `mires-L1a` et E-ECS-1 (lot proposé à l'ECS : `ecs-statistiques-de-noeud`)
- [ ] [`mires-L2`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — les mesures d'image, dont FLIP en Rust et la piste du scintillement à 1, 2 et 3 pas — attend `mires-L1a` et la recherche des brevets de FLIP
- [ ] [`mires-L3`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — le module, l'hôte `t3dd-test-scenes`, la série, l'étape `mires`, la part moteur du calibreur — attend `mires-L1a`, E-CORE-1, E-WS-1, E-WS-2
- [ ] [`mires-L4`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — le banc `bench/mires` — attend `mires-L3`
- [ ] [`mires-L5`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — `idle-host` en comptes — attend `mires-L3` et la porte de P1
- [ ] [`mires-L6`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — `cadence-under-load` en plein écran — attend `mires-L4`, `mires-L5`, `presentation-L3` et E-PRS-2
- [ ] [`mires-L7`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — `latency` et son défaut volontaire — attend `mires-L5`, `bancs-L1` et E-PRS-1 (crochet d'essai de la latence dans la présentation)
- [ ] [`mires-L8`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/010-mires-decoupage-en-lots.md) — `gpu-memory`, la mémoire de la carte par catégorie — attend `mires-L3` et E-GPU-4
- [ ] [`frame-calage-images`](P2-fenetre-carte-graphique-et-affichage/289-boucle-d-image-calage-des-images) — pas lancé : après frame-L4, frame-demande-image (mêmes fichiers) et frame-L6b ; avant pres
- [ ] [`frame-accroche-entrees`](P2-fenetre-carte-graphique-et-affichage/290-boucle-d-image-accroche-des-entrees) — dans crates/t3dd_frame : le point d'accroche au début du nœud 1 (BoundarySampler::sample,
- [ ] [`frame-presentation-tardive`](P2-fenetre-carte-graphique-et-affichage/291-boucle-d-image-presentation-tardive) — pas lancé : attend frame-accroche-entrees, qui crée InputSinceBoundary dans t3dd_frame ; s
- [ ] [`presentation-L2`](P2-fenetre-carte-graphique-et-affichage/292-affichage-rythme-et-redessin-a-la-demande) — presentation rythme et redessin a la demande — pas lancé : attend `presentation-L1`
- [ ] [`presentation-L3`](P2-fenetre-carte-graphique-et-affichage/293-affichage-marqueurs-et-latence) — presentation marqueurs et latence — pas lancé : attend `presentation-L2`, `gpu-L7`
- [ ] [`gpu-L8`](P2-fenetre-carte-graphique-et-affichage/294-carte-graphique-diagnostic-et-reouverture-de-l-appareil) — gpu diagnostic et reouverture de l appareil — pas lancé
- [ ] [`vulkan-L1`](P2-fenetre-carte-graphique-et-affichage/295-carte-graphique-vulkan-premier-jeu) — vulkan realisation du premier jeu — pas lancé (conçu sans être mesuré : aucune machine de mesure Vulkan)
- [ ] [`d3d12-L1`](P2-fenetre-carte-graphique-et-affichage/296-carte-graphique-d3d12-premier-jeu) — d3d12 realisation du premier jeu — pas lancé (conçu sans être mesuré : aucune machine de mesure Windows)
- [ ] [`metal-L2`](P2-fenetre-carte-graphique-et-affichage/299-carte-graphique-metal-chemin-de-composition) — metal chemin de composition — pas lancé : attend en plus `gpu-L4b` et `metal-pont-image-cible`
- [ ] [`presentation-L4`](P2-fenetre-carte-graphique-et-affichage/300-affichage-camera-reprojection-hdr) — remis par fenetre-L1 (presentation.md amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) point 4) : le profil de sortie d'un éc
- [ ] [`presentation-L5`](P2-fenetre-carte-graphique-et-affichage/301-affichage-manuel-de-l-utilisateur) — presentation manuel de l utilisateur — pas lancé : attend `presentation-L3`, `entrees-L2`
- [ ] [`entrees-L2`](P2-fenetre-carte-graphique-et-affichage/302-affichage-entrees-carte-et-echantillonnage) — entrees carte et echantillonnage — pas lancé : attend `entrees-L1`, `frame-accroche-entrees`, `commandes-puits-actions` ; contrat des modules : l'heure au point de service : ctx.clock() (core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md)
- [ ] [`entrees-L3`](P2-fenetre-carte-graphique-et-affichage/303-affichage-entrees-manettes-par-gilrs) — gilrs 0.11.2 au Cargo.toml racine ; libudev admise (réponse 5), dite au rapport
- [ ] [`entrees-L4`](P2-fenetre-carte-graphique-et-affichage/304-affichage-entrees-manettes-natives-windows) — rusty-xinput 1.3.0, admis par cargo deny
- [ ] [`fenetre-L2`](P2-fenetre-carte-graphique-et-affichage/305-affichage-fenetre-plateformes-prises-en-charge) — remis par fenetre-L1 (presentation.md amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) points 3, 4, 8, 16 et 21 (i)) : window
- [ ] [`exemple-L2`](P2-fenetre-carte-graphique-et-affichage/306-affichage-exemple-camera-lue-au-debut-de-l-image) — exemple camera lue au debut de l image — pas lancé : attend `exemple-L1`, `entrees-L2`, `presentation-L2`, `frame-presentation-tardive`
- [ ] [`exemple-L3`](P2-fenetre-carte-graphique-et-affichage/307-affichage-exemple-rendu-minimal-sans-liaison) — exemple rendu minimal sans liaison fixe — pas lancé : attend `exemple-L2`, `presentation-L4`, `gpu-L7`, `metal-pont-L2`, les premiers lots de `render-graph.md` et `shaders-et-pipelines.md`
- [ ] [`basse-latence-L1`](P2-fenetre-carte-graphique-et-affichage/308-affichage-basse-latence-outils-des-fabricants) — basse latence outils des fabricants — pas lancé : attend `presentation-L3`, `frame-accroche-entrees`, F31 étendue dans les lots de `gpu.md`, la ligne de la table des modules de `core.md` (
- [ ] [`win32-pont-L1`](P2-fenetre-carte-graphique-et-affichage/309-affichage-pont-windows-vers-le-systeme) — windows 0.62 à ses options ; inscription dans tools/frontieres-autorisees.txt par l'agent
- [ ] [`apple-pont-L1`](P2-fenetre-carte-graphique-et-affichage/310-affichage-pont-apple-vers-le-systeme) — objc2-game-controller, objc2-foundation à leurs options ; inscription (DEC-086)
- [ ] [`android-pont-L1`](P2-fenetre-carte-graphique-et-affichage/311-affichage-pont-android-vers-le-systeme) — ndk à ses options ; inscription (DEC-086)
- [ ] [`openxr-pont-L1`](P2-fenetre-carte-graphique-et-affichage/312-affichage-pont-openxr-chargeur-et-instance) — openxr 0.22.0, option loaded seule ; inscription (DEC-086)
- [ ] [`xr-L1`](P2-fenetre-carte-graphique-et-affichage/313-affichage-casque-module-openxr) — casque module openxr — pas lancé : attend `openxr-pont-L1`, `presentation-L2`, `vulkan-pont-xr`, `d3d12-pont-xr`, `gpu-L4`
- [ ] [`commandes-puits-actions`](P2-fenetre-carte-graphique-et-affichage/318-commandes-puits-d-actions) — dans crates/t3dd_command : le trait, sa réalisation tendue par le nœud 1, son test ; fichi
- [ ] [`vulkan-pont-xr`](P2-fenetre-carte-graphique-et-affichage/320-carte-graphique-vulkan-pont-realite-etendue) — openxr 0.22.0 au Cargo.toml racine, sans option par défaut (téléchargement à demander au m
- [ ] [`d3d12-pont-xr`](P2-fenetre-carte-graphique-et-affichage/321-carte-graphique-d3d12-pont-realite-etendue) — comme vulkan-pont-xr ; conçu sans être mesuré sur la machine de mesure
- [ ] [`metal-pont-xr`](P2-fenetre-carte-graphique-et-affichage/322-carte-graphique-pont-metal-realite-etendue) — objc2-compositor-services 0.3.2 (téléchargement à demander au mainteneur) ; la fonction re
### P3 rendu
- [ ] [`graphe-accord-pipelines`](P3-rendu-3d-editeur-et-personnages/337-graphe-de-rendu-accord-des-pipelines) — le refus nommé d'un écart de cibles, les replis déclarés d'eux-mêmes
- [ ] [`outils-lancer-avec-la-cle`](P3-rendu-3d-editeur-et-personnages/338-outillage-lancer-avec-la-cle-machine) — l'éditeur et les exemples lancés en développement avec la clé de la machine, par dev.progr
- [ ] [`metal-concurrence-porte`](P3-rendu-3d-editeur-et-personnages/339-carte-graphique-metal-compilation-concurrente) — la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour pré
### Éditeur, autres pas
- [ ] [`editeur-cadence`](P3-rendu-3d-editeur-et-personnages/351-editeur-cadence-d-affichage) — pas 3b
- [ ] [`editeur-sans-fenetre`](P3-rendu-3d-editeur-et-personnages/352-editeur-sans-fenetre) — pas 4
- [ ] [`editeur-disposition`](P3-rendu-3d-editeur-et-personnages/354-editeur-disposition-des-panneaux) — pas 5
- [ ] [`editeur-transactions`](P3-rendu-3d-editeur-et-personnages/355-editeur-transactions) — pas 6

### Lots de raccord demandés par les specs validées (chacun avant les lots qui en dépendent)
- [ ] `socle-philox-slang` — miroir Slang de Philox et fonctions transcendantes déterministes (DEC-360) ; avant 024 L10, L11, L13, 026, 030
- [ ] `rendu-deux-tailles` — précision R-U2 au texte de 014 et son code (DEC-349) ; avant 032 L1
- [ ] `terrain-precision-014` — précisions R-TV-1, R-TV-2 au texte de 014 (DEC-351) ; avant les lots de 030 qui en dépendent
- [ ] `monde-vue-au-pas` — vue « au pas k » du monde (`StepView`), précision au design du monde (DEC-364) ; avant les lots de 027 qui lisent le passé et 028
- [ ] demandes D-1, D-2, D-3, D-5, D-6 au dépôt `../Trillion3D-Physics` (027, partie 018, §13.3 : plusieurs mondes, tâches du moteur, une couche de phase large, requêtes en lots, sauvegarde filtrée) ; avant le lot du pont de 027
- [ ] précisions demandées par 015 (E-R2, E-R3), 023 (D-1, D-10, D-15, D-16) et 024 (R-OCI) aux designs validés — portées par les lots nommés dans ces specs
- [ ] Banc `prep-pgo-bolt` (spec 023, 027 §3.8.1) — à lancer avant P7 : il tranche le défaut de l'optimisation guidée par profil et de BOLT

## Bancs de mesure — en une série de nuit, avant le rapport de fin de P1 (DEC-223, DEC-224, DEC-235)
- [ ] [`ordonnanceur-L6`](P1-coeur-du-moteur/039-ordonnanceur-banc-de-mesure) — banc bench/ordonnanceur, partie « canaux » comprise (DEC-136) ; seconde passe : parties «
- [ ] [`ecs-L9`](P1-coeur-du-moteur/074-monde-bancs-de-mesure) — six bancs (dont, DEC-136, bench/ecs-structure sur des lots du jeu de lignes de 16 octets à
- [ ] [`ecs-L11`](P1-coeur-du-moteur/076-monde-banc-des-instantanes) — DEC-136 : banc bench/ecs-instantane, dans les deux portées (all, marked) ; seconde passe :
- [ ] [`frame-L8`](P1-coeur-du-moteur/093-boucle-d-image-bancs-de-mesure) — bancs ; seconde passe : B6, B7, B8, cas à 480 Hz, profils de cœurs ; `002-boucle-d-image` A1
- [ ] [`frame-L10`](P1-coeur-du-moteur/095-boucle-d-image-bancs-resimulation) — DEC-136 : bancs bench/resimulation, bench/session-solo (« accord » entre le build solo et
- [ ] [`reglages-L7`](P1-coeur-du-moteur/108-socle-reglages-banc-de-mesure) — banc bench/reglages
- [ ] [`scene-L9`](P1-coeur-du-moteur/121-scenes-bancs-de-mesure) — bancs ; seconde passe : fusion de 10⁶ objets ; troisième passe (demandes d'ecs.md, scene.m
- [ ] [`prep-image-par-image`](P1-coeur-du-moteur/124-boucle-d-image-bancs-image-par-image) — neuf
- [ ] [`prep-ecs-contention`](P1-coeur-du-moteur/130-monde-bancs-contention) — neufs
- [ ] [`prep-grande-maquette`](P1-coeur-du-moteur/131-scenes-bancs-grande-maquette) — neuf
- [ ] [`prep-scene-fusion`](P1-coeur-du-moteur/132-scenes-bancs-fusion-de-scene) — neuf
- [ ] [`prep-monde-cle`](P1-coeur-du-moteur/136-monde-bancs-monde-a-cle) — neuf
- [ ] [`prep-panne-systeme`](P1-coeur-du-moteur/137-socle-bancs-panne-du-systeme) — neuf
- [ ] [`prep-durable-plateforme`](P1-coeur-du-moteur/138-socle-bancs-stockage-durable) — neuf, plus tard
- [ ] [`outils-recompilation-dependants`](P1-coeur-du-moteur/194-outillage-mesure-recompilation-dependants) — le cas de mesure « corps privé changé » : le temps de chaque dépendant, publié ; l'écart d
- [ ] [`mesure-cache-build`](P1-coeur-du-moteur/196-outillage-mesure-cache-de-build-partage) — la mesure qui tranche le cache de build partagé (agent de mesures, séries existantes)
- [ ] [`core-L9`](P1-coeur-du-moteur/217-socle-bancs-de-mesure) — cinq bancs de ce design, dont bench/pool (DEC-129) ; seconde passe : B2 et les tampons dir
- [ ] [`commandes-L9`](P1-coeur-du-moteur/241-commandes-banc-de-latence) — banc bench/commandes-latence ; seconde passe : avec prep-commandes-recherche mesuré
- [ ] [`bancs-L1`](P2-fenetre-carte-graphique-et-affichage/315-affichage-bancs-latence-garde-contre-sans-garde) — bancs latence et garde contre sans garde — pas lancé : attend `exemple-L2`, `presentation-L3`
- [ ] [`bancs-L2`](P2-fenetre-carte-graphique-et-affichage/316-affichage-bancs-cadence-entrees-et-presentation) — bancs cadence entrees et presentation — pas lancé : attend `presentation-L2`, `entrees-L2`, `entrees-L4`
- [ ] [`bancs-L3`](P2-fenetre-carte-graphique-et-affichage/317-affichage-bancs-camera-relue-avant-soumission) — bancs camera relue avant soumission — pas lancé : attend `presentation-L4`, `exemple-L3`, `bancs-L1`

## Chantiers suivants (ni design ni lots)
- [ ] chantier P4 — assets
- [ ] chantier P5 — physique
- [ ] chantier P6 — monde ouvert
- [ ] chantier P6b — animation, audio, interface
- [ ] chantier P6c — terrain, végétation
- [ ] chantier P6d — PNJ, navigation, foules
- [ ] chantier P6e — séquenceur, film
- [ ] chantier P7 — code de jeu
- [ ] chantier P8 — éditeur complet
- [ ] chantier P8b — export web
- [ ] chantier P8c — modèles IA
- [ ] chantier P9 — réseau
- [ ] chantier P9b — serveurs
- [ ] chantier P9c — production virtuelle
- [ ] chantier P10 — rendu avancé
- [ ] chantier P11 — configurateurs, jumeaux

## Ranger les anciens amendements dans les designs (DEC-322)
> Choix du mainteneur, 2026-12-18 : finaliser toutes les specs, d'abord ce rangement, puis les specs restantes. Chaque fichier `NNN-<sujet>-decision-…` entre dans le texte de son design, comme pour la boucle d'image ; les validations du mainteneur restent dans le bloc « Validation » ; aucune promesse retirée. Les renvois « amendment N » des commentaires du code changent après la fusion des lots en cours.
- [x] `008-modules-et-compilation` (workspace, 63 décisions) — essai de la méthode : chaque décision est devenue une section du design (§15.21 à §15.78), sans fusion fine dans le texte des §15.1 à §15.20 ; les renvois de `docs/` suivent
- [x] `011-affichage-a-l-ecran-et-latence` (presentation, 73 décisions) — rangé en §15.1 à §15.39, fusion fine à faire
- [x] `005-ordonnanceur-de-taches` (93 décisions) — rangé en §15.1 à §15.83, fusion fine à faire
- [x] `010-carte-graphique` (gpu, 125 décisions) — rangé en §15.1 à §15.79, fusion fine à faire
- [x] `007-commandes-et-pilotage` (143 décisions) — rangé en §15.1 à §15.114, fusion fine à faire
- [x] `001-socle-du-moteur-et-reglages` (core, 216 décisions) — rangé en §15.1 à §15.114, fusion fine à faire
- [ ] les renvois « amendement N » des autres specs, de la liste et des règles — script `repointer.py` passé (les renvois sans étiquette pointent vers la spec entière) ; reste : les renvois nus (sans nom de fichier) des fichiers à plusieurs documents, et les plages
- [ ] les renvois « amendment N » des commentaires du code (après la fusion de `metal-dessin` et de `frame-L7-suite`) — reste t3dd_ecs, t3dd_frame, t3dd_command, t3dd_engine, après l'étape 1

## Specs restantes (DEC-323) — toutes VALIDÉES le 2026-12-19
> Chaque sujet : étude d'Unreal finie, recherche sourcée, questions au mainteneur, spec au format de P1, relectures, statut RELUE ; VALIDÉ par le mainteneur. Une case se coche à VALIDÉ.
### P3
- [x] [`eclairage-et-matieres`](P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres) — spec `016-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`ombres-ciel-et-image`](P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image) — spec `008-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`image-temporelle`](P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution) — spec `007-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur
- [x] [`niveaux-de-rendu`](P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu) — spec `004-…` écrite (DEC-363) — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`lumiere-indirecte`](P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte) — spec `003-…` écrite (DEC-364) — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
### P4
- [x] [`chargement-des-assets`](P4-assets-et-chargement/017-chargement-des-assets-en-continu) — spec `007-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur
- [x] [`registre-et-cuisson`](P4-assets-et-chargement/018-registre-et-preparation-des-assets) — spec `008-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
### P5
- [x] [`physique`](P5-physique/027-physique) — spec `009-…` **RELUE**, alignée sur `../Trillion3D-Physics` (DEC-362) ; seconde passe du validateur en cours — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
### P6
- [x] [`interface-en-jeu`](P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu) — spec réécrite `039-…` (DEC-356) **RELUE** ; l'ancien brouillon `001-…` à `023-…` est retiré par le lot qui repointe `tools/crates.tsv`, `16-decoupage-en-crates.md` et `crates/t3dd_ui/Cargo.toml` vers `039-…` — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`animation`](P6-monde-animation-audio-terrain-foules-film/019-animation) — spec `009-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur
- [x] [`audio`](P6-monde-animation-audio-terrain-foules-film/020-audio) — spec `010-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur
- [x] [`particules`](P6-monde-animation-audio-terrain-foules-film/026-particules) — spec `011-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`terrain-et-vegetation`](P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation) — spec `020-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`sequenceur-et-film`](P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation) — spec `006-…` **RELUE** ; la navigation en sort (DEC-357), dossier à renommer — **VALIDÉE le 2026-12-19** par délégation du mainteneur
- [x] [`monde-ouvert`](P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert) — neuf (DEC-360) ; crate `t3dd_world` ; à faire ; reprend la demande `R-TV-20` de la spec 030 (naissance et sauvegarde des objets posés par le graphe de placement) — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`pnj-navigation-et-foules`](P6-monde-animation-audio-terrain-foules-film/373-pnj-navigation-et-foules) — neuf (DEC-357, DEC-360) ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`cheveux-et-poils`](P6-monde-animation-audio-terrain-foules-film/371-cheveux-et-poils) — neuf (vu à la relecture de la spec 018, 2026-12-19) : rendu, simulation et cuisson des cheveux (courbes importées d'Alembic par 018 §3.39.1) ; aucune spec ne le porte ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`tissu-et-vetements`](P6-monde-animation-audio-terrain-foules-film/376-tissu-et-vetements) — neuf (vu à la relecture de la spec 371, 2026-12-19) : vêtement porté par un personnage animé (attache peinte au maillage, distance au corps, solveur sur la carte graphique, niveaux de détail) ; 027 §3.17 fixe seulement le contrat du module `cloth` et 019 le renvoie ailleurs ; aucune spec ne le porte ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
### P7
- [x] [`jeu-livre`](P7-code-de-jeu/023-jeu-livre-au-joueur) — spec `025-…` **RELUE** ; écarts du validateur global corrigés — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`code-de-jeu`](P7-code-de-jeu/029-script-et-code-de-jeu) — spec `006-…` **RELUE** — **VALIDÉE le 2026-12-19** par délégation du mainteneur
### P8
- [x] [`outils-de-debogage`](P8-editeur-complet-export-web-et-ia/365-outils-de-debogage) — spec `006-…` écrite (DEC-364) — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`travail-en-equipe`](P8-editeur-complet-export-web-et-ia/366-travail-en-equipe) — étude seulement ; avant P10 (DEC-355) — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`export-web`](P8-editeur-complet-export-web-et-ia/374-export-web) — neuf (DEC-360) ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
### P9
- [x] [`reseau`](P9-reseau-serveurs-et-production-virtuelle/028-reseau) — spec `010-…` **RELUE** — **VALIDÉE le 2026-12-19** par délégation du mainteneur
### P10
- [x] [`geometrie-a-detail-infini`](P10-rendu-avance/021-geometrie-a-detail-infini) — étude d'Unreal en brouillon ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`eclairage-global`](P10-rendu-avance/022-eclairage-global) — étude d'Unreal en brouillon ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`ombres-virtuelles`](P10-rendu-avance/025-ombres-detaillees) — étude d'Unreal en brouillon ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`textures-virtuelles`](P10-rendu-avance/031-textures-virtuelles) — étude d'Unreal en brouillon ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture
- [x] [`trace-de-chemins`](P10-rendu-avance/375-trace-de-chemins) — neuf (vu à la relecture de la spec 367, 2026-12-19) : rendu par tracé de chemins pour le film et la référence, avec débruiteurs spatial et temporel ; aucune spec ne le porte ; Unreal l'a ; à faire — **VALIDÉE le 2026-12-19** par délégation du mainteneur, après ajout des manques vus à la relecture

## Déjà fait (fusionné dans develop)
- [x] [`socle-du-moteur-et-reglages`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`boucle-d-image`](P1-coeur-du-moteur/002-boucle-d-image) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`monde-entites-et-composants`](P1-coeur-du-moteur/004-monde-entites-et-composants) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`ordonnanceur-de-taches`](P1-coeur-du-moteur/005-ordonnanceur-de-taches) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`scenes-et-sauvegarde`](P1-coeur-du-moteur/006-scenes-et-sauvegarde) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`commandes-et-pilotage`](P1-coeur-du-moteur/007-commandes-et-pilotage) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`modules-et-compilation`](P1-coeur-du-moteur/008-modules-et-compilation) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`carte-graphique`](P2-fenetre-carte-graphique-et-affichage/010-carte-graphique) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`graphe-de-rendu`](P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`shaders-et-pipelines`](P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`rendu-de-la-scene`](P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene) — spec et design écrits, `Statut : VALIDÉ`
- [x] [`ordonnanceur-L0`](P1-coeur-du-moteur/033-ordonnanceur-manifestes-des-crates) — manifestes des deux crates (DEC-234 : métadonnées seulement, chaque lot ajoute ses dépenda (P1 cœur)
- [x] [`ordonnanceur-L1`](P1-coeur-du-moteur/034-ordonnanceur-topologie-et-classes-de-fils) — topologie, classes de threads ; seconde passe (§3.23) : domaines de cache et nœuds mémoire (P1 cœur)
- [x] [`ordonnanceur-L2`](P1-coeur-du-moteur/035-ordonnanceur-noyau-d-execution) — noyau d'exécution ; lib.rs, fichiers vides de L3 à L5 ; seconde passe : vol « domaine d'ab (P1 cœur)
- [x] [`ordonnanceur-L3`](P1-coeur-du-moteur/036-ordonnanceur-graphe-de-taches) — graphe, liaison, ModulePresence, nœuds exclusifs, BlockOutput ; test burst_rearms_and_neve (P1 cœur)
- [x] [`ordonnanceur-L4`](P1-coeur-du-moteur/037-ordonnanceur-voies-et-minuteurs) — voies, minuteurs, JobRunner ; seconde passe : tolérance et regroupement des minuteurs, mar (P1 cœur)
- [x] [`ordonnanceur-L5`](P1-coeur-du-moteur/038-ordonnanceur-diagnostics-et-reglages) — task., diagnostics, allocation-probe ; seconde passe : champs nouveaux de task. et réglage (P1 cœur)
- [x] [`ecs-L1`](P1-coeur-du-moteur/040-monde-reflexion-des-types) — réflexion ; seconde passe : genres relation, asset_ref, rate, timecode, timecode_format (P1 cœur)
- [x] [`ecs-L2`](P1-coeur-du-moteur/041-monde-derivation-de-la-reflexion) — #[derive(Reflect)] ; seconde passe : attributs color_space, display ; troisième passe (dem (P1 cœur)
- [x] [`ecs-L3`](P1-coeur-du-moteur/042-monde-entites-et-stockage) — monde, entités, stockage, identités, empreintes (par composant aussi, DEC-136) ; drapeau p (P1 cœur)
- [x] [`ecs-L4`](P1-coeur-du-moteur/043-monde-changements-et-requetes) — changements, requêtes ; require_log_window (point d'accroche générique, DEC-136) ; seconde (P1 cœur)
- [x] [`ecs-L5`](P1-coeur-du-moteur/044-monde-ecritures-differees-par-lots) — différé, CreationBatch et son origine (BatchOrigin, une entrée de journal par application (P1 cœur)
- [x] [`ecs-L6a`](P1-coeur-du-moteur/045-monde-base-des-systemes) — la base des systèmes : SystemDecl, SystemNeed, AccessList, conflicts, SystemSetup (avec ra (P1 cœur)
- [x] [`ecs-L6b`](P1-coeur-du-moteur/046-monde-attributs-de-prediction) — les attributs : DEC-136 : predicted des composants, ressources et systèmes et leurs refus (P1 cœur)
- [x] [`ecs-L6c`](P1-coeur-du-moteur/047-monde-regel-des-cles) — le regel à nouvelles clés (troisième passe) : World::rekey, RekeyReport, RekeyRefusal, Key (P1 cœur)
- [x] [`ecs-L7`](P1-coeur-du-moteur/048-monde-placement-et-hierarchie) — placement, hiérarchie, propagation ; Placement, ParentLink et GlobalPlacement déclarés pre (P1 cœur)
- [x] [`ecs-L7b`](P1-coeur-du-moteur/049-monde-points-d-accroche-du-placement) — les points d'accroche du placement dans le monde : TypeRegistry::new déclare les types et (P1 cœur)
- [x] [`ecs-L7c`](P1-coeur-du-moteur/050-monde-passes-de-propagation-allumees) — les passes s'allument : spatial.propagate déclaré passes = "ecs.spatial.depth_passes" (la (P1 cœur)
- [x] [`ecs-L7d`](P1-coeur-du-moteur/051-monde-passes-de-propagation-pour-de-vrai) — ce qu'ecs-L7c laisse, avec un porteur : les passes s'allument pour de vrai : le champ Syst (P1 cœur)
- [x] [`ecs-archetypes-directs`](P1-coeur-du-moteur/052-monde-ajout-direct-a-l-archetype) — l'ajout de plusieurs types va droit à l'archétype d'arrivée : insert_all_now, AddValues, l (P1 cœur)
- [x] [`ecs-lots-de-creation-reutilises`](P1-coeur-du-moteur/053-monde-lots-de-creation-reutilises) — un lot de création se réemploie sans allouer : un CreationBatch n'a aujourd'hui ni clear n (P1 cœur)
- [x] [`reglages-graphe-de-pas`](P1-coeur-du-moteur/054-boucle-d-image-reglage-recompilant-le-graphe-de-pas) — une nouvelle valeur d'un réglage partagé à cible step_graph recompile le graphe de pas : a (P1 cœur)
- [x] [`mondes-graphe-de-pas`](P1-coeur-du-moteur/055-boucle-d-image-graphe-de-pas-des-mondes-secondaires) — le graphe de pas d'un monde non principal suit ses attentes step_graph : aujourd'hui seul (P1 cœur)
- [x] [`modules-ressources-rechargees`](P1-coeur-du-moteur/056-modules-ressources-rechargeables) — un module dit au registre des réglages qu'une de ses ressources est rechargée : aujourd'hu (P1 cœur)
- [x] [`mondes-naissances`](P1-coeur-du-moteur/057-monde-naissance-et-mort-des-mondes-secondaires) — un monde non principal naît et meurt par la façade : aujourd'hui aucun chemin du moteur ne (P1 cœur)
- [x] [`present-rechargements-restants`](P1-coeur-du-moteur/058-affichage-rechargements-restants) — present dit rechargées ses deux autres cibles : present.thread_class (cible present_thread (P1 cœur)
- [x] [`ecs-premiere-lecture`](P1-coeur-du-moteur/060-monde-premiere-lecture-des-changements) — un passage de requête à since = 0 ne filtre pas par changement (la première passe voit les (P1 cœur)
- [x] [`ecs-journal-sorties`](P1-coeur-du-moteur/061-monde-journal-des-sorties) — la seconde suite du journal (les sorties), la version de la dernière sortie, removals_sinc (P1 cœur)
- [x] [`ecs-pas-de-piste`](P1-coeur-du-moteur/062-monde-pas-du-monde-suit-sa-piste) — le pas d'un monde est celui de sa piste : World::open_step(step, StepTime { tick, anchor } (P1 cœur)
- [x] [`ecs-entretien`](P1-coeur-du-moteur/063-monde-entretien-du-stockage) — l'entretien du stockage ne tient pas le monde lié : StorageBinding::upkeep_share, que seul (P1 cœur)
- [x] [`ecs-commutateurs`](P1-coeur-du-moteur/064-monde-lecture-des-commutateurs) — deux accès de requête lisent le commutateur d'un type avec la ligne : Switch<T> (lecture) (P1 cœur)
- [x] [`ecs-L8`](P1-coeur-du-moteur/065-monde-commandes-et-reglages) — commandes, WorldRead/WorldAccess implémentés, réglages (dont ecs.authority.check ; DEC-236 (P1 cœur)
- [x] [`ecs-L8b`](P1-coeur-du-moteur/066-monde-commandes-du-monde-deuxieme-partie) — points 2, 3, 4, 5, 6 (a), 8 et 10 de `004-monde-entites-et-composants` 52.1 (la part du monde ; celle de la (P1 cœur)
- [x] [`ecs-L8c`](P1-coeur-du-moteur/068-monde-demonstration-de-l-exemple) — la démonstration de l'exemple (demo.move, types et systèmes prédits, écrivains structurels (P1 cœur)
- [x] [`projet-module-du-jeu`](P1-coeur-du-moteur/071-modules-module-propre-au-jeu) — point 4 de core.md amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) : une crate de jeu déclare son propre module dans son man (P1 cœur)
- [x] [`tasks-interrupteur-systemes`](P1-coeur-du-moteur/072-ordonnanceur-interrupteur-des-systemes) — vérifiées par git diff --name-only develop...<branche> le 2026-12-09 : doublons-9-en-jeu e (P1 cœur)
- [x] [`ecs-L8a`](P1-coeur-du-moteur/073-monde-lecture-du-stockage-par-commandes) — la part du stockage lue par les commandes : impl t3dd_command::WorldRead for StorageShare, (P1 cœur)
- [x] [`ecs-L10`](P1-coeur-du-moteur/075-monde-retour-en-arriere-du-monde) — DEC-136 : tout le code de l'option rollback de la crate (ombre, nœuds de photo, contrôle d (P1 cœur)
- [x] [`frame-L0`](P1-coeur-du-moteur/078-boucle-d-image-modules-et-manifeste) — modules déclarés, fichiers vides (dont ceux de L9), manifeste (DEC-234 : métadonnées et op (P1 cœur)
- [x] [`frame-L1`](P1-coeur-du-moteur/079-boucle-d-image-temps-et-pistes) — temps et pistes ; TrackRole dans TrackSpec, TrackGroup (DEC-136) ; seconde passe : Rate da (P1 cœur)
- [x] [`frame-L2`](P1-coeur-du-moteur/080-boucle-d-image-conducteur-et-anneau) — conducteur, anneau ; crochet de piste TrackHook (LotChoice::Run ou NotYet, redemandé à la (P1 cœur)
- [x] [`frame-L3`](P1-coeur-du-moteur/081-boucle-d-image-gabarit-du-pas) — gabarit du pas, nœuds 1, 2, 9, 10, lot de service, budget lu à k+1 ; DEC-136, sans code d' (P1 cœur)
- [x] [`frame-L3b`](P1-coeur-du-moteur/082-boucle-d-image-frontiere-et-naissances) — la frontière, les naissances, les réglages par piste : ce que frame-L3 n'a pas pu écrire : (P1 cœur)
- [x] [`frame-L4`](P1-coeur-du-moteur/083-boucle-d-image-publication-et-cadence) — publication, interpolation, cadence ; seconde passe : follow_sim, sample_at, sample_many (P1 cœur)
- [x] [`frame-L5`](P1-coeur-du-moteur/084-boucle-d-image-sommeil-et-reveil) — sommeil, réveil ; l'armement du réveil au repos du journal et son test (frame.md amendemen (P1 cœur)
- [x] [`frame-L5b`](P1-coeur-du-moteur/085-boucle-d-image-sommeil-jusqu-a-l-echeance) — une piste dort jusqu'à l'échéance de ses systèmes : le nœud de bilan lit World::next_deadl (P1 cœur)
- [x] [`frame-vidage`](P1-coeur-du-moteur/086-boucle-d-image-noeuds-de-vidage) — les nœuds de vidage au graphe de service : le graphe de service se lie au monde à S6 (à S2 (P1 cœur)
- [x] [`frame-suite-publication`](P1-coeur-du-moteur/087-boucle-d-image-reprise-de-publication) — la reprise d'une suite rompue par le conducteur (étage ajouté, emplacement sauté ou repris (P1 cœur)
- [x] [`frame-disparitions`](P1-coeur-du-moteur/088-boucle-d-image-disparitions) — tout le point 2 de l'amendement 21 tel que les points 13 et 14 le précisent : les disparit (P1 cœur)
- [x] [`frame-L6a`](P1-coeur-du-moteur/089-boucle-d-image-commande-statut) — ce que lot/P1-frame-L6 tient, retouché : frame.status (toutes les pistes sans track, la pr (P1 cœur)
- [x] [`frame-jeton-arret`](P1-coeur-du-moteur/090-boucle-d-image-jeton-d-arret) — ExternalClockSource::run reçoit &DedicatedContext ; l'enveloppe StopToken de t3dd_frame es (P1 cœur)
- [x] [`frame-L6b`](P1-coeur-du-moteur/091-boucle-d-image-cellule-de-controle) — premier temps (après frame-L3b et commandes-L14) : la cellule de contrôle dans le TrackLot (P1 cœur)
- [x] [`reglages-L1`](P1-coeur-du-moteur/101-socle-reglages-base-des-valeurs) — t3dd_settings ; manifeste complet ; src/file/mod.rs et src/commands/mod.rs vides ; valeurs (P1 cœur)
- [x] [`reglages-L2`](P1-coeur-du-moteur/102-socle-reglages-macros-de-declaration) — t3dd_settings_macros, crate créée entière (simulation exige scope = track, DEC-136) ; sa s (P1 cœur)
- [x] [`reglages-L3`](P1-coeur-du-moteur/103-socle-reglages-fichiers-de-reglages) — fichiers de réglages ; seconde passe : partagé ou local, file::merge3, ligne #:schema, TOM (P1 cœur)
- [x] [`reglages-L4a`](P1-coeur-du-moteur/104-socle-reglages-les-reglages-restants) — les réglages setting. laissés à L4 : setting.strict_files, schema_directive, dev_user_dir, (P1 cœur)
- [x] [`reglages-L4b`](P1-coeur-du-moteur/105-socle-reglages-commandes-de-reglage) — les commandes setting. du §9 (dont setting.get_fingerprint, DEC-136) et la commande neuve (P1 cœur)
- [x] [`reglages-L5`](P1-coeur-du-moteur/106-socle-reglages-lot-renvoye-a-un-autre) — pas un lot : demande à core-LT5 (P1 cœur)
- [x] [`reglages-defaut-par-cle`](P1-coeur-du-moteur/109-socle-reglages-defaut-par-cle) — un réglage à clé peut avoir un défaut par clé : declare_keys reçoit un défaut facultatif a (P1 cœur)
- [x] [`reglages-cle-au-milieu`](P1-coeur-du-moteur/110-socle-reglages-cle-au-milieu-du-nom) — la dérivation Settings sait placer la clé d'un réglage à clé au milieu de son nom (frame.f (P1 cœur)
- [x] [`scene-L0`](P1-coeur-du-moteur/111-scenes-squelette-de-la-crate) — squelette : manifeste (sans t3dd_module ; hôtes du module, server compris, DEC-136), lib.r (P1 cœur)
- [x] [`scene-L1`](P1-coeur-du-moteur/112-scenes-format-et-migration) — format et migration ; seconde passe : écrivain TOML 1.0, ligne #:schema, clés réservées, p (P1 cœur)
- [x] [`scene-L2`](P1-coeur-du-moteur/113-scenes-document-et-identites) — document, identités, index ; seconde passe : AssetRef, source_key ; troisième passe (deman (P1 cœur)
- [x] [`scene-L3`](P1-coeur-du-moteur/114-scenes-compositions) — compositions ; seconde passe : instances différées (P1 cœur)
- [x] [`scene-L4`](P1-coeur-du-moteur/115-scenes-projection-et-chargement) — projection, chargement, nœud S4 ; lots du nœud S4 d'origine Service { owner: "scene" }, ch (P1 cœur)
- [x] [`scene-L5`](P1-coeur-du-moteur/117-scenes-editions-et-annulation) — éditions, annulation (P1 cœur)
- [x] [`scene-L8`](P1-coeur-du-moteur/120-scenes-comparaison) — comparaison ; seconde passe : diff sémantique (déplacé, renommé, chemins lisibles) (P1 cœur)
- [x] [`prep-temps-rationnel`](P1-coeur-du-moteur/123-socle-bancs-temps-rationnel) — neuf (P1 cœur)
- [x] [`prep-memoire`](P1-coeur-du-moteur/125-socle-bancs-memoire) — complément (P1 cœur)
- [x] [`prep-maths`](P1-coeur-du-moteur/126-socle-bancs-maths) — complément (P1 cœur)
- [x] [`prep-frame-attente`](P1-coeur-du-moteur/127-boucle-d-image-bancs-attente-d-image) — complément (P1 cœur)
- [x] [`prep-commandes-socket`](P1-coeur-du-moteur/128-commandes-bancs-socket) — remesure (P1 cœur)
- [x] [`prep-ordonnanceur`](P1-coeur-du-moteur/129-ordonnanceur-bancs-de-preparation) — remesure et complément (P1 cœur)
- [x] [`prep-pistes`](P1-coeur-du-moteur/133-boucle-d-image-bancs-pistes) — neuf (P1 cœur)
- [x] [`prep-commandes-recherche`](P1-coeur-du-moteur/134-commandes-bancs-recherche-de-commandes) — neuf (P1 cœur)
- [x] [`prep-reglages-lecture`](P1-coeur-du-moteur/135-socle-reglages-bancs-lecture) — neuf (P1 cœur)
- [x] [`core-LT5`](P1-coeur-du-moteur/139-socle-admission-des-points-de-reglages) — l'admission des points 1, 5, 7, 9 et 10 de `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md` ; la liste des consta (P1 cœur)
- [x] [`levee-restes`](P1-coeur-du-moteur/140-outillage-valeurs-en-dur-restes-du-code-fusionne) — ce que la règle resserrée du contrôle refuse dans le code déjà fusionné : la macro reflect (P1 cœur)
- [x] [`levee-base`](P1-coeur-du-moteur/141-socle-valeurs-en-dur-de-base) — t3dd_base : 104 constantes Fixed ; 70 refus de structure ; les unités communes publiques ( (P1 cœur)
- [x] [`base-horloge-hote`](P1-coeur-du-moteur/142-socle-horloge-de-l-hote) — l'étape web-target repasse, sans aucune permission dans le code : l'analyse du web pose un (P1 cœur)
- [x] [`tasks-test-reveil`](P1-coeur-du-moteur/143-ordonnanceur-essai-du-reveil-sous-charge) — un test ne fait plus échouer le contrôle complet sous la charge : no_wake_is_lost_when_a_t (P1 cœur)
- [x] [`levee-math`](P1-coeur-du-moteur/144-socle-valeurs-en-dur-des-maths) — t3dd_math : 36 constantes Fixed ; les constantes de dimension pour les longueurs de tablea (P1 cœur)
- [x] [`levee-alloc`](P1-coeur-du-moteur/145-socle-valeurs-en-dur-de-l-allocateur) — t3dd_alloc : 23 réglages en Setting default et Setting bound (É1) ; les facteurs des règle (P1 cœur)
- [x] [`levee-journal-collections-profiling`](P1-coeur-du-moteur/146-socle-valeurs-en-dur-journal-et-profilage) — t3dd_journal, t3dd_collections, t3dd_profiling : 22 réglages en Setting default et Setting (P1 cœur)
- [x] [`levee-reflect`](P1-coeur-du-moteur/147-monde-valeurs-en-dur-de-la-reflexion) — t3dd_reflect, t3dd_reflect_macros : 49 constantes Fixed ; trois réglages de build des moti (P1 cœur)
- [x] [`levee-settings`](P1-coeur-du-moteur/148-socle-reglages-valeurs-en-dur) — t3dd_settings, t3dd_settings_macros : E1 (dérivation des trois ensembles : 32 réglages et (P1 cœur)
- [x] [`reglages-ecriture-directe`](P1-coeur-du-moteur/149-socle-reglages-ecriture-directe) — une écriture directe n'a qu'un juge : le contrôle d'avance sur les valeurs en marche dispa (P1 cœur)
- [x] [`levee-command`](P1-coeur-du-moteur/150-commandes-valeurs-en-dur) — t3dd_command, t3dd_command_macros : 78 défauts et bornes en Setting default et Setting bou (P1 cœur)
- [x] [`levee-mcp-utcp`](P1-coeur-du-moteur/151-commandes-valeurs-en-dur-de-mcp-et-utcp) — t3dd_mcp, t3dd_utcp : McpSettings dérivé (dépendance t3dd_settings), défauts et bornes dan (P1 cœur)
- [x] [`levee-tasks`](P1-coeur-du-moteur/152-ordonnanceur-valeurs-en-dur) — t3dd_tasks, t3dd_topology : les défauts une fois, depuis TaskSettingSets (33 refus, la dou (P1 cœur)
- [x] [`tasks-arret`](P1-coeur-du-moteur/153-ordonnanceur-arret-sans-attente-des-fils) — t3dd_tasks : l'arrêt n'attend plus les workers de service endormis (ordonnanceur.md amende (P1 cœur)
- [x] [`tasks-liberation-graphes`](P1-coeur-du-moteur/154-ordonnanceur-liberation-des-graphes-retires) — un défaut du moteur, dans du code fusionné : un graphe retiré peut ne jamais être libéré s (P1 cœur)
- [x] [`scene-preuves`](P1-coeur-du-moteur/155-scenes-preuves-par-essais) — des preuves seulement, sur du code fusionné : cinq des douze essais que la table des défau (P1 cœur)
- [x] [`tasks-ecarts-controle`](P1-coeur-du-moteur/156-ordonnanceur-ecarts-du-controle) — trois écarts de code dans l'ordonnanceur fusionné : une attente depuis une tâche ou depuis (P1 cœur)
- [x] [`tasks-amorcage`](P1-coeur-du-moteur/157-ordonnanceur-amorcage-par-fil) — t3dd_tasks : la tâche d'amorçage par worker. PrimingKind, PrimingSpec, Priming (retrait à (P1 cœur)
- [x] [`modules-amorcage`](P1-coeur-du-moteur/158-modules-amorcage-par-fil) — un module inscrit sa tâche d'amorçage par PrepareContext::enlist_priming ou DedicatedConte (P1 cœur)
- [x] [`tasks-travaux-panique`](P1-coeur-du-moteur/159-ordonnanceur-travaux-en-panique) — la fusion de core-L6 : même fichier crates/t3dd_tasks/src/job.rs (ordonnanceur.md amendeme (P1 cœur)
- [x] [`commandes-reprise-panique`](P1-coeur-du-moteur/160-commandes-reprise-en-panique) — une reprise de point de reprise (job.resume) qui panique rend ce qu'elle avait pris : la m (P1 cœur)
- [x] [`commandes-reprise-une-place`](P1-coeur-du-moteur/161-commandes-reprise-une-seule-place) — une reprise de point de reprise ne tient qu'une place : le travail que l'appel job.resume (P1 cœur)
- [x] [`tasks-fin-sans-blocage`](P1-coeur-du-moteur/162-ordonnanceur-arret-et-demarrage-sans-blocage) — deux blocages du code fusionné, et ce qu'ils cachent : l'arrêt et le démarrage demandés de (P1 cœur)
- [x] [`tasks-voies-panique`](P1-coeur-du-moteur/163-ordonnanceur-voies-en-panique) — un vidage de voie qui panique rend la voie : aujourd'hui, une panique pendant lane::run_dr (P1 cœur)
- [x] [`alloc-sous-charge`](P1-coeur-du-moteur/164-socle-allocateur-sous-charge) — un ouvrier fait ce qu'il garde avant de poser sa classe, et le démarrage l'attend : épingl (P1 cœur)
- [x] [`alloc-sous-charge-2`](P1-coeur-du-moteur/165-socle-allocateur-sous-charge-lecture-de-classe) — un fil lit sa classe avant de la changer pour la première fois : la première lecture garde (P1 cœur)
- [x] [`tasks-fil-image`](P1-coeur-du-moteur/167-ordonnanceur-fil-appelant-lisible) — la lecture publique du fil appelant : CallingThread { FrameWorker, Conductor, FrameTask, O (P1 cœur)
- [x] [`ordonnanceur-banc-tir`](P1-coeur-du-moteur/168-ordonnanceur-banc-du-tir-de-minuteur) — la mesure d'un tir de minuteur, qui décide de la fusion de tasks-fin-sans-blocage : bench/ (P1 cœur)
- [x] [`ordonnanceur-banc-reprise`](P1-coeur-du-moteur/169-ordonnanceur-banc-poser-puis-reprendre) — la mesure « poser puis reprendre, avec l'exécution » : la partie du point 10 (2) ajoutée à (P1 cœur)
- [x] [`commandes-reveil`](P1-coeur-du-moteur/170-commandes-reveil-du-service) — trois trous que le premier hôte réel a montrés : un appel déposé réveille le service (une (P1 cœur)
- [x] [`commandes-abonnement-lecture`](P1-coeur-du-moteur/171-commandes-abonnement-aux-evenements) — un agent qui observe s'abonne aux événements pour sa propre lecture : event.subscribe et e (P1 cœur)
- [x] [`alloc-pression-apple`](P1-coeur-du-moteur/173-socle-allocateur-pression-memoire-apple) — la lecture de la pression mémoire sous les systèmes d'Apple n'alloue plus : aujourd'hui ci (P1 cœur)
- [x] [`levee-ecs-a`](P1-coeur-du-moteur/174-monde-valeurs-en-dur-premiere-moitie) — t3dd_ecs, pendant ecs-L6a : la déclaration EcsSettings (ce qu'EcsRules tient, 51 refus) (P1 cœur)
- [x] [`levee-ecs-b`](P1-coeur-du-moteur/175-monde-valeurs-en-dur-seconde-moitie) — t3dd_ecs, sur les fichiers d'ecs-L6a : World::apply_rules, apply_step_facts, la fenêtre du (P1 cœur)
- [x] [`levee-frame`](P1-coeur-du-moteur/176-boucle-d-image-valeurs-en-dur) — t3dd_frame : la déclaration FrameConductorSettings (19 réglages tenus) ; frame.sim.backlog (P1 cœur)
- [x] [`levee-scene`](P1-coeur-du-moteur/177-scenes-valeurs-en-dur) — t3dd_scene : la déclaration SceneDocumentSettings (9 réglages lus) ; les bornes du format (P1 cœur)
- [x] [`levee-project`](P1-coeur-du-moteur/178-socle-valeurs-en-dur-du-projet) — t3dd_project : project. dérivé (dépendance t3dd_settings) ; les trois lignes du §9 ; read_ (P1 cœur)
- [x] [`levee-tooling`](P1-coeur-du-moteur/179-outillage-valeurs-en-dur-des-outils) — xtask, tools/conformity, bench/shared : les refus des outils et des bancs (non comptés : à (P1 cœur)
- [x] [`build-aux-bornes`](P1-coeur-du-moteur/180-outillage-build-bornes-des-reglages) — tout réglage de build tient à ses deux bornes (workspace.md amendement [`021-l-etape-build-settings-bornes-des-reglages-de-build`](P1-coeur-du-moteur/008-modules-et-compilation/amendements/021-l-etape-build-settings-bornes-des-reglages-de-build.md), corrigé par l'a (P1 cœur)
- [x] [`reflect-motifs-a-la-compilation`](P1-coeur-du-moteur/181-monde-motifs-prepares-a-la-compilation) — les motifs de texte préparés à la compilation : chaque motif devient, dans la dérivation o (P1 cœur)
- [x] [`levee-exemples`](P1-coeur-du-moteur/182-outillage-valeurs-en-dur-des-exemples) — les exemples tiennent la règle n°4 (workspace.md amendement [`023-retouches-de-levee-tooling-nombres-en-dur`](P1-coeur-du-moteur/008-modules-et-compilation/amendements/023-retouches-de-levee-tooling-nombres-en-dur.md) point 2) : les dix refus de (P1 cœur)
- [x] [`alloc-option-par-cible`](P1-coeur-du-moteur/183-socle-allocateur-option-par-cible) — le socle compile pour iOS : t3dd_alloc ne prend l'option extended de mimalloc en version 3 (P1 cœur)
- [x] [`outils-lancer-un-banc`](P1-coeur-du-moteur/184-outillage-lancer-un-banc) — un banc se lance par l'outil, avec ses réglages (workspace.md amendement [`022-conformite-courte-de-levee-tooling`](P1-coeur-du-moteur/008-modules-et-compilation/amendements/022-conformite-courte-de-levee-tooling.md) point 2) : la (P1 cœur)
- [x] [`service-sans-boucle-a-vide`](P1-coeur-du-moteur/190-boucle-d-image-service-sans-boucle-a-vide) — les sources du conducteur qui tourne à vide ou ne répond plus, hors de la façade, trouvées (P1 cœur)
- [x] [`xtask-essais-charge`](P1-coeur-du-moteur/197-outillage-verrous-de-fichier-rendus) — les verrous de fichier de l'outillage sont rendus explicitement à leur destruction, et non (P1 cœur)
- [x] [`reflect-variantes-par-nom`](P1-coeur-du-moteur/198-monde-variantes-par-nom) — une liste de choix non vide s'écrit dans un réglage par toutes les voies : le lecteur de l (P1 cœur)
- [x] [`core-L0`](P1-coeur-du-moteur/199-socle-manifestes-et-nouvelles-crates) — DEC-226 : plus les six crates neuves de P1 (chacune inscrite par le lot qui la crée) ; la (P1 cœur)
- [x] [`core-L0b`](P1-coeur-du-moteur/200-socle-dependances-communes) — les clés de ordonnanceur, ecs, frame, reglages, scene, une fois chacune (syn, quote, proc- (P1 cœur)
- [x] [`core-L1`](P1-coeur-du-moteur/201-socle-identifiants-et-temps) — handles, StableId, IdSource, temps, UtcClock, TickIndex, TrackId, PlayerId, ModuleName (DE (P1 cœur)
- [x] [`core-L2`](P1-coeur-du-moteur/202-socle-types-de-maths) — nos types de maths sur glam, séries wide (DEC-123), quatre méthodes réécrites (DEC-122) (P1 cœur)
- [x] [`core-L3`](P1-coeur-du-moteur/203-socle-allocateur-et-arenes) — allocateur global, arènes, FrameBuffer, Pool, étiquettes, lectures de la machine, pression (P1 cœur)
- [x] [`core-L4`](P1-coeur-du-moteur/204-socle-collections) — crate t3dd_collections entière ; troisième passe : spsc_round_trip_returns_ownership (T-AU (P1 cœur)
- [x] [`core-L5`](P1-coeur-du-moteur/205-socle-journal) — crate t3dd_journal entière, réveil armé ; seconde passe : sujet facultatif d'un enregistre (P1 cœur)
- [x] [`core-L6`](P1-coeur-du-moteur/206-socle-modules) — crate t3dd_module entière (dont PresentModule::hosts, DEC-136 ; KnownModule et HostSet son (P1 cœur)
- [x] [`core-L6b`](P1-coeur-du-moteur/207-socle-porte-des-commandes-des-modules) — le drapeau de la porte des commandes suit l'état du module (core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 28 (P1 cœur)
- [x] [`modules-garde`](P1-coeur-du-moteur/208-modules-garde) — neuf (2026-11-30, core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) points 189 et 192 ; sur le chemin de la première f (P1 cœur)
- [x] [`essai-repos-service`](P1-coeur-du-moteur/209-boucle-d-image-essai-service-au-repos) — neuf (2026-11-30, correctif ; core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 206) : l'essai service_only_loop (P1 cœur)
- [x] [`journal-reveil-hote`](P1-coeur-du-moteur/210-boucle-d-image-journal-du-reveil-de-l-hote) — neuf (2026-11-30, core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 205 ; hors du chemin de la première fenêtre) (P1 cœur)
- [x] [`core-L7a`](P1-coeur-du-moteur/213-socle-facade-reglages-et-mcp) — le registre de réglages, son application et MCP depuis un hôte sans fenêtre : au démarrage (P1 cœur)
- [x] [`core-L7b`](P1-coeur-du-moteur/214-socle-reste-de-la-facade) — le reste de la façade (ce que la ligne L7 de core.md §14 tenait hors de core-L7a) : la cré (P1 cœur)
- [x] [`core-L8`](P1-coeur-du-moteur/216-socle-crate-projet) — crate t3dd_project (logique des project.) ; marque de construction avec l'état des options (P1 cœur)
- [x] [`core-LT1`](P1-coeur-du-moteur/219-outillage-controles-de-structure) — contrôles de §3.6 (dont le programme serveur, DEC-136, server_graph_refuses_client_module) (P1 cœur)
- [x] [`core-LT2`](P1-coeur-du-moteur/220-outillage-lanceur-de-bancs) — bench-runner (bench/shared) membre du workspace, listes de variables uniques, dev.build_ti (P1 cœur)
- [x] [`core-LT3`](P1-coeur-du-moteur/221-outillage-commandes-de-developpement) — commandes dev. par la macro, catalog, call, dev.math_api.check, dev.math_usage.measure, ét (P1 cœur)
- [x] [`core-LT4`](P1-coeur-du-moteur/222-outillage-conformite-en-rust) — conformité en Rust (dev.conformity.check, paquet tools/conformity et son entrée de members (P1 cœur)
- [x] [`commandes-L1`](P1-coeur-du-moteur/225-commandes-registre-et-files) — t3dd_command : registre, porte, frontière, files, travaux, événements, relevé, scripts, re (P1 cœur)
- [x] [`commandes-L2`](P1-coeur-du-moteur/226-commandes-macros-de-declaration) — t3dd_command_macros ; attribut play = input et ses contraintes (DEC-136) ; seconde passe : (P1 cœur)
- [x] [`commandes-L3`](P1-coeur-du-moteur/227-commandes-liaison-locale) — t3dd_link, ses réglages link. ; Windows : la prise de domaine Unix, la boucle locale TCP e (P1 cœur)
- [x] [`reglages-ecriture-admin`](P1-coeur-du-moteur/228-socle-reglages-ecriture-reservee-aux-admins) — pour qui n'a pas admin, l'écriture d'un réglage qui accorde des portées, lève une confirma (P1 cœur)
- [x] [`commandes-sources`](P1-coeur-du-moteur/230-commandes-sources-des-appels) — neuf (2026-11-30, commandes.md [`003-commandes-architecture.md` §3.1.2](P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md) ; sur le chemin de la première fenêt (P1 cœur)
- [x] [`commandes-L4`](P1-coeur-du-moteur/231-commandes-serveur-mcp) — t3dd_mcp ; seconde passe : rmcp = "=3.11.0", McpHost, serveur minimal en plan B, tracepare (P1 cœur)
- [x] [`commandes-L4d`](P1-coeur-du-moteur/232-commandes-hote-mcp-integre) — un hôte qui sert MCP lui-même : l'option rmcp de t3dd_mcp, allumée par défaut (rmcp, tokio (P1 cœur)
- [x] [`commandes-L4e`](P1-coeur-du-moteur/233-commandes-vraie-attente-mcp) — une vraie attente par l'hôte qui sert MCP lui-même : une réponse pending qui en annonce un (P1 cœur)
- [x] [`commandes-L4c`](P1-coeur-du-moteur/234-commandes-evenements-pour-agents-mcp) — les événements offerts à un agent MCP comme ressources (E3) : chaque sujet est une ressour (P1 cœur)
- [x] [`commandes-L4f`](P1-coeur-du-moteur/235-commandes-cles-de-requete-gardees) — l'hôte qui sert MCP lui-même garde ses clés de requête : GateHost accepte une clé (command (P1 cœur)
- [x] [`commandes-cles-de-requete-uniques`](P1-coeur-du-moteur/236-commandes-cles-de-requete-uniques) — les clés de requête à un seul endroit : la mémoire d'une réponse à clé gardée là où la rép (P1 cœur)
- [x] [`commandes-L5`](P1-coeur-du-moteur/237-commandes-utcp) — t3dd_utcp (P1 cœur)
- [x] [`commandes-L6`](P1-coeur-du-moteur/238-commandes-terminal-et-manuel) — t3dd_cli, réglages de l'outil, branchement des project., manuel ; seconde passe : compléti (P1 cœur)
- [x] [`commandes-L10`](P1-coeur-du-moteur/242-commandes-table-de-synonymes) — la table de synonymes livrée avec le moteur, défaut de command.search.synonyms : des mots (P1 cœur)
- [x] [`commandes-L10b`](P1-coeur-du-moteur/243-commandes-synonymes-completes) — la table de synonymes complétée pour les commandes déclarées depuis commandes-L10, mêmes r (P1 cœur)
- [x] [`commandes-L11`](P1-coeur-du-moteur/244-commandes-etat-des-commandes-globales) — l'état des commandes globales, demandé par reglages-L4b : état publié figé avec le registr (P1 cœur)
- [x] [`commandes-L12`](P1-coeur-du-moteur/245-commandes-frontiere-vue-par-la-boucle) — la frontière vue par la boucle, ce que l'arrêt de frame-L3 demande à t3dd_command : Bounda (P1 cœur)
- [x] [`commandes-L13`](P1-coeur-du-moteur/246-commandes-changements-de-joueurs) — les changements de joueurs datés d'un groupe : trois entrées publiques de t3dd_command : d (P1 cœur)
- [x] [`commandes-L14`](P1-coeur-du-moteur/247-commandes-demandes-de-la-boucle) — ce que la boucle demande au registre pour ses commandes : l'état du propriétaire de la fro (P1 cœur)
- [x] [`commandes-L15`](P1-coeur-du-moteur/248-commandes-fichiers-de-commandes) — les fichiers de commandes.md [`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.1](P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md) (P1 cœur)
- [x] [`p1-simulation`](P1-coeur-du-moteur/250-outillage-exemple-simulation-p1) — C-9 sur p1-simulation à reglages-L4 (P1 cœur)
- [x] [`paired-tracks`](P1-coeur-du-moteur/252-boucle-d-image-pistes-appariees-options-de-crates) — options de crates : rollback (t3dd_command, t3dd_ecs, t3dd_frame), replication (t3dd_ecs), (P1 cœur)
- [x] [`frame-L6`](P1-coeur-du-moteur/253-boucle-d-image-pause-d-un-groupe) — troisième relecture : la pause d'un groupe arrête ses pistes à un pas commun, frame.step a (P1 cœur)
- [x] [`metal-pont-L1`](P2-fenetre-carte-graphique-et-affichage/257-carte-graphique-pont-metal-appareil-et-files) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-empreinte`](P2-fenetre-carte-graphique-et-affichage/258-carte-graphique-pont-metal-empreinte-de-l-appareil) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-boutons`](P2-fenetre-carte-graphique-et-affichage/259-carte-graphique-pont-metal-boutons-de-fenetre) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-plein-ecran`](P2-fenetre-carte-graphique-et-affichage/260-carte-graphique-pont-metal-plein-ecran) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-opacite`](P2-fenetre-carte-graphique-et-affichage/261-carte-graphique-pont-metal-opacite-de-fenetre) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-transaction`](P2-fenetre-carte-graphique-et-affichage/263-carte-graphique-pont-metal-transactions) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-surface`](P2-fenetre-carte-graphique-et-affichage/264-carte-graphique-pont-metal-surface-d-affichage) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-images`](P2-fenetre-carte-graphique-et-affichage/265-carte-graphique-pont-metal-images) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`gpu-L1`](P2-fenetre-carte-graphique-et-affichage/266-carte-graphique-module-et-choix-de-l-appareil) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`entrees-L1`](P2-fenetre-carte-graphique-et-affichage/267-affichage-evenements-clavier-souris) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`frame-demande-image`](P2-fenetre-carte-graphique-et-affichage/268-boucle-d-image-demande-d-image) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`gpu-L2`](P2-fenetre-carte-graphique-et-affichage/269-carte-graphique-ressources) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`platform-avis-fenetres-ecrans`](P2-fenetre-carte-graphique-et-affichage/270-affichage-avis-fenetres-et-ecrans) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`gpu-L3`](P2-fenetre-carte-graphique-et-affichage/271-carte-graphique-files-de-commandes) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`facade-fil-principal`](P2-fenetre-carte-graphique-et-affichage/272-socle-facade-fil-principal) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`gpu-L4`](P2-fenetre-carte-graphique-et-affichage/273-carte-graphique-presentation-des-images) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`fenetre-L1`](P2-fenetre-carte-graphique-et-affichage/274-affichage-fenetre-ouverture-et-evenements) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`gpu-L4-images`](P2-fenetre-carte-graphique-et-affichage/275-carte-graphique-images-de-presentation) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`gpu-metal-accords`](P2-fenetre-carte-graphique-et-affichage/276-carte-graphique-metal-accords-d-appareil) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-copies`](P2-fenetre-carte-graphique-et-affichage/277-carte-graphique-pont-metal-copies) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`metal-L1`](P2-fenetre-carte-graphique-et-affichage/278-carte-graphique-metal-appareil-et-presentation) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`frame-etages-en-marche`](P2-fenetre-carte-graphique-et-affichage/279-boucle-d-image-etages-en-marche) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`gpu-porte-image`](P2-fenetre-carte-graphique-et-affichage/280-carte-graphique-porte-de-l-image) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`presentation-L1`](P2-fenetre-carte-graphique-et-affichage/281-affichage-premiere-image-a-l-ecran) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`exemple-L1`](P2-fenetre-carte-graphique-et-affichage/282-affichage-exemple-fenetre-qui-s-affiche) — P2 (P2 fenêtre (GPU, présentation))
- [x] [`commandes-appel-local`](P2-fenetre-carte-graphique-et-affichage/283-commandes-appel-local) — le pas 1b d'editeur.md (editeur-geste-sans-allocation) (P2 fenêtre (GPU, présentation))
- [x] [`commandes-source-locale`](P2-fenetre-carte-graphique-et-affichage/284-commandes-source-locale) — core-piste-du-programme (P2 fenêtre (GPU, présentation))
- [x] [`core-piste-du-programme`](P2-fenetre-carte-graphique-et-affichage/285-socle-piste-du-programme) — le pas 3 d'editeur.md (editeur-lien) (P2 fenêtre (GPU, présentation))
- [x] [`calibreur-apercu`](P2-fenetre-carte-graphique-et-affichage/286-affichage-calibreur-apercu-de-l-interface) — le sous-menu Outils › Débogage, l'onglet Calibreur et ses volets, toutes les mires grisées (P2 fenêtre (GPU, présentation))
- [x] [`gpu-L4b`](P2-fenetre-carte-graphique-et-affichage/297-carte-graphique-image-acquise-comme-cible) — gpu image acquise comme cible — lot fusionné (P2 fenêtre (GPU, présentation))
- [x] [`metal-pont-image-cible`](P2-fenetre-carte-graphique-et-affichage/298-carte-graphique-pont-metal-image-comme-cible) — metal pont image comme cible — lot fusionné (P2 fenêtre (GPU, présentation))
- [x] [`xr-L2`](P2-fenetre-carte-graphique-et-affichage/314-affichage-casque-d-apple-visionos) — la bibliothèque standard de Rust pour aarch64-apple-visionos (installée, DEC-254) (P2 fenêtre (GPU, présentation))
- [x] [`modules-reouverture`](P2-fenetre-carte-graphique-et-affichage/319-modules-reouverture) — dans crates/t3dd_engine : la commande, ses événements, ses tests ; fichiers à fixer à son (P2 fenêtre (GPU, présentation))
- [x] [`controle-metal-cibles-telephone`](P2-fenetre-carte-graphique-et-affichage/323-outillage-controle-metal-cibles-telephone) — xtask/src/features.rs, xtask/src/commands/features.rs, tools/check.sh, .github/workflows/c (P2 fenêtre (GPU, présentation))
- [x] [`editeur-vitesse`](P3-rendu-3d-editeur-et-personnages/347-editeur-vitesse-de-reaction) — pas 1
- [x] [`editeur-geste-sans-allocation`](P3-rendu-3d-editeur-et-personnages/348-editeur-geste-sans-allocation) — pas 1b
- [x] [`editeur-commandes`](P3-rendu-3d-editeur-et-personnages/349-editeur-commandes) — pas 2
- [x] [`editeur-auto-essai-hors-livre`](P3-rendu-3d-editeur-et-personnages/353-editeur-auto-essai-hors-du-livre) — pas 4b
- [x] [`editeur-fichiers`](P3-rendu-3d-editeur-et-personnages/362-editeur-ouvrir-un-projet) — ouvrir un projet du disque
- [x] [`editeur-grille-sans-bruit`](P3-rendu-3d-editeur-et-personnages/363-editeur-grille-sans-bruit) — grille provisoire
