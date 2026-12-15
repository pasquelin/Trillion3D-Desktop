# reglages — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié
Index : [reglages.md](../reglages.md)

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs **sans attendre les mesures préparatoires** (DEC-223). Pour
chaque point qui attend une mesure, ce design dit le défaut qu'il prend en attendant, le banc qui
tranchera et la règle qui choisira : entre deux options mesurées, la plus rapide au-delà du bruit
l'emporte, quelle que soit la taille du gain ; dans le bruit, le défaut reste et se remesure ; quand
chaque option gagne sur un point, on les combine (DEC-103, DEC-130). Là où c'est possible, le défaut
est un réglage déclaré (DEC-105). Le code part sur ces défauts ; la mesure les corrige par
amendement. Rien ne suppose un trait de la machine de mesure (DEC-148). Le design reste `SOUMIS`.

**Ce qui change dans cette passe**

| Point | Où | Ce qui change |
|-------|----|---------------|
| la mesure du rapport entre niveaux de cœurs (`cpu.level_ratio`) ne disait pas comment écarter les boucles interrompues, que le banc `prep-ordonnanceur` retire d'abord : le moteur aurait mesuré autrement que le banc | §3.6, §3.20 | la méthode du banc, pas à pas, alignée sur `ordonnanceur.md` §3.25 point 3 : un participant par cœur physique permis quand la topologie distingue cœurs et fils (sinon par processeur logique, dit par `level_ratio_hardware_threads_not_told`), échéance commune, **retrait des boucles interrompues** (au-delà de `task.throttle.level_interrupt_factor` fois la plus grande des médianes des participants qui ont gardé au moins `task.throttle.level_least_durations` durées), coupure en **autant de groupes que de niveaux lus**, rapport des médianes du groupe le plus lent et du plus rapide ; **aucun participant au minimum : le fait est absent** (raison `no_participant_at_least_durations`) ; trois réglages, déclarés par `ordonnanceur.md` §9 et repris au §3.20 : `level_interrupt_factor` (2), `level_least_durations` (64), et `task.throttle.confined_probes` (0, coupé), troisième indice de `cpu.throttled` |
| textes restés d'avant la passe de cohérence | §13 (tables des passes) | `assumed_level_ratio` et le repli de 4 ne sont plus décrits comme en vigueur ; `level_calibration_ms` garde 20 ms, la valeur que le banc mesure |
| `prep-reglages-lecture` n'est plus « avant la porte » | §3.9, §12, §14 | mesuré après la validation ; L1 code la copie publiée ; les cinq questions de la fiche sont tranchées ou ont un défaut (R-M2 à R-M6) |

**À trancher par la mesure** (chaque ligne : le point, le défaut pris en attendant, le banc, la règle)

