# scene — 12. Plan de tests et de mesures … Questions ouvertes des fiches de bancs : réponses (seconde passe)
Index : [scene.md](001-scene-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | frame sans commande `scene.*`, documents ouverts ; un geste en cours, avec une et deux cibles ; un pas nouveau | tests `idle_scene_allocates_nothing`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box` | 0 au repos et pendant un geste ; 1 par pas nouveau (la boîte du pas) |
| C-5 scène immobile | `p1-simulation` avec une scène ouverte en édition et une chargée en jeu, aucune commande | `bench/scene-immobile-cpu` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), scénario « scène ouverte » | écart à la scène sans document dans le bruit du banc |
| C-8 couverture de commande | parité de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | test de parité | 100 % |
| C-9 couverture des réglages | test de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | test de couverture | 100 % |
| B1 ouverture | `scene.open` d'un document de 10⁴, 10⁵, 10⁶ objets (quatre composants en moyenne), en édition et en jeu, à 1, 2, 4, 8 workers de service | `bench/scene-document` (banc annoncé) | proposés : 10⁵ objets en jeu ≤ 0,5 s, en édition ≤ 1 s ; 10⁶ en jeu ≤ 3 s, en édition ≤ 6 s, sur la machine de mesure `[à mesurer : bench/scene-document, B1]` |
| B2 la frame pendant un chargement | part de chaque frame prise par les tranches d'application, en mode `progressive` | `bench/scene-document` | p99 de la durée du nœud S4 ≤ `ecs.apply.batch_budget_fraction` du pas + coût d'un groupe ; les pas de la piste retardés (`frame.service.deferred_ticks`) publiés ; temps de la réservation des handles et délai de l'aller et retour (§3.11) publiés |
| B3 compositions | 1 000 instances d'une source de 100 objets ; profondeur 4 ; mémoire du document et temps de projection | `bench/scene-document` | mémoire du document O(source + surcharges) : ≤ 1,1 fois celle d'un document sans instance de même source |
| B4 mémoire par objet | objet placé avec une référence de maillage et un nom : document, carte, entité | `bench/scene-document` | ≤ 600 octets en édition (≥ 5 fois moins que 3 168) ; ≤ 300 en jeu |
| B5 un pas d'annulation | octets d'un pas : un champ ; une création ; un retrait de 10⁴ objets ; un glisser de 1 200 frames | `bench/scene-document` | champ : ≤ 64 octets + deux fois la taille du champ ; glisser : la même chose qu'un champ |
| B6 une édition | latence frontière : plan + application + pas + projection, pour 1, 100, 10⁴, 10⁶ objets (dont `scene.object.destroy` d'une racine de 10⁶ descendants, `scene.identity.set {scope: "document"}`, `history.undo {cascade}`) ; et, avec une seconde cible, le pas où le paquet est appliqué dans l'autre piste ; l'attente d'un appel pendant un geste simulé (`scene.edit.gesture_wait_ms`) | `bench/scene-document` | 1 champ ≤ 5 µs hors transport `[à mesurer]` ; **aucune frontière** au-delà de son budget de plus d'un objet, quelle que soit la taille de l'édition ; nombre de frontières d'une édition de 10⁶ objets publié ; le paquet appliqué au premier pas pas encore commencé de la cible |
| B7 enregistrement | scène de 10⁶ objets en 256 tranches, un objet changé ; tout changé ; part prise à la frontière | `bench/scene-document` | un objet : une tranche écrite, ≤ 50 ms de bout en bout, frontière ≤ `scene.save.snapshot_budget_fraction` du pas |
| B8 rien ne change | compteurs du module sur 10⁴ frames | `bench/scene-document`, test | 0 tâche, 0 allocation, 0 lecture du disque |
| B9 ouverture face à l'app de référence (règle 2) | la même scène de comparaison des deux côtés (les scènes `cmp-*` de P3, DEC-050 : un agent les prépare, le mainteneur lance l'app de référence) : temps de l'ordre d'ouverture à la scène complète et interactive, en édition (le niveau ouvert dans l'éditeur de l'app de référence ; `scene.open {mode: "edit"}` ici) et en jeu (chargement du niveau jusqu'à la première image complète ; `scene.open {mode: "play"}`), médiane de 5 ouvertures, cache du système vidé, même machine | banc annoncé `bench/cmp-scene-files`, mesuré en P3 avec les scènes de comparaison, puis en P4 avec le format cuit | plancher : strictement plus rapide que l'app de référence, en édition et en jeu ; cible : deux fois plus rapide ; publié avec la mémoire par objet (B4) des deux côtés |
| B11 enregistrement face à l'app de référence (règle 2) | la même scène de comparaison des deux côtés (10⁵ objets), un objet changé : temps de la commande d'enregistrement jusqu'à ce qu'elle rende la main, octets écrits, fichiers touchés, et si chaque côté synchronise ses fichiers (relevé par l'outil de traçage des appels système de la machine) ; puis tous les objets changés | `bench/cmp-scene-files`, avec B9 | plancher : strictement plus rapide que l'app de référence ; si les deux côtés ne synchronisent pas de la même façon, l'écart est publié avec ce que chacun synchronise, pour juger à garantie égale ; cible : deux fois plus rapide |
| B12 fusion face à l'app de référence | **par construction**, pas par un banc : le format par défaut des documents de l'app de référence est **binaire** (spec `core-modele-objet.md` 4.7, point 8) ; git ne fusionne pas un fichier binaire ligne à ligne : deux auteurs qui changent le même fichier ont un conflit entier, à trancher en prenant l'une des deux versions ; avec un fichier par objet de jeu, renommer un objet change le chemin de son fichier (spec 4.9), ce que git voit comme une suppression et un ajout. Ici, deux auteurs qui changent des objets disjoints fusionnent ligne à ligne le plus souvent ; deux champs voisins d'un même objet donnent un conflit (limite dite, §3.8) | banc préparatoire Q-SC5 (notre côté) ; la spec (le côté de l'app de référence) | Q-SC5, **mesuré** : pour des objets disjoints, dans l'ordre de la hiérarchie avec clé d'ordre, 50 essais en conflit sur 1 000 (5,0 %, IC 95 % 3,8–6,5 %), soit **95,0 % sans conflit**, le moins des six dispositions (règle 5) ; deux champs voisins d'un même bloc : conflit dans 1 000 essais sur 1 000 (limite dite, fusion par champ à P8). Le côté de l'app de référence, un fichier binaire, est en conflit à chaque fois que deux auteurs changent le même fichier |
| B10 travail de fond en pas | sur un écran de chargement, puis pendant un jeu qui tourne au pas par défaut d'un nouveau jeu (120 par seconde, DEC-116) et à 120 images par seconde : durée de chaque pas de décodage, retard du début d'étape, temps total de chargement à 1 travailleur et avec tous | `bench/scene-document` (avec la partie « fond » de `bench/ordonnanceur`) | aucun pas au-delà de `task.background_step_budget_fraction` de la période d'image hors des blocs déclarés gros ; aucun travail rangé à la famille de service pour trois dépassements ; temps de chargement sur écran de chargement au moins divisé par deux face à la seule famille de service (seuil de `ordonnanceur.md` §3.13) |

**Tests unitaires et d'intégration** (dans la crate) :

- format : aller-retour octet pour octet d'un fichier canonique ; lecture d'un TOML valide non
  canonique, puis réécriture canonique ; chaque erreur rend fichier, ligne, colonne ; marqueur de
  conflit reconnu ; flottants `f32` et `f64` au bit près (dont `-0.0`, sous-normaux, infinis) ;
  commentaires remis à leur place ; un bloc lu seul égale le même bloc lu dans le fichier ;
- migration : `every_migration_step_has_a_fixture` ; chaîne complète rejouée ; bloc trop récent
  gardé ; format trop récent refusé proprement ; alias de type, de champ et de variante ;
- inconnues : `unknown_blocks_round_trip_bytes` (sans le module, ouvrir, éditer un autre objet,
  enregistrer : le bloc est identique) ; retour du module ; champ inconnu gardé ;
- identités : `derived_ids_same_on_all_machines` ; `replay_gives_same_file` ; doublons et
  références pendantes signalés et gardés ; copie qui remappe les références internes ;
  `order_keys_total_and_stable` ;
- compositions : `nested_override_any_depth`, `pinned_value_survives_base_change`,
  `orphan_overrides_survive_base_change`, cycle refusé, détachement annulable,
  `base_edit_reprojects_only_touched` ;
- projection : `reproject_gives_same_content` (empreinte `content` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), `simulation_changes_not_saved`,
  `drag_is_one_step_document_leads`, `unload_touches_only_its_entities`,
  `load_same_document_1_and_n_workers` ;
- annulation et clients : `two_calls_same_objects_two_steps`, `selective_undo_blocked_until_patent_reading`
  (`commandes-L1` ; `selective_undo_refuses_on_overlap` attend la levée du blocage en P8),
  `history_trim_is_announced`, `undo_to_saved_is_clean`, `stale_edit_is_refused`,
  `agent_waits_for_gesture_on_same_objects` ;
- réflexion : `new_component_round_trips_without_scene_code` ;
- seconde passe : `additive_field_filled_then_graved` (un champ ajouté sans version : rempli,
  signalé, écrit au prochain enregistrement, puis lu sans signalement) ;
  `kind_change_without_version_refused` (le contrôle resserré, côté `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ;
  `replay_two_tracks_same_documents_and_worlds` (§3.15) ; `wrong_track_refused` (une commande sur
  un document arrivée à une autre piste rend `scene.wrong_track`, sans rien écrire) ;
  `at_once_stops_only_its_track` (une autre piste avance pendant le lot long) ;
  `decode_steps_yield_between_blocks` ;
- multijoueur par défaut (DEC-136, §3.18) : `same_identities_any_composition` (le même document
  ouvert par une composition « serveur », sans les modules de rendu témoins, et par une
  composition « client », avec eux : mêmes `StableIdentity`, même empreinte par composant sur
  les composants communs, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) ; `server_skips_client_only_modules_silently` (lot L4 :
  une liste `ModulesNotHosted` fournie par le test, aucun `scene.module_missing` pour un module
  de la liste, blocs comptés ; un module hors de la liste qui manque reste signalé ; lot L7 : la
  liste tirée de l'annuaire pour l'hôte `Server`) ; `document_fingerprint_is_stable`
  (deux ouvertures, deux machines de test, mêmes octets, même empreinte ; un objet changé la
  change) ; `pair_load_refused_while_running` (lot L7 : `scene.pair_running` sur une piste d'un
  groupe de deux en marche, accepté le groupe en pause) ;
- un test de propriété : une suite aléatoire de commandes d'édition, puis toutes défaites, redonne
  le document de départ octet pour octet ; refaites, le document d'arrivée ;
- conformité : `unknown_field_round_trips` (un champ inconnu gardé, réécrit à sa place) ;
  `returning_module_reads_kept_blocks` (un document enregistré plusieurs fois sans un module se
  relit en entier quand le module revient) ; `far_position_round_trips` (une position à 2⁴² unités
  de l'origine écrite puis relue au bit près, D12) ; `long_edit_is_sliced` (une édition de 10⁶
  objets ne dépasse jamais le budget de la frontière de plus d'un objet, et reste un seul pas) ;
  `reserve_in_slices_under_budget` ; `catalog_grows_past_capacity` ;
  `document_required_when_ambiguous` (deux documents ouverts sur la piste, aucun nommé) ;
  `reload_refuses_unsaved_and_clears_history` ; `save_as_leaves_original_untouched` ;
  `signals_have_a_channel` (chaque code de §9 « Signalements » sort par son canal) ;
- enregistrement interrompu, par le point d'échec de test du mécanisme commun (§3.13) :
  `scene_open_after_cut_reads_what_resume_leaves`, `scene_open_after_unsynced_cut_reads_previous`,
  `scene_torn_opens_read_only`, `scene_save_is_one_batch` ; le mécanisme lui-même est éprouvé par
  les tests `persist_*` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1.

**Le critère de fin de P1, un test nommé** (`P1-coeur.md`, « une scène s'enregistre, se recharge et
redonne le même monde ») : `save_reload_gives_same_world` (lot L7, `crates/t3dd_scene/tests/end_to_end.rs`).
« Le même monde » est défini ici : l'**empreinte `content`** d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.16 (les entités qui ont une
`StableIdentity`, rangées par elle ; leurs composants `authored` rangés par nom stable ; les
références d'entité remplacées par l'identité stable de leur cible). Le test, avec
`scene.play.stable_ids = keep` (le défaut ; avec `drop`, l'empreinte `content` n'a rien à couvrir,
et ce réglage est donc fixé par le test) :

1. ouvrir `scenes/demo.scene.toml` en édition dans une piste neuve, avec compositions, surcharges,
   un bloc d'un module absent et un champ inconnu ; projeter ; relever l'empreinte E₀ ;
2. éditer par `scene.*` (créer, changer, surcharger, retirer, annuler, refaire) ; relever E₁ ;
3. `scene.save` ; fermer ; vider la piste ;
4. rouvrir en **édition** dans une piste neuve : empreinte égale à E₁ ; le fichier réécrit sans
   changement est identique octet pour octet (aucun objet ne bouge de ligne) ;
5. rouvrir en **jeu** dans une autre piste neuve : empreinte égale à E₁.

L'exemple exécutable joue le même scénario par son script ; le test est ce qui fait foi.

**Exemple exécutable** : `examples/p1-simulation` part d'une scène (`scenes/demo.scene.toml`) ; son
script de démonstration l'ouvre en édition, crée et modifie des objets par `scene.*`, annule,
enregistre, ferme, la recharge en jeu, et compare l'empreinte du monde (critère de fin de P1 :
« une scène s'enregistre, se recharge et redonne le même monde, test à l'appui »).

