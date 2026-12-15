# scene — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié
Index : [scene.md](../scene.md)

## 13. Écarts, risques, questions ouvertes

### Préparation à la validation (DEC-223, 2026-11-19) : ce qui a changé, et où

Seules ces retouches ; rien d'autre n'est réécrit.

| Retouche | Où |
|----------|----|
| les points qui attendaient une mesure ont chacun un défaut, un banc et une règle (tableau « À trancher par la mesure » ci-dessous) ; L1 n'attend plus `prep-pistes`, L10 n'attend plus `prep-scene-fusion` | §3.19, §3.20, §12, §13, §14 |
| la courbe d'une piste s'écrit en sous-table `[object.track.curve]` (une table en ligne tient sur une ligne en TOML 1.0) ; pentes `hermite` en valeur par seconde, poignées `bezier` en part de l'intervalle et écart de valeur (défaut réel relevé par le banc `prep-pistes`) | §3.20 |
| la part de `memmem` dans la lecture parallèle : **4,7 %** (`share_of_cut_by_memmem` 0,04745 à 1 Mio, 8 fils), et non 4,8 % | §12 (règle 7, deux fois), §13 (question 10) |
| « machine de référence » remplacé par « machine de mesure » (DEC-148) | §3.12, §3.13, §8, §9, §12 |
| `scene.load.max_concurrent` : relu aux cinq endroits qui le citent (§9, §13 trois fois, et `ordonnanceur.md`) ; tous disent `machine = none`, défaut 2 : déjà aligné par la passe de cohérence (`11d31d1`), rien à changer | §9, §13 |
| DEC-221 (`ryu` pour les `f32` de scène, `zmij` ailleurs) : déjà au §3.4, §10, §12, §13 (question 11) et §14 ; la fiche de `prep-pistes` le dit désormais aussi | `docs/plan/P1-bancs-preparatoires/scene.md` |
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
| TM-S8 | évaluation sur la carte graphique (partie bloquée avant P2 ; question 5 du banc) | ticks `i64` dans le shader là où l'appareil a les entiers de 64 bits, **capacité lue sur l'appareil au démarrage**, jamais supposée d'après une API ou un nom de machine (DEC-142, DEC-148) : `shaderInt64` sous Vulkan, `Int64ShaderOps` sous Direct3D 12, la capacité correspondante sous Metal `[à vérifier : gpu.md, P2]`, WebGPU sans elle aujourd'hui `[à vérifier : P8b]` ; sinon ticks ramenés sur le processeur à un décalage de 32 bits depuis le début de la séquence, et une courbe trop longue pour ce décalage évaluée sur le processeur : jamais retirée, bloquée seulement où le matériel manque (DEC-142) | partie « carte graphique » de `prep-pistes`, à P6b, par la couche graphique de P2 | entre le décalage de 32 bits sur la carte et l'évaluation sur le processeur, sur un appareil sans entiers de 64 bits : la plus rapide au-delà du bruit |
| TM-S9 | évaluation en WebAssembly (partie bloquée : la cible `wasm32-wasip1` et le lanceur `wasmtime` ne sont pas installés ; question B, tranchée en (a) par DEC-224 : ils s'installent à l'ouverture de P8b) | le même évaluateur en ticks | partie `wasm` de `prep-pistes`, à l'ouverture de P8b, une fois les deux logiciels installés | celle de P2 : un écart se corrige dans l'évaluateur, pas dans le format |
| TM-S10 | projection partielle d'une grande maquette, 10⁶ et 10⁷ objets (`load = "deferred"`, §3.20) | la projection partielle telle qu'écrite (`scene.projection.add`, `remove`) | `prep-grande-maquette`, partagé avec `ecs.md`, après la validation | celle de sa fiche (`docs/plan/P1-bancs-preparatoires/ecs.md`), lue avec DEC-130 |
| TM-S11 | durabilité d'une écriture sous Linux et Windows (T-DOC-8) | `persist.sync = full` partout | `prep-durable-plateforme`, conçu, quand une machine Linux ou Windows existe | `full` sauf dépassement publié de 200 ms pour 16 fichiers de 1 Mio ; un autre défaut sur une plateforme seulement par amendement, s'il garde la même promesse (§12) |
| TM-S12 | les vitesses dans le moteur (§12 : B1 à B8, B10, B12) : ouverture, frame pendant un chargement, compositions, mémoire par objet, pas d'annulation, édition, enregistrement, rien ne change, travail en pas | le code tel qu'écrit, sous les seuils proposés au §12 | `bench/scene-document` (L9) | un seuil manqué est un défaut, corrigé avant de rendre le lot (DEC-080) ; une forme plus rapide au-delà du bruit remplace celle en place |
| TM-S13 | ouvrir et enregistrer plus vite qu'Unreal (B9, B11) | le code tel qu'écrit | `bench/cmp-scene-files`, en P3, avec les scènes de comparaison | plancher : strictement plus rapide qu'Unreal, en édition et en jeu ; cible : deux fois |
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
| `history.get` citée ici, absente de `commandes.md` ; arguments de `history.list` et `history.undo` différents | §9 | `commandes.md` §9.1 déclare `history.get {document, step}` ; ce design renvoie à sa table, la seule |
| hôte `server` du module (DEC-136) absent de `core.md` | — | `core.md` §3.2 l'ajoute |
| `scene.load.max_concurrent` dit `machine = none`, 2, au §9, et « dérivé des unités disponibles » au §13 | §13 | une seule forme, celle du §9 : `machine = none`, défaut 2 (un chargement occupe déjà tous les workers, par tranches) ; les deux lignes d'histoire du §13 le disent |
| domaine au singulier : `tasks.*` | §3.12, §9, §12, §13 | `task.*` (réglages de l'ordonnanceur, `commandes.md` §9.3) |
| règles 1, 2 et 7 du banc préparatoire relues avec DEC-130 | §12, demande `docs/plan/P1-bancs-preparatoires/scene.md` | règle 1 : budgets absolus de 150 Mo/s et de 1,5 fois justifiés, un lecteur à nous gardé dès qu'il gagne au-delà du bruit (« deux fois mieux » retiré) ; règle 2 : la forme se choisit sur sa capacité (DEC-102) et le budget absolu de 3 s, « plus de quatre fois » retiré ; règle 7 : `memmem` retenu s'il découpe plus vite au-delà du bruit, « plus de 5 % » retiré ; aucune décision ne change |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-206 ; les familles T-AUD, T-UI, T-MON,
T-EFX et T-JEU de `docs/regles/03-techniques-de-pointe.md`. P1 prévoit le format et les fonctions
pures ; le code des chantiers suivants y reste.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-195, DEC-196, T-MON-5, T-MON-7, T-MON-15 : cellules et écarts | §3.22.1, §4, §8, §9 | empreinte de cellule ; identités générées par la fonction du socle ; document `t3dd.cell_delta.v1` ; `project_cell` pure ; entrée par l'origine `Cell`, la limite S4 tombe pour ce cas | `cell_delta_*` (L1), `cell_projection_is_pure` (L4) |
| DEC-192, T-UI-9 : écrans en documents | §3.22.2, §8, §9 | `purpose = "ui_screen"`, chemin stable, genre `text_key`, chaîne littérale refusée | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` (L2) |
| T-AUD-4 : piste de son | §3.20, §3.22.3, §8 | courbe `event` connue de P1, événements nommés, ticks d'une `Rate` | `sound_track_event_curve_round_trips` (L1) |
| T-EFX-2 : effets | §3.22.4, §8 | graine sauvée, jamais l'état des particules ; repère facultatif | `effect_instance_round_trips_seed` (L1) |
| DEC-203, T-JEU-5 : migration en mémoire | §3.22.5, §4, §8 | `SourceTree::from_world_saved` ; champs `saved` seule frontière | `migration_same_from_file_and_memory` (L6) |
| DEC-137, T-JEU-17, T-JEU-18 : sauvegarde de partie | §3.22.6, §4, §8, §9 | document `t3dd.save.v1`, photo à la frontière sous `scene.save_game.photo_budget_fraction`, écriture atomique de fond, migrations et fichiers d'or, plus récente refusée ; commandes `save.*` à P7 | `save_*` (L1, L6) ; `prep-sauvegarde-fond` (P7) |
| DEC-207 à DEC-210, `etude-editeur.md` §5 : points d'accroche de l'éditeur | §3.22.7, §9 | `scene.object.field_state` (propre, hérité, surchargé, mixte) ; « appliquer » et « rétablir » à cible obligatoire ; vignette et empreinte dans le document ou l'index ; présence et sélection jamais écrites ; données lourdes hors du texte ; `scene.snapshot.write` pour « Jouer » ; `rpds` et `imbl` refusés (MPL-2.0) | `field_state_reports_mixed`, `override_*_requires_*` (L7) ; `selection_never_written`, `heavy_inline_refused_at_save`, `play_snapshot_is_current_state` (L6) ; `thumbnail_key_round_trips` (L1) |
| DEC-215, T-WEB-5 : les deux chemins de l'export web | §3.21, §3.22.8, §14 (L6), Export web | lecture et écriture par `StorageBackend`, jamais `std::fs` dans la crate ; promesse de l'enregistrement inchangée ; rien pour un jeu natif | `scene_round_trip_on_memory_storage` (L6) |
| remarque de la contre-relecture (`502b202`) : ligne T-DOC-6 | §8 | le remplacement par `golden_files_are_writer_output` et l'étape `toml-1-0` y est dit | — |

**Coût éteint, en un mot.** Sans monde ouvert, sans module `ui`, sans module `save`, sans rechargeur :
trois formats de plus dans `format::syntax`, lus seulement quand un fichier les nomme ; aucune réserve
allouée.


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-145, DEC-148, DEC-150, DEC-152,
DEC-154, DEC-181 ; les lignes T-DOC-5 à T-DOC-8, T-REG-4, T-PIL-5, T-IO-3 de
`docs/regles/03-techniques-de-pointe.md` ; les parties « P1 » de `etude-p1-commandes-reglages-scene.md`,
`etude-equipe.md`, `etude-usages-hors-jeu.md`, `etude-assets-streaming.md`, `etude-pnj-navigation.md` ;
la remarque R-a de la dernière relecture. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-143, T-DOC-5 : fusion à trois voies en P1 | §1, §2 (Q-20), §3.8, §3.19 (nouvelle), §4, §8, §9, §14 (L10 neuf) | `merge3` sur l'arbre de source, sans monde (option `engine` de la crate) ; conflits rangés dans le document (`[[merge_conflict]]`), réglés par `scene.conflict.set` ; `scene.merge` ; pilote `t3dd merge-driver`, installé par `project.vcs.generate` (`core.md`) ; repli sur la fusion de texte de git | `merge3_*`, `merge_driver_falls_back_to_git_text` ; `prep-scene-fusion` |
| DEC-143 : diff sémantique | §3.19, §9 | déplacé, renommé, migré, chemins lisibles ; sortie `entries` ou `text` | `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` |
| `etude-equipe.md` §4 : migration paresseuse, forme canonique vérifiée, découpage par zone | §3.10, §3.19, §9 | `scene.save.migrate = touched` ; `scene.validate {check_canonical}` ; règle « une scène par zone, les tranches pour les données denses » | `save_migrates_only_touched_objects` |
| DEC-154, T-DOC-6 : écrire du TOML 1.0, lire le 1.1 ; fichiers d'or | §3.4, §12 | écrivain limité à 1.0 ; lecteur de contrôle indépendant épinglé ; `tests/golden/` | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, `golden_files_open_current` ; étape `toml-1-0` (`core-LT7`) |
| relecture de conformité : qui joue la lecture par `tomllib` | §3.4, §8, §12, §14 (L1) | `cargo test` de la crate ne dépend plus de Python : scene-L1 garde deux tests Rust (`writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, ce dernier remplace `canonical_output_is_toml_1_0_valid`) ; la lecture par `tomllib` est l'étape `toml-1-0` de `core-LT7` (DEC-189) | les deux tests (L1) ; l'étape `toml-1-0` |
| DEC-154, T-DOC-7 : format cuit en P4 | §3.17 | phrase ajoutée : seuls la forme résolue et son empreinte sont garanties | `prep-cuisson-formats` (P4) |
| T-DOC-8, DEC-142, DEC-148 : chemins par plateforme | §3.21 (nouvelle) | table capacité, chemin, repli, état : durabilité, fins de ligne, longueur et casse des chemins, recherche vectorisée, lecture | `prep-durable-plateforme` |
| T-REG-4 : schéma des composants dans le projet | §3.4, §3.19, §9 | `scene.schema.generate` vers `.t3dd/schema/` (non versionné) ; directive `#:schema` en tête de fichier | `scene_schema_validates_golden_files` |
| DEC-145, T-IO-3 : lien vers un asset par identité | §3.4, §3.10, §9 | `AssetRef` de 128 bits (`ecs.md` §3.3) ; un chemin refusé et gardé | `asset_path_refused`, `asset_ref_round_trips` |
| accord avec `core.md` fini : `AssetId(u128)` dans `t3dd_base` ; `project.validate` défini par `commandes.md` (DEC-188) | §3.4, §3.19, §13 | l'identité d'asset s'écrit en 32 chiffres hexadécimaux minuscules (forme de `core.md`), plus en `<16 hex>-<16 hex>` ; le renvoi de `project.validate` va à `commandes.md` §9.2 | `asset_ref_round_trips` ; `project_validate_refuses_merge_conflict` (`commandes-L6`) |
| DEC-181 : temps et pistes, charge différée, clé de source, métadonnées, clés réservées | §3.4 (exemple), §3.20 (nouvelle), §9 | temps en ticks et `Rate` ; `[[object.track]]` ; `load = "deferred"` ; `source_key` ; `[object.meta]` ; `time_offset`, `time_scale`, `sublayers`, `up_axis`, `meters_per_unit`, `source_units` réservés | tests de §3.20 ; `prep-pistes`, `prep-grande-maquette` |
| `etude-pnj-navigation.md` §8 : index de cases commun | §3.10 | aucun index dans le document ; l'index unique vit dans le monde (`ecs.md` §3.19) | — |
| DEC-152, T-PIL-5 : texte non fiable | §9 | textes du document marqués `untrusted` dans les résultats | tests de schéma de `commandes.md` |
| **R-a** : condition « paire en marche » au moment d'appliquer | §3.18, §9 | refaite au nœud 1 de la piste cible ; paquet retenu jusqu'à la pause du groupe ; rien demandé à `frame.md` | `pair_projection_held_until_pause` |
| état de l'art, techniques | §8 | lignes T-DOC-5 à T-DOC-8, T-REG-4, T-PIL-5, T-IO-3 ; six lignes d'état de l'art | — |