| N° | Point | Défaut pris en attendant | Réglage ? | Banc qui tranchera | Règle qui choisira |
|:--:|-------|--------------------------|-----------|--------------------|--------------------|
| R-M1 | lire un réglage dans une boucle chaude (T-REG-5, §3.9) | la **copie publiée** : un champ ordinaire, pris une fois par exécution du système | non : c'est la forme même de la lecture ; un réglage mettrait un test dans chaque lecture, le coût que la copie évite | `prep-reglages-lecture` | une série de `R1` (copie publiée) plus lente que `R0` (constante) au-delà du bruit, à un nombre de lecteurs ou sous un écrivain : la cause se cherche et se corrige par amendement (un champ que le compilateur ne garde plus dans un registre, par exemple) ; `R1` plus rapide que `R0` au-delà du bruit : le témoin est faussé, rien ne se lit avant d'en avoir trouvé la cause ; les rivales (`AtomicU64`, `RwLock`, `arc-swap`) sont publiées, preuve chiffrée de T-REG-5 ; 0 allocation par passe attendu |
| R-M2 | question 1 de la fiche : une colonne par lecteur, ou une colonne partagée ? | **tranchée par le design** : une colonne par lecteur, comme le banc est écrit. Dans le moteur, les workers d'un système prennent des plages disjointes d'une même colonne, alignées sur les blocs de l'ECS (`ecs.md`) : c'est le même accès à la mémoire que des colonnes séparées ; une colonne partagée découpée sans cet alignement mesurerait un faux partage que l'ECS évite | — | — | — |
| R-M3 | question 2 : l'opération `y = x × réglage` est-elle la bonne ? | **tranchée** : oui. C'est l'usage le plus courant d'un réglage dans une boucle (un facteur), et celui où l'écart compte le plus : la copie publiée laisse le compilateur sortir la lecture de la boucle et la vectoriser, une lecture atomique ou un verrou à chaque élément l'interdisent | — | — | — |
| R-M4 | question 3 : publier, ou non, le coût de la prise de la référence de `R1` ? | **tranchée** : non, pas par ce banc. Il la prend derrière un verrou du banc, qui tient lieu de l'ordonnanceur ; son chiffre ne serait pas celui du moteur. Le vrai coût (l'accès à la ressource de l'ECS et sa marque de version, payés une fois par exécution d'un système) se publie sur le vrai code par `bench/reglages`, scénario « lecture » (`reglages-L7`), et par les bancs de l'ECS | — | — | — |
| R-M5 | question 4 : `R1` sous l'écrivain à 120 écritures par seconde | **tranchée** : gardé et lu par la même règle que R-M1. C'est le cas du moteur : une version s'applique à l'étape 1c, entre deux exécutions des systèmes, jamais pendant une lecture ; l'effet de l'écrivain sur `R1` (`writer_effect`) est publié | — | — | — |
| R-M6 | question 5 : la classe de qualité de service des lecteurs | **à trancher par la mesure** : aucune classe posée, comme le banc est écrit (la comparaison de `R1` à `R0` est relative : les deux subissent le même placement) | non (un réglage du banc, pas du moteur) | `prep-reglages-lecture`, avec une variante qui pose aux lecteurs la classe des workers de frame (`ordonnanceur.md`), à ajouter au banc | si le verdict de `R1` face à `R0` change d'une variante à l'autre, celui de la variante à la classe des workers de frame fait foi : c'est la condition du moteur ; sinon, rien ne change |
| R-M7 | lire un réglage en marche ou le figer au build (§3.13) | lu en marche (un champ de la copie publiée) | le moment de prise d'effet de chaque réglage est déjà déclaré | `bench/reglages`, scénario « build contre exécution » (`reglages-L7`) | un réglage passe au build dès que la constante est plus rapide au-delà du bruit et qu'aucune combinaison ne rattrape l'écart (DEC-130) |
| R-M8 | la mesure de `cpu.level_ratio` et le troisième indice de `cpu.throttled` : `task.throttle.level_calibration_ms` (20 ms, TM-2), `level_interrupt_factor` (2), `level_least_durations` (64), `confined_probes` (0, coupé, TM-4) | les défauts du banc ; le troisième indice coupé | oui, les quatre (déclarés par `ordonnanceur.md` §9) | `prep-ordonnanceur`, partie Aprobe (comparaison à une mesure longue, boucles interrompues comptées, séparation des groupes) | la règle d'`ordonnanceur.md` §3.25 point 3 et §9, que son architecte tient |
| R-M9 | la classe des workers de service (`task.service_class`) | `economy` | oui | remesure au calme de `prep-ordonnanceur` | la règle d'`ordonnanceur.md` (son architecte) |
| R-M10 | le poids et la vitesse de notre lecteur et de notre écrivain JSON du fichier du joueur (DEC-127) | notre lecteur et notre écrivain | non : le choix est celui du mainteneur (DEC-127) | `bench/reglages`, scénario « fichier du joueur » (`reglages-L7`) | budgets : au plus 150 Kio ajoutés au jeu livré, écriture de 200 clés en 1 ms au plus ; lecture publiée. Un budget manqué se corrige dans notre code ; si rien ne le fait tenir, le repli (`serde_json` seul) rouvre DEC-127 : la question revient au mainteneur avec les chiffres |
| R-M11 | les tailles et délais de la tâche de réglages : `setting.user_save_delay_ms` (500), `setting.queue_capacity` (1 024), `setting.delta_capacity` (4 096), `setting.fact_settle_ms` (2 000) | les valeurs du §9 | oui, tous | `bench/reglages`, scénarios « rafale » et « profil » ; `prep-ordonnanceur`, partie E (fréquence des changements de mode d'énergie) | délai d'écriture : le plus petit pour lequel un glissé de 2 s n'écrit le fichier qu'une fois, après le geste ; file : elle tient la plus grosse rafale mesurée sans `command.busy` ; tampon de version : la plus grosse version mesurée y tient sans grandir ; délai de confirmation d'un fait : au-delà de l'intervalle le plus court mesuré entre deux bascules du mode d'énergie |

Se mesurent sans rien choisir (budgets publiés ; un budget manqué est un défaut, corrigé) : le coût
d'une écriture, d'une bascule de profil, d'un champ appliqué à l'étape 1c, du gel et de la première
résolution, la mémoire face aux estimations du §6 et le délai entre une écriture et son application
dans chaque piste (`bench/reglages`) ; le taux de fausses alertes du contrôle des valeurs en dur
(`dev.hardcoded.check` sur le code de P1), qui ne retarde pas le blocage.

**Ce que les bancs doivent changer** (transmis par l'agent qui conduit ; ce design n'écrit pas dans
`bench/`) : `prep-reglages-lecture` ajoute la variante de R-M6, une classe posée aux lecteurs, celle
des workers de frame.

**Questions au mainteneur : toutes tranchées.** Les huit questions du design sont tranchées
(DEC-108, DEC-127 ; texte et réponses plus bas) ; tout ce qui se tranche par la mesure est dans la
table ci-dessus. La lecture de l'architecte qui restait, la question 9, est **tranchée le
2026-11-19 par DEC-224, option (a)** (recommandation suivie) ; son texte reste ci-dessous pour
mémoire.

9. **Le contrôle des valeurs écrites en dur bloque-t-il dès son entrée ?** (question 5, DEC-108 :
   il bloque ; §3.15) — **tranchée : (a), DEC-224** : il bloque dès son entrée, à `core-LT5`,
   sans lot où il ne ferait qu'avertir. *Pour l'auteur d'un jeu* : rien ne change dans son jeu ; c'est la façon dont
   le moteur se garantit tout réglable.
   (a) **recommandé** — bloquant dès son entrée (passe `core-LT5`) : une fausse alerte arrête une
   fusion jusqu'à ce qu'une constante nommée et justifiée ou la liste admise la lève ; le taux de
   fausses alertes est publié ;
   (b) un lot où il ne fait qu'avertir, le temps de corriger le code déjà écrit, puis bloquant.
   (Qu'il avertisse seulement est exclu : DEC-108 le veut bloquant.)

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| boucle `t3dd_settings` ↔ `t3dd_module` et dépendance de `t3dd_settings` vers la façade (`SettingsBuilder::new` nommait `KnownModule`, de `t3dd_module`, et `HostKind`, de `t3dd_engine`) | §4, §14 (L1) | `KnownModule`, `HostSet`, `HostKind`, `HostProfile` sont des formes de donnée de `t3dd_base` (`core.md` §4, lot `core-L1`) ; `t3dd_settings` ne dépend ni de `t3dd_module` ni de `t3dd_engine` ; l'annuaire n'a qu'un nom, `&'static [KnownModule]` |
| deux formes de domaine : `settings.*` pour les réglages de ce design, `setting.*` pour ses commandes ; `tasks.*` pour ceux de l'ordonnanceur, `task.*` pour ses commandes | §3.3, §3.6, §3.9, §3.11, §9, et partout | un seul espace de domaines, au singulier (`commandes.md` §9.3) : les réglages de ce design s'écrivent `setting.*` (`setting.author_files`, `setting.user_file`, `setting.facts_override`…), ceux de l'ordonnanceur `task.*` (exemple de §3.3 compris). Les noms de fichiers et de formats (`settings.json`, `t3dd.settings.v1`, `settings.schema.json`) et les tables `[settings.values]` et `[settings.select]` d'une scène ne sont pas des noms de réglage : ils ne changent pas. `ordonnanceur.md` renomme ses réglages de même (demande, ci-dessous) |
| un objet, deux noms : `SettingSet` (`core.md`) et `SettingSetDecl` | — | le nom de ce design, `SettingSetDecl`, est repris par `core.md` (`ModuleDeclarations::settings`) |
| rapport entre niveaux de cœurs fixé à 4 sous macOS et iOS (`task.throttle.assumed_level_ratio`), DEC-105, DEC-148 ; amendement d'`ordonnanceur.md` (`fbc4886`, §3.25 point 3, §9) | §3.6, §3.20 | `task.throttle.level_ratio` (`auto`, dérivé du fait **`cpu.level_ratio`**, déclaré au §3.6 : mesuré au démarrage par la méthode saturée avec la boucle de la sonde), `task.throttle.level_calibration_ms` (20) ; `task.throttle.slowdown_factor` lit `level_ratio`. **Aucun repli chiffré** : aucun rapport fixe ne remplace la mesure (décision de l'agent qui conduit, 2026-11-19 ; DEC-142, DEC-105 point 1, DEC-148 point 2) : quand le fait manque, la sonde est bloquée et le dit (`level_ratio_unmeasured`), et l'auteur peut poser le rapport par fichier de plateforme. Dernière lecture : `level_ratio`, `slowdown_factor` et `release_factor` sont des `Option<f64>` (la forme facultative, seule à admettre une règle qui rend vide) ; le fait peut manquer aussi quand sa mesure est coupée ; sa remesure n'a lieu que quand rien n'est en vol, donc au chargement suivant ; `level_calibration_ms` prend effet à la prochaine mesure |

**Demande à `ordonnanceur.md`** (passe de cohérence) : ses réglages `tasks.*` deviennent `task.*`
(domaine au singulier, celui de ses commandes) ; la table de §3.20 de ce design les nomme déjà
ainsi.

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-210 ; les familles T-AUD, T-UI, T-MON,
T-EFX, T-JEU, T-EDI et T-WEB de `docs/regles/03-techniques-de-pointe.md` ; DEC-215 à DEC-218.

| Écart ou décision | Où | Ce qui change | Test qui le tient |
|-------------------|----|---------------|-------------------|
| DEC-192, DEC-206, T-UI-7, T-JEU-12 : une seule portée de la personne | §3.3, §3.4, §3.8, §9, §14 (L1, L3, L4) | `scope = user`, une valeur par profil ; adresse `nom@user:<profil>` ; valeurs de départ lues de la plateforme à la création du profil, `setting.user.follow_platform` ; défauts aux minimums XAG 101 et 102 et des Game Accessibility Guidelines, posés par P3b et P6b | `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts`, `unknown_user_address_refused` (L1), `user_profile_file_round_trips` (L3), `user_profile_follows_platform_when_asked` (L4) |
| T-MON-1, T-MON-4, T-MON-14, T-EFX-24 : familles neuves | §3.18 | `ui_access.*`, `input.*`, `world.cell.*` et voisins (sous-domaines cédés), `water.*`, `traffic.*`, `effects.*` et leurs règles (taille de cellule `simulation` et de build, rayon dérivé, budgets en fraction, effets par plateforme en fraction de la période d'image) | revue de la table ; C-9 quand ils seront déclarés |
| DEC-185 : réglages audio | §3.18 | inchangés depuis la seconde passe (blocs lus à l'ouverture, unités dB, dBTP, LKFS, échantillons) | `resolves_on_synthetic_machines` |
| DEC-203, T-JEU : rechargement et jeu livré | §3.20 | `reload(module)` = rechargement du code sur le poste, au prochain lancement dans un jeu livré ; seuls les réglages `player` se changent dans un jeu livré | — |
| `etude-editeur.md` §5 : l'éditeur hors du projet | §3.18, §3.20, §14 (L2) | `editor.*` en portée `user` ou sur le poste, sources `project`, `platform`, `scene` refusées | `editor_settings_refuse_project_source` (L2) |
| accord avec l'autre architecte | §3.20 | `frame.output.background_rate_hz` en `Option<Rate>` ; `frame.ui.budget_permille`, `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille` (relatifs au pas, T-JEU-5), `frame.output.redraw`, `frame.publish.threads` (défaut dérivé au démarrage), `task.panic.on_system` conformes ; `task.editor.class_while_playing` à marquer `only_in = development` | — |
| DEC-142, DEC-148 : faits d'accessibilité par plateforme | §3.19 | une ligne par plateforme | conçu |
| sonde de bridage de l'autre architecte (`ordonnanceur.md` §3.25, point 3) | §3.6, §3.20, §14 (L1) | fait **dérivé** `cpu.throttled` (lu, jamais écrit par un auteur ; classé par son fournisseur `t3dd_tasks` avec les réglages `task.throttle.*` ; cycle refusé au gel) ; fait `clock.resolution_ns` ; réglages `task.throttle.*` relus, dont `min_resolution_multiple`, `factor_margin`, le rapport entre niveaux (aujourd'hui `level_ratio`, dérivé du fait mesuré `cpu.level_ratio`, sans repli chiffré : passe de cohérence ci-dessus et préparation de la validation), `probe_iterations = auto` et la règle du facteur, et deux combinaisons refusées ; `task.service_class` sans choix `idle_while_imaging` (la classe par image reste une candidate, `ordonnanceur.md` §13) ; fait affiché par la façade, lu depuis `t3dd_tasks` | `derived_fact_cycle_refused` (L1) ; table des machines synthétiques |
| DEC-215 : faits de la troisième passe | §3.6, §3.19 | `host.caller_may_wait` (façade), `memory.returns_to_system` (`t3dd_alloc`), `device.class` (façade ou hôte), chacun avec sa ligne par plateforme ; `os` reste le nom du système (aucun `os.family`) | table des machines synthétiques |
| DEC-215, T-WEB-5 : les deux chemins de l'export web | §3.19, §3.20, §14 (L3), Export web | tous les fichiers par `StorageBackend`, jamais `std::fs` dans `t3dd_settings` ; rien pour un jeu natif | `settings_round_trip_on_memory_storage` (L3) |


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-144, DEC-145, DEC-148,
DEC-152, DEC-154, DEC-170, DEC-171, DEC-180, DEC-181 ; les lignes T-REG-4, T-REG-5, T-PIL-5 de
`docs/regles/03-techniques-de-pointe.md` ; les parties « P1 » de
`etude-p1-commandes-reglages-scene.md`, `etude-equipe.md`, `etude-debug.md`,
`etude-usages-hors-jeu.md`, `etude-animation.md`, `etude-pnj-navigation.md`, `etude-audio.md`. Le
design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : types rationnel et espace colorimétrique | §3.3 | `Rate` et `ColorSpace` (types de `core.md`) dans la liste fermée | `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values` |
| accord avec `frame.md` : `frame.output.rate_hz` « vide, ou une `Rate` » | §3.3, §12, §14 (L1) | forme facultative `Option<T>` sur les types de la liste fermée : vide (`{}` en TOML, `null` en JSON) distinct d'absent, schéma `anyOf`, bornes sur la seule valeur présente | `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent` (L1) |
| DEC-181 : cadences par piste et par sortie | §3.4 | portée `output` à côté de `track`, adresses `nom@output:<sortie>` et `nom@track:<piste>` ; le contenu est à `frame.md` ; puis l'accord fini avec `frame.md` §3.16 point 5 : entrée commune pour tout étage, `main` sans adresse, frontière d'un étage au début de son image, maître de phase en portée `global`, codes `not_per_output` et `unknown_output` ; `frame.output.rate_hz` est en portée `output` dans `frame.md` §9 | `output_scope_resolves_per_output`, `output_born_gets_resolution`, `output_common_entry_applies_to_every_stage` |
| DEC-145 : partagé contre local | §3.11, §9 | table de ce qui se versionne ; fichier utilisateur de développement par projet, hors du projet (`setting.dev_user_dir`) ; état de l'éditeur dans `.t3dd/local/`, non versionné | `dev_user_file_is_per_project_and_outside` |
| DEC-143, DEC-145, DEC-188 : fusion des fichiers de réglages par clé | §3.11, §8, §9 | `file::merge3`, conflits dans `[[merge_conflict]]` gardés dans le fichier (DEC-188), `setting.file.merge`, appelée par le pilote de git | `settings_merge3_*` |
| T-REG-4, DEC-154 : schéma dans le projet, TOML 1.0 à l'écriture | §3.11, §8, §9 | `setting.schema.generate`, directive `#:schema`, `setting.schema_directive` | `schema_file_validates_all_shipped_files`, `author_file_written_is_toml_1_0` |
| T-REG-5 : lecture sans coût prouvée | §8, §12 | banc contre `AtomicU64`, `RwLock`, `arc-swap` | `prep-reglages-lecture` |
| DEC-152, T-PIL-5 : texte non fiable | §3.14, §8 | textes et positions de fichiers marqués dans `setting.export` et les lectures | `export_marks_file_texts_untrusted` |
| DEC-144 : débogage | §3.3, §3.18 | marque `only_in` ; famille `debug.*`, jamais `simulation` | `development_settings_absent_from_production`, `debug_setting_cannot_be_simulation` |
| DEC-180, DEC-170, DEC-171 et l'étude audio : familles réservées | §3.18 (nouvelle) | `anim.*`, `npc.*`, `nav.*`, `crowd.*`, `audio.*` : noms et règles ; aucun budget de famille redéclaré, la seule clé est `frame.family.<famille>.budget_permille` (`frame.md`) ; réglages audio par plateforme de forme dérivée (bloc de départ, bloc maximal, sonie à −24 et −18 LKFS, **hypothèses à relire**) ; unités dB, dBTP, LKFS, échantillons (`ecs.md` §3.14) | `resolves_on_synthetic_machines` (périphériques audio synthétiques) |
| DEC-142, DEC-148 : chemins par plateforme | §3.19 (nouvelle) | table capacité, chemin, repli, état | — |
| techniques | §8 | lignes T-REG-4, T-REG-5, T-PIL-5, T-DOC-5 (sa part) | — |

**Ce qui n'est pas repris, et pourquoi.** Le « profil de rendu hors ligne » (un profil nommé qui
change d'un coup échantillons, obturateur, résolution et passes, `etude-usages-hors-jeu.md` §9.6) est
à P6e : le mécanisme des profils (§3.5) suffit déjà. Les valeurs audio elles-mêmes se déclarent en
P6b, qui relira le texte de Sony.

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md`, l'étude
`docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| `simulation` par monde | exige `scope = track` | §3.3, §3.17 (nouvelle) |
| valeurs imposées | un monde client prend les réglages `simulation` de son autorité, par le mécanisme du rejeu, au même pas ; écriture refusée | §3.16 (ce que ce design fournit), §3.17, §4 |
| empreinte | `setting.get_fingerprint` sur les réglages `simulation` d'une piste | §3.17, §9 |
| réglages du multijoueur | la liste de ceux que P1 pose, leur design, leur règle, l'option qui les fait exister ; `net.*` reste au module de P9 | §3.17 |
| D12 | passe à « oui » | §7 |
| preuves | trois tests | §12 |
| secrets | **retirés de P1** (relecture de conformité) : aucun réglage de P1 n'en a l'usage, et un code sans usage n'entre pas ; la place est réservée à P9b, avec la règle qu'il devra tenir (source de session seulement) | §3.3 (ligne retirée), §3.17, §4, §12, §14 |
| état de l'art, techniques, export | une ligne d'état de l'art (valeurs qui doivent correspondre entre serveur et client) ; `T-NET-1` ; les réglages imposés à l'export | §8 |
| lots | aucun lot nouveau : L1 (imposition, empreinte), L2 (refus de compilation), L4 (`setting.get_fingerprint`, code `setting.imposed_by_authority`) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Les huit questions ci-dessous (« Questions pour le mainteneur ») sont tranchées, le conseil suivi
partout : les six premières le 2026-11-17 (DEC-108), les questions 7 et 8 le 2026-11-18, après la
mesure de `prep-reglages-formats` (DEC-127). Les six premières réponses ne faisaient aucune mesure ; les choix qui attendaient
le banc préparatoire `prep-reglages-formats` sont tranchés depuis sa mesure (dernières lignes de
la table) ; les `[à mesurer : bench/…]` attendent les bancs annoncés.

| Réponse | Ce qui a changé | Sections touchées |
|---------|-----------------|-------------------|
| DEC-130 (2026-11-18) : tout gain lisible compte, plus de seuil relatif entre deux options mesurées | aucun choix ne change (§12, « Lues avec DEC-130 ») ; la règle « chaud ou build » de §3.13 perd son seuil de 2 % : une constante compilée est prise dès qu'elle est plus rapide au-delà du bruit et qu'aucune combinaison (lecture sortie de la boucle, deux versions de la boucle) ne rattrape l'écart | §3.13, §12 (table, « Résultats »), §13 |
| Q7 et Q8 (2026-11-18, DEC-127) : JSON pour le fichier du joueur ; un petit lecteur JSON écrit pour le moteur | conseil suivi : ce que le design appliquait « en attendant » devient le choix ; rien d'autre ne change dans le corps ; le poids et la vitesse du lecteur et de l'écrivain JSON restent à mesurer (`bench/reglages`, scénario « fichier du joueur ») | en-tête, §3.11, §11, §12 (« Résultats »), §13 (écarts, risques, questions 7 et 8), §14 (L3) |
| Q1 : le joueur l'emporte, sauf ce qui est réservé à l'auteur | « question au mainteneur » devient « décidé » | §3.4 (conséquences), §13 (risques) |
| Q2 : tout choix du joueur est gardé, même égal au défaut | idem | §2 (Q-16) |
| Q3 : fichier du joueur en texte lisible | rien : c'était le conseil | — |
| Q4 : dans un jeu livré, seulement les réglages « au joueur », par menu, fichier et ligne de commande | « question au mainteneur » devient « décidé » | §2 (points laissés au design), §3.12 |
| Q5 : le contrôle des valeurs en dur bloque | dit en clair : il bloque (DEC-108) ; bloquant dès son entrée au lot d'outillage LT, sans période d'avertissement, est un choix de l'architecte, conforme à l'option (a) ; une fausse alerte se lève par une constante nommée ou la liste admise | §2 (REG-1), §3.15, §13 (risques) |
| Q6 : le code du jeu ne change pas un réglage en pleine partie | « sous réserve de la question 6 » retiré ; le paragraphe « se reprend par amendement » retiré | §3.10, §9, §13 (écarts, réponses, attendu de `commandes.md`) |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | rien à recalculer : aucun défaut ni budget de ce design n'est exprimé en cadence ; `frame.sim.rate_hz` est déclaré par `frame.md` | — |
| Point ouvert de `commandes.md` §13 : le fait `os.user_data_dir` | réglé : quatre faits « dossiers de l'utilisateur » déclarés, acceptés par `core.md` (§3.7) ; `setting.user_file` lit `os.user_config_dir` | §3.6 (table des faits), §9 (`setting.user_file`), §13 (réponses, attendu de `core.md`) |
| `docs/plan/P1-lots.md` §4 (points 1, 9, 12, 13, 17, 18, 20, 21) et l'amendement de `core.md` (`core-L0b`), décisions de l'agent qui conduit le chantier | ligne de `t3dd_settings_macros` dans `tools/crates.tsv` par `core-L0`, sans régénérer de squelette ; clés de `[workspace.dependencies]` par `core-L0b` seulement (les « lignes ajoutées » de L1 tombent), L1 et L2 l'attendent ; dépendances nommées par lot ; L4 se termine sur les déclarations présentes, C-9 sur `p1-simulation` passe à L6 ; L6 ne possède plus que `settings/project.toml` (coquille de `core-L7`) et `tests/settings_integration.rs`, écrit les réglages de projet que demande `frame-L7`, dépend de `ecs-L8`, `core-L7`, `frame-L7` ; le branchement dans la façade, le module et la frame devient une demande écrite à `core-L7`, `core-L6`, `frame-L1`, `L3`, `L4`, `L6` ; réglages de `commandes.md` déclarés par la façade dans `CommandCoreSettings` (`CommandSettingsValues` à la construction, `Registry::apply_settings` en marche), `link.*` par `t3dd_link`, ceux de l'outil par l'outil | §3.3 (« Qui peut déclarer »), §3.15 (C-9), §3.16, §13 (écarts, attendu de `core.md`), §14 |
| Lecture de conformité courte, point 9 (crates neuves de P1) | le manifeste de L1 nomme ses dépendances une à une ; `t3dd_collections` et `t3dd_journal` sont des crates neuves : L1 attend aussi `core-L5` (sans coût : il attend déjà les sept validations) ; `t3dd_settings_macros` n'est pas nommé par L1 : L2 ajoute cette ligne et la réexportation, exception écrite | §14 (texte d'ouverture, L1, L2) |
| Demande de `scene.md` (résultats de `prep-scene-formats`, règle 7) | `toml_parser` prend l'option `simd` pour tout le moteur (options unies par Cargo) ; `memchr` 2.8.3 (Unlicense OR MIT) entre dans la chaîne de `t3dd_settings`, inscrit à la table des licences. Pour `prep-reglages-formats` : la demande a été amendée le 2026-11-17 (décision du mainteneur : mesurer la chaîne réelle) ; le banc mesure `toml_edit` **avec `toml_parser/simd`** (donc `winnow/simd` et `memchr`), F1 à F6 et leurs règles se lisent sur cette chaîne, la variante sans `simd` est publiée sans verdict ; l'option est confirmée par DEC-125 (`scene.md` validé, `simd` pris). Mesuré : `simd` ne change aucune décision (§12, « Résultats ») | §10 (licences), §12, §13 |
| `P1-lots.md` §4, points 34 et 36 | `settings/platforms/*.toml` et `scripts/reglages-demo.jsonl` de l'exemple donnés à `reglages-L6`, qui les crée ; `TrackId` (avec `TickIndex`) repris de `t3dd_base` (`core-L1`) dans l'esquisse d'API, plus déclaré ici | §4, §12, §14 (L6) |
| `workspace.md` §15.16, demande D1 (amendement du lot LT) | le test `settings_coverage` est marqué `#[ignore = "run by the settings-coverage step"]` : seule l'étape `settings-coverage` de `tools/check.sh` le lance, par `dev.settings_coverage.check` | §12 (C-9), §14 (L4) |
| Lecture de conformité : prise d'effet de `frame.sim.rate_hz` | `reload(resource("track_clock"))` confirmé par l'agent qui conduit le chantier ; un défaut `auto` peut lire d'autres réglages, et ceux dérivés de la cadence suivent son rechargement | §3.3 (`default`), §3.10, §13 (réponse « `frame.md` 2 ») |
| **Décision du mainteneur sur F6** (2026-11-17, DEC-126) | la règle 2 se lit **à la lettre de la demande** : les octets ajoutés par `toml_edit` se comptent par rapport à `serde_json` seul, sans la base commune de la bibliothèque standard ; le chiffre sur la base commune est publié sans verdict ; le lire demanderait d'amender la règle 2. Écrite ici et dans la demande | §3.11, §12 (« Résultats »), §13 (question 7, tranchée : DEC-127) ; `docs/plan/P1-bancs-preparatoires/reglages.md` |
| **Résultats de `prep-reglages-formats`** (`bench/resultats/P1/prep-reglages-formats.json`, commit `4979a19`, Rust 1.100.0, machine pas au repos ; règles 1 à 4 appliquées) | **TOML par `toml_edit`** pour les fichiers de l'auteur (règle 1 : 0,336 ms pour 1 000 clés, une ligne changée, positions rendues) ; **JSON pour le fichier du joueur** (règle 2 : F6 +161,8 Kio au-delà de 150 Kio, F3 tient), lu par notre lecteur à positions et écrit par notre écrivain, flottants par `zmij` ; `toml_edit` hors du jeu livré, derrière l'option `author-files`, déclarée comme réglage de build `setting.author_files` ; les entrées non appliquées du fichier du joueur recopiées à l'identique ; `setting.user_file` en `settings.json` ; `--settings-file` d'après l'extension ; règle 3 publiée (l'arbre à positions est plus rapide que `toml` dès 1 000 clés) ; KDL écarté ; toutes les marques « à mesurer » de ce banc préparatoire remplacées ; deux questions au mainteneur (7 et 8), tranchées par DEC-127 ; demande de banc mise à jour (toolchain 1.100.0, décision sur F6, renvoi aux résultats) | en-tête, §2, §3.2, §3.11, §3.12, §3.13 (`setting.author_files`), §4, §7 (D14), §8, §9 (`setting.user_file`, `setting.author_files`, codes `author_files_absent` et `file_format_unknown`), §10, §11, §12 (« Résultats », scénario « fichier du joueur », tests `player_file_*`), §13, §14 (L1, L3, L7) |

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| Une crate ajoutée : `t3dd_settings_macros` (couche 1, macros) | une crate de plus au squelette (DEC-015 le permet) ; son build (D14), mesuré au rapport | une macro dérivée vit dans une crate de macros ; la mettre dans celle des commandes mêlerait deux propriétaires |
| Les réglages des crates de couche 0, et ceux de `t3dd_command`, sont déclarés par la façade, pas par leur crate | la déclaration n'est pas à côté du code qui lit la valeur | une crate de couche 0 ne peut pas dépendre du registre (couche 1), ni `t3dd_command`, dont `t3dd_settings` dépend ; le nom reste celui de son domaine ; ensemble `CommandCoreSettings`, `CommandSettingsValues` à la construction, puis `Registry::apply_settings` depuis `settings_changed` (§3.3) |
| Le verbe `reload` est demandé à la grammaire de `commandes.md` | un amendement de ce design | « relire depuis le disque et appliquer » n'a pas de verbe dans la liste ; P4 en aura besoin aussi |
| Un système ne peut pas envoyer une écriture `setting.*` : `SystemSendable` n'est implémenté que pour les commandes `scope = track` (`commandes.md` `391a616` §3.15), `DeferredWriter::send` (`ecs.md` `5734fe3` §3.8) la refuse à la compilation, `command.not_sendable_from_system` sur les chemins sans type connu | un système ne peut pas écrire un réglage ; décidé par le mainteneur (question 6, DEC-108) | les réglages sont globaux, appliqués par l'écrivain unique (nœud S1 du lot de service), puis à l'étape 1c de chaque monde : un système n'aurait pas la garantie « appliquée au pas suivant » (§3.10) |
| Les lectures d'état `setting.get`, `setting.source.list` et `setting.pending.list` passent par la tâche de réglages | une latence jusqu'au lot de service suivant de la piste principale, plus le lien | un état cohérent sans seconde copie ni verrou (§11) |
| Un attribut de plus sur chaque réglage à défaut fixe (`machine = none`) | un mot par réglage | DEC-105 tenue par la compilation et par C-9 (§3.3) |
| `xtask` prend `syn` pour le contrôle des valeurs en dur | build de l'outillage ; amendement de `workspace.md` | aucun contrôle des littéraux sans analyse du code ; les lints du compilateur stable ne le font pas |
| Deux formats de fichier : TOML pour l'auteur, JSON pour le joueur ; un lecteur et un écrivain JSON à nous ; une option `author-files` dans `t3dd_settings` | deux syntaxes à tenir et à tester (`parse_never_panics` sur les deux) ; quelques centaines de lignes de plus dans le module `file` ; le fichier du joueur n'a pas de commentaires | règle 2 de `prep-reglages-formats` : TOML pèse 161,8 Kio dans le jeu livré, au-delà de 150 (§12) ; le sens passe toujours par le seul `ReflectReader` ; décidé par le mainteneur (questions 7 et 8, DEC-127) |

