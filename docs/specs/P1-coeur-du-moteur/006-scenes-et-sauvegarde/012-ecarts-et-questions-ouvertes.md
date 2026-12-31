# scene — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 1/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### Préparation à la validation (DEC-223, 2026-11-19) : ce qui a changé, et où

Seules ces retouches ; rien d'autre n'est réécrit.

| Retouche | Où |
|----------|----|
| les points qui attendaient une mesure ont chacun un défaut, un banc et une règle (tableau « À trancher par la mesure » ci-dessous) ; L1 n'attend plus `prep-pistes`, L10 n'attend plus `prep-scene-fusion` | §3.19, §3.20, §12, §13, §14 |
| la courbe d'une piste s'écrit en sous-table `[object.track.curve]` (une table en ligne tient sur une ligne en TOML 1.0) ; pentes `hermite` en valeur par seconde, poignées `bezier` en part de l'intervalle et écart de valeur (défaut réel relevé par le banc `prep-pistes`) | §3.20 |
| la part de `memmem` dans la lecture parallèle : **4,7 %** (`share_of_cut_by_memmem` 0,04745 à 1 Mio, 8 fils), et non 4,8 % | §12 (règle 7, deux fois), §13 (question 10) |
| « machine de référence » remplacé par « machine de mesure » (DEC-148) | §3.12, §3.13, §8, §9, §12 |
| `scene.load.max_concurrent` : relu aux cinq endroits qui le citent (§9, §13 trois fois, et `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) ; tous disent `machine = none`, défaut 2 : déjà aligné par la passe de cohérence (`11d31d1`), rien à changer | §9, §13 |
| DEC-221 (`ryu` pour les `f32` de scène, `zmij` ailleurs) : déjà au §3.4, §10, §12, §13 (question 11) et §14 ; la fiche de `prep-pistes` le dit désormais aussi | `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` |
| la question 12 (un lecteur à nous) devient un point à trancher par la mesure (TM-S15) ; une seule question neuve au mainteneur, les téléchargements des outils de mesure (question B) ; tranchée le même jour par DEC-224, option (a) | §13 |

### À trancher par la mesure (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures (DEC-223). Chaque point qui dépend d'une
mesure a ici **le défaut que le design prend en attendant** — l'option la plus probable d'après les
mesures et les essais déjà faits —, **le banc qui tranchera** et **la règle qui choisira** :
l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; un écart dans le bruit garde
le défaut et se remesure ; quand chaque option gagne sur un point, on les combine (DEC-103,
DEC-130). Une mesure faite sur la machine du moment ne vaut que pour elle (DEC-148). Partout où
c'était possible, le défaut est un **réglage déclaré** (DEC-105). **Aucun lot n'attend ces
mesures** : chacun code le défaut, et la mesure le corrige plus tard par amendement.

| # | Point | Défaut pris en attendant | Banc qui tranchera | Règle qui choisira |
|---|-------|--------------------------|--------------------|--------------------|
| TM-S1 | fusion : ce que font git et Mergiraf sur les quatre cas (champs voisins, objets différents, déplacé et changé, même champ changé des deux côtés) ; `prep-scene-fusion` n'est pas écrit (il demande Mergiraf, question B, tranchée en (a) par DEC-224 : Mergiraf installé à son lancement, dans un dossier temporaire effacé après) | `merge3` champ par champ tel qu'écrit (§3.19) ; les quatre cas sont ses tests `merge3_*` (L10) | `prep-scene-fusion`, après la validation : partie `git merge-file` et Mergiraf, puis notre pilote après L10 | notre pilote : 0 conflit sur les champs voisins, 0 fusion fausse sur les quatre cas, toujours un fichier valide (seuils absolus) ; un cas que Mergiraf fusionne juste et que `merge3` laisse en conflit est un défaut de `merge3`, corrigé par amendement |
| TM-S2 | durée d'une fusion, à 10⁴ et 10⁶ objets | publiée, sans seuil | `prep-scene-fusion` ; `bench/scene-document`, B12 (L9) | une forme de `merge3` plus rapide au-delà du bruit remplace celle en place |
| TM-S3 | aller-retour des pistes dans le fichier (§3.20) | le format de §3.20 : ticks `i64` et `Rate`, courbe en sous-table, pentes en valeur par seconde, poignées en part de l'intervalle ; `ryu` pour les `f32`, `zmij` pour les `f64` (DEC-221) | `prep-pistes`, partie « aller-retour » (en cours, finit avant ou après la validation) | 0 clé différente et 0 clé sur une autre image pour les ticks, sur 60 s, 1 h et 24 h ; un seul écart est un défaut, corrigé au lecteur ou à l'écrivain de L1 (les fichiers d'or de L1 le tiennent ensuite) |
| TM-S4 | coût des ticks face aux secondes flottantes ; forme qui **prépare** la conversion (question 1 du banc) | pour l'évaluateur de P6b et P6e (aucun en P1) : l'instant de l'image converti une fois **par cadence et par image**, partagé par les courbes de cette cadence | `prep-pistes`, partie « coût » : la forme (a) qui convertit par courbe y est mesurée ; la forme préparée s'y ajoute si l'agent qui conduit l'accepte avant la mesure du banc, sinon au banc du design du séquenceur (P6e) | si les ticks coûtent plus que les secondes flottantes au-delà du bruit, l'écart est publié et la cause cherchée dans l'évaluateur, jamais dans le format ; entre la forme préparée et (a), la plus rapide au-delà du bruit ; dans le bruit, la forme préparée reste |
| TM-S5 | le genre `mixed`, ajouté par le banc (question 2) | **lu dans la règle de coût** comme les quatre autres genres : une séquence mélange ses genres, c'est le cas réel | `prep-pistes` | celle de P2, genre par genre et pour `mixed` |
| TM-S6 | clés « tombées sur une autre image » des secondes flottantes : définition exacte ou calculée en flottant (question 3) | pour les ticks, les **deux** définitions doivent donner 0 ; pour les secondes flottantes, publiées sans règle, le design lit `keys_on_another_image_in_float` (ce que ferait un évaluateur en flottants), l'exacte publiée à côté | `prep-pistes` | aucune pour les flottants (le format en ticks est décidé) ; celle de P1 pour les ticks |
| TM-S7 | les choix faits par le banc faute de texte (le design ne les fixait pas) | cadence des images 120 (DEC-116) ; séquence de 60 s ; aller-retour sur 60 s, 1 h et 24 h (la journée de `prep-temps-rationnel`) ; plages des nombres tirés en constantes nommées du banc, écrites dans le résultat : **acceptés**, ce sont des données de banc et non des valeurs du moteur, que DEC-105 vise ; dans le moteur, un `bezier` se résout par **4 pas de Newton** (réglage de l'évaluateur, déclaré par le design du séquenceur) et les pentes `hermite` sont en valeur par seconde dans le fichier, converties par tick une fois par courbe à l'évaluation | `prep-pistes` (le reste le plus grand, `bezier_largest_residual`, publié) | le nombre de pas : le plus petit dont le reste le plus grand reste sous 10⁻⁵ de l'intervalle ; moins de pas, c'est plus rapide |
| TM-S8 | évaluation sur la carte graphique (partie bloquée avant P2 ; question 5 du banc) | ticks `i64` dans le shader là où l'appareil a les entiers de 64 bits, **capacité lue sur l'appareil au démarrage**, jamais supposée d'après une API ou un nom de machine (DEC-142, DEC-148) : `shaderInt64` sous Vulkan, `Int64ShaderOps` sous Direct3D 12, la capacité correspondante sous Metal `[à vérifier : 010-carte-graphique/001-gpu-sommaire-et-validation.md, P2]`, WebGPU sans elle aujourd'hui `[à vérifier : P8b]` ; sinon ticks ramenés sur le processeur à un décalage de 32 bits depuis le début de la séquence, et une courbe trop longue pour ce décalage évaluée sur le processeur : jamais retirée, bloquée seulement où le matériel manque (DEC-142) | partie « carte graphique » de `prep-pistes`, à P6b, par la couche graphique de P2 | entre le décalage de 32 bits sur la carte et l'évaluation sur le processeur, sur un appareil sans entiers de 64 bits : la plus rapide au-delà du bruit |
| TM-S9 | évaluation en WebAssembly (partie bloquée : la cible `wasm32-wasip1` et le lanceur `wasmtime` ne sont pas installés ; question B, tranchée en (a) par DEC-224 : ils s'installent à l'ouverture de P8b) | le même évaluateur en ticks | partie `wasm` de `prep-pistes`, à l'ouverture de P8b, une fois les deux logiciels installés | celle de P2 : un écart se corrige dans l'évaluateur, pas dans le format |
| TM-S10 | projection partielle d'une grande maquette, 10⁶ et 10⁷ objets (`load = "deferred"`, §3.20) | la projection partielle telle qu'écrite (`scene.projection.add`, `remove`) | `prep-grande-maquette`, partagé avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, après la validation | celle de sa fiche (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`), lue avec DEC-130 |
| TM-S11 | durabilité d'une écriture sous Linux et Windows (T-DOC-8) | `persist.sync = full` partout | `prep-durable-plateforme`, conçu, quand une machine Linux ou Windows existe | `full` sauf dépassement publié de 200 ms pour 16 fichiers de 1 Mio ; un autre défaut sur une plateforme seulement par amendement, s'il garde la même promesse (§12) |
| TM-S12 | les vitesses dans le moteur (§12 : B1 à B8, B10, B12) : ouverture, frame pendant un chargement, compositions, mémoire par objet, pas d'annulation, édition, enregistrement, rien ne change, travail en pas | le code tel qu'écrit, sous les seuils proposés au §12 | `bench/scene-document` (L9) | un seuil manqué est un défaut, corrigé avant de rendre le lot (DEC-080) ; une forme plus rapide au-delà du bruit remplace celle en place |
| TM-S13 | la durée d'ouverture et d'enregistrement (B9, B11) | le code tel qu'écrit | `bench/scene-files`, en P3, avec les scènes de mesure | budget à fixer par la mesure, en édition et en jeu |
| TM-S14 | les réglages marqués `to_measure` au §9 : `scene.load.large_block_bytes`, `scene.load.reserve_chunk`, `scene.load.memory_margin_fraction`, `scene.load.max_concurrent`, `scene.documents.capacity`, `scene.projection.outbox_max_bytes`, `scene.edit.gesture_wait_ms`, `scene.save.snapshot_budget_fraction`, `scene.save.snapshot_page_objects`, `scene.composition.max_depth`, `scene.edit.step_arena_block_bytes`, `scene.save_game.photo_budget_fraction` | la valeur écrite au §9, avec sa raison | `bench/scene-document` (la partie que nomme chaque ligne) | la valeur que la mesure donne, par amendement de valeur ; sinon celle en place |
| TM-S15 | un lecteur à nous de la forme canonique (ancienne question 12) | **aucun en P1** : `toml_parser` tient son budget (163 Mo/s pour 150), et le chemin rapide d'un jeu est le format cuit (P4) | `bench/scene-document`, B1 (ouverture d'une grande scène source), puis l'éditeur complet (P8) | si l'ouverture d'une grande scène source manque son seuil de B1, ou si l'éditeur montre qu'elle compte, le lecteur s'écrit, mesuré contre `toml_parser`, et il est gardé dès qu'il lit plus vite au-delà du bruit (règle 1 de `prep-scene-formats`, DEC-130) |

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis, et deux décisions du mainteneur du
2026-11-19. **Le design reste `SOUMIS` et repasse devant le mainteneur** (DEC-219) : son accord de
DEC-125 portait sur le commit `5c8df84`, et le bloc « Validation » n'a jamais été rempli ; tout ce
qui a changé depuis est listé au §15.

