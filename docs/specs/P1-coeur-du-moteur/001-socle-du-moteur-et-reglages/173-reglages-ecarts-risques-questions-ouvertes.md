# reglages — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 1/2)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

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
| la mesure du rapport entre niveaux de cœurs (`cpu.level_ratio`) ne disait pas comment écarter les boucles interrompues, que le banc `prep-ordonnanceur` retire d'abord : le moteur aurait mesuré autrement que le banc | §3.6, §3.20 | la méthode du banc, pas à pas, alignée sur `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3 : un participant par cœur physique permis quand la topologie distingue cœurs et fils (sinon par processeur logique, dit par `level_ratio_hardware_threads_not_told`), échéance commune, **retrait des boucles interrompues** (au-delà de `task.throttle.level_interrupt_factor` fois la plus grande des médianes des participants qui ont gardé au moins `task.throttle.level_least_durations` durées), coupure en **autant de groupes que de niveaux lus**, rapport des médianes du groupe le plus lent et du plus rapide ; **aucun participant au minimum : le fait est absent** (raison `no_participant_at_least_durations`) ; trois réglages, déclarés par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9 et repris au §3.20 : `level_interrupt_factor` (2), `level_least_durations` (64), et `task.throttle.confined_probes` (0, coupé), troisième indice de `cpu.throttled` |
| textes restés d'avant la passe de cohérence | §13 (tables des passes) | `assumed_level_ratio` et le repli de 4 ne sont plus décrits comme en vigueur ; `level_calibration_ms` garde 20 ms, la valeur que le banc mesure |
| `prep-reglages-lecture` n'est plus « avant la porte » | §3.9, §12, §14 | mesuré après la validation ; L1 code la copie publiée ; les cinq questions de la fiche sont tranchées ou ont un défaut (R-M2 à R-M6) |

**À trancher par la mesure** (chaque ligne : le point, le défaut pris en attendant, le banc, la règle)