### Risques

- Ce design dépend de six designs écrits en même temps (`core.md`, `commandes.md`,
  `ecs.md`, `frame.md`, `ordonnanceur.md`, `scene.md`) : un désaccord se règle par
  amendement avant validation. Le modèle à un écrivain et à versions (§3.10) repose sur la
  direction R1 donnée aux designs de la frame, de l'ECS et de l'ordonnanceur ; s'ils la
  changent, §3.9 et §3.10 se reprennent.
- Le délai entre une écriture et son application dans chaque monde (un cycle du
  conducteur, la tâche, puis le pas suivant de chaque piste) n'est pas mesuré ; le banc
  « plusieurs mondes » le publie. Si une interface d'éditeur le trouve trop long (un
  curseur qui glisse), le repli est une écriture groupée de l'interface, pas un second
  chemin.
- Si l'ECS n'a pas de marque de version des ressources, ou si elle coûte, le repli est un
  compteur de génération par ensemble, lu par le système en début d'exécution.
- `toml_edit` publie souvent : version épinglée exactement, montée dans un lot à part.
- Notre lecteur JSON est du code neuf qui lit un fichier qu'un joueur peut modifier à la main :
  il ne doit jamais paniquer ni boucler (`parse_never_panics` sur des entrées aléatoires ; une pile
  explicite, bornée par la profondeur du schéma, invariant `player_file_depth_within_schema`,
  §3.11). S'il pèse plus que son budget (§12), le repli est `serde_json` seul, avec des erreurs qui
  nomment le réglage sans sa ligne et une clé en double à refuser par notre lecteur de valeurs
  (l'option b de la question 8, non retenue par DEC-127 : un repli qui demanderait de rouvrir la
  question) ; une bibliothèque JSON à positions ne serait proposée qu'après la vérification
  des licences de toute sa chaîne (`cargo deny`, §11).