| Écart ou décision | Où | Ce qui change |
|-------------------|----|---------------|
| DEC-219 : le design repasse devant le mainteneur | en-tête, §15 | §15 « Amendements », qui disait « Aucun » à tort, liste les passes depuis `5c8df84` |
| DEC-221 : `ryu` pour les `f32` de scène, `zmij` ailleurs (`prep-scene-formats.json`, `comparisons` : `f32/scene`, `ryu` 25,27 ns contre `zmij` 27,58 ns, au-delà du bruit ; `zmij` gagne les trois autres jeux) | §3.1, §3.4, §7 (D14), §10, §11, §12, §13 (question 11), §14 (clés, L1) | l'écrivain choisit le formateur par le type du champ ; la forme du texte est fixée par l'écrivain (test `float_text_shape_same_for_both_formatters`) ; `ryu` 1.0.23 (Apache-2.0 OR BSL-1.0) entre dans les dépendances |
| « `zmij` et `memchr` si les règles 4 et 7 les retiennent » | §3.1 | les deux sont retenus (règles 4 et 7, DEC-125) |
| `history.get` citée ici, absente de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; arguments de `history.list` et `history.undo` différents | §9 | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.1 déclare `history.get {document, step}` ; ce design renvoie à sa table, la seule |
| hôte `server` du module (DEC-136) absent de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | — | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 l'ajoute |
| `scene.load.max_concurrent` dit `machine = none`, 2, au §9, et « dérivé des unités disponibles » au §13 | §13 | une seule forme, celle du §9 : `machine = none`, défaut 2 (un chargement occupe déjà tous les workers, par tranches) ; les deux lignes d'histoire du §13 le disent |
| domaine au singulier : `tasks.*` | §3.12, §9, §12, §13 | `task.*` (réglages de l'ordonnanceur, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3) |
| règles 1, 2 et 7 du banc préparatoire relues avec DEC-130 | §12, demande `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` | règle 1 : budgets absolus de 150 Mo/s et de 1,5 fois justifiés, un lecteur à nous gardé dès qu'il gagne au-delà du bruit (« deux fois mieux » retiré) ; règle 2 : la forme se choisit sur sa capacité (DEC-102) et le budget absolu de 3 s, « plus de quatre fois » retiré ; règle 7 : `memmem` retenu s'il découpe plus vite au-delà du bruit, « plus de 5 % » retiré ; aucune décision ne change |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-206 ; les familles T-AUD, T-UI, T-MON,
T-EFX et T-JEU de `docs/regles/03-techniques-de-pointe/00-sommaire.md`. P1 prévoit le format et les fonctions
pures ; le code des chantiers suivants y reste.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-195, DEC-196, T-MON-5, T-MON-7, T-MON-15 : cellules et écarts | §3.22.1, §4, §8, §9 | empreinte de cellule ; identités générées par la fonction du socle ; document `t3dd.cell_delta.v1` ; `project_cell` pure ; entrée par l'origine `Cell`, la limite S4 tombe pour ce cas | `cell_delta_*` (L1), `cell_projection_is_pure` (L4) |
| DEC-192, T-UI-9 : écrans en documents | §3.22.2, §8, §9 | `purpose = "ui_screen"`, chemin stable, genre `text_key`, chaîne littérale refusée | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` (L2) |
| T-AUD-4 : piste de son | §3.20, §3.22.3, §8 | courbe `event` connue de P1, événements nommés, ticks d'une `Rate` | `sound_track_event_curve_round_trips` (L1) |
| T-EFX-2 : effets | §3.22.4, §8 | graine sauvée, jamais l'état des particules ; repère facultatif | `effect_instance_round_trips_seed` (L1) |
| DEC-203, T-JEU-5 : migration en mémoire | §3.22.5, §4, §8 | `SourceTree::from_world_saved` ; champs `saved` seule frontière | `migration_same_from_file_and_memory` (L6) |
| DEC-137, T-JEU-17, T-JEU-18 : sauvegarde de partie | §3.22.6, §4, §8, §9 | document `t3dd.save.v1`, photo à la frontière sous `scene.save_game.photo_budget_fraction`, écriture atomique de fond, migrations et fichiers d'or, plus récente refusée ; commandes `save.*` à P7 | `save_*` (L1, L6) ; `prep-sauvegarde-fond` (P7) |
| DEC-207 à DEC-210 : points d'accroche de l'éditeur | §3.22.7, §9 | `scene.object.field_state` (propre, hérité, surchargé, mixte) ; « appliquer » et « rétablir » à cible obligatoire ; vignette et empreinte dans le document ou l'index ; présence et sélection jamais écrites ; données lourdes hors du texte ; `scene.snapshot.write` pour « Jouer » ; `rpds` et `imbl` refusés (MPL-2.0) | `field_state_reports_mixed`, `override_*_requires_*` (L7) ; `selection_never_written`, `heavy_inline_refused_at_save`, `play_snapshot_is_current_state` (L6) ; `thumbnail_key_round_trips` (L1) |
| DEC-215, T-WEB-5 : les deux chemins de l'export web | §3.21, §3.22.8, §14 (L6), Export web | lecture et écriture par `StorageBackend`, jamais `std::fs` dans la crate ; promesse de l'enregistrement inchangée ; rien pour un jeu natif | `scene_round_trip_on_memory_storage` (L6) |
| remarque de la contre-relecture (`502b202`) : ligne T-DOC-6 | §8 | le remplacement par `golden_files_are_writer_output` et l'étape `toml-1-0` y est dit | — |

**Coût éteint, en un mot.** Sans monde ouvert, sans module `ui`, sans module `save`, sans rechargeur :
trois formats de plus dans `format::syntax`, lus seulement quand un fichier les nomme ; aucune réserve
allouée.


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-145, DEC-148, DEC-150, DEC-152,
DEC-154, DEC-181 ; les lignes T-DOC-5 à T-DOC-8, T-REG-4, T-PIL-5, T-IO-3 de
`docs/regles/03-techniques-de-pointe/00-sommaire.md` ; les parties « P1 » de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`,

la remarque R-a de la dernière relecture. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-143, T-DOC-5 : fusion à trois voies en P1 | §1, §2 (Q-20), §3.8, §3.19 (nouvelle), §4, §8, §9, §14 (L10 neuf) | `merge3` sur l'arbre de source, sans monde (option `engine` de la crate) ; conflits rangés dans le document (`[[merge_conflict]]`), réglés par `scene.conflict.set` ; `scene.merge` ; pilote `t3dd merge-driver`, installé par `project.vcs.generate` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; repli sur la fusion de texte de git | `merge3_*`, `merge_driver_falls_back_to_git_text` ; `prep-scene-fusion` |
| DEC-143 : diff sémantique | §3.19, §9 | déplacé, renommé, migré, chemins lisibles ; sortie `entries` ou `text` | `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` |
| migration paresseuse, forme canonique vérifiée, découpage par zone | §3.10, §3.19, §9 | `scene.save.migrate = touched` ; `scene.validate {check_canonical}` ; règle « une scène par zone, les tranches pour les données denses » | `save_migrates_only_touched_objects` |
| DEC-154, T-DOC-6 : écrire du TOML 1.0, lire le 1.1 ; fichiers d'or | §3.4, §12 | écrivain limité à 1.0 ; lecteur de contrôle indépendant épinglé ; `tests/golden/` | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, `golden_files_open_current` ; étape `toml-1-0` (`core-LT7`) |
| relecture de conformité : qui joue la lecture par `tomllib` | §3.4, §8, §12, §14 (L1) | `cargo test` de la crate ne dépend plus de Python : scene-L1 garde deux tests Rust (`writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, ce dernier remplace `canonical_output_is_toml_1_0_valid`) ; la lecture par `tomllib` est l'étape `toml-1-0` de `core-LT7` (DEC-189) | les deux tests (L1) ; l'étape `toml-1-0` |
| DEC-154, T-DOC-7 : format cuit en P4 | §3.17 | phrase ajoutée : seuls la forme résolue et son empreinte sont garanties | `prep-cuisson-formats` (P4) |
| T-DOC-8, DEC-142, DEC-148 : chemins par plateforme | §3.21 (nouvelle) | table capacité, chemin, repli, état : durabilité, fins de ligne, longueur et casse des chemins, recherche vectorisée, lecture | `prep-durable-plateforme` |
| T-REG-4 : schéma des composants dans le projet | §3.4, §3.19, §9 | `scene.schema.generate` vers `.t3dd/schema/` (non versionné) ; directive `#:schema` en tête de fichier | `scene_schema_validates_golden_files` |
| DEC-145, T-IO-3 : lien vers un asset par identité | §3.4, §3.10, §9 | `AssetRef` de 128 bits (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.3) ; un chemin refusé et gardé | `asset_path_refused`, `asset_ref_round_trips` |
| accord avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` fini : `AssetId(u128)` dans `t3dd_base` ; `project.validate` défini par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (DEC-188) | §3.4, §3.19, §13 | l'identité d'asset s'écrit en 32 chiffres hexadécimaux minuscules (forme de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), plus en `<16 hex>-<16 hex>` ; le renvoi de `project.validate` va à `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.2 | `asset_ref_round_trips` ; `project_validate_refuses_merge_conflict` (`commandes-L6`) |
| DEC-181 : temps et pistes, charge différée, clé de source, métadonnées, clés réservées | §3.4 (exemple), §3.20 (nouvelle), §9 | temps en ticks et `Rate` ; `[[object.track]]` ; `load = "deferred"` ; `source_key` ; `[object.meta]` ; `time_offset`, `time_scale`, `sublayers`, `up_axis`, `meters_per_unit`, `source_units` réservés | tests de §3.20 ; `prep-pistes`, `prep-grande-maquette` |
| index de cases commun | §3.10 | aucun index dans le document ; l'index unique vit dans le monde (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19) | — |
| DEC-152, T-PIL-5 : texte non fiable | §9 | textes du document marqués `untrusted` dans les résultats | tests de schéma de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` |
| **R-a** : condition « paire en marche » au moment d'appliquer | §3.18, §9 | refaite au nœud 1 de la piste cible ; paquet retenu jusqu'à la pause du groupe ; rien demandé à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | `pair_projection_held_until_pause` |
| techniques | §8 | lignes T-DOC-5 à T-DOC-8, T-REG-4, T-PIL-5, T-IO-3 ; six lignes de techniques connues | — |

**Ce qui n'est pas repris, et pourquoi.** Une seconde forme du pilote, qui séparerait chaque champ
par une ligne vide pour que git fusionne seul (variante (a)), n'est pas
retenue : elle allonge le fichier, ne règle ni les déplacements ni les migrations, et la variante
(b), le pilote, sert aussi l'éditeur. Ce qui est à P3b et P4, ce sont **les verrous** (prendre et
rendre un verrou sur un fichier lourd depuis l'éditeur, les commandes `vcs.*` qui les servent) ; Git LFS
et les commandes `project.vcs.*` sont préparés **dès P1** par `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.15 (`project.create` et
`project.vcs.generate` écrivent `.gitattributes` avec les fichiers lourds en LFS, marqués
verrouillables, et le pilote de fusion ; le texte n'est jamais verrouillé, DEC-145).

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| hôte `server` | le module nomme l'hôte `server` | §3.2 |
| identités | déjà les mêmes sur toutes les machines ; écrit aussi pour deux compositions différentes, et testé | §3.18 (nouvelle), §12 |
| empreinte d'un document | `scene.get_fingerprint`, sur la forme résolue, pour la connexion (P9) et l'accord des pistes appariées | §3.18, §9 |
| serveur sans fenêtre | l'absence d'un module que l'hôte n'accueille pas est attendue : blocs comptés, pas d'avertissement ; le chargement (L4) reçoit la liste `ModulesNotHosted`, que le descripteur du module (L7) tire de l'annuaire (`KnownModule::hosts`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : L4 ne dépend pas de `t3dd_module` | §3.18, §9 (`scene.module_missing`, `scene.status`), §14 |
| techniques, export | une ligne de techniques connues (identités des objets placés, entre serveur et client) ; `T-NET-1` ; l'export | §8 |
| pistes appariées | on charge une paire en pause, chaque piste par `scene.open` ; la reprise vérifie l'égalité des mondes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; `scene.open` refusé sur une paire en marche (`scene.pair_running`, lot L7, test `pair_load_refused_while_running`) ; l'accord est prouvé par `bench/session-solo` | §3.18, §9 |
| hors du document | état de prédiction, identités provisoires, table des joueurs : `runtime`, jamais enregistrés | §3.18 |
| preuves | trois tests | §12 |
| question tranchée par le mainteneur | chargement dans une paire en pause en P1 ; chargement daté en P9 (DEC-169) | §3.18 |
| origine des lots | le nœud S4 applique ses lots avec l'origine `Service { owner: "scene" }` : un retour ne revient pas avant un chargement (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2) | §14 (L4) |
| éditions et paires ; limite du rembobinage | éditions et projections vers une paire en marche refusées (`scene.pair_running`), acceptées en pause ; une partie éditée en direct ne se rembobine pas avant sa dernière édition (`ecs.rollback_before_load` nomme `scene`) | §3.18, §9, §12, §14 (L7) |
| lots | aucun lot nouveau : L0 (hôte `server` au manifeste), L4 (chargement selon la liste `ModulesNotHosted`), L7 (`scene.get_fingerprint`, la liste tirée de l'annuaire) | §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Les sept questions ci-dessous (« Questions pour le mainteneur ») sont tranchées : le conseil est
suivi partout (DEC-108). Aucune mesure n'est faite : les `[à mesurer]` restent.

| Réponse | Ce qui a changé | Sections touchées |
|---------|-----------------|-------------------|
| Réponses du mainteneur aux questions 8 à 11 (DEC-125) | conseil suivi partout | §13 |
| Q1 : module au choix, pris par défaut | « sous réserve de la réponse » devient « décidé » | §3.2, §13 (écarts, points qui attendaient) |
| Q2 à Q6 : valeur égale au défaut écrite ; chargement petit à petit ; chacun annule le sien ; la dernière modification l'emporte, contrôle à la demande ; un fichier sauf demande | rien dans le corps : c'était déjà le défaut écrit | §13 (points qui attendaient) |
| Q7 : un champ ajouté prend le défaut, sans version | « question au mainteneur » devient « décidé » | §13 (écarts) |
| `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §4 (points 9, 10, 13, 18) et l'amendement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-L0b`), décisions de l'agent qui conduit le chantier | dépendances nommées par lot : `ecs-L3` (au lieu de « `t3dd_ecs` (base) » et du « lot des colonnes détachées »), `ecs-L5` (lots de création), `ordonnanceur-L4`, `frame-L3`, `commandes-L1` ; `scene-L7` dépend de `reglages-L4`, `commandes-L2`, `core-L6`, `core-L7` ; clés de `[workspace.dependencies]` écrites par `core-L0b` (l'inscription par l'agent qui conduit tombe), L0 l'attend ; dans l'exemple, L7 ne possède que `src/scene_demo/**` et `scenes/**`, coquilles créées par `core-L7`, qui tient le manifeste et `main.rs` | §14 |
| **Résultats de `prep-scene-formats`** (`bench/resultats/P1/prep-scene-formats.json`, commit `6515a8d`, DEC-124 ; règles 1 à 7 appliquées) | lecteur : `toml_parser` seul, avec `simd`, bloc par bloc, jamais le document entier (163 Mo/s, 1,04 fois le fichier) ; TOML gardé (JSON Lines 2,8 fois plus rapide seulement en débit, 3,1 en temps) ; `scene.load.chunk_bytes` = 1 Mio (repli : écarts dans le bruit) ; flottants par `zmij` ; **objets dans l'ordre de la hiérarchie** au lieu du tri par identifiant (5,0 % des fusions en conflit contre 19,4 %) ; champs voisins : limite dite ; `persist.sync = full` (77 ms), `rustix` n'entre pas ; découpage par `memmem` ; 256 tranches confirmées (2,4 Mo) ; T-CPU-2 appliquée, l'écart retiré ; tous les `[à mesurer : banc préparatoire …]` remplacés ; quatre lectures de règle au mainteneur (questions 8 à 11) ; demandes à `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ci-dessous | en-tête, §2 (Q-20), §3.4, §3.7, §3.8, §3.12, §3.13, §6, §7, §8, §9, §10, §11, §12 (« Résultats »), §13, §14 |
| Lecture de conformité courte du report des résultats (`1118b18`) | « aucune vitesse mesurée » corrigé (en-tête et « Ce qui n'a pas pu être vérifié ») ; provenance complétée (charge de 116 % à la fin, machine virtuelle à 59,5 %, refus des compilateurs levé sans qu'aucun tourne, échantillons à deux niveaux) ; `ryu` au-delà du bruit sur les `f32` de scène : lecture de la règle 4, question 11 ; 0,69 s (tranches de 64 Kio, meilleure lecture) distingué de 0,73 s (défaut de 1 Mio) ; 0,98 s et 2,4 Mo par tranche marqués « calculé » ; parts du découpage à 1 Mio, et 5,0 % à 64 Kio ; synchronisation du dossier +4,9 ms ; origine de `scene.file.default_shard_count` ; 7 % au lieu de 6 % (question 9) | en-tête, §3.4, §3.12, §9, §10, §11, §12, §13 |
| Lecture de conformité courte, point 1 (crates neuves de P1), décision de l'agent qui conduit le chantier | L0 ne nomme pas `t3dd_module` (né à `core-L6`) ; L7 ajoute cette seule ligne au manifeste, exception écrite à « L0 seul propriétaire du manifeste » ; vérifié : les autres crates neuves nommées, `t3dd_collections` et `t3dd_journal`, sont attendues par L0, qui dépend désormais aussi de `core-L5` | §10, §14 (texte d'ouverture, L0, L7) |
| Audit des bancs préparatoires de P1 (2026-11-17), points SC-1 et SC-2 | B12 promettait « aucun conflit pour des objets disjoints dans au moins 99 % des essais (règle 5) » : la règle 5 ne fixe aucun taux, et la mesure donne 95,0 % sans conflit (`result.results.q_sc5.layouts`, `b-hierarchy+d-order-key` : `in_conflict` 50 sur `trials` 1 000, `share_in_conflict_95` 0,038–0,065) ; B12 écrit le chiffre mesuré, et ne dit plus que deux champs d'un même objet fusionnent (`neighbouring_fields.in_conflict` 1 000 sur 1 000). Règle 2 : le rapport de JSON Lines à TOML est 2,79 en débit (475,2 / 170,6 Mo/s, `q_sc1.sizes[2]`, `serde_json/jsonl` et `simd` `toml_parser/direct/blocks`) et 3,06 en temps (`reading_aid.rule_2…ratio_b_over_a`) ; « 3,06 fois » à côté des débits devient « 2,79 fois en débit, 3,06 en temps », et les « 3,1 fois » arrondis disent les deux. Aucune décision ne change : l'ordre de la hiérarchie reste le meilleur des six (règle 5), TOML reste gardé (les deux rapports sous 4, règle 2), B12 reste gagné par construction | §3.4, §10, §11, §12 (B12, « Résultats », règle 2), §13 |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | exemples de budget recalculés à 120 (instantané : 0,25 ms ; pas de fond : 0,52 ms à 120 images par seconde) ; B10 joué au pas par défaut et à 120 images par seconde ; les défauts restent des fractions du pas, inchangés | §3.12 (règle 2), §9 (`scene.save.snapshot_budget_fraction`), §12 (B10) |

### Demandes nées de `prep-scene-formats` aux autres designs

| À | Demande | Pourquoi |
|---|---------|----------|
| `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.4.1, §9.4, §10, §13 | `persist.sync` : défaut **`full`**, origine `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC6, règle 6 : 16 fichiers de 1 Mio en 77,2 ms, EIQ 6,6 ms, p95 82,3 ms, sous 200 ms), plus `to_measure` ; **`rustix` n'entre pas** dans `t3dd_command` (la ligne conditionnelle de son §10 et le dossier DEC-083 qui la justifiait tombent) ; publier le coût de la synchronisation des dossiers : avec `full`, dans le bruit pour 16 et 256 fichiers, +4,9 ms pour un seul fichier de 1 Mio (9,947 contre 5,058 ms) | règle 6, appliquée telle qu'écrite ; le réglage est au mécanisme commun, pas à ce design |
| `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11, §10 | `toml_parser`, partagé avec `toml_edit` et épinglé ensemble, prend l'option **`simd`** (règle 7) : par l'unification des options de Cargo, l'analyse des fichiers de réglages passe aussi par la voie vectorisée, et `memchr` 2.8.3 (Unlicense OR MIT, déjà dans `Cargo.lock`) entre dans la chaîne de `t3dd_settings` ; à écrire dans sa table des licences ; rien d'autre ne change pour lui | un seul `toml_parser` dans le moteur (contrat de §3.11) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-L0b`) | les clés de §14 ci-dessous, désormais fixées | §14 |

### Troisième passe (2026-11-17) : la relecture de conformité de `35b7bf8`

| Écart relevé | Ce qui a changé | Où |
|--------------|-----------------|-----|
| B1 le « document actif » sans commande ; « la commande qui recharge » absente | la notion est **retirée** : sans `document`, le seul document ouvert en édition sur la piste, sinon `scene.document_required` avec la liste ; `scene.reload {document, backup?}` (classe `control`, refusée s'il y a des changements non enregistrés ; historique vidé ; projection mise à jour par différence, au nœud S4) | §3.8, §3.13, §9 |
| M1 le critère de fin sans test | `save_reload_gives_same_world` (lot L7) : empreinte `content` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, édition puis rechargement en édition et en jeu, `stable_ids = keep` et `sync = full` fixés par le test | §12, §14 |
| M2 l'enregistrement interrompu | promesses par valeur de `scene.save.sync` et par système (macOS, Linux, Windows, sources citées, Linux et Windows conçus sans être mesurés) ; enregistrement en cinq temps avec **fichier de reprise** : une coupure est détectée et complétée, un mélange est dit et ouvert en lecture seule ; ménage des fichiers temporaires au prochain enregistrement ; quatre tests par injection de faute ; `F_BARRIERFSYNC` pesée et écartée | §3.13, §11, §12 |
| M3 `persist` sans copie ; `save_as` ; contradiction sur `migrate` | **copies de secours** par lien avant tout remplacement (`scene.backup.copies` ≥ 1, `scene.backup.list`, `scene.reload {backup}`), comme `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; `save_as` écrit une copie à identité neuve sans toucher l'original ; déplacer, renommer et supprimer un fichier sont à P4 (la commande de déplacement d'abord écrite ici a été retirée à la seconde lecture de conformité) ; `drop_retired` et `drop_unknown_fields` restent `persist`, récupérables ; plus de « pas annulable » pour `migrate` | §3.5, §3.6, §3.13, §3.14, §9 |
| M4 signalements sans canal | table « Signalements » : chaque code avec son canal (avertissement de la réponse, événement, erreur) ; test `signals_have_a_channel` | §9 |
| M5 du O(n) dans la frontière | éditions longues **découpées** en suites internes sous le budget de la frontière, un seul pas ; taille estimée par le nombre de descendants ; relectures du disque en travail de fond ; **réservation par tranches** au nœud S4 ; B6 jusqu'à 10⁶ objets | §3.11, §3.12, §3.14, §6, §12 |
| M6 la demande du banc préparatoire | la table « question → mesure → règle » de Q-SC1 à Q-SC7 et les sept règles sont dans le design ; la demande complète est `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` | §12 |
| M7 256 documents | `scene.documents.capacity` (1 024, place réservée, puis doublement) et `scene.documents.limit` (borne de sûreté, erreur nommée) | §3.10, §9 |
| M8 enregistrement et fusion | B11 (enregistrement, `bench/scene-files`, à garantie égale) ; B12 (fusion, par construction : fichier de texte, chemin stable au renommage) | §12 |
| M9 T-CPU-2 | option `simd` de `toml_parser` et découpage par `memchr::memmem`, pesés par Q-SC1 et Q-SC2, règle 7 ; écart déclaré | §8, §12, §13 |
| M10 lots non disjoints | lot **L0** squelette (manifeste, `lib.rs`, `state.rs`) ; dossiers transférés à leur lot dès L0 fusionné ; tests par lot ; module `index` dans §3.1 ; manifeste et `main.rs` de l'exemple : deux lignes demandées au lot qui possède l'exemple ; ordre réécrit | §3.1, §14 |
| M11 zéro allocation trop large | promesse restreinte et testée : 0 au repos et pendant un geste (une et deux cibles, paquets dans des tampons recyclés) ; **une** allocation par pas nouveau, la boîte du pas de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | §6, §7, §12 |
| M12 questions sur Trillion3D | `Q-3`, `Q-4`, `Q-10` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | §2 |
| mineurs | identifiants d'exemple tirés (bit de poids fort à 0) ; `plan` en `pub(crate)`, `resolve_ref` et `resolved_form` passent par le monde ; `scene.projection.set` au lieu d'`apply` ; provenances (`max_concurrent` 2 avec sa raison, `max_depth` à mesurer, `gesture_wait_ms` à mesurer, taille de page d'instantané et de bloc d'arène déclarées) ; petite machine (`memory.allowed_bytes`, `memory.pressure`) ; chiffres marqués ; fusion « le plus souvent », marquée ; tests nommés ; chaîne de `rustix` complète, dépendance Apple seule ; suppression et déplacement d'un fichier de scène | §2, §3.4, §3.8, §3.13, §4, §6, §9, §10, §12 |
| alignements | noms d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `15dd586` (`EntityHandle`, `AttachedTo`, devenu `ParentLink` à la seconde lecture de conformité d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `CreationBatch`, `BorrowedValue`) ; `reserve_entities` sur une tranche fournie ; références locales retirées ; en-tête aux commits du jour | partout |