**Ce qui n'est pas repris, et pourquoi.** Une seconde forme du pilote, qui séparerait chaque champ
par une ligne vide pour que git fusionne seul (`etude-equipe.md` §3.3, variante (a)), n'est pas
retenue : elle allonge le fichier, ne règle ni les déplacements ni les migrations, et la variante
(b), le pilote, sert aussi l'éditeur. Ce qui est à P3b et P4, ce sont **les verrous** (prendre et
rendre un verrou sur un fichier lourd depuis l'éditeur, les commandes `vcs.*` qui les servent) ; Git LFS
et les commandes `project.vcs.*` sont préparés **dès P1** par `core.md` §3.15 (`project.create` et
`project.vcs.generate` écrivent `.gitattributes` avec les fichiers lourds en LFS, marqués
verrouillables, et le pilote de fusion ; le texte n'est jamais verrouillé, DEC-145).

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md`, l'étude
`docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| hôte `server` | le module nomme l'hôte `server` | §3.2 |
| identités | déjà les mêmes sur toutes les machines ; écrit aussi pour deux compositions différentes, et testé | §3.18 (nouvelle), §12 |
| empreinte d'un document | `scene.get_fingerprint`, sur la forme résolue, pour la connexion (P9) et l'accord des pistes appariées | §3.18, §9 |
| serveur sans fenêtre | l'absence d'un module que l'hôte n'accueille pas est attendue : blocs comptés, pas d'avertissement ; le chargement (L4) reçoit la liste `ModulesNotHosted`, que le descripteur du module (L7) tire de l'annuaire (`KnownModule::hosts`, `core.md`) : L4 ne dépend pas de `t3dd_module` | §3.18, §9 (`scene.module_missing`, `scene.status`), §14 |
| état de l'art, techniques, export | une ligne d'état de l'art (identités des objets placés, entre serveur et client) ; `T-NET-1` ; l'export | §8 |
| pistes appariées | on charge une paire en pause, chaque piste par `scene.open` ; la reprise vérifie l'égalité des mondes (`frame.md`) ; `scene.open` refusé sur une paire en marche (`scene.pair_running`, lot L7, test `pair_load_refused_while_running`) ; l'accord est prouvé par `bench/session-solo` | §3.18, §9 |
| hors du document | état de prédiction, identités provisoires, table des joueurs : `runtime`, jamais enregistrés | §3.18 |
| preuves | trois tests | §12 |
| question tranchée par le mainteneur | chargement dans une paire en pause en P1 ; chargement daté en P9 (DEC-169) | §3.18 |
| origine des lots | le nœud S4 applique ses lots avec l'origine `Service { owner: "scene" }` : un retour ne revient pas avant un chargement (`ecs.md` §3.17.2) | §14 (L4) |
| éditions et paires ; limite du rembobinage | éditions et projections vers une paire en marche refusées (`scene.pair_running`), acceptées en pause ; une partie éditée en direct ne se rembobine pas avant sa dernière édition (`ecs.rollback_before_load` nomme `scene`) | §3.18, §9, §12, §14 (L7) |
| lots | aucun lot nouveau : L0 (hôte `server` au manifeste), L4 (chargement selon la liste `ModulesNotHosted`), L7 (`scene.get_fingerprint`, la liste tirée de l'annuaire) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Les sept questions ci-dessous (« Questions pour le mainteneur ») sont tranchées : le conseil est
suivi partout (DEC-108). Aucune mesure n'est faite : les `[à mesurer]` restent.

| Réponse | Ce qui a changé | Sections touchées |
|---------|-----------------|-------------------|
| Réponses du mainteneur aux questions 8 à 11 (DEC-125) | conseil suivi partout | §13 |
| Q1 : module au choix, pris par défaut | « sous réserve de la réponse » devient « décidé » | §3.2, §13 (écarts, points qui attendaient) |
| Q2 à Q6 : valeur égale au défaut écrite ; chargement petit à petit ; chacun annule le sien ; la dernière modification l'emporte, contrôle à la demande ; un fichier sauf demande | rien dans le corps : c'était déjà le défaut écrit | §13 (points qui attendaient) |
| Q7 : un champ ajouté prend le défaut, sans version | « question au mainteneur » devient « décidé » | §13 (écarts) |
| `docs/plan/P1-lots.md` §4 (points 9, 10, 13, 18) et l'amendement de `core.md` (`core-L0b`), décisions de l'agent qui conduit le chantier | dépendances nommées par lot : `ecs-L3` (au lieu de « `t3dd_ecs` (base) » et du « lot des colonnes détachées »), `ecs-L5` (lots de création), `ordonnanceur-L4`, `frame-L3`, `commandes-L1` ; `scene-L7` dépend de `reglages-L4`, `commandes-L2`, `core-L6`, `core-L7` ; clés de `[workspace.dependencies]` écrites par `core-L0b` (l'inscription par l'agent qui conduit tombe), L0 l'attend ; dans l'exemple, L7 ne possède que `src/scene_demo/**` et `scenes/**`, coquilles créées par `core-L7`, qui tient le manifeste et `main.rs` | §14 |
| **Résultats de `prep-scene-formats`** (`bench/resultats/P1/prep-scene-formats.json`, commit `6515a8d`, DEC-124 ; règles 1 à 7 appliquées) | lecteur : `toml_parser` seul, avec `simd`, bloc par bloc, jamais le document entier (163 Mo/s, 1,04 fois le fichier) ; TOML gardé (JSON Lines 2,8 fois plus rapide seulement en débit, 3,1 en temps) ; `scene.load.chunk_bytes` = 1 Mio (repli : écarts dans le bruit) ; flottants par `zmij` ; **objets dans l'ordre de la hiérarchie** au lieu du tri par identifiant (5,0 % des fusions en conflit contre 19,4 %) ; champs voisins : limite dite ; `persist.sync = full` (77 ms), `rustix` n'entre pas ; découpage par `memmem` ; 256 tranches confirmées (2,4 Mo) ; T-CPU-2 appliquée, l'écart retiré ; tous les `[à mesurer : banc préparatoire …]` remplacés ; quatre lectures de règle au mainteneur (questions 8 à 11) ; demandes à `commandes.md` et `reglages.md` ci-dessous | en-tête, §2 (Q-20), §3.4, §3.7, §3.8, §3.12, §3.13, §6, §7, §8, §9, §10, §11, §12 (« Résultats »), §13, §14 |
| Lecture de conformité courte du report des résultats (`1118b18`) | « aucune vitesse mesurée » corrigé (en-tête et « Ce qui n'a pas pu être vérifié ») ; provenance complétée (charge de 116 % à la fin, machine virtuelle à 59,5 %, refus des compilateurs levé sans qu'aucun tourne, échantillons à deux niveaux) ; `ryu` au-delà du bruit sur les `f32` de scène : lecture de la règle 4, question 11 ; 0,69 s (tranches de 64 Kio, meilleure lecture) distingué de 0,73 s (défaut de 1 Mio) ; 0,98 s et 2,4 Mo par tranche marqués « calculé » ; parts du découpage à 1 Mio, et 5,0 % à 64 Kio ; synchronisation du dossier +4,9 ms ; origine de `scene.file.default_shard_count` ; 7 % au lieu de 6 % (question 9) | en-tête, §3.4, §3.12, §9, §10, §11, §12, §13 |
| Lecture de conformité courte, point 1 (crates neuves de P1), décision de l'agent qui conduit le chantier | L0 ne nomme pas `t3dd_module` (né à `core-L6`) ; L7 ajoute cette seule ligne au manifeste, exception écrite à « L0 seul propriétaire du manifeste » ; vérifié : les autres crates neuves nommées, `t3dd_collections` et `t3dd_journal`, sont attendues par L0, qui dépend désormais aussi de `core-L5` | §10, §14 (texte d'ouverture, L0, L7) |
| Audit des bancs préparatoires de P1 (2026-11-17), points SC-1 et SC-2 | B12 promettait « aucun conflit pour des objets disjoints dans au moins 99 % des essais (règle 5) » : la règle 5 ne fixe aucun taux, et la mesure donne 95,0 % sans conflit (`result.results.q_sc5.layouts`, `b-hierarchy+d-order-key` : `in_conflict` 50 sur `trials` 1 000, `share_in_conflict_95` 0,038–0,065) ; B12 écrit le chiffre mesuré, et ne dit plus que deux champs d'un même objet fusionnent (`neighbouring_fields.in_conflict` 1 000 sur 1 000). Règle 2 : le rapport de JSON Lines à TOML est 2,79 en débit (475,2 / 170,6 Mo/s, `q_sc1.sizes[2]`, `serde_json/jsonl` et `simd` `toml_parser/direct/blocks`) et 3,06 en temps (`reading_aid.rule_2…ratio_b_over_a`) ; « 3,06 fois » à côté des débits devient « 2,79 fois en débit, 3,06 en temps », et les « 3,1 fois » arrondis disent les deux. Aucune décision ne change : l'ordre de la hiérarchie reste le meilleur des six (règle 5), TOML reste gardé (les deux rapports sous 4, règle 2), B12 reste gagné par construction | §3.4, §10, §11, §12 (B12, « Résultats », règle 2), §13 |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | exemples de budget recalculés à 120 (instantané : 0,25 ms ; pas de fond : 0,52 ms à 120 images par seconde) ; B10 joué au pas par défaut et à 120 images par seconde ; les défauts restent des fractions du pas, inchangés | §3.12 (règle 2), §9 (`scene.save.snapshot_budget_fraction`), §12 (B10) |

### Demandes nées de `prep-scene-formats` aux autres designs

| À | Demande | Pourquoi |
|---|---------|----------|
| `commandes.md` §3.4.1, §9.4, §10, §13 | `persist.sync` : défaut **`full`**, origine `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC6, règle 6 : 16 fichiers de 1 Mio en 77,2 ms, EIQ 6,6 ms, p95 82,3 ms, sous 200 ms), plus `to_measure` ; **`rustix` n'entre pas** dans `t3dd_command` (la ligne conditionnelle de son §10 et le dossier DEC-083 qui la justifiait tombent) ; publier le coût de la synchronisation des dossiers : avec `full`, dans le bruit pour 16 et 256 fichiers, +4,9 ms pour un seul fichier de 1 Mio (9,947 contre 5,058 ms) | règle 6, appliquée telle qu'écrite ; le réglage est au mécanisme commun, pas à ce design |
| `reglages.md` §3.11, §10 | `toml_parser`, partagé avec `toml_edit` et épinglé ensemble, prend l'option **`simd`** (règle 7) : par l'unification des options de Cargo, l'analyse des fichiers de réglages passe aussi par la voie vectorisée, et `memchr` 2.8.3 (Unlicense OR MIT, déjà dans `Cargo.lock`) entre dans la chaîne de `t3dd_settings` ; à écrire dans sa table des licences ; rien d'autre ne change pour lui | un seul `toml_parser` dans le moteur (contrat de §3.11) |
| `core.md` (`core-L0b`) | les clés de §14 ci-dessous, désormais fixées | §14 |

### Troisième passe (2026-11-17) : la relecture de conformité de `35b7bf8`

| Écart relevé | Ce qui a changé | Où |
|--------------|-----------------|-----|
| B1 le « document actif » sans commande ; « la commande qui recharge » absente | la notion est **retirée** : sans `document`, le seul document ouvert en édition sur la piste, sinon `scene.document_required` avec la liste ; `scene.reload {document, backup?}` (classe `control`, refusée s'il y a des changements non enregistrés ; historique vidé ; projection mise à jour par différence, au nœud S4) | §3.8, §3.13, §9 |
| M1 le critère de fin sans test | `save_reload_gives_same_world` (lot L7) : empreinte `content` d'`ecs.md`, édition puis rechargement en édition et en jeu, `stable_ids = keep` et `sync = full` fixés par le test | §12, §14 |
| M2 l'enregistrement interrompu | promesses par valeur de `scene.save.sync` et par système (macOS, Linux, Windows, sources citées, Linux et Windows conçus sans être mesurés) ; enregistrement en cinq temps avec **fichier de reprise** : une coupure est détectée et complétée, un mélange est dit et ouvert en lecture seule ; ménage des fichiers temporaires au prochain enregistrement ; quatre tests par injection de faute ; `F_BARRIERFSYNC` pesée et écartée | §3.13, §11, §12 |
| M3 `persist` sans copie ; `save_as` ; contradiction sur `migrate` | **copies de secours** par lien avant tout remplacement (`scene.backup.copies` ≥ 1, `scene.backup.list`, `scene.reload {backup}`), comme `reglages.md` ; `save_as` écrit une copie à identité neuve sans toucher l'original ; déplacer, renommer et supprimer un fichier sont à P4 (la commande de déplacement d'abord écrite ici a été retirée à la seconde lecture de conformité) ; `drop_retired` et `drop_unknown_fields` restent `persist`, récupérables ; plus de « pas annulable » pour `migrate` | §3.5, §3.6, §3.13, §3.14, §9 |
| M4 signalements sans canal | table « Signalements » : chaque code avec son canal (avertissement de la réponse, événement, erreur) ; test `signals_have_a_channel` | §9 |
| M5 du O(n) dans la frontière | éditions longues **découpées** en suites internes sous le budget de la frontière, un seul pas ; taille estimée par le nombre de descendants ; relectures du disque en travail de fond ; **réservation par tranches** au nœud S4 ; B6 jusqu'à 10⁶ objets | §3.11, §3.12, §3.14, §6, §12 |
| M6 la demande du banc préparatoire | la table « question → mesure → règle » de Q-SC1 à Q-SC7 et les sept règles sont dans le design ; la demande complète est `docs/plan/P1-bancs-preparatoires/scene.md` | §12 |
| M7 256 documents | `scene.documents.capacity` (1 024, place réservée, puis doublement) et `scene.documents.limit` (borne de sûreté, erreur nommée) | §3.10, §9 |
| M8 enregistrement et fusion face à Unreal | B11 (enregistrement, `bench/cmp-scene-files`, à garantie égale) ; B12 (fusion, par construction, sur la spec : format binaire par défaut, fichier qui change de chemin au renommage) | §12 |
| M9 T-CPU-2 | option `simd` de `toml_parser` et découpage par `memchr::memmem`, pesés par Q-SC1 et Q-SC2, règle 7 ; écart déclaré | §8, §12, §13 |
| M10 lots non disjoints | lot **L0** squelette (manifeste, `lib.rs`, `state.rs`) ; dossiers transférés à leur lot dès L0 fusionné ; tests par lot ; module `index` dans §3.1 ; manifeste et `main.rs` de l'exemple : deux lignes demandées au lot qui possède l'exemple ; ordre réécrit | §3.1, §14 |
| M11 zéro allocation trop large | promesse restreinte et testée : 0 au repos et pendant un geste (une et deux cibles, paquets dans des tampons recyclés) ; **une** allocation par pas nouveau, la boîte du pas de `commandes.md` | §6, §7, §12 |
| M12 questions de l'étude | `Q-3`, `Q-4`, `Q-10` de `trillion3d-actions-et-mcp.md` | §2 |
| mineurs | identifiants d'exemple tirés (bit de poids fort à 0) ; `plan` en `pub(crate)`, `resolve_ref` et `resolved_form` passent par le monde ; `scene.projection.set` au lieu d'`apply` ; provenances (`max_concurrent` 2 avec sa raison, `max_depth` à mesurer, `gesture_wait_ms` à mesurer, taille de page d'instantané et de bloc d'arène déclarées) ; petite machine (`memory.allowed_bytes`, `memory.pressure`) ; chiffres marqués ; fusion « le plus souvent », marquée ; tests nommés ; chaîne de `rustix` complète, dépendance Apple seule ; suppression et déplacement d'un fichier de scène | §2, §3.4, §3.8, §3.13, §4, §6, §9, §10, §12 |
| alignements | noms d'`ecs.md` `15dd586` (`EntityHandle`, `AttachedTo`, devenu `ParentLink` à la seconde lecture de conformité d'`ecs.md`, `CreationBatch`, `BorrowedValue`) ; `reserve_entities` sur une tranche fournie ; références locales retirées ; en-tête aux commits du jour | partout |

### Seconde passe (2026-11-17) : ce qui a changé, et où

Après le tour d'accord final des sept designs (treize points tranchés par l'agent qui conduit le
chantier), sa relecture de la première passe, puis les réponses des autres designs reçues pendant
la passe, lues sur `develop` : `core.md` `1d68a3f`, `reglages.md` `41e2b07` et `13e9e7f`,
`commandes.md` `391a616`, `frame.md` `104e545`, `ecs.md` `5734fe3`, `ordonnanceur.md` `13a337d`.

| Point | Ce qui a changé | Où |
|-------|-----------------|-----|
| A1 module ; historique au socle ; `undo`, `redo` | module « sous réserve de la réponse » (question 1) ; la pile générique vit dans `t3dd_command` (`commandes.md` §3.8.2), ce design fournit les pas de scène et ne possède plus le domaine `history` ; verbes retenus ; le moyen d'un module présent en développement et absent du jeu livré est celui de `core.md` §3.2 (`only_in = development`) | §3.1, §3.2, §3.14, §4, §9, §14 |
| A2 R1 et lot de service | l'application en volume est le **nœud S4 « projection de scène »** du lot de service de chaque piste (`frame.md` §3.8) : `apply_pending(track, &mut World, budget)`, sous `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot ; sans session prêtée : tout l'état par piste vit dans le monde ; le nœud 1(e) de la frontière n'est pas employé ; `at_once` n'est permis que pour une piste en pause, et ce qu'il fait aux autres pistes et à l'étage d'images est écrit ; une piste créée pour un document naît en pause au nœud S2, la scène la relance (`scene.load.resume`) | §3.11, §3.12, §3.15, §4, §5, §9 |
| A3 un seul lecteur de valeurs | **`ReflectReader`** de `t3dd_reflect`, lecteur à événements sans `serde` : la couche de syntaxe de la scène lui passe les événements de `toml_parser` ; l'écriture passe par `Reflect::visit` ; `t3dd_scene` ne dépend plus de `serde` ; même analyseur de base que les réglages (`toml_edit` est bâti sur `toml_parser`), versions épinglées ensemble ; deux couches pour la taille des fichiers | §3.1, §3.4, §4, §10, §11 |
| A4 réglages à la forme de `reglages.md` §3.3 | `machine = none` avec sa raison, ou `derived(…)` ; budgets en fraction du pas ; `scene.edit.inline_projection_max_changes` retiré ; **`history.max_bytes` ne dépend pas de la mémoire** (`machine = none`, défaut de `commandes.md`) ; `scene.load.max_concurrent` (d'abord dérivé des unités disponibles ; **sa seule forme depuis, au §9** : `machine = none`, défaut 2, avec sa raison — un chargement occupe déjà tous les workers ; passe de cohérence du 2026-11-19) ; ajoutés : `scene.load.resume`, `scene.projection.outbox_max_bytes` | §9 |
| A5 les cœurs | les travaux de décodage, de résolution et de préparation sont **écrits en pas**, reprenables, sans entrée-sortie, `should_yield()` à chaque objet, sous `task.background_step_budget_fraction` (`ordonnanceur.md` §3.13) : les workers de frame les prennent entre deux exécutions ; gros blocs à la famille de service | §3.12, §5 |
| B1 un document, plusieurs pistes | le document vit dans le **monde de sa piste d'édition** (ressource privée) ; ligne définitive de `commandes.md` §3.15 écrite ; la commande nomme sa piste dans l'enveloppe (piste principale par défaut, `scene.wrong_track` sinon) ; les autres mondes reçoivent des **paquets** comme **suites internes** dans leur file datée, ce qui les inscrit au relevé des appels et les rejoue à leur pas ; accès à la ressource par fermeture (`with_resource_mut`), en trois temps sans allocation | §3.11, §3.15, §4, §5, §9, §11 |
| B2 ajouter un champ | un champ ajouté ou retiré ne demande pas de version : défaut pris à la lecture, signalé, gravé au prochain enregistrement ; seule une conversion que la lecture ne peut pas deviner demande une version et un pas ; gestes comptés ; le contrôle de `ecs.md` est resserré (accepté) | §3.5, §3.7, §1, §11 |
| B3 relire le texte ; ouvrir mieux qu'Unreal | cache local pesé : attendu de P4 (le cook), clé définie ici ; banc annoncé `bench/cmp-scene-files` (B9) : plancher strictement plus rapide qu'Unreal, cible le double | §3.12, §12, §1 |
| B4 durabilité sous macOS | lue dans le source de la bibliothèque standard (1.99.1) : `sync_all` et `sync_data` font `F_FULLFSYNC` ; page `fcntl(2)` : vidange complète du disque et barrière ; trois valeurs de `scene.save.sync`, dont `once` par `rustix` ; la durabilité d'un renommage reste à vérifier dans la documentation d'Apple | §3.13, §10 |
| réservation des handles (`ecs.md` §13) | **réservation d'avance** (`World::reserve_entities` au nœud S4), pas les références locales : le travail réfléchi reste hors de la frame, l'aller et retour n'est qu'un délai, une fois par chargement | §3.11, §3.12, §11 |

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| `t3dd_scene` n'est pas dans le socle mais un **module** (`scene`), contre la première version de `core.md` §3.2 ; proposé au mainteneur (question 1) et décidé par lui (DEC-108) ; `core.md` et `commandes.md` l'avaient accepté sous cette réserve | un `ObjectRef` en chemin rend `module_absent` dans un projet sans le module | DEC-101 : un projet a monde, boucle et pilotage sans lui ; un jeu livré lira des scènes cuites (§3.2) |
| Un champ ajouté ou retiré ne demande pas de version de type (§3.5) | une fenêtre où un défaut agit encore, dite et fermable par un geste | l'itération rapide de l'auteur d'un jeu (D10), sans retirer les valeurs gravées ; décidé par le mainteneur (question 7, DEC-108) |
| Dépendances directes : `toml_parser` (option `simd`), `toml_writer`, `zmij`, `ryu` (DEC-221) et `memchr`, retenus par les règles 4 et 7 (§12) | aucune crate de plus dans le graphe pour les deux premières (déjà sous `toml_edit`) ; `memchr` est déjà dans `Cargo.lock` ; `ryu`, une petite crate sans dépendance | lecture en flux d'un format standard |

### Risques

- **La vitesse de lecture de `toml_parser`** sur une grosse scène, et le coût de la traduction de
  ses événements en événements de valeur pour `ReflectReader` (un appel indirect par champ,
  `ecs.md` §3.14). **Mesuré avant la porte** (Q-SC1) : 163 Mo/s, 13 Mo/s au-dessus du seuil de la
  règle 1, traduction comprise (4,6 %) ; la marge est faible, et elle tient à l'option `simd` (sans
  elle, 152,9 Mo/s, dans le bruit du seuil). Ce qui reste : le décodage vers les vrais composants
  par la réflexion, que le banc ne fait pas ; `bench/scene-document` B1 le mesurera, et si
  l'ouverture manque ses seuils, le lecteur de la forme canonique écrit chez nous redevient la voie,
  par amendement.
- **Les conflits de fusion réels** : deux auteurs qui changent deux champs voisins du même composant
  ont un conflit textuel (lignes voisines) : **mesuré**, 1 000 essais sur 1 000 (Q-SC5). C'est une
  limite dite (§3.8) ; l'outil de fusion par champ est à P8.
- **Un objet déplacé dans la hiérarchie déplace son bloc** dans le fichier (ordre de la hiérarchie,
  règle 5) : un diff de retrait et d'ajout, et un conflit si un autre auteur a changé ce bloc en
  même temps. Le banc ne l'a pas mesuré (ses auteurs ne déplaçaient pas d'objets).