| N° | Point | Défaut pris en attendant | Réglage ? | Banc qui tranchera | Règle qui choisira |
|:--:|-------|--------------------------|-----------|--------------------|--------------------|
| R-M1 | lire un réglage dans une boucle chaude (T-REG-5, §3.9) | la **copie publiée** : un champ ordinaire, pris une fois par exécution du système | non : c'est la forme même de la lecture ; un réglage mettrait un test dans chaque lecture, le coût que la copie évite | `prep-reglages-lecture` | une série de `R1` (copie publiée) plus lente que `R0` (constante) au-delà du bruit, à un nombre de lecteurs ou sous un écrivain : la cause se cherche et se corrige par amendement (un champ que le compilateur ne garde plus dans un registre, par exemple) ; `R1` plus rapide que `R0` au-delà du bruit : le témoin est faussé, rien ne se lit avant d'en avoir trouvé la cause ; les rivales (`AtomicU64`, `RwLock`, `arc-swap`) sont publiées, preuve chiffrée de T-REG-5 ; 0 allocation par passe attendu |
| R-M2 | question 1 de la fiche : une colonne par lecteur, ou une colonne partagée ? | **tranchée par le design** : une colonne par lecteur, comme le banc est écrit. Dans le moteur, les workers d'un système prennent des plages disjointes d'une même colonne, alignées sur les blocs de l'ECS (`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) : c'est le même accès à la mémoire que des colonnes séparées ; une colonne partagée découpée sans cet alignement mesurerait un faux partage que l'ECS évite | — | — | — |
| R-M3 | question 2 : l'opération `y = x × réglage` est-elle la bonne ? | **tranchée** : oui. C'est l'usage le plus courant d'un réglage dans une boucle (un facteur), et celui où l'écart compte le plus : la copie publiée laisse le compilateur sortir la lecture de la boucle et la vectoriser, une lecture atomique ou un verrou à chaque élément l'interdisent | — | — | — |
| R-M4 | question 3 : publier, ou non, le coût de la prise de la référence de `R1` ? | **tranchée** : non, pas par ce banc. Il la prend derrière un verrou du banc, qui tient lieu de l'ordonnanceur ; son chiffre ne serait pas celui du moteur. Le vrai coût (l'accès à la ressource de l'ECS et sa marque de version, payés une fois par exécution d'un système) se publie sur le vrai code par `bench/reglages`, scénario « lecture » (`reglages-L7`), et par les bancs de l'ECS | — | — | — |
| R-M5 | question 4 : `R1` sous l'écrivain à 120 écritures par seconde | **tranchée** : gardé et lu par la même règle que R-M1. C'est le cas du moteur : une version s'applique à l'étape 1c, entre deux exécutions des systèmes, jamais pendant une lecture ; l'effet de l'écrivain sur `R1` (`writer_effect`) est publié | — | — | — |
| R-M6 | question 5 : la classe de qualité de service des lecteurs | **à trancher par la mesure** : aucune classe posée, comme le banc est écrit (la comparaison de `R1` à `R0` est relative : les deux subissent le même placement) | non (un réglage du banc, pas du moteur) | `prep-reglages-lecture`, avec une variante qui pose aux lecteurs la classe des workers de frame (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), à ajouter au banc | si le verdict de `R1` face à `R0` change d'une variante à l'autre, celui de la variante à la classe des workers de frame fait foi : c'est la condition du moteur ; sinon, rien ne change |
| R-M7 | lire un réglage en marche ou le figer au build (§3.13) | lu en marche (un champ de la copie publiée) | le moment de prise d'effet de chaque réglage est déjà déclaré | `bench/reglages`, scénario « build contre exécution » (`reglages-L7`) | un réglage passe au build dès que la constante est plus rapide au-delà du bruit et qu'aucune combinaison ne rattrape l'écart (DEC-130) |
| R-M8 | la mesure de `cpu.level_ratio` et le troisième indice de `cpu.throttled` : `task.throttle.level_calibration_ms` (20 ms, TM-2), `level_interrupt_factor` (2), `level_least_durations` (64), `confined_probes` (0, coupé, TM-4) | les défauts du banc ; le troisième indice coupé | oui, les quatre (déclarés par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9) | `prep-ordonnanceur`, partie Aprobe (comparaison à une mesure longue, boucles interrompues comptées, séparation des groupes) | la règle d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3 et §9, que son architecte tient |
| R-M9 | la classe des workers de service (`task.service_class`) | `economy` | oui | remesure au calme de `prep-ordonnanceur` | la règle d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (son architecte) |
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
| boucle `t3dd_settings` ↔ `t3dd_module` et dépendance de `t3dd_settings` vers la façade (`SettingsBuilder::new` nommait `KnownModule`, de `t3dd_module`, et `HostKind`, de `t3dd_engine`) | §4, §14 (L1) | `KnownModule`, `HostSet`, `HostKind`, `HostProfile` sont des formes de donnée de `t3dd_base` (`001-core-sommaire-et-validation.md` §4, lot `core-L1`) ; `t3dd_settings` ne dépend ni de `t3dd_module` ni de `t3dd_engine` ; l'annuaire n'a qu'un nom, `&'static [KnownModule]` |
| deux formes de domaine : `settings.*` pour les réglages de ce design, `setting.*` pour ses commandes ; `tasks.*` pour ceux de l'ordonnanceur, `task.*` pour ses commandes | §3.3, §3.6, §3.9, §3.11, §9, et partout | un seul espace de domaines, au singulier (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3) : les réglages de ce design s'écrivent `setting.*` (`setting.author_files`, `setting.user_file`, `setting.facts_override`…), ceux de l'ordonnanceur `task.*` (exemple de §3.3 compris). Les noms de fichiers et de formats (`settings.json`, `t3dd.settings.v1`, `settings.schema.json`) et les tables `[settings.values]` et `[settings.select]` d'une scène ne sont pas des noms de réglage : ils ne changent pas. `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` renomme ses réglages de même (demande, ci-dessous) |
| un objet, deux noms : `SettingSet` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) et `SettingSetDecl` | — | le nom de ce design, `SettingSetDecl`, est repris par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`ModuleDeclarations::settings`) |
| rapport entre niveaux de cœurs fixé à 4 sous macOS et iOS (`task.throttle.assumed_level_ratio`), DEC-105, DEC-148 ; amendement d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`fbc4886`, §3.25 point 3, §9) | §3.6, §3.20 | `task.throttle.level_ratio` (`auto`, dérivé du fait **`cpu.level_ratio`**, déclaré au §3.6 : mesuré au démarrage par la méthode saturée avec la boucle de la sonde), `task.throttle.level_calibration_ms` (20) ; `task.throttle.slowdown_factor` lit `level_ratio`. **Aucun repli chiffré** : aucun rapport fixe ne remplace la mesure (décision de l'agent qui conduit, 2026-11-19 ; DEC-142, DEC-105 point 1, DEC-148 point 2) : quand le fait manque, la sonde est bloquée et le dit (`level_ratio_unmeasured`), et l'auteur peut poser le rapport par fichier de plateforme. Dernière lecture : `level_ratio`, `slowdown_factor` et `release_factor` sont des `Option<f64>` (la forme facultative, seule à admettre une règle qui rend vide) ; le fait peut manquer aussi quand sa mesure est coupée ; sa remesure n'a lieu que quand rien n'est en vol, donc au chargement suivant ; `level_calibration_ms` prend effet à la prochaine mesure |

**Demande à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`** (passe de cohérence) : ses réglages `tasks.*` deviennent `task.*`
(domaine au singulier, celui de ses commandes) ; la table de §3.20 de ce design les nomme déjà
ainsi.

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-210 ; les familles T-AUD, T-UI, T-MON,
T-EFX, T-JEU, T-EDI et T-WEB de `docs/regles/03-techniques-de-pointe/00-sommaire.md` ; DEC-215 à DEC-218.