**Module au choix (DEC-101)** : un test démarre l'exemple sans le module `scene` et vérifie que
`scene.open` rend `module_absent` et que le reste tourne ; un test l'éteint et vérifie qu'il n'a ni
tâche, ni mémoire (étiquette `scene` à zéro). Son poids dans l'exécutable se publie avec et sans lui
(`p1-simulation` en P1, `bench/build-application` en P7).

**Bancs annoncés** : `bench/scene-document` (B1 à B8, B10), lot L9 ; `bench/cmp-scene-files` (B9,
B11), avec les scènes de comparaison de P3.

### Tests et bancs de la seconde passe

| Ce qui est vérifié | Test ou banc | Lot | Seuil |
|--------------------|--------------|-----|-------|
| fichiers d'or (T-DOC-6) : une scène réelle par version publiée du format et par type versionné, dans `crates/t3dd_scene/tests/golden/<version>/`, relue à chaque version | `golden_files_open_current` ; `every_migration_step_has_a_fixture` (déjà) | L1 | toute la chaîne de migration rejouée sur chaque fichier d'or ; un fichier d'or ne se modifie jamais, il s'en ajoute |
| TOML 1.0 à l'écriture | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output` (L1, `cargo test`, sans Python) ; l'étape `toml-1-0` de `core-LT7` (lecteur indépendant `tomllib` de Python 3.11 à 3.14, DEC-189), hors de `cargo test` | L1 ; `core-LT7` | aucune construction de 1.1 ; chaque fichier d'or réécrit à l'identique ; tout fichier d'or et tout fichier TOML écrit par le moteur lus sans erreur par `tomllib` |
| fusion (DEC-143, T-DOC-5) | `merge3_random_against_oracle` (10 000 fusions), `merge3_disjoint_fields_clean`, `merge3_same_field_conflict_listed`, `merge3_moved_and_changed_clean`, `merge3_removed_and_changed_listed`, `merge3_version_split_migrated_in_host`, `merge3_output_is_canonical`, `merge_driver_falls_back_to_git_text` | L10 | aucune fusion fausse ; fichier toujours valide ; sorte et objet de chaque conflit justes |
| pilote, mesuré | `prep-scene-fusion` (après la validation pour `git merge-file` et Mergiraf, DEC-223 ; après L10 pour notre pilote ; TM-S1 et TM-S2, §13) | — | zéro conflit sur les champs voisins (contre 1 000 sur 1 000 avec git seul), zéro fusion fausse ; temps d'une fusion de 10⁶ objets publié `[à mesurer]` |
| diff sémantique | `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` | L8 | un déplacement est une entrée `object_moved`, pas un retrait et un ajout |
| migration paresseuse, forme canonique sur le dépôt | `save_migrates_only_touched_objects` ; `scene.validate {check_canonical}` sur les scènes de l'exemple | L6, L8 | un objet non touché garde son texte d'origine |
| schéma des composants (T-REG-4) | `scene_schema_validates_golden_files` | L7 | chaque fichier d'or valide contre le schéma écrit |
| lien vers un asset (DEC-145) | `asset_path_refused`, `asset_ref_round_trips` | L2 | un chemin refusé et gardé ; une identité relue à l'identique |
| ce que le format réserve (DEC-181) | `reserved_keys_round_trip_bytes`, `unknown_curve_kind_kept`, `deferred_subtree_not_projected_until_added`, `meta_never_projected`, `source_key_found`, `track_merged_by_target` | L1, L3, L4, L7, L10 | clés réservées réécrites à l'octet près ; sous-arbre différé absent du monde jusqu'à `scene.projection.add` |
| paire en marche à l'application d'un paquet (R-a) | `pair_projection_held_until_pause` | L7 | aucun paquet appliqué pendant la marche ; les deux mondes reçoivent l'édition au même pas à la pause ; empreintes égales à la reprise |
| texte non fiable (DEC-152) | tests de schéma de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` sur les résultats de §9 | L7 | chaque champ de texte venu du document marqué `untrusted` |
| pistes, grandes maquettes | `prep-pistes` (B4), `prep-grande-maquette` (B3, avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | — | règles de `etude-usages-hors-jeu.md` §12, lues avec DEC-130 ; aucun lot ne les attend (TM-S3 à TM-S10, §13) |
| durabilité par plateforme (T-DOC-8) | `prep-durable-plateforme` | — | « conçu sans être mesuré » tant qu'aucune machine Linux ou Windows n'existe |

### Banc préparatoire `bench/prep-scene-formats` : ce qu'il mesure, et la règle qui décide

Mesuré **avant la porte** (règle 03, « Mesurer avant la porte »). La demande complète, pour l'agent
qui écrira le banc (jeu de données, candidates et leurs versions, récepteur de référence, conditions
de mesure), est `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` ; ce qui fait foi pour le design est la
table et les règles ci-dessous. Un écart qui ne dépasse pas deux fois le plus grand écart
interquartile des deux mesures s'écrit « dans le bruit » et ne tranche rien.

| Question | Ce qui est mesuré | Variantes | Ce qu'elle décide |
|----------|-------------------|-----------|-------------------|
| Q-SC1 lecture en flux | Mo/s et ns par objet, un thread, à 10⁴, 10⁵, 10⁶ objets | `toml_parser` à événements, lecture directe, **avec et sans son option `simd`** ; `toml_parser` traduit en événements de valeur poussés par un appel indirect (la forme de §3.4) ; `toml` en arbre ; JSON Lines par `serde_json` ; `ron` ; `kdl` | règles 1, 2, 7 : le lecteur, le format, l'option `simd` |
| Q-SC2 lecture en parallèle | découpage en blocs puis lecture de tranches de `chunk` octets sur 1, 2, 4, 6, 8 threads, 10⁶ objets | `chunk` ∈ {64 Kio, 256 Kio, 1 Mio, 4 Mio} ; découpage par boucle simple et par `memchr::memmem` (recherche vectorisée) | règles 2, 3, 7 : `scene.load.chunk_bytes`, le découpage vectorisé |
| Q-SC3 mémoire de pointe | octets alloués au plus haut pour lire 10⁶ objets, rapportés à la taille du fichier | les candidates de Q-SC1 | règle 1 : qu'une lecture en arbre est exclue ; le facteur mémoire d'une ouverture (§3.12) |
| Q-SC4 écriture des flottants | ns par valeur `f32` et `f64`, puis Mo/s du fichier entier ; exactitude sur 10⁷ valeurs par type (aléatoires, sous-normales, `-0.0`, extrêmes, infinis) relues au bit près | bibliothèque standard, `ryu`, `zmij` | règle 4 : le formateur des nombres |
| Q-SC5 fusion par git | 1 000 essais par disposition : une base de 10⁴ objets, deux auteurs (graines différentes) qui ajoutent chacun 20 objets et changent un champ de 50 objets disjoints ; `git merge-file` ; essais en conflit et blocs en conflit ; puis deux auteurs qui changent deux champs voisins d'un même bloc | objets triés par identifiant, par hiérarchie, par création ; ordre des frères par clé ou par liste dans le parent | règle 5 : l'ordre du fichier et la forme de l'ordre des frères (§3.4, §3.8) |
| Q-SC6 enregistrement sûr | écrire N fichiers (N ∈ {1, 16, 256}) de {64 Kio, 1 Mio}, les rendre durables, les renommer : durée totale, médiane et p95 | `full` (`sync_all` par fichier) ; `once` (`rustix::fs::fsync` par fichier, puis un `sync_all`) ; `none` ; et la synchronisation du dossier ajoutée aux deux premières | règle 6 : le défaut de `persist.sync` (`commandes.md` §3.4.1), et `rustix` dans `t3dd_command` |
| Q-SC7 taille des fichiers | taille de 10⁶ objets par forme, brute et compressée | TOML, JSON Lines, RON, KDL | `scene.file.default_shard_count`, et l'ordre de grandeur qui sert aux seuils de B1 et B7 |

**Les règles, écrites d'avance :**

1. **Lecteur.** Deux **budgets absolus** (DEC-130 les garde), justifiés : **≥ 150 Mo/s** sur un
   thread à 10⁶ objets, traduction en événements de valeur comprise (Q-SC1) — lire en un fil les
   quelque 600 Mo d'une scène de 10⁶ objets en 4 s, donc sous le budget de 3 s de la règle 2 sur
   huit fils ; et une mémoire de pointe **≤ 1,5 fois** la taille du fichier (Q-SC3) — la lecture en
   flux (D13) ne garde que le texte et une demi-fois pour ses structures, jamais un arbre. Les deux
   tenus : la scène se lit par `toml_parser`, sans lecteur à nous annoncé. Entre 50 et 150 Mo/s :
   `toml_parser` reste le lecteur de tout fichier, et un lecteur de la seule forme canonique, écrit
   chez nous, est annoncé ; sous 50 Mo/s, il est dû dès le lot L1. Un tel lecteur, s'il est écrit,
   **est gardé dès qu'il lit plus vite que `toml_parser` au-delà du bruit** sur `bench/scene-document`,
   quelle que soit la taille du gain (DEC-130 ; le « au moins deux fois mieux » d'origine est retiré).
   Dans tous les cas, le fichier reste du TOML 1.1 valide.
2. **Format.** Le format se choisit d'abord sur ce qu'il sait faire (DEC-102, « capable »), justifié
   par écrit : TOML garde les commentaires et la forme d'un fichier qu'une personne écrit, se fusionne
   ligne à ligne par git (règle 5), et c'est la famille des réglages ; JSON Lines n'a pas de
   commentaire et n'est pas fait pour être écrit à la main. Une candidate qui ne couvre pas ces
   besoins ne gagne pas sur sa seule vitesse (DEC-102) : JSON Lines plus rapide au-delà du bruit ne
   change donc pas le format. Ce qui l'amenderait est le **budget absolu** : la lecture TOML de 10⁶
   objets au-delà de **3 s** sur 8 threads (Q-SC2) ; elle se mesure, et JSON Lines se publie à côté
   pour dire ce qu'on laisse. (Le seuil relatif d'origine, « plus de quatre fois plus vite », est
   retiré par DEC-130.) Sinon TOML est gardé.
3. **Grain de découpe.** `scene.load.chunk_bytes` est la taille dont l'accélération à 8 threads
   n'est battue par aucune autre au-delà du bruit (Q-SC2, lue avec DEC-130 : plus de seuil de 10 %) ;
   si plusieurs sont invaincues, le repli, 1 Mio, s'il est lui-même invaincu ; sinon la plus
   rapide des invaincues (le bruit n'est pas transitif : deux tailles invaincues peuvent battre
   le repli). Sur la mesure versée, les quatre tailles sont dans le bruit : 1 Mio.
4. **Flottants.** `zmij` si Q-SC4 le donne plus rapide que la bibliothèque standard au-delà du bruit
   et que l'exactitude est totale ; sinon la bibliothèque standard. `ryu` seulement s'il bat les
   deux. Une valeur qui ne se relit pas au bit près exclut la candidate.
5. **Ordre du fichier.** La disposition qui a le moins d'essais en conflit (Q-SC5) ; à égalité
   (intervalle de confiance à 95 % sur la proportion), le tri par identifiant. Si deux champs
   voisins d'un même bloc changés par deux auteurs donnent un conflit dans plus de la moitié des
   essais, c'est une limite dite, et l'outil de fusion par champ reste à P8.
6. **Durabilité.** `persist.sync` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) vaut `full` par défaut si `full` tient en
   **≤ 200 ms** pour 16 fichiers de 1 Mio (Q-SC6) ; sinon `once`, s'il fait mieux que `full`
   au-delà du bruit, et `rustix` entre alors dans les dépendances de `t3dd_command` (pour les seules
   plateformes Apple) ; sinon `full`, et `rustix` n'entre pas. Le coût de la synchronisation des
   dossiers est publié ; elle est faite avec `full` et `once`, sous macOS et Linux.
7. **Vectorisation (T-CPU-2).** L'option `simd` de `toml_parser` est retenue si elle lit plus vite
   au-delà du bruit à 10⁶ objets (Q-SC1) ; le découpage par `memchr::memmem` est retenu s'il découpe
   plus vite que la boucle simple au-delà du bruit (Q-SC2), quelle que soit la part du découpage dans
   la lecture (DEC-130 ; la condition d'origine, « le découpage pèse plus de 5 % », est retirée). Les deux sont des dépendances déjà dans `Cargo.lock` (`memchr`, sous `toml_parser`
   avec l'option `simd`) ; aucune n'ajoute de licence.

### Résultats de `prep-scene-formats`, et les décisions qu'ils donnent

**La mesure.** `bench/resultats/P1/prep-scene-formats.json` (fiche :
`bench/prep-scene-formats/README.md`), le 2026-11-17 à 16 h 37 UTC, commit mesuré `6515a8d`
(publié sous ce commit par DEC-124 : des documents ont été committés pendant la mesure, rien de ce
que le banc construit ou lit ; voir son champ `publication_note`), Rust 1.100.0, machine de
mesure sur secteur, sans alerte thermique, **au repos selon le banc** : charge de 92 % au
départ, **116 % à la fin**, une machine virtuelle à 59,5 % du processeur parmi les programmes les
plus gourmands à la fin ; le refus des compilateurs était levé (`T3DD_BENCH_ALLOW_COMPILERS=1`),
mais aucun ne tournait, ni avant ni après ; 74 min de mesure. Profil `release` redit, niveau
`apple-m2`. 15 échantillons par cas (11 pour Q-SC6), médiane et écart interquartile (EIQ). **Les
échantillons sont à deux niveaux** : dans plusieurs cas, un groupe d'échantillons est nettement plus
lent que les autres (par exemple Q-SC1 à 10⁴ objets, échantillons 6 à 10 environ 1,6 fois plus lents),
signe d'une machine qui a travaillé à côté pendant un des lancements ; la médiane et l'EIQ les
comprennent, et la règle du bruit les absorbe ; le verdict de bruit de chaque
comparaison est celui que publie le banc (règle de DEC-103). Mo = 10⁶ octets. Jeu de données :
10⁶ objets, 602,6 Mo en TOML.

| Règle | Chiffres lus | Décision |
|-------|--------------|----------|
| 1. Lecteur | forme du moteur (événements de valeur), un thread, 10⁶ objets, **bloc par bloc**, avec `simd` : **163,0 Mo/s** (EIQ 1,6 Mo/s ; 3 696 ms par passe, EIQ 36 ms), à 13 Mo/s du seuil de 150, plus de deux EIQ ; sans `simd` : 152,9 Mo/s (EIQ 3,9). Document entier : 150,7 Mo/s avec `simd`, 139,3 sans. Mémoire de pointe bloc par bloc : **1,04 fois** le fichier, texte compris (0,036 fois sans lui) ; document entier : 10,0 fois | **`toml_parser` seul, sans lecteur à nous**, lu bloc par bloc, jamais le document entier d'un coup (§3.4). Lecture du design, écrite : la règle se lit sur la forme du moteur telle qu'elle est retenue, donc avec `simd` (règle 7) et bloc par bloc (la lecture du design, que la fiche du banc nomme ainsi ; le document entier dépasse le seuil de mémoire) |
| 2. Format | JSON Lines 475,2 Mo/s, un thread, contre la meilleure lecture TOML 170,6 Mo/s (`simd`, lecture directe, bloc par bloc) : **2,79 fois** en débit (475,2 / 170,6 ; 3,06 en temps, 3 533,4 / 1 154,6 ms, les deux fichiers n'ayant pas la même taille), sous le seuil de 4 ; meilleure lecture TOML sur 8 threads : **0,69 s** (tranches de 64 Kio : lecture 0,656 s et découpage `memmem` 0,035 s), sous le seuil de 3 s ; au défaut de 1 Mio, 0,73 s (693,8 + 34,6 ms) | **TOML gardé** : le budget de 3 s est tenu, et JSON Lines ne couvre pas les besoins (DEC-102) ; relu avec DEC-130 à la passe de cohérence, le seuil relatif de 4 retiré, la décision ne change pas |
| 3. Grain | à 8 threads, accélération 5,71 (64 Kio), 5,52 (256 Kio), 5,40 (1 Mio), 5,60 (4 Mio) ; les six comparaisons entre tailles sont **dans le bruit** | aucune taille n'en bat une autre au-delà du bruit (DEC-130) : la règle prend son repli, **1 Mio** (`scene.load.chunk_bytes`) ; l'ancienne lecture « la plus petite à 10 % de la meilleure » aurait donné 64 Kio |
| 4. Flottants | exactitude : 10⁷ valeurs par type relues au bit près par les quatre formateurs (NaN relus NaN, charge perdue, comme TOML le veut) ; `zmij` contre la bibliothèque standard, plus rapide au-delà du bruit partout : `f32` de scène 27,6 contre 55,9 ns, `f64` de scène 25,2 contre 68,9 ns, fichier entier 0,82 s contre 1,30 s ; `ryu` : plus rapide que `zmij` et que la bibliothèque standard **au-delà du bruit** sur les `f32` de scène (25,27 contre 27,58 ns, seuil 0,79 ns), plus lent que `zmij` sur les trois autres jeux, dans le bruit sur le fichier entier | **`ryu` pour les `f32` de scène, `zmij` ailleurs** (DEC-221 ; la première lecture, `zmij` seul, question 11, est remplacée) |
| 5. Ordre | essais en conflit sur 1 000 : hiérarchie + clé d'ordre **50** (5,0 %, IC 95 % 3,8–6,5 %), hiérarchie + liste des enfants 51 (5,1 %, 3,9–6,6 %), par identifiant + clé 194 (19,4 %), par identifiant + liste 210, ordre de création 1 000 ; fusions propres mais fausses : 1 par identifiant (pour chaque forme des frères), 0 par hiérarchie. Deux champs voisins du même bloc : conflit dans **1 000 essais sur 1 000** | **ordre de la hiérarchie** (§3.4) ; la forme des frères reste la **clé par enfant** (lecture de l'architecte, ci-dessous) ; champs voisins : **limite dite** (§3.8), fusion par champ à P8 |
| 6. Durabilité | `full`, 16 fichiers de 1 Mio : **77,2 ms** (EIQ 6,6 ; p95 82,3), sous 200 ms ; pour mémoire, `once` 12,1 ms (6,4 fois plus rapide, au-delà du bruit), `none` 4,2 ms ; synchronisation du dossier en plus de `full` : 80,0 ms (dans le bruit) ; pour un seul fichier de 1 Mio, 9,9 contre 5,1 ms (+4,9 ms : 9,947 − 5,058) ; 256 fichiers de 1 Mio : 1,29 s avec `full`, 0,13 s avec `once` | **`persist.sync = full`** par défaut ; **`rustix` n'entre pas** dans `t3dd_command` (demande à `commandes.md`, §13) |
| 7. Vectorisation | `simd` contre sans, 10⁶ objets : forme du moteur bloc par bloc 3 696 contre 3 943 ms, **au-delà du bruit** (écart 246 ms, seuil 201 ms) ; les trois autres lectures (directe, document entier) **dans le bruit**. Découpage : boucle sur les lignes 283,2 ms, soit **29 %** de la lecture parallèle à 8 threads (tranches de 1 Mio) ; `memmem` 34,6 ms (8,2 fois plus vite, au-delà du bruit), soit 4,7 % à 1 Mio (`share_of_cut_by_memmem` 0,04745, 8 fils) et 5,0 % à 64 Kio | **option `simd` retenue** (lecture de l'architecte : la règle se lit sur la forme du moteur, la seule au-delà du bruit, et de peu) ; **découpage par `memchr::memmem` retenu** (lecture : « le découpage pèse » se lit sur la boucle simple qu'il remplace) |
| Q-SC7 (sans règle) | 10⁶ objets : TOML 602,6 Mo, JSON Lines 548,6 Mo, RON 729,1 Mo, KDL 581,1 Mo ; compression non mesurée (pas de `zstd` niveau 3 en Rust sûr sans nouvelle licence) | `scene.file.default_shard_count` = 256 confirmé (environ 2,4 Mo par tranche) |

Autres chiffres publiés, qui ne tranchent rien ici : la traduction en événements de valeur coûte
4,6 % de plus que la lecture directe (`simd`, bloc par bloc, au-delà du bruit ; 8,2 % sans `simd`,
dans le bruit) ; `toml` en arbre lit à 62,6 Mo/s et prend 35,7 fois le fichier ; `ron` 129,7 Mo/s ;
`kdl` 4,0 Mo/s, non lu à 10⁶ objets (mémoire prévue au-delà de 8 Gio, 2,89 Go mesurés à 10⁵).

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites, au mainteneur
de les confirmer ; §13) :

- **Règle 5, forme de l'ordre des frères.** Le moins d'essais en conflit est « hiérarchie + clé
  d'ordre » (50), à égalité, au sens de la règle, avec « hiérarchie + liste des enfants » (51). Le
  repli de la règle (« à égalité, le tri par identifiant ») nomme un ordre des objets, pas une forme
  des frères, et le tri par identifiant n'est pas parmi les ex æquo (194 essais en conflit) : il ne
  s'applique pas. Ce design garde la clé par enfant, sa forme déjà écrite, qui donne aussi moins de
  blocs en conflit (51 contre 73). L'ordre des objets, lui, est tranché sans ambiguïté : la
  hiérarchie bat le tri par identifiant au-delà de l'intervalle de confiance.
- **Règle 7, option `simd`.** La règle dit « lit plus vite au-delà du bruit à 10⁶ objets » sans
  nommer la lecture ; une seule des quatre comparaisons est au-delà du bruit, celle de la forme du
  moteur, et de peu (246 ms pour un seuil de 201 ms). Retenue sur elle. Si l'on lisait la règle
  sur la lecture directe, l'option ne serait pas retenue ; la règle 1 serait alors lue sur 152,9
  Mo/s, à moins de deux EIQ du seuil, donc dans le bruit, et la règle 1 n'a pas de repli écrit pour
  ce cas.
- **Règle 7, découpage.** « Le découpage pèse plus de 5 % » : à 8 threads et tranches de 1 Mio, la
  boucle simple pèse 29 %, `memmem` lui-même 4,7 % (5,0 % à 64 Kio : lue sur `memmem`, la règle
  dépendrait donc de la taille de tranche). Lu sur la boucle simple, celle que `memmem` remplace.
  Relue avec DEC-130 (passe de cohérence du 2026-11-19) : la part ne compte plus, seule compte la
  vitesse au-delà du bruit, que `memmem` a ; la décision ne change pas.
- **Règle 4, `ryu`.** « `ryu` n'est retenu que s'il bat les deux » : il les bat au-delà du bruit
  sur les seuls `f32` de scène (25,3 contre 27,6 ns pour `zmij`, seuil 0,79 ns), perd sur les trois
  autres jeux, et l'écart sur le fichier entier est dans le bruit. La règle ne dit pas sur quel jeu
  se lire. Première lecture : `zmij` gardé seul (question 11, DEC-125). **Remplacée par DEC-221**
  (2026-11-19), lue avec DEC-130 : chaque option gagne un jeu, on combine ; `ryu` écrit les `f32`
  de scène, `zmij` le reste.
- **Règle 3.** Le premier critère donnerait 64 Kio, mais tous les écarts entre tailles sont dans le
  bruit : le repli « à défaut d'écart lisible, 1 Mio » est appliqué (DEC-103 : un écart dans le
  bruit ne tranche rien).
- **Règle 1, mémoire.** La règle ne dit pas si le texte du fichier compte : les deux rapports
  (1,04 et 0,036) tiennent le seuil de 1,5.

### Tests et bancs de la troisième passe

| Point | Test ou banc | Lot | Attendu |
|-------|--------------|-----|---------|
| écarts de cellule (§3.22.1) | `cell_delta_round_trips`, `cell_delta_base_mismatch_kept` | L1 | aller-retour octet pour octet ; un écart à base périmée gardé, signalé, non appliqué |
| projection d'une cellule (§3.22.1) | `cell_projection_is_pure` | L4 | même lot octet pour octet, deux fois, à 1 et N workers |
| écrans (§3.22.2) | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` | L2 | chaîne littérale refusée et gardée ; chemin inchangé après un réordonnancement des frères |
| piste de son (§3.22.3) | `sound_track_event_curve_round_trips` | L1 | courbe `event` relue et réécrite à l'identique ; un chemin à la place d'un nom d'événement refusé |
| effet (§3.22.4) | `effect_instance_round_trips_seed` | L1 | graine, type et pas de naissance relus ; aucun autre état |
| migration en mémoire (§3.22.5) | `migration_same_from_file_and_memory` | L6 | mêmes empreintes par les deux entrées |
| sauvegarde (§3.22.6) | `save_photo_is_one_step`, `save_written_atomically` ; `save_golden_files_open_current`, `save_newer_than_game_refused` | L6 ; L1 | rien du pas suivant dans la photo ; ancienne ou nouvelle sauvegarde après un échec, jamais un fichier coupé ; fichiers d'or lus ; refus nommé |
| éditeur (§3.22.7) | `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` ; `selection_never_written`, `heavy_inline_refused_at_save`, `play_snapshot_is_current_state` ; `thumbnail_key_round_trips` | L7 ; L6 ; L1 | état `mixed` quand trois objets ne s'accordent pas ; refus sans cible ; fichier identique après une sélection ; tableau trop long refusé ; l'instantané porte les éditions non enregistrées |
| stockage (§3.22.8) | `scene_round_trip_on_memory_storage` | L6 | même empreinte sur `MemoryStorage` et sur disque |
| photo de sauvegarde | `bench/scene-document`, scénario « sauvegarde » à 10⁴ et 10⁶ entités | L9 | durée publiée, comparée à `scene.save_game.photo_budget_fraction` ; `prep-sauvegarde-fond` en P7 |