- **Enregistrer beaucoup de tranches d'un coup** avec `persist.sync = full` : 256 tranches de 1 Mio
  en 1,29 s (Q-SC6), en travail de fond ; changer le nombre de tranches ou migrer toute une grosse
  scène paie ce temps une fois.
- **Une scène d'un seul fichier très gros** (centaines de Mio) : lent à comparer pour git et pour un
  éditeur de texte. Moyen : l'avertissement de `scene.file.shard_warn_bytes` et la commande
  `scene.layout.set`.
- **La mémoire de pointe du chargement en jeu** (deux fois les valeurs). Moyen : B2 la publie ; si
  elle gêne, l'application par archétype au fil de la préparation se conçoit par amendement.
- **Le coût des identités dérivées** pour des instances très nombreuses (une empreinte par objet à
  chaque projection). Moyen : B3 ; si elle pèse, un cache des identités dérivées par instance
  (16 octets par objet dérivé).
- **Un monde cible en retard** (file pleine, piste cible lente) : la piste d'édition garde les
  paquets dans sa boîte sortante ; au-delà de `scene.projection.outbox_max_bytes`, la cible est
  **reprojetée** depuis un instantané, et c'est dit (`scene.projection.list`, `scene.projected`).
- **Le délai de la réservation** (un lot de service de la piste cible entre la première tranche
  décodée et le premier remplissage ; les tranches suivantes se recouvrent) : B2 et B9 le publient.