- Revenir à TOML pour le fichier du joueur (l'option b de la question 7, non retenue par DEC-127)
  serait un amendement : le lecteur et l'écrivain
  JSON disparaissent, le réglage de build `setting.author_files` et l'option `author-files`
  aussi, les codes `setting.author_files_absent` et `setting.file_format_unknown` avec eux, et
  `setting.user_file` revient à `settings.toml` : seuls §3.2, §3.11, §3.12, §3.13, §4, §9 (table
  « Réglages » et codes), §10, §11, §12 (scénario « fichier du joueur », tests `player_file_*`,
  `shipped_build_links_no_toml`), L1, L3 et L7 changeraient, aucun consommateur.
- Le contrôle des valeurs en dur peut donner des fausses alertes, et il bloque (question 5) ;
  qu'il bloque dès son entrée, sans période d'avertissement, est un choix de l'architecte,
  conforme à l'option (a) retenue, confirmé par le mainteneur (DEC-224, question 9 (a)) : une
  fausse alerte arrête une fusion jusqu'à ce qu'une constante
  nommée ou la liste admise la lève. Le taux est mesuré sur le code de P1 et publié ; s'il
  gêne, on corrige l'outil, pas le blocage.
- Le rang de l'utilisateur au-dessus de la scène est tranché (question 1) ; un auteur qui
  oublie la marque « réservé à l'auteur » laisse le joueur changer l'ambiance d'une scène.
  Changer cet ordre après P3 toucherait tous les fichiers.
- Une règle dérivée mal écrite peut donner une valeur absurde sur une machine que la table
  synthétique n'a pas prévue : la valeur est ramenée dans les bornes et l'erreur se voit
  au journal ; la table s'enrichit à chaque fait nouveau (P2, P3).

### Réponses aux « Attendu de `reglages.md` » des autres designs

| Design, point | Réponse |
|---------------|---------|
| `ecs.md` 1 : déclarer ses réglages par ce mécanisme ; `t3dd_settings` ne dépend pas de `t3dd_ecs` | **acceptée.** `t3dd_settings` ne dépend que de `t3dd_reflect`, `t3dd_command` et du socle ; la publication passe par le trait `SettingsPublisher`, que le monde implémente (§4). `t3dd_ecs` déclare ses réglages `ecs.*` par la macro ; `ecs.chunk.*` reçoit un défaut dérivé des caches (DEC-105) |
| `ecs.md` 2 : le monde copie les réglages d'un module dans une ressource à chaque changement, au point de service ; la version de la ressource réveille les systèmes réactifs | **acceptée sur la forme, modifiée sur le moment, et accordée** (`ecs.md` `dca7ceb` : une ressource des valeurs résolues par piste, écrite à la frontière ; le registre reste à la façade) : la copie se fait à l'**étape 1c** du pas, pour un numéro de pas exact par monde (§3.9). Le registre fournit la version, les valeurs typées et les bits des champs changés |
| `ecs.md` 3 : bornes, unités et documentation viennent de `t3dd_reflect`, sans seconde description | **acceptée et accordée** : `#[reflect(range(..), unit = "…")]` ; le défaut s'écrit une fois dans `#[setting(default = …)]`, la réflexion le reprend par `TypeDesc::default_value` (rempli à partir du `Default` du type, `ecs.md` §3.14) ; les fichiers de réglages se lisent par `ReflectReader` de `t3dd_reflect`, sans `serde` (`ecs.md` `5734fe3`, §3.14 et §4 ; §3.11) |
| `frame.md` 1 : réglages résolus mis à jour à l'étape 1c de chaque pas, après les commandes | **acceptée, avec une précision** : l'étape 1c **applique** une version déjà résolue (écritures de champs), elle ne résout rien ; la résolution se fait dans la tâche de réglages (§3.10). L'ordre « après les commandes de 1a et 1b » convient |
| `frame.md` 2 : ses réglages ; la portée « scène » pour `frame.sim.rate_hz` et `frame.time_scale` ; changement de cadence au point de service (nouvelle ancre) | **acceptée, et le pas est fixé ici.** Ces deux réglages sont `scope = track` ; `frame.sim.rate_hz` est `simulation` (rejeu). **`frame.sim.rate_hz` se déclare `takes_effect = reload(resource("track_clock"), reason = "the step duration changes only with a new anchor")`** : la nouvelle valeur est résolue tout de suite et se lit comme « en attente » ; le lot de service de la piste pose la nouvelle ancre et fait d'elle la valeur qui tourne ; elle vaut **à partir du premier pas qui suit ce lot de service**, et ce pas est relevé. Aucun pas ne voit donc une cadence que son horloge n'applique pas. `frame.time_scale` reste immédiat (étape 1c). La forme `auto` d'un défaut demandée par `frame.md` est le défaut `derived` (§3.3), qui peut lire d'autres réglages autant que des faits, et dont `setting.describe` affiche la règle et ce qu'elle lit ; les défauts `auto` dérivés de la cadence (`frame.sim.max_ticks_per_job`, et par lui `max_backlog_ticks`, `max_pending_ticks`) suivent le rechargement de `track_clock` (§3.10). Prise d'effet confirmée par l'agent qui conduit le chantier : `reload(resource("track_clock"))`, `frame.md` s'aligne |
| `frame.md` 3 : réglage par piste, clé suffixée `frame.sim.rate_hz@apercu`, à défaut la piste principale | **acceptée comme adresse, refusée comme nom de réglage** : un réglage `scope = track` a une valeur par monde ; `nom@piste` adresse une entrée de session et une lecture ; sans piste, une écriture de session vaut pour tous les mondes, et une lecture rend une ligne par piste, pas seulement la principale (§3.4) |
| `ordonnanceur.md` 1 : `task.*` déclarés par ce mécanisme ; la façade construit `SchedulerConfig` des valeurs résolues | **acceptée** |
| `ordonnanceur.md` 2 : un changement `task.*` immédiat arrive, la façade le transmet à `Scheduler::apply` | **acceptée** : par `settings_changed` du module de l'ordonnanceur, au nœud S3 du lot de service (§3.10), y compris quand le changement vient d'un fait (topologie relue) |
| `ordonnanceur.md` 3 : le test de couverture vérifie que la valeur déclarée est la valeur effective au démarrage | **acceptée** : `declared_default_is_running_value`, pour chaque ensemble, sur chaque machine synthétique |
| `ordonnanceur.md` 4 : `t3dd_tasks` déclare-t-il lui-même, ou par une donnée que la façade inscrit ? | **lui-même** : `t3dd_tasks` est en couche 1 et peut dépendre de `t3dd_settings`, qui ne dépend pas de lui (§3.3). Seule `t3dd_topology` (couche 0) passe par la façade, et elle n'a pas de réglage : elle **fournit des faits** |
| `ordonnanceur.md` 5 : faits de cœurs par niveau et caches, fournis par `CpuTopology`, défauts `auto` des `task.*` tirés par `from_fact` | **acceptée et étendue** : les faits suivent les niveaux de `CpuTopology`, quel qu'en soit le nombre, avec les cœurs **disponibles** ; `from_fact` s'appelle `derived(…, reads = […])` ; un défaut dérivé accepte la valeur `auto` dans toute source ; il est recalculé quand la topologie relue change (§3.6) |
| `ordonnanceur.md` (troisième passe) : la topologie relue en marche, avec unités permises et quota ; `t3dd_tasks` dépend de `t3dd_settings` (repli : la façade) ; droit « auteur » pour `task.topology.override` | **acceptée** pour la relecture (tâche du lot de service, chaque fait changé poussé au registre, défauts dérivés de `task.*` recalculés, §3.6) ; **acceptée** pour la dépendance (pas de repli) ; **tranchée** pour l'override (accord final, point 7) : un seul mécanisme, les faits donnés (`setting.facts_override`, `--fact`, `setting.fact.simulate`, `writer = author`), d'où la façade construit `CpuTopology::from_description` ; `task.topology.override` disparaît |
| `ordonnanceur.md` (`13a337d`, §13) : le fait `cpu.occupied_units`, fourni par `t3dd_tasks` (unités qu'occupent les threads attachés ou dédiés), qui vaut 0 en P1 | **acceptée** : ligne ajoutée à la table des faits (§3.6), fournisseur `t3dd_tasks`, **change en marche** (un thread attaché qui arrive ou part, à partir de P2) ; poussé au registre comme les autres faits, il recalcule les défauts dérivés qui le lisent (le nombre de workers de frame en premier) |
| `core.md` (troisième passe) : défauts dérivés pour les arènes, les pools et les anneaux du journal ; table à la forme de ce design ; `EngineCoreSettings` ; `settings_changed`, `start`, `stop`, `trim` en tâches de service ; ordre de démarrage | **acceptée** ; l'ordre de démarrage de `core.md` §3.7 fixe la lecture des fichiers au démarrage sur le thread de la façade (§3.11) ; `settings_changed` en tâche de service avec son `ServiceContext` (§3.10) |
| `commandes.md` (troisième passe) : table refaite, `link.enabled` retiré, verbe `reload`, domaine `setting`, avertissements en codes `domaine.raison`, lecture pilotée par la réflexion, §3.15 « plusieurs pistes », `scope = track \| global` | **acceptée** : les écritures de réglages sont `scope = global`, acceptées à la frontière de la piste principale, exécutées par le nœud S1 du lot de service (§3.10) ; un système ne peut pas envoyer d'écriture de réglage : `SystemSendable` n'est implémenté que pour les commandes `scope = track`, donc `DeferredWriter::send` la refuse à la compilation, et `command.not_sendable_from_system` couvre les chemins sans type connu (décidé, question 6, DEC-108) |
| `ordonnanceur.md` 6 : la portée « moteur » est le défaut, chaque réglage nomme une autre portée | **acceptée** ; à quoi s'ajoute DEC-105 : `task.service_workers_max` (« 4, les cœurs efficacité des puces Apple courantes ») devient une règle dérivée ou passe `machine = none` avec une raison qui ne tient pas à la machine ; de même `task.max_participants = auto` est dérivé, `task.service.max_blocking` (« la moitié des workers de service ici ») est dérivé du nombre de workers de service |
| `commandes.md` §3.11 et §13 (« `reglages.md` : §3.11 ») | **acceptée** : domaine `setting`, commandes génériques, `unchanged`, avertissements dans `warnings`, `setting.changed` seulement sur changement effectif, classes d'effet, `module_absent` et `module_off` (§3.2, §3.8, §9) |
| `core.md` §3.9 (ligne `reglages.md`) : sa table de réglages ; l'étape `declare` qui inscrit les réglages d'un module ; réglage d'un module absent inexistant, d'un module éteint lisible | **acceptée** (§3.2) ; ce que sa table doit changer est ci-dessous |
| `commandes.md` §13 : déclarer le fait `os.user_data_dir` (dossier de données de l'utilisateur, jamais un cache), à côté de `os.user_cache_dir` et `os.user_runtime_dir` ; repli écrit chez lui en attendant | **acceptée** (2026-11-17, après la porte) : les quatre dossiers de l'utilisateur sont des faits du §3.6 (`os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`), fournis par la façade, absents quand le système n'en donne pas ; `persist.backup_dir` dérive d'`os.user_data_dir` et `persist.no_data_dir` couvre le cas absent. Son repli (calcul dans `t3dd_command`) peut tomber dès que `core.md` les fournit |

### Attendu de `core.md`

1. **Ordre de démarrage** (accordé, `core.md` §3.7) : faits de la machine,
   `EngineCoreSettings`, `declare` des modules, lecture des fichiers et gel, ordonnanceur,
   valeurs passées aux crates de couche 0, `start` des modules, conducteur. Avant le gel,
   le socle tourne sur les défauts déclarés et les règles dérivées.
2. **Réglages de couche 0.** La façade déclare un ensemble (`EngineCoreSettings`, domaines
   `memory`, `journal`, `name`, `id`, `module`, `engine`) pour `t3dd_alloc`,
   `t3dd_journal`, `t3dd_collections` et `t3dd_base` ; à côté, `CommandCoreSettings`, les
   réglages de `commandes.md` pour `t3dd_command` (accordé, `core.md` §3.7 et §9 ;
   `CommandSettingsValues` à sa construction, puis `Registry::apply_settings` depuis
   `settings_changed`, §3.3) ; elle leur passe des valeurs ordinaires
   au démarrage et à chaque version.
3. **`settings_changed`.** Un appel facultatif de `RunningModule`, au nœud S3 (modules) du
   lot de service, avec son `ServiceContext`, quand le nœud S1 a produit une version
   (accordé : `core.md` §3.7 et §4) :
   `fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
   values: &dyn SettingSetValue)`, appelé seulement pour les ensembles changés, et au
   `start` avec tous les champs marqués (§3.10).
4. **Le registre est tenu par la façade**, passé au conducteur ; la façade fournit la
   tâche de réglages (le nœud S1 du lot de service de `frame.md` §3.8) et la file des
   réglages.
5. **Copies publiées.** Au `start` d'un module et à la naissance d'un monde, au point de
   service de la piste, la façade insère dans le monde les copies publiées des ensembles
   du module ; elle les retire au `stop` et à la mort du monde.
6. **Faits du socle** (§3.6) — **accepté en entier** par `core.md` (`ee9006c`, §6.3, §6.4,
   §13), avec un écart qu'il dit : sous Windows, la limite d'objet de tâche n'est pas lue en
   P1 (aucune interface sûre), la mémoire permise y vaut la physique. Le contrat : `os`, `os.version`, `arch`, `memory.total_bytes`,
   `memory.page_bytes`, `cpu.cache_line_bytes`, `host.*` ; les niveaux de cœurs et
   l'énergie viennent de `t3dd_topology`. La façade pousse un fait qui change.
   **Quatre faits de plus, ajoutés après la porte (2026-11-17)** : `os.user_config_dir`,
   `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir` (§3.6), que la façade lit
   au démarrage avec les autres faits `os.*` ; demandés par `commandes.md` §13 pour
   `persist.backup_dir`, `link.socket_dir` et `cli.catalog_cache_dir`, et lus ici par
   `setting.user_file`. Acceptés par `core.md` (§3.7, étape 1 ; sa table des attentes de
   `reglages.md` au §13 ; son lot L7).
   **Deux faits mémoire de plus, demandés à `t3dd_alloc`** (DEC-105 : la mémoire comme le
   processeur, ce que le processus a le droit d'utiliser, pas ce que l'hôte possède) :
   (a) `memory.allowed_bytes`, la plus petite de la mémoire physique et de la limite posée
   au processus (Linux : limite de mémoire du groupe de contrôle du processus ; Windows :
   limite de l'objet de tâche ; macOS : aucune limite par processus exposée, donc la
   mémoire physique), lue avec `read_machine_memory_facts` puis **relue à l'intervalle de la
   pression**, dans la même tâche de service ; (b) `memory.pressure`, le niveau que
   `core.md` §6.4 publie déjà (`pressure()`, `memory.pressure.changed`) : la façade le pousse
   au registre quand il change, sans seconde lecture. La source d'événements que pose la
   question 8 de `core.md` ne change rien à ce contrat : lue par interrogation ou par
   événement, la pression arrive au registre comme un fait. `t3dd_alloc` fournit ces faits
   comme `t3dd_topology` fournit ceux du processeur ; le journal (`journal.rings_max_bytes`,
   0,1 % de la mémoire) et toute règle « par Gio » lisent `memory.allowed_bytes`, pas la
   mémoire physique. Enfin, la commande `memory.pressure.simulate` de `core.md` et le fait
   simulé `memory.pressure` (`setting.fact.simulate`) doivent être une seule chose (l'une
   alias de l'autre, au choix de `core.md`) : un seul moyen de mentir au moteur sur la
   machine (§3.6), et une pression simulée que voient à la fois le vidage des caches et
   les réglages qui lisent le fait.
7. **Profil de lancement.** `HostProfile` et `HostKind` passés au `SettingsBuilder` : défauts
   `by_host`, droits du jeu livré.
8. **Ta table « Réglages » (§9)** : (a) la portée « moteur » n'est pas une source où l'on
   écrit ; chaque réglage nomme au moins une autre source ; (b) les prises d'effet
   « démarrage » et « création du pool » deviennent `reload(host)` et
   `reload(resource("<pool>"))`, avec leur raison ; (c) `module.<nom>.initial_state` et
   `journal.level.<canal>` sont des réglages à clé (§3.3) ; (d) `id.session_seed` :
   source session seulement, `reload(host)`, `simulation` ; (e) `math.deterministic` :
   réglage de build, option `deterministic` de `t3dd_math` (§3.13) ; (f) un `writer` pour
   chacun ; (g) **DEC-105** : `memory.arena.initial_bytes` (« 1 Mio par worker »),
   `memory.pool.default_block_bytes` (« 4 pages »), `journal.thread_ring_records`
   et `journal.max_writer_threads` (« 64 ») reçoivent soit une
   règle dérivée (de la page, des caches, du nombre de cœurs disponibles), soit
   `machine = none` avec une raison qui ne tient pas à la machine de mesure.
9. **Annuaire des modules** : le même que pour les commandes, pour répondre
   `command.module_absent` à un réglage d'un module absent.
10. **Le lot d'outillage LT** (`core.md` `ee9006c` §14), seul propriétaire de `xtask/**` et de
    `tools/check.sh`, porte ce qui était le lot L5 de ce design (§14) : `dev.hardcoded.check`
    et les étapes `hardcoded` et `settings-coverage` (accordé : il les a inscrites).
11. **Allocateur de comptage par thread** : déjà demandé par `commandes.md` ; ce design
    s'en sert pour `step_1c_allocates_nothing` et `settings_task_allocates_nothing_in_steady_state`.

### Attendu de `commandes.md`

1. **Domaine `setting`** du socle, possédé par `t3dd_settings` ; `scene.setting.*` dans le
   domaine `scene`.
2. **Les écritures de réglages en `scope = global`** (§3.15 de `commandes.md`, accordé) ;
   l'enveloppe d'une écriture de réglage porte le numéro de version du registre ; un système
   ne peut pas envoyer d'écriture de réglage (accordé, `391a616` §3.15 et §4 : `SystemSendable`
   implémenté par la macro pour les seules commandes `scope = track`, d'où un refus à la
   compilation par `DeferredWriter::send`, et `command.not_sendable_from_system` sur les
   chemins sans type connu). Appliqué ici ; décidé par le mainteneur (question 6, DEC-108).
3. **Le verbe `reload`** ajouté à la liste de §9.3 : « relire depuis le disque et
   appliquer ».
4. **Avertissements typés** dans l'enveloppe (§9).
5. **Le rédacteur de schémas** accepte des mots-clés d'annotation propres aux réglages
   (`x-t3dd-*`, §3.14) et la valeur réservée `auto` d'un défaut dérivé ; le schéma des
   réglages est construit une fois et mis en cache par empreinte, comme le catalogue.
6. **La lecture des arguments par la réflexion** (voie (a) de `ecs.md` §3.14) : le même
   lecteur de valeurs lit le JSON des commandes et le TOML des réglages (§3.11).
7. **Le banc de parité** expose un moyen d'appeler une commande par chacune des trois
   surfaces dans un test, pour l'aller-retour de C-9.
8. **Le relevé des appels** note, pour une écriture de réglage, son pas et son rang dans
   l'ordre du conducteur, sa version, et le pas d'application de chaque piste (§3.10).
9. **Ta table « Réglages » (§9.4)** : (a) la portée « moteur » seule ne suffit pas ; (b)
   prises d'effet : « rechargement (redémarrage du point d'entrée) » → `reload(module)` du
   module `link` ; « au prochain abonnement », « nouvelles connexions », « à la prochaine
   liste » → immédiat ; « à la génération », « au lancement de `t3dd serve --http` » →
   `reload(host)` de l'outil ; (c) **`link.enabled`** fait double emploi avec
   `module.link.initial_state` de `core.md` : un seul réglage ; (d) le domaine `surface`
   n'est pas dans la liste des domaines de §9.3 ; (e) un `writer` et `machine = none` (ou
   une règle) pour chacun : `link.thread_stack_bytes` est le seul qui pourrait dépendre de
   la machine.
10. **Les réglages de l'outil `t3dd`** (`http.*`, `mcp.*`, `utcp.*`, `cli.*`) : l'outil lie
    `t3dd_settings` et a ses propres sources (défaut, fichier utilisateur, session).

### Attendu de `ecs.md`

1. **Ressources** : une copie publiée par ensemble et par monde, lue en lecture partagée
   dans les systèmes, écrite seulement à l'étape 1c par `SettingsPublisher` (que le monde
   implémente) ; marque de version qui réveille les systèmes réactifs ; coût d'obtention de
   la ressource par exécution d'un système.