### Questions ouvertes des fiches de bancs : réponses (seconde passe)

Les fiches de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (commit `5ba746a`) posent trois questions :

| Question de la fiche | Réponse | Pourquoi |
|----------------------|---------|----------|
| 1. `prep-pistes` : règle du coût des ticks face aux secondes flottantes ; `f32`, `f64` ou les deux | **la lecture de la fiche est retenue** : le format en ticks est décidé et ne se remet pas en cause ; si les ticks coûtent plus que les secondes flottantes au-delà du bruit, l'écart est publié et ce design en cherche la cause par amendement (une conversion de cadence préparée une fois par courbe, par exemple), sans changer le format. Le témoin mesure **les deux**, `f32` et `f64` | le format garde l'exactitude (0 clé déplacée à l'aller-retour, sinon défaut) ; le coût se corrige dans l'évaluation, pas dans le fichier |
| 2. `prep-durable-plateforme` : quel défaut sur une plateforme qui dépasse 200 ms | **`full` reste le défaut partout** ; le dépassement est publié avec la plateforme, le système de fichiers et le disque. Un autre défaut (`once` : une synchronisation par fichier puis une seule vidange par lot, là où le système l'offre) n'entre sur une plateforme que par amendement, et seulement s'il garde la même promesse (après un retour réussi, l'ancienne ou la nouvelle version, jamais un fichier coupé) | l'enregistrement est un travail de fond qui ne bloque aucune image (§3.13) : sa durée gêne moins qu'une scène perdue ; la vitesse ne justifie pas seule de baisser la durabilité |
| 3. `prep-scene-fusion` : le témoin S4 | **retenu** | un vrai conflit sur le même champ, où une fusion propre serait fausse : il rend la règle « zéro fusion fausse » vérifiable |

**Précision A20.4.** **Essais**, à `scene-L5` (le pas) et `scene-L7` (la commande) : `changes_clear_undo_gives_same_bytes` (enregistrer après `history.undo` donne les octets d'un enregistrement fait avant l'abandon), `changes_clear_redo_discards_again`, `changes_clear_leaves_document_clean`, `changes_clear_keeps_copy_before_applying` (une copie qui ne s'écrit pas : document inchangé, aucun pas), `changes_clear_copy_reloads_after_close` (fermer, rouvrir, `scene.reload {backup}` rend le document abandonné), `changes_clear_long_is_cut` (10⁵ objets changés : aucune frontière ne dépasse son budget de plus d'un objet), `changes_clear_nothing_unsaved_is_unchanged`, `changes_clear_dry_run_lists_loss` (comptes et `file_changed_since_open`, rien d'écrit) ; ajoutés par `005-projection-chargement-et-enregistrement.md` A20.6 : `changes_clear_matches_file`, `changes_clear_never_saved_returns_to_empty`, `changes_clear_sharded_copies_dirty_shards_only`, `changes_clear_round_trips` (l'aller-retour de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`004-commandes-la-declaration-d-une-commande.md` §3.4.1](../007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md), sur cette commande)