- **Une coupure pendant un enregistrement** : la fiche de reprise du mécanisme commun la fait
  terminer ou revenir au prochain enregistrement ; l'ouverture lit la version que la reprise
  laissera et le dit (`scene.save_interrupted`) ; seuls un fichier changé entre-temps par un autre
  outil, ou une tranche déjà renommée dont la copie gardée est absente ou abîmée, ouvrent le
  document en lecture seule (`scene.save_torn`, §3.13). Avec `persist.sync = none`,
  la promesse est celle du §3.13 : après un arrêt du processus seul, l'écriture coupée se termine
  ou revient ; après une coupure de courant ou un arrêt du système, rien n'est promis, ni le
  contenu ni la détection. Sous Windows, la durabilité d'un renommage n'est pas
  promise `[à vérifier : documentation de Microsoft]` ; sous macOS, celle d'un renommage après la
  synchronisation du dossier `[à vérifier : documentation d'Apple]`.
- **Une édition longue** occupe la file de son document plusieurs frontières : les autres commandes
  sur ce document attendent (`pending`). B6 publie le nombre de frontières d'une édition de 10⁶
  objets.
- **La fenêtre où un défaut agit encore** sur un champ ajouté (§3.5). Moyen : le signalement à
  chaque ouverture, `scene.migrate {grave_filled}`, et `scene.validate {deny: ["filled"]}` avant une
  livraison.