2. **Réflexion** : les attributs `range`, `length`, `pattern`, `unit` et la documentation ;
   `#[reflect(default)]` qui reprend le `Default` du type au lieu d'un second défaut ; les
   types admis d'un réglage (§3.3) ; le lecteur de valeurs piloté par les descripteurs
   (voie (a)), qui accepte un arbre de valeurs avec leurs positions, refuse toute
   conversion entre genres et rend la position de chaque erreur.
3. Un **test de compilation** : une structure de réglages qui contient un type à mutabilité
   intérieure est refusée.

### Attendu de `frame.md`

1. **L'étape 1c** applique la version déposée pour ce pas (§3.9) ; la file datée de chaque
   piste accepte une entrée « version v », datée au premier pas non commencé ; le rejeu la
   force au pas relevé.
2. **Le lot de service** qui suit un lot de la piste principale (accordé, `b388049` §3.8) :
   le conducteur décide seulement de le lancer, quand des entrées attendent et que le
   registre est rentré ; le **nœud S1** écrit le registre et dépose la version dans la file
   datée de chaque piste ; le **nœud S3** (modules), après S1, appelle `settings_changed` des
   modules dont un ensemble a changé. Le conducteur n'écrit pas le registre et n'appelle
   aucun module.
3. **La préparation du rendu** copie, à l'extraction, les ensembles de réglages qu'elle lit
   dont la marque de version a avancé (§3.9).