**Précision A21.3.** **Essais** (`tests/compose.rs`) : `override_parent_moves_object_in_instance` (l'objet est sous le nouveau parent dans la résolution et dans le monde, identité inchangée), `override_parent_missing_is_orphaned_then_returns`, `override_parent_deferred_waits`, `override_parent_cycle_refused_and_kept_unapplied`, `override_parent_outside_refused_and_kept_orphaned`, `override_parent_keeps_world_placement` (même transformation dans le monde à 10⁻⁶ près avec `keep_world`), `override_parent_detach_applies`, `override_parent_round_trips` (aller-retour du fichier, octet pour octet), `override_parent_undo` (un pas : surcharge de parent et de transformation défaites ensemble) ; ajoutés par `004-identites-compositions-et-documents.md` A21.8 : `override_parent_removed_by_stronger_is_orphaned`, `override_parent_nested_instance`, `override_parent_to_host_added_object_refused`, `override_parent_detach_drops_unapplied`, `override_parent_singular_transform_refused`, `override_parent_remove_keeps_world`, `override_parent_cycle_order_is_deterministic` (les mêmes surcharges écrites dans deux ordres du fichier : la même est laissée en `Cycle`), `override_parent_moves_only_its_subtree` (seul le sous-arbre déplacé est reprojeté)

**Précision A27.15.** **Les essais de ces points** (`tests/project.rs`, sauf mention) : `a_failed_preparation_frees_the_track`, `a_part_added_goes_with_its_parent`, `an_addition_of_nothing_is_refused`, `unloading_an_absent_document_is_said`, `a_broken_source_in_play_is_refused_when_told_to_fail`, `the_node_at_rest_costs_nothing_and_lowers_its_flag` (`src/project/node.rs`), `an_identity_the_world_holds_is_not_made_twice`, `a_whole_projection_never_answers_an_addition`, `a_step_of_a_removal_costs_the_same_whatever_the_children`, `an_object_installed_before_its_parent_is_adopted` et `a_mark_keeps_what_lies_under_it_reachable` (`src/project/map.rs`), `the_report_of_a_refusal_says_the_errors_of_the_sources`, `a_source_without_identity_is_named_by_its_rank`, `a_loading_cancelled_between_two_stages_says_it_ended` (une migration tient la lecture d'un bloc le temps que l'essai annule), `a_loading_whose_peak_does_not_hold_is_refused_before_anything_is_read`, `an_object_removed_is_deferred_again`, `a_row_the_world_refuses_keeps_what_lies_under_it`, `a_row_the_world_refused_can_be_asked_again`, `a_mark_asked_again_links_its_children_across_passages` (sans budget : plusieurs passages, un seul document, l'ordre des frères), `a_cancellation_names_its_work`, `a_work_cancelled_before_it_begins_launches_nothing`, `an_object_projected_before_its_parent_goes_with_it`, `a_merge_by_steps_keeps_the_order_and_each_identity_once`, `a_merge_moves_long_ranges_in_one_step_each`, `a_compaction_by_steps_takes_out_only_what_is_taken` et `a_compaction_moves_long_ranges_in_one_step_each` (`src/project/expanded.rs`), `an_addition_after_a_rekeying_takes_the_new_types` (le gel des types partagé est repris quand le monde change de clés, `World::rekey`). Le monde des essais de projection garde sa hiérarchie (`World::keep_hierarchy`), comme celui du moteur

**Précision A29.12.** **Essais de la première partie** (`tests/edit.rs`, 13 ; la seconde en ajoute 4, `006-editions-annulation-et-reglages-de-scene.md` A29.14, 16 et 17) : `field_edit_undo_redo_gives_same_bytes`, `every_kind_of_edit_undoes_and_redoes`, `two_calls_same_objects_two_steps`, `an_edit_without_effect_pushes_nothing`, `a_gesture_is_one_step_with_the_first_old_and_the_last_new_value`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box`, `history_trim_is_announced`, `conditional_edit_checks_revisions`, `edit_refused_on_newer_block`, `a_parent_under_the_object_is_refused`, `the_plan_counts_without_changing`, et la propriété `any_sequence_of_edits_undone_gives_the_document_back` (24 suites tirées de 12 éditions : chaque annulation redonne les octets du pas d'avant, chaque réfection ceux d'après) ; dans le code : `kept::tests` (2), `settings::edit::tests` (1)