### Réponses aux attendus des autres designs

**`commandes.md`** (`391a616`)

| Attente | Réponse |
|---------|---------|
| §3.15 : la ligne « document de scène », écrite par `scene.md` | **écrite, définitive** (§3.15) : la frontière de la piste d'édition, ou le nœud S4 du lot de service de cette piste ; jamais la tâche des commandes globales, qui dépose une demande |
| §3.8.2 : `UndoEntry`, `ChangeKey`, `DocumentAccess`, `StepSink`, `NoDocuments` | **pris** (§3.14, §4) ; la scène implémente `DocumentAccess` (révision, `check_expectations`) |
| §3.8.1 : `EditCtx` donne la source d'identifiants, l'état du module (une ressource du monde), le geste ouvert | **pris** (§3.8, §3.15) ; l'état du module s'atteint par fermeture (`with_resource_mut`, `ecs.md` §3.16), en trois temps sans allocation |
| §3.7.1 : la suite interne d'un travail de fond | **prise** pour la fin d'un chargement et, en plus, pour les **paquets de projection** vers une autre piste (§3.15) : ils entrent au relevé des appels et le rejeu les remet à leur pas |
| §3.15 « Nommer sa piste » : `track` dans l'enveloppe | **pris** : c'est le routage de la scène (§3.15) ; le routage automatique demandé à la première passe est **retiré** (§11) |
| §9.4 : `history.max_steps` 1 000, `history.max_bytes` 64 Mio, `machine = none` | **acceptés** ; la proposition dérivée de la mémoire est retirée (§9) |
| §3.8.4 : formes textuelles d'`ObjectRef` | inchangées (§3.8) |