4. **Réglages par monde** : `frame.sim.rate_hz` et `frame.time_scale` déclarés
   `scope = track` ; l'adresse `nom@piste` ; `frame.sim.rate_hz` en
   `reload(resource("track_clock"))` : la nouvelle cadence vaut à partir du premier pas qui
   suit le lot de service de la piste, qui pose la nouvelle ancre (réponse « `frame.md` 2 »
   ci-dessus).
5. **Commandes doublons** : une commande `frame.set_fixed_step` doublerait `setting.set` :
   la supprimer, ou n'en faire qu'un alias qui écrit la source session par `setting.set`.
6. **Les nœuds du lot de service** où passent la naissance et le retrait d'un monde et le
   démarrage, l'arrêt et le rechargement d'un module (accordé, `f7c95d5` §3.8) : S2, après
   avoir créé le monde, appelle `track_born(track, scene)` sur le registre et insère les
   copies publiées qu'il rend, avant le pas 0 ; au retrait, S2 appelle `track_removed(track)` ;
   S3 insère et retire les copies d'un module qui démarre ou s'arrête. Le second argument de
   `track_born` est la table de réglages de la scène, préparée par le chargement et portée
   par la commande qui crée la piste.

### Attendu de `ordonnanceur.md`

1. **Le lot de service** (`frame.md` §3.8), dont le nœud S1 reçoit le registre
   possédé (un à la fois, garanti par la
   propriété), et des tâches de fond pour lire, analyser, comparer et écrire les fichiers,
   et pour libérer les anciennes valeurs.