| Écart ou décision | Où | Ce qui change | Test qui le tient |
|-------------------|----|---------------|-------------------|
| DEC-192, DEC-206, T-UI-7, T-JEU-12 : une seule portée de la personne | §3.3, §3.4, §3.8, §9, §14 (L1, L3, L4) | `scope = user`, une valeur par profil ; adresse `nom@user:<profil>` ; valeurs de départ lues de la plateforme à la création du profil, `setting.user.follow_platform` ; défauts aux minimums XAG 101 et 102 et des Game Accessibility Guidelines, posés par P3b et P6b | `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts`, `unknown_user_address_refused` (L1), `user_profile_file_round_trips` (L3), `user_profile_follows_platform_when_asked` (L4) |
| T-MON-1, T-MON-4, T-MON-14, T-EFX-24 : familles neuves | §3.18 | `ui_access.*`, `input.*`, `world.cell.*` et voisins (sous-domaines cédés), `water.*`, `traffic.*`, `effects.*` et leurs règles (taille de cellule `simulation` et de build, rayon dérivé, budgets en fraction, effets par plateforme en fraction de la période d'image) | revue de la table ; C-9 quand ils seront déclarés |
| DEC-185 : réglages audio | §3.18 | inchangés depuis la seconde passe (blocs lus à l'ouverture, unités dB, dBTP, LKFS, échantillons) | `resolves_on_synthetic_machines` |
| DEC-203, T-JEU : rechargement et jeu livré | §3.20 | `reload(module)` = rechargement du code sur le poste, au prochain lancement dans un jeu livré ; seuls les réglages `player` se changent dans un jeu livré | — |
| l'éditeur hors du projet | §3.18, §3.20, §14 (L2) | `editor.*` en portée `user` ou sur le poste, sources `project`, `platform`, `scene` refusées | `editor_settings_refuse_project_source` (L2) |
| accord avec l'autre architecte | §3.20 | `frame.output.background_rate_hz` en `Option<Rate>` ; `frame.ui.budget_permille`, `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille` (relatifs au pas, T-JEU-5), `frame.output.redraw`, `frame.publish.threads` (défaut dérivé au démarrage), `task.panic.on_system` conformes ; `task.editor.class_while_playing` à marquer `only_in = development` | — |
| DEC-142, DEC-148 : faits d'accessibilité par plateforme | §3.19 | une ligne par plateforme | conçu |
| sonde de bridage de l'autre architecte (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25, point 3) | §3.6, §3.20, §14 (L1) | fait **dérivé** `cpu.throttled` (lu, jamais écrit par un auteur ; classé par son fournisseur `t3dd_tasks` avec les réglages `task.throttle.*` ; cycle refusé au gel) ; fait `clock.resolution_ns` ; réglages `task.throttle.*` relus, dont `min_resolution_multiple`, `factor_margin`, le rapport entre niveaux (aujourd'hui `level_ratio`, dérivé du fait mesuré `cpu.level_ratio`, sans repli chiffré : passe de cohérence ci-dessus et préparation de la validation), `probe_iterations = auto` et la règle du facteur, et deux combinaisons refusées ; `task.service_class` sans choix `idle_while_imaging` (la classe par image reste une candidate, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §13) ; fait affiché par la façade, lu depuis `t3dd_tasks` | `derived_fact_cycle_refused` (L1) ; table des machines synthétiques |
| DEC-215 : faits de la troisième passe | §3.6, §3.19 | `host.caller_may_wait` (façade), `memory.returns_to_system` (`t3dd_alloc`), `device.class` (façade ou hôte), chacun avec sa ligne par plateforme ; `os` reste le nom du système (aucun `os.family`) | table des machines synthétiques |
| DEC-215, T-WEB-5 : les deux chemins de l'export web | §3.19, §3.20, §14 (L3), Export web | tous les fichiers par `StorageBackend`, jamais `std::fs` dans `t3dd_settings` ; rien pour un jeu natif | `settings_round_trip_on_memory_storage` (L3) |


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-144, DEC-145, DEC-148,
DEC-152, DEC-154, DEC-170, DEC-171, DEC-180, DEC-181 ; les lignes T-REG-4, T-REG-5, T-PIL-5 de
`docs/regles/03-techniques-de-pointe/00-sommaire.md` ; les parties « P1 » de
`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`. Le
design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : types rationnel et espace colorimétrique | §3.3 | `Rate` et `ColorSpace` (types de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) dans la liste fermée | `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values` |
| accord avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : `frame.output.rate_hz` « vide, ou une `Rate` » | §3.3, §12, §14 (L1) | forme facultative `Option<T>` sur les types de la liste fermée : vide (`{}` en TOML, `null` en JSON) distinct d'absent, schéma `anyOf`, bornes sur la seule valeur présente | `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent` (L1) |
| DEC-181 : cadences par piste et par sortie | §3.4 | portée `output` à côté de `track`, adresses `nom@output:<sortie>` et `nom@track:<piste>` ; le contenu est à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; puis l'accord fini avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 5 : entrée commune pour tout étage, `main` sans adresse, frontière d'un étage au début de son image, maître de phase en portée `global`, codes `not_per_output` et `unknown_output` ; `frame.output.rate_hz` est en portée `output` dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9 | `output_scope_resolves_per_output`, `output_born_gets_resolution`, `output_common_entry_applies_to_every_stage` |
| DEC-145 : partagé contre local | §3.11, §9 | table de ce qui se versionne ; fichier utilisateur de développement par projet, hors du projet (`setting.dev_user_dir`) ; état de l'éditeur dans `.t3dd/local/`, non versionné | `dev_user_file_is_per_project_and_outside` |
| DEC-143, DEC-145, DEC-188 : fusion des fichiers de réglages par clé | §3.11, §8, §9 | `file::merge3`, conflits dans `[[merge_conflict]]` gardés dans le fichier (DEC-188), `setting.file.merge`, appelée par le pilote de git | `settings_merge3_*` |
| T-REG-4, DEC-154 : schéma dans le projet, TOML 1.0 à l'écriture | §3.11, §8, §9 | `setting.schema.generate`, directive `#:schema`, `setting.schema_directive` | `schema_file_validates_all_shipped_files`, `author_file_written_is_toml_1_0` |
| T-REG-5 : lecture sans coût prouvée | §8, §12 | banc contre `AtomicU64`, `RwLock`, `arc-swap` | `prep-reglages-lecture` |
| DEC-152, T-PIL-5 : texte non fiable | §3.14, §8 | textes et positions de fichiers marqués dans `setting.export` et les lectures | `export_marks_file_texts_untrusted` |
| DEC-144 : débogage | §3.3, §3.18 | marque `only_in` ; famille `debug.*`, jamais `simulation` | `development_settings_absent_from_production`, `debug_setting_cannot_be_simulation` |
| DEC-180, DEC-170, DEC-171 et l'audio : familles réservées | §3.18 (nouvelle) | `anim.*`, `npc.*`, `nav.*`, `crowd.*`, `audio.*` : noms et règles ; aucun budget de famille redéclaré, la seule clé est `frame.family.<famille>.budget_permille` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; réglages audio par plateforme de forme dérivée (bloc de départ, bloc maximal, sonie à −24 et −18 LKFS, **hypothèses à relire**) ; unités dB, dBTP, LKFS, échantillons (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) | `resolves_on_synthetic_machines` (périphériques audio synthétiques) |
| DEC-142, DEC-148 : chemins par plateforme | §3.19 (nouvelle) | table capacité, chemin, repli, état | — |
| techniques | §8 | lignes T-REG-4, T-REG-5, T-PIL-5, T-DOC-5 (sa part) | — |

**Ce qui n'est pas repris, et pourquoi.** Le « profil de rendu hors ligne » (un profil nommé qui
change d'un coup échantillons, obturateur, résolution et passes) est
à P6e : le mécanisme des profils (§3.5) suffit déjà. Les valeurs audio elles-mêmes se déclarent en
P6b, qui relira le texte de Sony.

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md`.
Le design reste `SOUMIS`.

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
| lots | aucun lot nouveau : L1 (imposition, empreinte), L2 (refus de compilation), L4 (`setting.get_fingerprint`, code `setting.imposed_by_authority`) | §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` |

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
| Q6 : le code du jeu ne change pas un réglage en pleine partie | « sous réserve de la question 6 » retiré ; le paragraphe « se reprend par amendement » retiré | §3.10, §9, §13 (écarts, réponses, attendu de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | rien à recalculer : aucun défaut ni budget de ce design n'est exprimé en cadence ; `frame.sim.rate_hz` est déclaré par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | — |
| Point ouvert de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13 : le fait `os.user_data_dir` | réglé : quatre faits « dossiers de l'utilisateur » déclarés, acceptés par `001-core-sommaire-et-validation.md` (§3.7) ; `setting.user_file` lit `os.user_config_dir` | §3.6 (table des faits), §9 (`setting.user_file`), §13 (réponses, attendu de `001-core-sommaire-et-validation.md`) |
| `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §4 (points 1, 9, 12, 13, 17, 18, 20, 21) et l'amendement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-L0b`), décisions de l'agent qui conduit le chantier | ligne de `t3dd_settings_macros` dans `tools/crates.tsv` par `core-L0`, sans régénérer de squelette ; clés de `[workspace.dependencies]` par `core-L0b` seulement (les « lignes ajoutées » de L1 tombent), L1 et L2 l'attendent ; dépendances nommées par lot ; L4 se termine sur les déclarations présentes, C-9 sur `p1-simulation` passe à L6 ; L6 ne possède plus que `settings/project.toml` (coquille de `core-L7`) et `tests/settings_integration.rs`, écrit les réglages de projet que demande `frame-L7`, dépend de `ecs-L8`, `core-L7`, `frame-L7` ; le branchement dans la façade, le module et la frame devient une demande écrite à `core-L7`, `core-L6`, `frame-L1`, `L3`, `L4`, `L6` ; réglages de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` déclarés par la façade dans `CommandCoreSettings` (`CommandSettingsValues` à la construction, `Registry::apply_settings` en marche), `link.*` par `t3dd_link`, ceux de l'outil par l'outil | §3.3 (« Qui peut déclarer »), §3.15 (C-9), §3.16, §13 (écarts, attendu de `001-core-sommaire-et-validation.md`), §14 |
| Lecture de conformité courte, point 9 (crates neuves de P1) | le manifeste de L1 nomme ses dépendances une à une ; `t3dd_collections` et `t3dd_journal` sont des crates neuves : L1 attend aussi `core-L5` (sans coût : il attend déjà les sept validations) ; `t3dd_settings_macros` n'est pas nommé par L1 : L2 ajoute cette ligne et la réexportation, exception écrite | §14 (texte d'ouverture, L1, L2) |
| Demande de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (résultats de `prep-scene-formats`, règle 7) | `toml_parser` prend l'option `simd` pour tout le moteur (options unies par Cargo) ; `memchr` 2.8.3 (Unlicense OR MIT) entre dans la chaîne de `t3dd_settings`, inscrit à la table des licences. Pour `prep-reglages-formats` : la demande a été amendée le 2026-11-17 (décision du mainteneur : mesurer la chaîne réelle) ; le banc mesure `toml_edit` **avec `toml_parser/simd`** (donc `winnow/simd` et `memchr`), F1 à F6 et leurs règles se lisent sur cette chaîne, la variante sans `simd` est publiée sans verdict ; l'option est confirmée par DEC-125 (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` validé, `simd` pris). Mesuré : `simd` ne change aucune décision (§12, « Résultats ») | §10 (licences), §12, §13 |
| `005-table-des-lots.md` §4, points 34 et 36 | `settings/platforms/*.toml` et `scripts/reglages-demo.jsonl` de l'exemple donnés à `reglages-L6`, qui les crée ; `TrackId` (avec `TickIndex`) repris de `t3dd_base` (`core-L1`) dans l'esquisse d'API, plus déclaré ici | §4, §12, §14 (L6) |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.16, demande D1 (amendement du lot LT) | le test `settings_coverage` est marqué `#[ignore = "run by the settings-coverage step"]` : seule l'étape `settings-coverage` de `tools/check.sh` le lance, par `dev.settings_coverage.check` | §12 (C-9), §14 (L4) |
| Lecture de conformité : prise d'effet de `frame.sim.rate_hz` | `reload(resource("track_clock"))` confirmé par l'agent qui conduit le chantier ; un défaut `auto` peut lire d'autres réglages, et ceux dérivés de la cadence suivent son rechargement | §3.3 (`default`), §3.10, §13 (réponse « `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` 2 ») |
| **Décision du mainteneur sur F6** (2026-11-17, DEC-126) | la règle 2 se lit **à la lettre de la demande** : les octets ajoutés par `toml_edit` se comptent par rapport à `serde_json` seul, sans la base commune de la bibliothèque standard ; le chiffre sur la base commune est publié sans verdict ; le lire demanderait d'amender la règle 2. Écrite ici et dans la demande | §3.11, §12 (« Résultats »), §13 (question 7, tranchée : DEC-127) ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` |
| **Résultats de `prep-reglages-formats`** (`bench/resultats/P1/prep-reglages-formats.json`, commit `4979a19`, Rust 1.100.0, machine pas au repos ; règles 1 à 4 appliquées) | **TOML par `toml_edit`** pour les fichiers de l'auteur (règle 1 : 0,336 ms pour 1 000 clés, une ligne changée, positions rendues) ; **JSON pour le fichier du joueur** (règle 2 : F6 +161,8 Kio au-delà de 150 Kio, F3 tient), lu par notre lecteur à positions et écrit par notre écrivain, flottants par `zmij` ; `toml_edit` hors du jeu livré, derrière l'option `author-files`, déclarée comme réglage de build `setting.author_files` ; les entrées non appliquées du fichier du joueur recopiées à l'identique ; `setting.user_file` en `settings.json` ; `--settings-file` d'après l'extension ; règle 3 publiée (l'arbre à positions est plus rapide que `toml` dès 1 000 clés) ; KDL écarté ; toutes les marques « à mesurer » de ce banc préparatoire remplacées ; deux questions au mainteneur (7 et 8), tranchées par DEC-127 ; demande de banc mise à jour (toolchain 1.100.0, décision sur F6, renvoi aux résultats) | en-tête, §2, §3.2, §3.11, §3.12, §3.13 (`setting.author_files`), §4, §7 (D14), §8, §9 (`setting.user_file`, `setting.author_files`, codes `author_files_absent` et `file_format_unknown`), §10, §11, §12 (« Résultats », scénario « fichier du joueur », tests `player_file_*`), §13, §14 (L1, L3, L7) |

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| Une crate ajoutée : `t3dd_settings_macros` (couche 1, macros) | une crate de plus au squelette (DEC-015 le permet) ; son build (D14), mesuré au rapport | une macro dérivée vit dans une crate de macros ; la mettre dans celle des commandes mêlerait deux propriétaires |
| Les réglages des crates de couche 0, et ceux de `t3dd_command`, sont déclarés par la façade, pas par leur crate | la déclaration n'est pas à côté du code qui lit la valeur | une crate de couche 0 ne peut pas dépendre du registre (couche 1), ni `t3dd_command`, dont `t3dd_settings` dépend ; le nom reste celui de son domaine ; ensemble `CommandCoreSettings`, `CommandSettingsValues` à la construction, puis `Registry::apply_settings` depuis `settings_changed` (§3.3) |
| Le verbe `reload` est demandé à la grammaire de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | un amendement de ce design | « relire depuis le disque et appliquer » n'a pas de verbe dans la liste ; P4 en aura besoin aussi |
| Un système ne peut pas envoyer une écriture `setting.*` : `SystemSendable` n'est implémenté que pour les commandes `scope = track` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` `391a616` §3.15), `DeferredWriter::send` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `5734fe3` §3.8) la refuse à la compilation, `command.not_sendable_from_system` sur les chemins sans type connu | un système ne peut pas écrire un réglage ; décidé par le mainteneur (question 6, DEC-108) | les réglages sont globaux, appliqués par l'écrivain unique (nœud S1 du lot de service), puis à l'étape 1c de chaque monde : un système n'aurait pas la garantie « appliquée au pas suivant » (§3.10) |
| Les lectures d'état `setting.get`, `setting.source.list` et `setting.pending.list` passent par la tâche de réglages | une latence jusqu'au lot de service suivant de la piste principale, plus le lien | un état cohérent sans seconde copie ni verrou (§11) |
| Un attribut de plus sur chaque réglage à défaut fixe (`machine = none`) | un mot par réglage | DEC-105 tenue par la compilation et par C-9 (§3.3) |
| `xtask` prend `syn` pour le contrôle des valeurs en dur | build de l'outillage ; amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | aucun contrôle des littéraux sans analyse du code ; les lints du compilateur stable ne le font pas |
| Deux formats de fichier : TOML pour l'auteur, JSON pour le joueur ; un lecteur et un écrivain JSON à nous ; une option `author-files` dans `t3dd_settings` | deux syntaxes à tenir et à tester (`parse_never_panics` sur les deux) ; quelques centaines de lignes de plus dans le module `file` ; le fichier du joueur n'a pas de commentaires | règle 2 de `prep-reglages-formats` : TOML pèse 161,8 Kio dans le jeu livré, au-delà de 150 (§12) ; le sens passe toujours par le seul `ReflectReader` ; décidé par le mainteneur (questions 7 et 8, DEC-127) |

### Risques

- Ce design dépend de six designs écrits en même temps (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`,
  `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) : un désaccord se règle par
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