**`reglages.md`** (`41e2b07`, `13e9e7f`, puis `0ccf7b2`)

| Attente | Réponse |
|---------|---------|
| §3.11 : la source « scène » réservée au document racine d'une piste ; une erreur par entrée, avec sa position | **acceptée** (§3.16) |
| §3.11 : la table vaut dès le pas 0 pour un monde qui naît de son document ; sinon à l'étape 1c du premier pas pas encore commencé | **acceptée** (§3.16) |
| §3.11 : `setting.module_absent_kept` pour l'entrée d'un module absent | **pris** (§3.16, §9) |
| §3.11 : même version de TOML, mêmes versions de `toml_parser`, `toml_writer`, `winnow` (les deux premières épinglées, `winnow` tenue par `Cargo.lock`, amendement 1) ; `ReflectReader` commun | **accepté** (§3.4, §10) |
| §3.11 : `scene.*` déclarés par la macro, `history.*` dans `t3dd_command` | **accepté** (§9) |

**`frame.md`** (`104e545`, puis `425f3ad`, qui a pris ces réponses)

| Attente | Réponse |
|---------|---------|
| §3.8 : nœud S4 `apply_pending(track, &mut World, budget)`, après les modules, avant le vidage des caches ; budget `ecs.apply.batch_budget_fraction`, borné par le lot | **accepté** (§3.11, §4, §5) ; **sans session prêtée** : `frame.md` écrivait « la session de scène prêtée par la façade » ; deux lots de service de deux pistes la voudraient en même temps, donc tout l'état par piste vit dans le monde, et S4 ne reçoit que le monde. À relire par la conformité, comme `frame.md` §3.8 l'annonce |
| §3.8 : piste créée en pause au nœud S2 ; c'est la scène qui la relance | **pris** : `scene.load.resume` (`at_end` par défaut, ou `never`) ; une piste d'édition n'est jamais relancée (§3.12) |
| §3.8 : `at_once` seulement pour une piste en pause | **pris** : demandé pour une piste qui joue, le chargement passe en `progressive`, avertissement `scene.reveal_downgraded` (§3.12, §9) |
| §3.8 : retrait d'une piste à la fermeture, par S2, au retour de son monde | **pris** (§3.15) |
| §3.8 : « qui tient le document entre les lots de ces pistes est à `scene.md` » | **répondu** (§3.15) : le monde de la piste d'édition |
| `425f3ad` §13 : le lot de création reste offert par `ecs.md`, mais la scène ne l'emploierait pas | **corrigé** : la scène l'emploie. Le nœud S4 applique les lots de création (`CreationBatch`, `World::apply_creation_batch`) que les travaux de fond ont remplis ; seule la petite projection d'une édition, dans la frontière, passe par `insert_reflected` et la création directe (§3.11) |

**`ecs.md`** (`5734fe3`, puis `15dd586`)