2. **Faits** : `CpuTopology` par niveaux, quel qu'en soit le nombre, avec cœurs
   disponibles et maximum, caches par niveau, mode d'énergie et état thermique ; la
   relecture qui change un fait le pousse au registre (§3.6).
3. **Ses réglages** déclarés par `t3dd_tasks` lui-même, avec les défauts dérivés de §3.3 et
   la liste DEC-105 de la réponse au point 6 ci-dessus ; les règles de §3.3 de
   `ordonnanceur.md` deviennent les fonctions `derived`.

### Attendu de `scene.md`

1. **Source « scène », par monde** : le document de scène **racine de chaque monde** porte
   une table de valeurs de réglages `scope = track` (nom, valeur typée) ; les documents
   inclus n'en portent pas (ou la règle que `scene.md` choisit, écrite) ; au chargement, la
   table est lue par le lecteur de valeurs, validée, et échangée par la tâche de réglages.
2. **Commandes** `scene.setting.set`, `scene.setting.clear`, `scene.setting.list`, classe
   `edit`, un pas d'annulation par appel ; un réglage global y est refusé
   (`setting.source_not_allowed`).
3. **Rien de perdu** : la valeur d'un réglage d'un module absent est gardée dans le
   document et signalée.
4. **Un lecteur commun et le même analyseur de base** (accordé, accord final point 6) :
   `ReflectReader` de `t3dd_reflect` (sans `serde`) ; TOML 1.1 des deux côtés ; `toml_edit` ici, `toml_parser`
   en flux pour la scène, sur la même `toml_parser` (épinglée) et la même `winnow` (tenue par
   `Cargo.lock`), montées ensemble (§3.11, amendement 2).
5. **Le moment où la table d'une scène vaut** : dès le pas 0 d'un monde qui naît de son
   document ; sinon à l'étape 1c du premier pas de sa piste qui suit le lot de service qui
   l'a échangée (§3.11).

### Ce que ce design laisse à `niveaux-de-rendu.md` (P3)

Le nombre, les noms, les groupes et les valeurs des niveaux ; le sélecteur global et sa
**règle dérivée** pour une machine inconnue ; la mesure de la machine et son fait ;
l'adaptation en cours de jeu ; les profils livrés avec le moteur ; leur correspondance à
l'export.

### Points ouverts, à traiter par amendement après la porte

Besoins apparus au tour de clôture ; ils ne sont pas demandés aux autres designs avant la
porte. Pour chacun, le repli que ce design applique en attendant.

| Point | Envers | Repli appliqué en attendant |
|-------|--------|-----------------------------|
| Le registre doit apprendre qu'un fichier de réglages qu'il a lu vient d'être remis par `backup.restore` (§9) : un événement `backup.restored {path}`, ou un appel au domaine propriétaire du chemin | `commandes.md` §3.4.1 (aucun événement à la remise dans `1a9ad54`) | la remise ne relit rien côté réglages : `setting.file.list` et `setting.file.check` montrent que le fichier a changé sur le disque (empreinte) ; `setting.file.reload {path}` le relit et applique ; d'ici là, toute écriture par commande sur ce fichier est refusée par `command.conflict`, avec la commande qui le relit (§3.11). Rien n'est écrasé ni perdu en silence ; l'effet de la remise attend seulement un appel de plus |
| `frame.md` (`f7c95d5` §3.8) écrit `track_born(track)` ; ce design a besoin du second argument, la table de réglages de la scène préparée par le chargement, portée par la commande qui crée la piste | `frame.md` | l'API de ce design garde `track_born(track, scene: Option<PreparedSource>)` ; si la commande de S2 ne porte pas la table, S2 appelle `track_born(track, None)` et la scène remet sa table comme source préparée dans la file des réglages : elle vaut alors à l'étape 1c du premier pas de la piste qui suit le lot de service suivant, au lieu du pas 0 ; la piste naît en pause (`frame.md` §3.8), donc aucun pas de jeu ne tourne sans elle |

### Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier, avec ce que chacun change pour
l'auteur d'un jeu. **Les huit sont tranchées** (DEC-108, DEC-127) ; elles restent ici avec leur
réponse, pour la trace. La question 9, née de la préparation de la validation, est au début du
§13 (« Préparation de la validation ») ; elle est tranchée en (a) par DEC-224.

1. **Le choix du joueur face aux valeurs d'une scène** :
   (a) **recommandé** — pour un réglage que l'auteur laisse au joueur, le choix du joueur
   l'emporte sur la scène et sur le projet ; ce qui fait l'ambiance d'une scène, l'auteur
   le marque « réservé à l'auteur » et le joueur ne peut pas le changer ;
   (b) la scène l'emporte toujours sur le joueur.
   *Pour l'auteur d'un jeu :* avec (a), un joueur qui baisse la qualité voit toujours
   l'effet, et l'auteur protège ce qui compte pour lui en un mot ; avec (b), une scène peut
   annuler sans le dire un choix du joueur.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le choix du joueur
   l'emporte sur la scène et le projet, sauf pour ce que l'auteur marque « réservé à l'auteur ».
2. **Une préférence du joueur égale au réglage par défaut** :
   (a) **recommandé** — tout choix du joueur est gardé, même égal au défaut du moment ;
   (b) seules les différences avec le défaut sont gardées.
   *Pour l'auteur d'un jeu :* avec (a), une mise à jour du jeu qui change un réglage par
   défaut ne change pas ce que le joueur avait choisi ; avec (b), le fichier est plus
   court, mais le joueur peut voir ses choix changer après une mise à jour.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Tout choix du joueur
   est gardé, même égal au défaut du moment.
