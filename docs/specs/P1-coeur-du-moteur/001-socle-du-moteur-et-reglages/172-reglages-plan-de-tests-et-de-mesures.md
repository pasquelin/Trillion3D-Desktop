# reglages — 12. Plan de tests et de mesures … Question ouverte de la fiche de banc : réponse (seconde passe)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-9 couverture des réglages | toutes les déclarations des crates du moteur, pour les trois compositions de modules du test de parité de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : défaut dans les bornes et son origine, bornes, unité, description, source admise, `writer`, moment et raison, groupe, `machine = none` ou défaut dérivé ; aller-retour `setting.set` puis `setting.get` par le terminal, MCP et UTCP ; `setting.describe` rend le schéma | test `settings_coverage` (`#[ignore]`, lancé par l'étape `settings-coverage` de `tools/check.sh`, `dev.settings_coverage.check`) ; `setting.coverage.check` | 100 % |
| Valeurs en dur | `dev.hardcoded.check` sur le code des crates du moteur | étape `hardcoded` de `tools/check.sh` | 0 littéral hors des cas admis |
| réglages imposés (DEC-136, §3.17) | deux pistes appariées ; `frame.sim.rate_hz` et `command.play.max_per_second` changés sur l'autorité ; une écriture directe sur le client | `mirror_track_simulation_settings_imposed` (lot L1, avec un faux de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | mêmes valeurs au même pas dans les deux mondes ; empreintes égales ; écriture refusée (`setting.imposed_by_authority`) |
| `simulation` par monde | un réglage `simulation` déclaré `global` | test de compilation refusée (lot L2) | ne compile pas, message qui nomme la règle |
| C-2 zéro allocation | application d'une version à l'étape 1c (écritures scalaires, bascule de profil de 200 réglages) ; 1 000 lectures d'un champ publié dans un système ; tâche de réglages en régime établi, comptée à part ; fenêtre par thread de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `step_1c_allocates_nothing`, `hot_read_allocates_nothing`, `settings_task_allocates_nothing_in_steady_state` ; `bench/alloc-frame` | 0 sur les threads du graphe de frame ; 0 dans la tâche de réglages pour des écritures scalaires |
| DEC-105 : aucune machine supposée | résolution de tous les réglages, trois compositions de modules, deux profils d'hôte, sur chaque machine synthétique de §3.6 ; passage en marche d'une machine à une autre | `every_setting_states_machine_dependence` (toutes les crates, `EngineCoreSettings` de la façade compris), `resolves_on_synthetic_machines`, `fact_change_equals_direct_start` | 0 réglage sans `machine = none` ni défaut dérivé ; 100 % des résolutions réussies, dans les bornes et les limites |
| C-5 scène immobile (contribution) | `p1-simulation` en pause, sans écriture ni fichier qui change : compteur de résolutions, de publications et d'événements | `no_work_when_nothing_changes` ; `bench/scene-immobile-cpu` | 0 ; écart dans le bruit du banc |
| Coût de lecture | une boucle chaude qui lit un champ publié contre la même boucle sur une constante | `bench/reglages`, scénario « lecture » | dans le bruit du banc |
| Coût d'un changement | écriture scalaire changée, identique, masquée ; bascule de profil de 200 réglages ; échange d'une source de 1 000 et 10 000 clés ; rafale de 1 000 écritures ; glissé d'un curseur de 2 s (écritures du fichier utilisateur) | `bench/reglages`, scénarios « écriture », « profil », « fichier », « rafale », « plusieurs mondes » (quatre pistes qui appliquent la même version) | ≤ 1 µs par écriture dans la tâche ; ≤ 100 µs par bascule de 200 ; ≤ 50 ns par champ à l'étape 1c ; délai entre l'écriture et l'application dans chaque piste publié (p50, p99) |
| Gel et première résolution ; mémoire | 2 000 et 10 000 réglages, avec fichiers de projet, de plateformes et de profils ; mémoire tenue par ensemble, par réglage et par entrée de source (§3.2, §6) | `bench/reglages`, scénario « gel » | ≤ 5 ms pour 10 000 sur la machine de mesure (critère du banc ; le défaut `setting.freeze_warn_ms` n'en dépend pas) ; mémoire publiée face aux estimations de §6 |
| Chaud ou build | une boucle chaude qui lit un réglage comme champ, puis comme constante compilée | `bench/reglages`, scénario « build contre exécution » | un réglage passe au build dès que la constante est plus rapide au-delà du bruit et qu'aucune combinaison ne rattrape l'écart (§3.13, DEC-130) |
| Format des fichiers | lecture, écriture, édition, poids, temps de build des candidates | banc préparatoire `prep-reglages-formats`, **mesuré** (ci-dessous, « Résultats ») | règles de la demande : appliquées |
| Fichier du joueur en JSON | octets que notre lecteur et notre écrivain JSON ajoutent au jeu livré, par rapport à `serde_json` seul ; lecture et écriture d'un fichier de 200 clés ; erreurs de chaque genre, chacune sur sa ligne | `bench/reglages`, scénario « fichier du joueur » ; tests `player_file_error_has_line_and_column`, `player_file_duplicate_key_refused` | ≤ 150 Kio ajoutés (le budget de la règle 2 ; attendu bien en dessous) ; écriture ≤ 1 ms pour 200 clés (celui de F3) ; lecture publiée |

Tests unitaires et d'intégration prévus, outre la table : `starts_without_any_file`,
`declared_default_is_running_value`, `default_exists_once`, `identical_write_notifies_nobody`,
`masked_write_warns_and_names_source`, `source_list_shows_what_comes_back`,
`same_inputs_same_result` (ordre de découverte des fichiers, de démarrage des modules et de
fin des tâches mélangés), `platform_order_is_written_order`, `selecting_level_keeps_direct_values`,
`user_level_choice_takes_effect`, `profile_writes_outside_group_refused`,
`profile_overlap_refused_unless_ordered`, `profile_cycle_refused`,
`profile_unknown_parent_refused`, `selector_deviations_listed`, `profile_diff_lists_all_values`,
`beyond_device_limit_refused_names_file`, `profile_value_clamped_with_warning`,
`fact_change_reresolves_only_affected`, `unknown_name_in_file_reported_with_line`,
`absent_module_line_kept_not_applied`, `unconvertible_value_refused`,
`out_of_range_refused_with_range`, `invalid_combination_names_settings`,
`not_writable_by_player_in_shipped_game`, `pending_reload_visible_until_target_reloads`,
`session_host_reload_warns_lost_at_close`, `command_line_beats_reloaded_file`,
`user_choice_equal_to_default_is_kept`, `user_file_migration_reports_kept_renamed_dropped`,
`broken_user_file_starts_on_defaults`, `file_reload_applies_without_restart`,
`file_conflict_detected`, `edit_keeps_comments_and_order`, `parse_never_panics` (entrées
aléatoires, TOML et JSON), `player_file_error_has_line_and_column`,
`player_file_duplicate_key_refused`, `player_file_keeps_unapplied_entries` (nom inconnu, module
absent, réglage retiré, valeur refusée recopiés à l'identique ; ancien nom gardé jusqu'à la
migration), `player_file_depth_within_schema`, `player_file_unknown_extension_refused`,
`shipped_build_links_no_toml` (deux parties : le test lit le graphe résolu par
`cargo tree --offline --locked -p t3dd_settings --no-default-features -e normal --prefix none`, lancé par le
`cargo` que Cargo donne au test dans la variable `CARGO`, et vérifie que ni `toml_edit` ni
`toml_parser` n'y sont ; et `t3dd_settings` sans ses options par défaut se construit, lit et
écrit le fichier du joueur : une construction demandée au lot d'outillage LT de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
seul propriétaire de `tools/check.sh` et de la CI, dans l'étape qui construit chaque crate
avec ses options, DEC-117), `only_changed_fields_flagged`, `render_slot_keeps_its_settings`,
`systems_read_settings_in_parallel`, `tracks_apply_version_concurrently`,
`version_applied_at_recorded_tick_on_replay`, `track_setting_differs_per_track`,
`global_setting_refused_from_scene`, `system_cannot_send_setting_command` (compilation
refusée : `DeferredWriter::send` d'une commande `setting.*`),
`untyped_setting_command_from_system_refused` (refus nommé
`command.not_sendable_from_system` sur le chemin sans type connu), `fact_change_reresolves_only_affected_derived`, `fixed_default_without_machine_none_refused`
(compilation refusée), `auto_value_returns_to_rule`, `name_only_platform_reported`,
`unknown_machine_gets_rules`, `reader_error_has_line_and_column`,
`schema_matches_validation` (valeurs tirées du schéma,
même verdict que la validation), `manual_matches_schema`, `module_states_reported`, et les
tests de compilation refusée de la macro (champ sans bornes, sans unité, sans description,
sans `writer`, type à mutabilité intérieure, rechargement sans raison).

L'exemple `examples/p1-simulation` part de fichiers `settings/project.toml` et
`settings/platforms/*.toml` ; le script de démonstration (`scripts/reglages-demo.jsonl`), tous à
`reglages-L6` (§14), change un réglage par `t3dd setting
set`, lit sa provenance par `t3dd setting source list`, sauve la session dans le fichier
utilisateur, relance et retrouve la valeur.

### Tests et bancs de la seconde passe

| Ce qui est vérifié | Test ou banc | Lot | Seuil |
|--------------------|--------------|-----|-------|
| types `Rate` et `ColorSpace` | `rate_setting_round_trips_exactly` (`24000/1001`, `120`, bornes), `color_space_setting_lists_its_values` | L1 | aller-retour exact, aucune conversion en flottant ; valeurs du type listées dans le schéma |
| forme facultative `Option<T>` | `optional_setting_round_trips_empty` (`Option<Rate>` : `{}` en TOML et `null` en JSON relus vides, `"24000/1001"` relu tel quel, schéma `anyOf` validé sur les deux formes), `optional_setting_empty_is_not_absent` (projet à `120`, session vide : la valeur effective est vide ; session sans entrée : `120` ; `setting.reset` sur la session redonne `120`) | L1 | vide et absent ne se confondent jamais ; bornes appliquées à la seule valeur présente ; `Option<SettingList<T>>` et `Option<Option<T>>` refusés par la macro |
| portée par sortie | `output_scope_resolves_per_output`, `output_born_gets_resolution` | L1 | une valeur par sortie ; une sortie neuve reçoit la résolution avant son premier usage |
| partagé ou local | `dev_user_file_is_per_project_and_outside` | L3 | deux fichiers distincts, aucun sous le projet |
| fusion par clé | `settings_merge3_disjoint_keys_clean`, `settings_merge3_same_key_listed`, `settings_merge3_keeps_comments` | L3 | deux clés voisines changées : aucune marque ; même clé : conflit listé, fichier valide ; commentaires gardés |
| schéma écrit, TOML 1.0 | `schema_file_validates_all_shipped_files`, `author_file_written_is_toml_1_0` | L3, L4 | tout fichier livré valide ; aucune construction de 1.1 |
| texte non fiable | `export_marks_file_texts_untrusted` | L4 | chaque texte venu d'un fichier marqué |
| marque « développement seulement » | `development_settings_absent_from_production` | L2, L4 | un réglage `only_in = development` absent du registre d'une sortie « production » |
| familles réservées | `debug_setting_cannot_be_simulation` (compilation refusée) | L2 | refusé, la règle nommée |
| réglages audio de forme dérivée | `resolves_on_synthetic_machines` avec trois périphériques audio synthétiques et un module de test | L1 | dans les bornes sur chaque machine synthétique |
| lecture sans coût contre ses rivales (T-REG-5) | `prep-reglages-lecture` : champ de la copie publiée, `AtomicU64`, `RwLock`, `arc-swap` ; 1, 4, 8 threads ; avec et sans écritures concurrentes | banc préparatoire (aucun code du moteur : la copie publiée est un champ ordinaire, modélisé dans le banc), écrit (`bf7aa95`), mesuré **après** la validation (DEC-223) | publié sans seuil ; la copie publiée ne doit coûter qu'un chargement (un écart au-delà du bruit avec la lecture d'une constante se dit et se corrige, par amendement) ; défauts et règles des cinq questions de la fiche : points R-M2 à R-M6 du §13 |

### Résultats de `prep-reglages-formats`, et les décisions qu'ils donnent

**La mesure.** `bench/resultats/P1/prep-reglages-formats.json` (fiche :
`bench/prep-reglages-formats/README.md` ; demande : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`),
le 2026-11-18 (horodatage du résultat : 02 h 23 UTC), commit mesuré `4979a19`, Rust 1.100.0,
MacBook Pro M2 Max (`Mac14,6`), macOS 27.0, sur secteur, sans alerte thermique. **La machine
n'était pas au repos** (`machine_at_rest: false`) : charge des autres programmes de 385 % au début
de l'attente, 305 % au relevé de départ après 280 s d'attente, de 268 à 676 % après les neuf
lancements du programme mesuré, de 90 à 917 % après les 35 tours de F5, et **481 % à la fin,
au-dessus de la limite de 400 %** ; aucun compilateur Rust (`rustc`, `cargo`, `clippy`) ni autre
banc ne tournait, ni avant ni après ; les programmes les plus gourmands étaient ceux d'autres
sessions (`node`, un terminal, une machine virtuelle) et, au relevé de fin, l'indexeur Spotlight
(`corespotlightd`, 97,1 %) et `trillion3d-compiler` (18,2 %). Permis par DEC-103. 17 min de mesure (1 034 s), plus 462 s de pause et
d'attente. Profil `release` redit, niveau `apple-m2` pour F1 à F4, `apple-m1` (le plancher du
dépôt) pour F5 et F6. 30 échantillons gardés par cas (trois lancements de chaque build, cinq tours
d'échauffement), 30 builds gardés par ensemble pour F5 ; médiane, écart interquartile (EIQ), p95.
Chaîne principale : `toml_edit` avec l'option `simd` de `toml_parser` (DEC-125) ; la variante sans
`simd` est publiée à côté, sans verdict.

**Ce que la charge touche.** Les temps de F1 à F4 : leur dispersion reste petite (EIQ de 1 à 3 %
de la médiane pour `toml_edit` dans le build `base`), et aucune décision ne se joue près d'un seuil
(la plus proche, F1 à 1 000 clés, est six fois sous son budget). Les temps de build de F5 en
souffrent le plus (EIQ de 5 à 9 % à froid) ; aucune règle ne les lit. Les tailles de F6, les contrôles de F4 et
le relevé de F7 ne dépendent pas de la charge. **Rien ne reste à trancher faute d'une machine calme.**

| Règle | Chiffres lus | Décision |
|-------|--------------|----------|
| 1. Fichiers de l'auteur | F1, `toml_edit` (build `base`) : 1 000 clés **0,336 ms** (EIQ 0,004 ; p95 0,340) pour un budget de 2 ms ; 10 000 clés **3,50 ms** (EIQ 0,065 ; p95 3,58) pour 20 ms. F4 : pour un entier, un flottant, un booléen et un texte, une seule ligne changée, la nouvelle valeur écrite à la place de l'ancienne, le texte relu redonne le fichier. F7 : les trois fautes de syntaxe (clé en double, `abc` sans guillemets, guillemet non fermé) rendues sur leur ligne ; les trois valeurs fautives lues (`"abc"` et `2.7` pour un entier, `"On"` pour un booléen) avec leur genre (texte, flottant, texte) et leur position, sur la ligne de la faute ; aucune clé en double gardée | **TOML par `toml_edit`** : aucune des trois conditions de repli n'est remplie. `kdl`, le repli, n'aurait pas tenu F1 : 11,6 ms à 1 000 clés, 120,9 ms à 10 000 (build `kdl-span`) |
| 2. Fichier du joueur | F3, `toml_edit` : 206 clés écrites (les 200 de `[values]`, plus `[meta]`, `[select]` et `format`) en **80,5 µs** (EIQ 1,9 ; p95 81,9), sous 1 ms. F6 à la lettre, sans la base commune : programme avec `serde_json` seul 352 320 octets, avec `serde_json` et `toml_edit` 518 000 : **+165 680 octets, 161,8 Kio, pour un budget de 150 Kio (153 600 octets)** ; en taille des sections, exacte à l'octet, +172 138 octets (168,1 Kio). La taille du fichier avance par pages de 16 Kio et l'écart au seuil (11,8 Kio) est sous une page, mais la taille des sections confirme le dépassement. Sans verdict : sur la base commune, +132 480 octets (129,4 Kio ; sections +135 005, 131,8 Kio) | **JSON pour le fichier du joueur** : F3 tient, F6 non. L'analyseur qui garde les positions, « à choisir alors » : notre lecteur (§3.11), choisi par le mainteneur (question 8, DEC-127) ; `toml_edit` hors du jeu livré (option `author-files`). La lecture à la lettre est la décision du mainteneur du 2026-11-17, DEC-126 ; la lecture sur la base commune (question 7) n'est pas retenue : DEC-127 |
| 3. Arbre à positions contre `serde` | F1, `toml_edit` contre le témoin `toml` (lecture par `serde` dans une table, sans positions) : 100 clés 30,2 contre 29,5 µs, **dans le bruit** ; 1 000 clés 0,336 contre 0,421 ms (`toml` 1,25 fois plus lent, au-delà du bruit, seuil 10,5 µs) ; 10 000 clés 3,50 contre 5,12 ms (1,46 fois, seuil 0,21 ms) | publié : lire par l'arbre à positions **ne coûte rien**, c'est même plus rapide dès 1 000 clés ; le choix ne change pas |
| 4. Bruit | aucune décision ne tient à un écart dans le bruit | sans emploi |

Autres chiffres publiés, qui ne tranchent rien ici (médianes ; build `base` sauf mention) :

- **F2**, 50 profils de 200 clés : `toml_edit` 3,63 ms (EIQ 0,05), `toml` 4,07, `serde_json` 1,77
  (sans positions), `ron` 4,95, `kdl` 118,1 ms.
- **F3**, autres écrivains : `toml` 36,9 µs, `serde_json` 21,6, `ron` 49,5, `kdl` 301,7 ; `toml_edit`
  écrit 2,2 fois plus lentement que `toml`, au-delà du bruit, sans effet ici : les fichiers de
  l'auteur sont édités, pas réécrits, et le fichier du joueur n'est plus en TOML.
- **F4** : depuis le texte (analyse, changement, écriture), `toml_edit` 0,453 ms, `kdl` 11,65 ms ;
  sur un document gardé, 65,5 contre 86,0 µs. L'éditeur et l'outil, qui gardent l'arbre, lisent
  le second chiffre.
- **F1, témoin `serde_json`** : 1 000 clés en 0,180 ms (EIQ 0,003), 1,9 fois plus vite que
  `toml_edit`, dans une table et sans positions. F7 : aucune position de valeur, une clé en double
  gardée en silence ; les fautes de syntaxe rendues sur leur ligne.
- **F5**, build `dev` à froid du programme minimal (médiane, EIQ) : sans candidate 0,25 s ;
  `serde_json` 2,32 s (0,15) ; `toml_edit` 2,04 s (0,12) ; sans `simd` 1,86 s (0,16) ; `toml`
  2,63 s (0,19) ; `kdl` 3,82 s (0,19), avec `span` 3,81 s (0,24) ; `ron` 6,27 s (0,37). Incrémental :
  de 169 à 226 ms pour tous (`toml_edit` 199 ms, EIQ 10). Le banc ne compare pas F5 ; par la règle
  de DEC-103, calculée ici sur ses quartiles : `toml_edit` contre `serde_json` à froid, écart de
  283 ms pour un seuil de 308 : dans le bruit ; avec et sans `simd`, 181 ms pour 328 : dans le
  bruit ; `toml_edit` se construit plus vite que `toml`, `kdl` et `ron`, au-delà du bruit.
- **Variante sans `simd`** (sans verdict ; le banc ne compare pas deux builds entre eux) : F1
  1 000 clés 0,347 ms (EIQ 0,005), 10 000 clés 3,65 ms ; F3 81,2 µs ; F6 +165 680 octets (le même
  nombre de pages), sections +169 333 (2 805 octets de moins qu'avec `simd`) ; sur la base commune
  +115 968 octets (une page de moins), sections +132 208. `simd` ne change aucune décision.

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites, confirmées par le
mainteneur : DEC-126 et DEC-127 ; §13) :

- **Règle 2, « un analyseur qui garde les positions (à choisir alors) »** : la règle ne dit pas
  lequel. Lecture : notre petit lecteur, qui donne exactement les événements de `ReflectReader` et
  n'ajoute aucune bibliothèque (§3.11) ; `serde_json` seul ne garde pas les positions (F7) et
  s'écarterait de la lettre de la règle ; une bibliothèque JSON à positions n'est pas proposée
  tant que les licences de toute sa chaîne ne sont pas vérifiées (§11). Question 8 : notre lecteur, DEC-127.
- **Règle 2, ce que compte « par rapport à `serde_json` seul »** : tranché par le mainteneur, à la
  lettre. Le chiffre sur la base commune (129,4 Kio) tiendrait le seuil ; il est publié sans
  verdict, et le reprendre demanderait d'amender la règle. Question 7 : la règle s'applique, JSON
  pour le fichier du joueur, DEC-127.
- **Règle 1, budget de F1** lu sur la médiane, comme le banc ; le p95 tient aussi (0,340 et
  3,58 ms).

**Lues avec DEC-130** (tout gain lisible compte ; les budgets absolus restent) : rien ne change.
Les règles 1 et 2 ne lisent que des budgets absolus (2 et 20 ms, 150 Kio, 1 ms). La règle 3
gardait `toml_edit` « tant que le budget de F1 tient » : selon DEC-130, l'option plus rapide
au-delà du bruit est prise, et c'est `toml_edit` (1,25 fois à 1 000 clés, 1,46 fois à 10 000 ;
dans le bruit à 100, ce qui garde l'option en place). `toml` gagne un seul point, l'écriture
complète d'un fichier (F3 : 36,9 contre 80,5 µs, au-delà du bruit) : rien à combiner, car le
moteur n'écrit jamais un fichier TOML en entier (ceux de l'auteur sont édités, ce que `toml` ne
sait pas faire, F4 ; celui du joueur est en JSON). La règle 4 (un écart dans le bruit garde la
candidate en place) est celle de DEC-130. La variante sans `simd` ne se choisit pas ici (Cargo
unit les options de `toml_parser`, `simd` pris par DEC-125). Le lecteur JSON à mesurer n'a
qu'un budget absolu (§12) ; s'il a un jour une autre forme en face, la plus rapide au-delà du
bruit sera prise.

**Ce qui reste non mesuré** : le poids et la vitesse de notre lecteur et de notre écrivain JSON
(`bench/reglages`, scénario « fichier du joueur », §12 ci-dessus) ;
la part de la base commune qu'un vrai jeu contient déjà ; F5 sur une machine calme ; Linux et
Windows (non exécutables ici).

### Tests de la troisième passe

| Point | Cas | Test (lot) | Attendu |
|-------|-----|-----------|---------|
| portée `user` | deux profils, une entrée commune et une entrée `@user:p2` | `user_scope_resolves_per_profile` (L1) | chaque profil lit sa valeur ; une lecture sans adresse rend deux lignes |
| premier lancement | faits d'accessibilité synthétiques ; un profil créé ; le fait change ensuite | `user_profile_starts_from_platform_facts` (L1), `user_profile_follows_platform_when_asked` (L4) | valeurs écrites à la création, stables ensuite ; à `follow_platform = true`, elles suivent le fait tant que rien n'est posé |
| adresses | `nom@user:absent` ; `@user:` sur un réglage `global` | `unknown_user_address_refused` (L1) | `setting.unknown_user` ; `setting.not_per_user` |
| éditeur | un réglage `editor.*` déclaré avec la source `project` | `editor_settings_refuse_project_source` (L2) | ne compile pas, le message nomme la famille et la règle |
| fichier de profil | un profil écrit puis relu | `user_profile_file_round_trips` (L3) | mêmes valeurs, même format que le fichier du joueur |
| stockage | les fichiers de l'exemple lus et réécrits sur `MemoryStorage` | `settings_round_trip_on_memory_storage` (L3) | mêmes valeurs et mêmes octets que sur disque |

### Question ouverte de la fiche de banc : réponse (seconde passe)

La fiche de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (commit `5ba746a`) demande si les 1, 4 et
8 fils lecteurs de `prep-reglages-lecture` se lisent, sur une autre machine, comme « 1, la moitié et
la totalité du niveau de cœurs le plus rapide ». **Oui** : le nombre de fils se lit au démarrage
(`cpu.levels`), jamais d'après la machine de mesure (DEC-148) ; sur le M2 Max, dont le niveau rapide a
8 cœurs, cela redonne 1, 4 et 8. Une machine à un seul niveau prend ses cœurs ; un niveau d'un cœur
donne 1, 1 et 1, mesuré une fois et dit.