| Attente | Réponse |
|---------|---------|
| §13 : réserver les handles, deux formes au choix | **réservation d'avance** (`reserve_entities` au nœud S4), raisons et coûts en §3.11 ; les références locales sont écartées (§11) |
| §3.14 : `ReflectReader`, événements de `toml_parser`, sans `serde` ; champs inconnus rendus avec l'empan de toute la valeur | **pris** (§3.4, §4) |
| §3.16 : accès à une ressource par fermeture | **pris** (§3.15, §4) |
| §3.15 : `DetachedColumn`, `CreationBatch` à sections et groupes, `EntityHandle::DANGLING`, `ObjectLink` (module `identity`), index qui refuse (`IdentityTaken`), `Clone` des composants `authored`, `type_by_name`, `read_reflected` par emprunt | **pris** (§3.6, §3.8, §3.10, §6) |
| §3.14 : contrôle de version resserré sur le genre d'un champ existant | **pris** (§3.5) |
| `ecs.apply.batch_budget_fraction` au lieu d'une durée | **pris** (§3.11, §9, §12) |
| `15dd586` : noms (`EntityHandle`, `AttachedTo`, devenu `ParentLink` à la seconde lecture de conformité d'`ecs.md`, `CreationBatch`, `apply_creation_batch`, `BorrowedValue`) ; `reserve_entities` remplit une tranche fournie par l'appelant ; références locales retirées ; journal de structure jamais coupé dans un pas | **pris** partout ; la réservation se fait par tranches dans un tampon que le chargement possède (§3.11) ; la scène ne lit pas le journal de structure |

**`core.md`** (`1d68a3f`) : `only_in = development` (§3.2 de `core.md`), `scan_types` lié par
`t3dd_project` (son §3.10), `ContentHasher` par morceaux (son §3.4) — **pris** (§3.2, §3.8, §4).
Une précision : `scan_types` prend les **octets** d'un fichier, pas son chemin ; `t3dd_project` lit
le fichier (une entrée-sortie reste chez celui qui l'ordonne), la scène ne lit que des en-têtes.
La demande d'une table d'emplacements publiée est **retirée** : le routage automatique qui
l'employait est écarté (§11).

**`ordonnanceur.md`** (`13a337d`) : travaux en pas reprenables, `should_yield()` à chaque objet,
`task.background_step_budget_fraction`, `is_cancelled()` entre deux pas, tâches bloquantes à la
famille de service, `worker_counts()` (que `scene.load.max_concurrent` ne lit plus : `machine = none`, défaut 2, §9), rangement à la famille de
service après trois dépassements — **pris** (§3.12, §9, §12).

### Tour de clôture (2026-11-17) : réponses reçues

**Les trois demandes à `commandes.md` sont acceptées** (`b561a7d`) ; ce design écrit la forme
acceptée :

| Demande | Réponse, et où elle est prise ici |
|---------|-----------------------------------|
| un pas d'annulation qui continue à la frontière suivante | `UndoProgress { Done, Continue }`, rendu par `revert` et `reapply` ; le même pas continue comme suite interne, et les commandes qui nomment le document attendent dans la file (`commandes.md` §3.8.2) ; pris en §3.14 et §4 |
| une borne totale de l'historique | `history.max_total_bytes`, dérivée de `memory.allowed_bytes` (un huitième), tenue par le nœud S5 de chaque piste (`commandes.md` §3.8.2, §9.4) ; prise en §6 |
| une suite interne qui porte un tampon par déplacement | une valeur possédée de taille fixe, déplacée dans l'entrée de la file, sans copie ni allocation (`commandes.md` §3.7.1) ; prise en §3.15 et §6 |

**La copie de secours est le mécanisme commun** (tour de clôture, point B ; `commandes.md` §3.4.1) :
`scene.backup.copies`, `scene.backup.dir` et `scene.backup.list` sont retirés ; le lien dur de ce
design y est repris ; la scène garde `scene.reload {backup: n}` (§3.13, §9). Noms de `core.md` :
`PresentModule`, `id.session_seed`.

**L'enregistrement en lot, traité dans le même tour** (`commandes.md` §3.4.1, `1b13345`) : le
point ouvert que ce design avait écrit est repris par le mécanisme commun
(`PersistCtx::replace_files`, `persist.sync`, fiche de reprise, reprise qui termine ou revient,
`persist::pending_write`). Un enregistrement écrit toutes ses tranches par un seul lot ; la fiche
propre à la scène et `scene.save.sync` sont retirés ; la scène garde ce qu'elle voit à l'ouverture
(`scene.save_interrupted`, `scene.save_torn`, §3.13). Aucun point ouvert ne reste.

**Seconde lecture de conformité (`cc0070f`).** `history.clear` suit `commandes.md` §3.8.2
(`control`, réserve, `history.restore`) ; `scene.changes.clear` reste `destroy`, la seule de ce
design (`commandes.md` dira qu'elle existe ; elle s'annule depuis l'amendement 20, qui a retiré la
raison écrite alors au §3.14) ; la commande qui
déplaçait les fichiers d'un document est retirée, déplacer, renommer et supprimer allant ensemble à
P4, et un fichier déplacé hors du moteur est retrouvé par son identité (§3.13) ; la promesse de
`persist.sync = none` et la synchronisation des dossiers (`full` et `once`, macOS et Linux) disent
la même chose que `commandes.md` §3.4.1 (§3.13, règle 6) ; les deux lignes de l'exemple sont une
demande au lot qui le possède (§14).

### `[à accorder]` qui restent : aucun

Il ne reste aucun point à accorder avec un autre design de P1. Ce qui attend encore attend une
**mesure** ou une **documentation** ; ce qui attendait le **mainteneur** est tranché depuis le
2026-11-17 :

| Point | Ce qu'il attend |
|-------|-----------------|
| le format de lecture (TOML ou JSON Lines), le lecteur (`toml_parser` ou le nôtre), le formateur des flottants, le grain des tranches, la fusion, la taille des tranches, la synchronisation (`full` ou `once`) | **tranchés par la mesure** du banc préparatoire `prep-scene-formats` (§12, « Résultats ») : TOML, `toml_parser` avec `simd`, `ryu` pour les `f32` et `zmij` ailleurs (DEC-221), 1 Mio, ordre de la hiérarchie, 256 tranches, `full` ; les quatre lectures de règle sont tranchées par le mainteneur (questions 8 à 11, DEC-125, DEC-221) |
| les vitesses (ouverture, édition, enregistrement, mémoire par objet, compositions, travail en pas) et le délai de la réservation | une **mesure** : `bench/scene-document`, B1 à B8 et B10 ; à trancher par la mesure, avec leur défaut (§13, TM-S12 et TM-S14) |
| ouvrir plus vite qu'Unreal | une **mesure** : `bench/cmp-scene-files`, B9, sur les scènes de comparaison de P3 (§13, TM-S13) |
| le module au choix plutôt qu'au socle | **tranché** par le mainteneur (question 1, DEC-108) |
| les autres choix par défaut (valeurs gravées, apparition progressive, annulation d'un pas précis, dernière écriture qui gagne, une seule tranche par défaut, champ ajouté sans version) | **tranchés** par le mainteneur (questions 2 à 7, DEC-108) |
| la durabilité d'un renommage sur APFS après synchronisation du dossier | la **documentation d'Apple** (aucun banc ne la prouve) |

### Attendu des designs à venir

- `assets.md` (P4) : consommer la forme résolue (§3.17) ; remplacer l'index des documents par le
  registre d'assets derrière `DocumentResolver` ; fournir le **cache local de la forme décodée** par
  le cache de son cook, sous la clé de §3.12 ; le chargeur cuit ne dépend que du monde.
- `io-et-streaming.md` (P4) : lectures asynchrones derrière la même interface de lecture.
- `monde.md` (P6) : lecture sélective, tranches, document partiel (§3.10).
- `editeur.md` (P3b) : panneaux sur les commandes de §9.
- `application-native.md` (P7) : un jeu livré sans le module `scene` (`only_in = development`).
- `assets.md` (P4), **seconde passe** : arrêter avec ce design, avant tout lot de code, la forme du
  fichier d'accompagnement qui porte l'`AssetId` d'un asset (128 bits aléatoires, forme textuelle
  de 32 chiffres hexadécimaux minuscules, `core.md` §3.3, collision testée à la création et par la CI, index reconstruit, DEC-145,
  T-IO-3) ; une scène n'écrit que cette identité (§3.10), jamais un chemin.
- `editeur-complet.md` (P8) : l'écran des conflits de fusion, sur `scene.conflict.list` et
  `scene.conflict.set` ; la fusion et le pilote de git sont en P1 depuis DEC-143 (§3.19).
- `frame.md` (P1, l'autre architecte) : la seconde passe ne lui demande rien pour la remarque R-a ;
  elle lit `TrackRole` et `TrackGroup` (`frame-L1`) au nœud 1 d'une piste cible, comme pour
  `scene.open`.
- `export-web.md` (P8b) : conversion depuis la forme résolue.
- Les scènes de comparaison de P3 (DEC-050) : une scène de comparaison sert aussi
  `bench/cmp-scene-files`.

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu.

**Ce qui reste au mainteneur, depuis DEC-224** : rien. La question B, la seule qui restait depuis
DEC-223, est **tranchée le 2026-11-19 par DEC-224, option (a)** (recommandation suivie) ; son texte
reste ci-dessous pour mémoire. Les questions 1 à 11 sont **tranchées** (DEC-108, DEC-125, DEC-221) : leur réponse est écrite sous chacune, pour
mémoire. La question 12 est **devenue un point à trancher par la mesure** (TM-S15 ci-dessus), avec son
défaut : pas de lecteur à nous en P1.

B. **Autoriser trois téléchargements pour des bancs de mesure** : Mergiraf 0.20.0 (un programme de
   fusion sous GPL-3.0, l'étalon extérieur de `prep-scene-fusion`, jamais une dépendance ni une ligne
   du dépôt, DEC-061), la cible `wasm32-wasip1` du compilateur et le lanceur `wasmtime` (la partie
   WebAssembly de `prep-pistes`). Aucun ne retient un lot ; les bancs disent aujourd'hui « bloqué »
   faute d'eux. **Tranchée : (a), DEC-224** — aucun téléchargement maintenant ; Mergiraf au
   lancement de `prep-scene-fusion`, dans un dossier temporaire effacé après ; la cible
   `wasm32-wasip1` et `wasmtime` à l'ouverture de P8b.
   (a) **recommandé** — Mergiraf au lancement de `prep-scene-fusion`, après la validation, installé
   dans un dossier temporaire et effacé à la fin (DEC-131) ; la cible WebAssembly et `wasmtime` à
   l'ouverture de P8b, où l'export web se mesure ;
   (b) les trois dès maintenant ;
   (c) aucun : Mergiraf n'est pas publié (notre pilote n'est jugé que sur ses seuils absolus), et le
   web reste conçu sans être mesuré jusqu'à P8b.
   *Pour l'auteur d'un jeu :* avec (a), il saura, chiffres à l'appui, que la fusion de ses scènes
   fait au moins aussi bien que le meilleur outil existant, et le coût de ses pistes sur le web sera
   mesuré quand l'export web arrive ; avec (c), la fusion reste prouvée par nos tests seuls.

Les questions déjà tranchées, avec leur réponse :

1. **Le document de scène : une partie du moteur que chaque projet choisit, ou une partie toujours
   présente ?**
   (a) **recommandé** — une partie au choix, prise par défaut dans chaque nouveau projet : l'éditeur
   et le jeu en développement l'ont ; un jeu livré, qui lira ses scènes déjà préparées, peut s'en
   passer ; (b) toujours présente.
   *Pour l'auteur d'un jeu :* avec (a), rien ne change pendant qu'il développe, et son jeu livré est
   plus léger ; avec (b), le jeu livré emporte de quoi éditer des scènes sans jamais s'en servir.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le document de scène est un
   module au choix, pris par défaut dans chaque nouveau projet ; un jeu livré peut s'en passer.
2. **Une valeur égale à la valeur par défaut : l'écrire dans le fichier, ou la laisser suivre le
   code ?**
   (a) **recommandé** — l'écrire : le fichier dit exactement ce qu'il y a ; si le moteur change un
   défaut, ses scènes ne bougent pas ; ce qui doit être partagé passe par une scène réutilisée ;
   (b) ne pas l'écrire : fichiers plus courts, mais un changement de défaut change toutes ses scènes
   sans qu'il le voie.
   *Pour l'auteur d'un jeu :* avec (a), une scène ouverte dans un an est celle qu'il a laissée.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Une valeur égale au défaut
   est écrite dans le fichier.
3. **Quand le jeu charge une grande scène, par défaut :**
   (a) **recommandé** — les objets apparaissent petit à petit, sans à-coup ; (b) tout d'un coup : la
   partie du jeu qui charge attend le temps de l'installer, le reste continue (adapté à un écran de
   chargement, qui doit alors vivre à part pour rester animé ; possible seulement quand cette
   partie du jeu est en pause, sinon le moteur charge petit à petit et le dit).
   *Pour l'auteur d'un jeu :* il peut choisir l'autre par un réglage ; la question porte sur le
   défaut d'un nouveau projet.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Par défaut, une grande scène
   se charge petit à petit ; le chargement d'un coup reste un réglage.
4. **Annuler quand une personne et une IA travaillent sur la même scène :**
   (a) **recommandé** — chacun peut annuler une action précise ; si quelqu'un a modifié les mêmes
   choses depuis, l'annulation est refusée avec la liste de ce qui gêne ; (b) une seule pile : le
   dernier changement, quel qu'en soit l'auteur.
   *Pour l'auteur d'un jeu :* avec (a), son assistant IA ne peut pas défaire son travail en défaisant
   le sien.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Chacun annule le sien ; une
   annulation gênée par un changement plus récent est refusée avec la liste de ce qui gêne.
5. **Deux personnes ou agents qui modifient en même temps :**
   (a) **recommandé** — la dernière modification d'un même réglage d'un même objet l'emporte, et
   celui qui veut être sûr de partir du bon état le demande (la commande est alors refusée si la
   scène a changé entre-temps) ; (b) exiger ce contrôle de toute IA.
   *Pour l'auteur d'un jeu :* avec (a), les outils restent simples ; (b) protège plus mais oblige
   chaque IA à relire avant chaque modification.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). La dernière modification
   l'emporte ; le contrôle de l'état de départ se fait à la demande.