3. **Le fichier de réglages du joueur dans un jeu livré** :
   (a) **recommandé** — un fichier texte lisible, que le joueur peut ouvrir et modifier ;
   chaque ligne est vérifiée, une ligne fausse est signalée et ignorée, jamais de
   plantage ;
   (b) un fichier illisible pour le joueur.
   *Pour l'auteur d'un jeu :* avec (a), ses joueurs peuvent régler à la main ce que le menu
   ne propose pas, dans les limites qu'il a fixées ; avec (b), seul le menu du jeu change
   les réglages.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le fichier du joueur
   est un texte lisible ; une ligne fausse est signalée et ignorée, jamais un plantage.
4. **Ce qu'un joueur peut changer dans un jeu livré, y compris par la ligne de commande** :
   (a) **recommandé** — seulement les réglages que l'auteur marque « au joueur », par le
   menu, par son fichier et par la ligne de commande ;
   (b) les mêmes, mais pas par la ligne de commande ;
   (c) tout réglage.
   *Pour l'auteur d'un jeu :* avec (a), il décide réglage par réglage de ce qui est ouvert,
   et un lanceur ou un outil de test peut passer ces réglages au lancement ; avec (c), un
   joueur peut changer des réglages qui touchent le jeu lui-même.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Dans un jeu livré,
   seuls les réglages marqués « au joueur » se changent, par le menu, le fichier et la ligne
   de commande.
5. **Le contrôle automatique des valeurs écrites en dur dans le moteur** :
   (a) **recommandé** — il bloque la fusion d'un lot, avec une courte liste de valeurs
   admises (0 et 1) et les constantes nommées et justifiées ;
   (b) il avertit seulement, et la relecture de conformité tranche.
   *Pour l'auteur d'un jeu :* avec (a), tout ce que le moteur fait se règle, garanti par la
   CI ; avec (b), une valeur figée peut passer et ne se découvrir que quand il voudra la
   changer.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le contrôle bloque la
   fusion d'un lot ; il entre au lot d'outillage LT de `core.md` (§3.15, §14 ligne L5).
6. **Le code du jeu peut-il changer un réglage en pleine partie, depuis la simulation ?**
   (a) **recommandé** — non : un réglage change par le menu, l'éditeur, un outil ou la ligne
   de commande, et prend effet au pas suivant de chaque monde ; ce qui doit changer pendant
   la partie sous le contrôle du jeu (une difficulté qui s'adapte, une vitesse de ralenti)
   est une donnée du jeu, pas un réglage ;
   (b) oui, avec un délai : le changement demandé par la simulation prend effet quelques
   pas plus tard, et le rejeu le refait au même pas grâce au relevé.
   *Pour l'auteur d'un jeu :* avec (a), une partie rejouée donne exactement la même chose,
   et un réglage ne change jamais au milieu d'un calcul ; avec (b), son code de jeu peut
   piloter ses propres options, au prix d'un effet qui n'arrive pas tout de suite.
   *En attendant la réponse*, le design applique (a), comme `commandes.md` et `ecs.md` :
   le code de la simulation qui tente d'écrire un réglage ne compile pas (§3.10). Choisir (b)
   se ferait par amendement de ces trois designs.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le code du jeu ne
   change pas un réglage en pleine partie ; ce qui doit varier sous son contrôle est une donnée
   du jeu. Ce que le design appliquait en attendant est donc la règle (§3.10).

**Après la mesure de `prep-reglages-formats`** (§12, « Résultats »). Deux questions, tranchées par le
mainteneur le 2026-11-18 (DEC-127) : conseil suivi, (a) aux deux ; aucune ne change un chiffre.

7. **Le fichier de réglages du joueur, dans un jeu livré : quel format ?** Mesuré : la
   bibliothèque qui lit les fichiers de l'auteur (TOML) ajouterait 161,8 Kio dans un programme
   d'essai minimal ; la règle écrite avant la mesure fixait 150 Kio au plus, et vous avez décidé
   de la lire à la lettre (DEC-126). Comptée en retirant ce qu'un jeu contient probablement déjà
   (non mesuré : la lecture et l'écriture des nombres à virgule, une table de recherche), elle
   n'ajouterait que 129,4 Kio.
   (a) **recommandé** — appliquer la règle : le fichier du joueur est en JSON, un format texte que
   le moteur lira avec un petit lecteur à lui (question 8) ; les fichiers de l'auteur restent en
   TOML ; le jeu livré n'embarque pas la bibliothèque TOML ;
   (b) garder TOML aussi pour le fichier du joueur, en changeant la règle pour compter « ce qu'un
   jeu contient déjà » : un seul format partout, 129 à 162 Kio de plus dans chaque jeu livré.
   *Pour l'auteur d'un jeu :* avec (a), son jeu est attendu plus léger (ce que gagne le jeu, lecteur
   JSON compris, sera mesuré par le banc des réglages), et le fichier du joueur reste un texte
   lisible et modifiable à la main, mais sans commentaires ; les fichiers qu'il écrit lui-même ne
   changent pas. Avec (b), un seul format à connaître, même pour le joueur, et des commentaires
   possibles dans son fichier ; le jeu pèse un peu plus.

   **Réponse du mainteneur (2026-11-18, DEC-127)** : conseil suivi, (a). Le fichier du joueur est en
   JSON ; les fichiers de l'auteur restent en TOML par `toml_edit` ; le jeu livré n'embarque pas la
   bibliothèque TOML (`setting.author_files` éteint). Ce que le jeu y gagne, lecteur JSON compris,
   reste à mesurer (`bench/reglages`, scénario « fichier du joueur », §12).
8. **Si le fichier du joueur est en JSON : qui le lit ?** La règle demande un lecteur qui sache dire
   à quelle ligne est une erreur.
   (a) **recommandé** — un petit lecteur écrit pour le moteur : il donne la ligne et la colonne de
   chaque erreur, les signale toutes d'un coup, refuse un réglage écrit deux fois, et n'ajoute
   aucune bibliothèque ; son poids et sa vitesse seront mesurés par le banc des réglages ;
   (b) la bibliothèque JSON déjà présente dans le moteur (`serde_json`), seule : rien à écrire, rien
   de plus dans le jeu, mais une erreur nomme le réglage fautif sans sa ligne (sauf une faute de
   syntaxe), un réglage écrit deux fois est gardé en silence (le dernier l'emporte, mesuré par
   F7), et la lecture repasserait par `serde`, que ce design avait écarté : cela s'écarte de la
   règle.
   *Pour l'auteur d'un jeu :* avec (a), un joueur qui a mal modifié son fichier voit « ligne 12,
   colonne 20 : un nombre entier est attendu » pour chaque faute ; avec (b), il voit le nom du
   réglage fautif, sans la ligne, et une ligne recopiée deux fois par erreur passe sans message.
   Une bibliothèque existante qui donne aussi les lignes n'est pas proposée ici : la licence de
   tous les paquets qu'elle tire n'a pas encore pu être vérifiée (§11).

   **Réponse du mainteneur (2026-11-18, DEC-127)** : conseil suivi, (a). Le fichier du joueur est lu
   par un petit lecteur JSON écrit pour le moteur (§3.11) : ligne et colonne de chaque faute, toutes
   signalées d'un coup, réglage écrit deux fois refusé, aucune bibliothèque de plus. Son poids et sa
   vitesse restent à mesurer (`bench/reglages`, scénario « fichier du joueur » : au plus 150 Kio
   ajoutés, écriture de 200 clés en 1 ms au plus, lecture publiée, §12).

### Ce qui n'a pas pu être vérifié

- La vitesse et le poids des formats : **mesurés** par `prep-reglages-formats` (§12,
  « Résultats »), sur une machine qui n'était pas au repos ; aucune décision n'en dépend, mais F5
  (temps de build) serait à refaire sur une machine calme pour être cité comme chiffre sûr.
- `kdl` 6.7.1 garde la forme si l'on réécrit nous-mêmes le texte gardé de la valeur, et rend la
  position de chaque valeur avec `span` : vérifié par F4 et F7 ; sans objet depuis la règle 1.
- Le poids et la vitesse de notre lecteur et de notre écrivain JSON : non mesurés (`bench/reglages`,
  scénario « fichier du joueur »). Une bibliothèque JSON à positions trouvée par recherche
  (`struson`, §11) : ni essayée, ni pesée, licences de sa chaîne non résolues, donc non proposée.
- Le coût d'accès à une ressource de l'ECS, sa marque de version et le coût d'une étape 1c :
  `ecs.md` et `frame.md` sont des brouillons ; rien n'est mesuré.
- Le délai entre une écriture et son application dans chaque monde : banc annoncé.
- Ce que la machine fait réellement du mode basse consommation (cœurs disponibles qui
  baissent) : `ordonnanceur.md` le laisse à `prep-ordonnanceur` E ; les machines
  synthétiques de §3.6 le simulent, sans preuve sur du matériel.
- La date exacte de publication de TOML 1.1 (fin décembre 2025) ; les pages de Unity et de
  Visual Studio Code citées en §8 n'ont été lues que par des résumés de recherche.
- Le dossier de configuration de l'utilisateur sous macOS (`Application Support`) est la
  convention du système ; sa documentation Apple n'a pas été relue pour ce design.
- Les faits du GPU et de l'écran viendront de P2 ; aucun n'a été lu ici.
- Le nombre réel de réglages du moteur à la fin de P3, sur lequel reposent les budgets de
  §6 : estimé, pas compté.
- `scene.md` est en seconde passe (`26b08a8` committé, la suite dans l'arbre de travail) :
  l'accord sur le format, le lecteur commun et la source « scène » (§3.11) repose sur
  `26b08a8` et sur l'accord final ; ce que la seconde passe changerait se reprend par
  amendement.