6. **Les très grandes scènes :**
   (a) **recommandé** — un seul fichier tant que l'auteur ne demande pas de les répartir en plusieurs
   fichiers ; le moteur le lui propose au-delà d'une taille ; (b) répartir automatiquement au-delà
   d'une taille.
   *Pour l'auteur d'un jeu :* avec (a), rien ne bouge dans son dépôt sans qu'il l'ait demandé ; avec
   (b), il n'a rien à faire, mais un enregistrement peut un jour réécrire toute la scène en
   centaines de fichiers.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Un seul fichier tant que
   l'auteur ne demande pas de répartir ; le moteur le lui propose au-delà d'une taille.
7. **Quand l'auteur ajoute une propriété à un de ses objets de jeu** (un nouveau champ à un
   composant), que deviennent ses scènes déjà écrites ?
   (a) **recommandé** — elles prennent la valeur par défaut de la nouvelle propriété, le moteur le dit
   à chaque ouverture, et la valeur est écrite dans la scène au prochain enregistrement ; il n'a rien
   d'autre à faire ; seul un changement que le moteur ne peut pas deviner (une propriété qui change de
   nature ou de sens) lui demande d'écrire une conversion ;
   (b) chaque ajout lui demande de déclarer une nouvelle version et d'écrire la conversion, même
   quand c'est « prendre le défaut ».
   *Pour l'auteur d'un jeu :* avec (a), ajouter une propriété est un seul geste, et ses scènes restent
   exactes ; avec (b), quatre gestes à chaque fois, pour une garantie à peine plus forte (si l'on
   change le défaut d'une propriété qu'on vient d'ajouter avant d'avoir réenregistré ses scènes,
   celles-ci prennent le nouveau défaut, en le disant).

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Les scènes déjà écrites
   prennent le défaut de la nouvelle propriété, le moteur le dit à chaque ouverture, et la valeur
   est écrite au prochain enregistrement.

**Après la mesure de `prep-scene-formats`** (§12, « Résultats »). Quatre lectures de règle, que ce
design applique en attendant ; aucune ne change un chiffre, chacune dit sur quoi une règle se lit.

8. **L'ordre des enfants d'un même parent, dans le fichier** (règle 5). Mesuré : une clé d'ordre
   par enfant et une liste des enfants dans le parent font presque aussi bien (50 et 51 fusions en
   conflit sur 1 000) ; la règle prévoyait, à égalité, le tri par identifiant, qui n'est pas parmi
   les ex æquo et fait bien pire (194).
   (a) **recommandé** — garder la clé par enfant, déjà écrite, qui donne aussi moins de blocs en
   conflit (51 contre 73) ; (b) la liste des enfants dans le parent.
   *Pour l'auteur d'un jeu :* avec (a), deux personnes qui ajoutent un enfant au même objet touchent
   deux lignes différentes.

   **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). Une clé d'ordre par enfant.
9. **L'accélération du texte par le processeur** (option `simd`, règle 7). Une seule des quatre
   lectures mesurées est plus rapide au-delà du bruit, celle que le moteur utilise (7 % de mieux : 6,7 %).
   (a) **recommandé** — la retenir, en lisant la règle sur la lecture du moteur ; (b) ne pas la
   retenir : la lecture tomberait juste au seuil de vitesse de la règle 1 (152,9 Mo/s pour 150), dans
   le bruit, et la règle 1 ne dit pas quoi faire dans ce cas.
   *Pour l'auteur d'un jeu :* avec (a), une grosse scène s'ouvre un peu plus vite, sans rien à faire.

   **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). `simd` pris.
10. **Le découpage du fichier en blocs** (règle 7). La règle dit « si le découpage pèse plus de 5 % »
    : la façon simple pèse 29 % de la lecture, la façon rapide 4,7 %.
    (a) **recommandé** — lire la règle sur la façon simple, celle qu'on remplacerait : la façon
    rapide est retenue (8 fois plus rapide) ; (b) la lire sur la façon rapide : elle ne serait pas
    retenue, et le découpage reprendrait 29 % de la lecture.
    *Pour l'auteur d'un jeu :* avec (a), une scène d'un million d'objets se lit en 0,73 s (réglage par défaut,
    tranches de 1 Mio) au lieu de 0,98 s, calculé (lecture 693,8 ms plus découpage simple 283,2 ms),
    pour cette étape.

    **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). Découpage par `memmem` pris.
11. **Le formateur des nombres à virgule** (règle 4). La règle ne prend `ryu` que s'il bat les deux
    autres ; il les bat sur un seul des quatre jeux (les nombres de rotation et d'échelle : 25,3
    contre 27,6 milliardièmes de seconde par nombre), perd sur les trois autres, et sur le fichier
    entier l'écart est dans le bruit.
    (a) **recommandé** — garder `zmij` : sur le seul critère d'ensemble, le fichier entier, rien ne
    les distingue ; (b) prendre `ryu`.
    *Pour l'auteur d'un jeu :* aucune différence visible ; les deux écrivent les mêmes nombres, exacts.

    **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). `zmij` gardé.

    **Décision du mainteneur du 2026-11-19 (DEC-221), qui remplace cette réponse** : on combine,
    `ryu` pour les `f32` de scène (25,27 contre 27,58 ns, au-delà du bruit), `zmij` ailleurs
    (il gagne sur les trois autres jeux) ; §3.4, §10, §12, §14 (L1).

12. **Écrire quand même un lecteur à nous de la forme canonique ?** (passe de cohérence, DEC-130).
    **Devenue un point à trancher par la mesure** (DEC-223, TM-S15 ci-dessus) : la recommandation
    d'alors est le défaut — pas en P1, le chemin rapide d'un jeu est le format cuit (P4) ; le
    lecteur s'écrit si `bench/scene-document` ou l'éditeur (P8) montrent que l'ouverture d'une
    grande scène source compte, et il est gardé dès qu'il gagne au-delà du bruit.

### Ce qui n'a pas pu être vérifié

- **Les vitesses dans le moteur** : la lecture et l'écriture du format sont mesurées, mais hors du
  moteur (banc préparatoire, §12) ; la projection, l'ouverture face à Unreal et le décodage par la
  réflexion ne le sont pas : leurs chiffres sont des propositions ou des seuils, en attente des
  bancs annoncés (`bench/scene-document`, `bench/cmp-scene-files`).
- **La fusion par git** de la forme canonique est mesurée (Q-SC5, `git` 2.54.0) sur des ajouts et
  des changements de champ ; pas sur des déplacements dans la hiérarchie, des suppressions, ni des
  scènes en tranches.
- **Le décodage vers les vrais composants** : le banc préparatoire ne fait qu'une somme de
  contrôle ; la réflexion, la projection et la mémoire du document attendent `bench/scene-document`.
- **Linux et Windows** : aucune mesure de Q-SC6 hors d'APFS.
- **La durabilité d'un renommage** sur APFS après la synchronisation du dossier : la page de manuel
  `fcntl(2)` parle des données d'un fichier ; la documentation d'Apple n'a pas été trouvée sur ce
  point `[à vérifier : documentation d'Apple]`. Ce que font `sync_all` et `sync_data` sous macOS, lui,
  est lu dans le source (§3.13).
- **Windows** : le remplacement atomique d'un fichier par `MoveFileExW` avec
  `MOVEFILE_REPLACE_EXISTING`, et la durabilité d'un renommage sans `MOVEFILE_WRITE_THROUGH` ni
  synchronisation du dossier `[à vérifier : documentation de Microsoft]` ; ce que fait la
  bibliothèque standard est lu dans son source. Linux et Windows sont conçus sans être mesurés.
- **Le lien d'une copie de secours** (`std::fs::hard_link`) sur un volume qui ne le permet pas
  (certains volumes réseau, FAT) : le repli est une copie ; non essayé.
- **Le décodage des valeurs scalaires** par `toml_parser` et la traduction en flux de ses événements
  en événements de valeur sont désormais essayés par le banc préparatoire (Q-SC1 : chaque lecture
  redonne la somme de contrôle attendue ; la traduction coûte 4,6 %), sur une copie de la forme, pas
  sur le code du moteur.
- **La forme finale de `ReflectReader`** et de son réceptacle : lue dans `ecs.md` §3.14,
  pas essayée par ce design.
- **Unity** : la perte de surcharges quand la cible est renommée ou déplacée dans la source n'est
  rapportée que par une source tierce ; le design n'en dépend pas.
- **Les tailles d'un objet de jeu dans un jeu Unreal cuit** (spec, `[à vérifier]`) : la comparaison de
  B4 porte sur l'éditeur, comme le relevé de la spec ; B9 mesurera l'ouverture en jeu des deux côtés.

