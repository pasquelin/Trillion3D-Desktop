# registre et cuisson — 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ; 14. Lots
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

### 12.1 Critères et bancs

Machine de mesure du moment : MacBook Pro M2 Max (DEC-148) ; chaque chiffre porte machine, commande et
commit ; ce qui ne tourne pas ici est « conçu sans être mesuré ». Règles de lecture : DEC-103 (bruit),
DEC-130 (tout gain au-delà du bruit compte). Les bancs `prep-*` des études sont repris sous les noms
ci-dessous. Les projets synthétiques des bancs sont tirés par graine (`bench/shared`), jamais versés.

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| cuisson à vide | projets synthétiques de 4 000 (taille de Lyra), 32 000 (City Sample) et 10⁶ assets ; programme chaud (rien n'a changé depuis la dernière cuisson) et froid (programme relancé, index sur le disque) ; médiane de 5 ; actions lancées comptées | `bench/cuisson-vide` | **plancher** : strictement moins que les chiffres qu'Epic publie à nombre de paquets égal (28 s, 68 s ; `004-…` §1.2) ; **cible** : chaud ≤ 50 ms à toutes les tailles, pente t(10⁶) ÷ t(4 000) ≤ 2 ; froid ≤ 1 s à 4 000, ≤ 3 s à 32 000 ; 0 action lancée |
| coupure précoce | changer un commentaire d'un glTF, un réglage sans effet, une source dont la sortie reste la même | `bench/cuisson-coupure-precoce` | actions rejouées = 1 (le pas qui lit la source) ; 0 en aval |
| durée d'une recuisson après une modification (brief) | modifier une texture 4K, un maillage de 10⁶ triangles, une scène de 10⁵ objets ; temps jusqu'à `cook.package_written` par niveau | `bench/cook-incremental` | **seuil proposé** : N0 ≤ 100 ms (texture), N1 ≤ durée d'encodage seule + 200 ms ; scène : ≤ 2 × le temps de la tranche changée ; publié contre une cuisson de la même modification par l'app de référence sur le même projet |
| cuisson complète | même scène de comparaison que P3 (CMP-2), cuisson complète dans un magasin vide | `bench/cmp-cuisson` | plancher : strictement plus rapide que l'app de référence sur la même scène ; cible : le double ; publié avec le niveau de texture (`final`) des deux côtés |
| reproductibilité | double cuisson (1 fil contre N, dossiers différents) de chaque sorte ; M2 Max contre une machine x86-64 de la CI | `bench/cuisson-reproductibilite` | 100 % d'identité pour chaque sorte `identical` ; taux publié par sorte |
| cache | taux de succès sur une branche ; première ouverture d'un projet avec et sans cache d'équipe ; BLAKE3 contre SHA-256 sur M2 Max et x86-64 ; clonage contre copie ; découpage par contenu (essai) | `bench/cuisson-cache` | publié ; gain de la première ouverture avec cache |
| encodeurs | débit, FLIP, PSNR, taille après zstd avec et sans préparation, par encodeur (aperçu sur la carte, `intel_tex_2`, `bc7e`, `rgbcx`, astcenc avec et sans LZ-RDO) ; identité M2 Max contre x86-64 ; délai « source enregistrée → N0 à l'écran » | `bench/encodeurs-textures` (complète `prep-textures-qualite` de 017) | identité à l'octet pour N1 et N2 ; N0 ≤ 100 ms pour une 4K sur Metal (cible) ; choix du BC7 final au banc |
| import isolé | 10² et 10³ assets (glTF, FBX, PNG) ; importeurs à part contre un seul ; panne simulée d'un importeur ; temps d'image de l'éditeur pendant l'import | `bench/import-isole` | 0 image de l'éditeur au-delà de sa cible attribuable à l'import ; panne : l'éditeur continue ; choix du lecteur PNG |
| balayage | 10⁵ et 10⁶ fichiers, 1 à 16 fils, cache chaud et froid ; un dossier de 10⁶ fichiers | `bench/balayage-demarrage` | cible : 10⁵ fichiers ≤ 0,5 s ; décide `scan.threads` et la crate-frontière de `getattrlistbulk` |
| pertes de la surveillance | extraction de 10⁵ fichiers (tempête), compte des relectures et des pertes ; latence d'un événement ; dossier protégé sur machine propre ; partage SMB | `bench/surveillance-pertes` | 0 changement manqué après accalmie ; latence publiée ; fixe `watch.settle_ms`, `watch.latency_ms` |
| même seconde | écritures rapides de même taille dans la même seconde, sur APFS, ext4, NTFS, exFAT | `bench/date-taille-meme-seconde` | 0 faux « inchangé » avec la règle ; compte des faux sans elle |
| validation par le projet (partie 012, §3.28.1) | 10⁴ et 10⁵ assets, 20 règles ; passage complet, puis passage sans changement, puis une règle changée ; temps d'image de l'éditeur pendant le passage | `bench/validation-assets` | sans changement : 0 action lancée ; règle changée : seules ses sortes revalidées ; 0 image de l'éditeur au-delà de sa cible ; temps publié contre la validation de l'app de référence sur le même projet |
| import Alembic (partie 014, §3.39.1) | cache public de 2 Gio, groom public ; `geometry_cache`, `static_mesh`, `skinned`, `hair` | `bench/import-alembic` | pic mémoire borné par `cook.workers.memory_max_bytes` ; 0 image de l'éditeur au-delà de sa cible ; erreur de `skinned` publiée ; temps contre l'app de référence |
| index | 10⁶ assets : instantané + journal contre `redb` ; ouverture, requête par sorte, par dossier, recherche qualifiée ; première image utile du navigateur | `bench/index-assets` (T-EDI-10) | choix de `registry.store` ; ouverture ≤ 300 ms (cible, à mesurer) |
| format cuit des scènes | blocs bruts alignés, `rkyv`, `bitcode`, `wincode`, `postcard` sur de vraies scènes résolues | `bench/cuisson-formats` (T-DOC-7) | choix du format |
| rechargement | délai « fichier enregistré → écran » ; rechargements à sortie inchangée | `bench/rechargement` (017, avec ce design) | 0 image au-delà de sa cible ; 0 rechargement à sortie inchangée |
| C-2 dans un hôte | allocateur qui compte, 1 000 images avec `cook_link` actif et des événements | essai `cook_link_allocates_nothing` | 0 |
| C-8, C-9 | parité des commandes, couverture des réglages | essais du socle | 100 % |
| C-10, C-11 | ce chantier ne change pas l'image (DEC-074) ; C-10 se lit face au C-11 de P3 | `bench/cmp-traversee` (017) | — |

### 12.2 Essais nommés

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `lookup_probes_at_most_max_probe` | recherche bornée (F-2) | `registre-cuisson-format` |
| `container_reads_in_one_read` | table d'un seul tenant (F-1) | `registre-cuisson-format` |
| `unknown_format_version_refused` | F-11 | `registre-cuisson-format` |
| `extent_alignment_is_f_align` | F-10 | `registre-cuisson-format` |
| `conditioning_round_trips_reference` | préparation sans perte ; vecteurs écrits pour 017 | `registre-cuisson-format` |
| `release_is_byte_identical_twice` | écrivain déterministe | `registre-cuisson-format` |
| `embedded_registry_reads_in_place` | EX-7 | `registre-cuisson-format` |
| `text_table_newer_version_refused` | EX-38 | `registre-cuisson-format` |
| `asset_handle_is_the_ecs_one` | `t3dd_asset::AssetHandle` est le type de `t3dd_ecs` (DEC-338, DEC-342) | `registre-cuisson-format` |
| `one_service_per_project` | verrou, second lancement relié | `registre-cuisson-service` |
| `idle_service_does_no_work` | D16 : aucun réveil, aucune écriture au repos | `registre-cuisson-service` |
| `service_survives_editor_close` | DEC-332 | `registre-cuisson-service` |
| `duplicate_id_refused_at_creation` | EX-17 | `registre-cuisson-identite-et-index` |
| `rename_touches_no_referrer` | EX-1 : 10⁴ référents, aucun ouvert | `registre-cuisson-identite-et-index` |
| `moved_outside_is_reattached` | réunion d'un fichier d'identité | `registre-cuisson-identite-et-index` |
| `unknown_reference_is_orphan_state` | EX-2 | `registre-cuisson-identite-et-index` |
| `queries_never_wait_for_writer` | EX-3, `AST-F5` | `registre-cuisson-identite-et-index` |
| `index_survives_kill` | journal durable | `registre-cuisson-identite-et-index` |
| `view_reloads_on_gap` | la vue ne diverge jamais | `registre-cuisson-identite-et-index` |
| `index_lives_in_user_cache` | EX-44 | `registre-cuisson-identite-et-index` |
| `same_second_edit_is_reread` | DEC-332 | `registre-cuisson-surveillance` |
| `rescan_flag_triggers_bounded_rescan` | EX-42 | `registre-cuisson-surveillance` |
| `queue_overflow_triggers_rescan` | aucune perte silencieuse | `registre-cuisson-surveillance` |
| `root_moved_is_seen` | `AST-F19` | `registre-cuisson-surveillance` |
| `move_reads_no_content` | EX-28 | `registre-cuisson-surveillance` |
| `file_being_written_is_not_imported` | EX-29 | `registre-cuisson-surveillance` |
| `protected_root_is_a_state_not_empty` | DEC-332 | `registre-cuisson-surveillance` |
| `watch_failure_falls_back_to_poll` | repli | `registre-cuisson-surveillance` |
| `same_project_two_folders_same_keys` | aucun chemin absolu dans une clé | `registre-cuisson-actions` |
| `cook_fingerprint_follows_source` | `AST-F2`, `CL-9` | `registre-cuisson-actions` |
| `fingerprint_covers_dependencies` | liste de `fingerprint.toml` complète | `registre-cuisson-actions` |
| `setting_read_is_traced` | `CL-8` | `registre-cuisson-actions` |
| `discovered_dependency_suspends_and_resumes` | dépendance découverte | `registre-cuisson-actions` |
| `same_output_stops_propagation` | coupure précoce | `registre-cuisson-actions` |
| `durable_actions_not_revisited` | durabilité | `registre-cuisson-actions` |
| `worker_holds_nothing_between_actions` | D1, EX-14 | `registre-cuisson-actions` |
| `worker_crash_fails_one_action` | D11 | `registre-cuisson-actions` |
| `evicted_output_removes_its_action` | complétude du magasin | `registre-cuisson-actions` |
| `kinds_name_no_ambient_call` | hermétisme (en attendant la règle de conformité) | `registre-cuisson-actions` |
| `why_names_the_changed_input` | `cook.why` | `registre-cuisson-actions` |
| `cook_request_moves_to_front` | EX-18 | `registre-cuisson-actions` |
| `verify_finds_planted_nondeterminism` | mode vérifié : une sorte d'essai qui écrit l'heure est prise | `registre-cuisson-reproductibilite` |
| `seal_refuses_differing_control` | DEC-332 | `registre-cuisson-reproductibilite` |
| `team_cache_refuses_incomplete_entry` | complétude | `registre-cuisson-cache-equipe` |
| `team_cache_rejects_wrong_bytes` | empreinte vérifiée | `registre-cuisson-cache-equipe` |
| `tolerant_output_never_shared` | classes | `registre-cuisson-cache-equipe` |
| `closure_lists_components_together` | F-4 | `registre-cuisson-livraison` |
| `dev_table_points_into_store` | `AST-F18` | `registre-cuisson-livraison` |
| `release_without_key_refused` | signature de livraison | `registre-cuisson-livraison` |
| `cook_report_lists_inline_streamed_optional` | EX-23 | `registre-cuisson-livraison` |
| `raw_output_never_in_package` | EX-24 | `registre-cuisson-livraison` |
| `encoders_identical_across_threads` | N1, N2 : mêmes octets à 1 et N fils | `registre-cuisson-encodeurs-natifs` |
| `texture_shows_best_ready_level` | DEC-332 | `registre-cuisson-textures` |
| `preview_blocked_without_gpu_is_said` | DEC-142 | `registre-cuisson-textures` |
| `translator_crash_leaves_editor_running` | `AST-F22`, D11 | `registre-cuisson-import` |
| `reimport_keeps_manual_values` | EX-40 | `registre-cuisson-import` |
| `failed_reimport_changes_nothing` | EX-40 | `registre-cuisson-import` |
| `editor_runs_no_import_step` | D2 | `registre-cuisson-import` |
| `fbx_import_matches_reference_scenes` | `fbx-rs` rend les scènes publiques de référence (nœuds, maillages, peaux, animations) ; écart publié (R-10) | `registre-cuisson-import` |
| `shader_service_uses_common_watch` | le service des shaders reçoit ses sources par `watch.subscribe`, sans `notify` à lui | `registre-cuisson-raccord-shaders` |
| `shader_jobs_live_in_store` | un travail de shader compilé une fois se retrouve par `cook.store.lookup`, depuis la cuisson comme depuis le service | `registre-cuisson-raccord-shaders` |
| `macos_safety_scan_is_bounded` | DEC-295 (2) : passage périodique sur les racines FSEvents, au plus `watch.safety_scan_files_per_s` | `registre-cuisson-surveillance` |
| `preview_uses_fixed_mode` | l'aperçu N0 n'a aucun choix de mode par modèle d'erreur (§8 de la tête, brevets) | `registre-cuisson-textures` |
| `streamed_mips_are_tile_ordered` | un mip diffusé est rangé tuile après tuile en étendues de 1 à 4 tuiles (≤ 256 Kio décodés, F-6), chacune décodable seule (partie 014, §3.43.1) | `registre-cuisson-textures` |
| `sequential_document_keys_spread` | 10⁵ `DocumentKey` d'une même session : sondage moyen ≤ 2 dans la table de recherche (partie 013, §3.31) | `registre-cuisson-format` |
| `shared_read_dir_is_consulted` | une sortie présente dans `cook.store.shared_read_dir` est servie sans être refaite | `registre-cuisson-actions` |
| `container_header_offsets_match_table` | décalages de l'en-tête, des sections, de `ExtentEntry` et de l'index : ceux des tables de ce design | `registre-cuisson-format` |
| `collection_name_has_one_writer` | seul le service écrit le nom et le fichier d'une collection | `registre-cuisson-editeur` |
| `simplifier_setting_recooks_only_its_meshes` | brief P4 | `registre-cuisson-maillages` |
| `triangulated_source_kept_for_export` | brief P4 | `registre-cuisson-maillages` |
| `unchanged_scene_chunks_served_from_store` | cuisson par tranches | `registre-cuisson-scenes` |
| `generated_packages_get_derived_ids` | D12 | `registre-cuisson-scenes` |
| `first_sound_chunk_inline_by_default` | DEC-329 | `registre-cuisson-sons-polices-textes` |
| `cooked_text_holds_no_source_string` | `AST-F23` | `registre-cuisson-sons-polices-textes` |
| `missing_parent_fails_cook` | `AST-F25` (sorte d'essai ; le cuiseur des matières l'emploiera) | `registre-cuisson-sons-polices-textes` |
| `cook_link_allocates_nothing` | C-2 | `registre-cuisson-rechargement` |
| `same_output_never_reloads` | `006-…` §9 | `registre-cuisson-rechargement` |
| `disabled_cook_link_costs_nothing` | DEC-101 | `registre-cuisson-rechargement` |
| `thumbnail_follows_output_hash` | DEC-328 | `registre-cuisson-vignettes` |
| `browser_query_off_ui_thread` | EX-30, `AST-F17` | `registre-cuisson-editeur` |
| `drop_refused_before_drop` | EX-32 | `registre-cuisson-editeur` |
| `every_setting_has_an_effect` | une ligne par réglage de la partie 015 | chaque lot, pour ses réglages |

**Exemple exécutable** : `examples/p4-assets` (brief) — importer, cuire, monter, charger, modifier la
source, voir le rechargement, le tout par commandes ; ce design en livre la moitié « cuisson » (lot
`registre-cuisson-exemple`), 017 la moitié « chargement ».

**Module au choix** : `disabled_cook_link_costs_nothing` ; taille d'un jeu livré avec et sans `cook_link`
(il est absent d'un jeu livré : contrôle `dev.shipped_build.check`).

### 12.3 Fiches des bancs neufs

Chaque fiche dit les données, le protocole et ce qui est publié. Les résultats vivent sous
`bench/<banc>/resultats/` avec machine, commande et commit (DEC-131 : un résultat remplacé est effacé).

| Banc | Données | Protocole | Publié |
|------|---------|-----------|--------|
| `bench/cuisson-vide` | projets synthétiques tirés par graine : 4 000, 32 000 et 10⁶ assets ; mélange de sortes (60 % textures, 30 % maillages, 10 % scènes) ; sorties factices de même taille que des vraies | (1) cuisson complète ; (2) programme chaud : `cook.run` sans changement, 5 fois ; (3) programme froid : arrêt, relance, `cook.run` ; (4) idem avec 1, 10, 100 sources changées | temps médian, 90e centile, actions lancées, octets lus ; pente selon le nombre d'assets ; écart aux chiffres d'Epic, dit « autre machine » |
| `bench/cuisson-coupure-precoce` | un glTF de 10 maillages et 10 textures ; une scène qui le cite | changements : commentaire, réglage sans effet, réglage avec effet, pixel d'une texture | actions rejouées par changement, par pas |
| `bench/cook-incremental` | texture 4K, maillage de 10⁶ triangles, scène de 10⁵ objets | modifier la source (outil scripté) ; temps jusqu'à `cook.package_written` par niveau ; puis jusqu'à `stream.reloaded` dans l'éditeur | temps par niveau ; comparaison au même projet dans l'app de référence (même machine, même source) |
| `bench/cmp-cuisson` | scène de comparaison de P3 (CMP-2) | cuisson complète, magasin vide, tous les cœurs ; même scène dans l'app de référence, cuisson complète | temps total, temps par sorte, pic mémoire ; plancher et cible |
| `bench/cuisson-reproductibilite` | l'exemple `p4-assets` et la scène de comparaison | `cook.verify` à échantillon 1,0 ; cuisson sur M2 Max et sur la machine x86-64 de la CI ; `cook.compare` | taux d'identité par sorte et par pas ; premier écart nommé |
| `bench/cuisson-cache` | une branche de 50 commits de l'exemple | la CI remplit ; une machine neuve ouvre le projet avec et sans cache ; BLAKE3 contre SHA-256 sur 1 Gio ; clonage contre copie ; FastCDC sur deux versions d'une texture finale | taux de succès, temps de première ouverture, débits ; verdict sur FastCDC |
| `bench/encodeurs-textures` | 32 textures publiques sous licence admise (photos, normales, masques, interface) | chaque encodeur, chaque niveau, 1 et N fils ; FLIP, PSNR ; taille après zstd avec et sans préparation ; identité ARM contre x86-64 ; délai N0 sur Metal | tables par encodeur et par usage ; choix du BC7 final |
| `bench/import-isole` | 10² et 10³ fichiers (glTF, FBX, PNG, JPEG) publics | import par `import.files` pendant que l'éditeur tourne une vue animée à sa cadence ; un importeur tué au milieu | images de l'éditeur au-delà de la cible ; temps total ; choix du lecteur PNG |
| `bench/balayage-demarrage` | arbres synthétiques de 10⁵ et 10⁶ fichiers, plus un dossier de 10⁶ fichiers | balayage à 1, 2, 4, 8, 16 fils, cache du système chaud et vidé | temps, CPU noyau ; règle de `scan.threads` ; verdict sur `getattrlistbulk` |
| `bench/surveillance-pertes` | extraction d'une archive de 10⁵ fichiers dans une racine surveillée ; partage SMB ; dossier protégé (machine propre) | compter les relectures, comparer l'index final au disque ; mesurer la latence d'un événement | changements manqués (cible 0) ; latence ; réponses aux points à vérifier des parties 011 et 014, levées par ce banc du lot registre-cuisson-surveillance |
| `bench/date-taille-meme-seconde` | un fichier réécrit à la même taille 10⁴ fois, à intervalles de 0 à 2 s | relevés avec et sans la règle ; APFS, ext4, NTFS, exFAT | faux « inchangé » (cible 0 avec la règle) |
| `bench/index-assets` | index synthétique de 10⁶ entrées | ouverture, requêtes par sorte, par dossier, qualifiées ; ajout de 10⁴ entrées ; instantané + journal contre `redb` | temps, mémoire ; choix de `registry.store` |
| `bench/cuisson-formats` | scènes résolues de 10³ à 10⁶ objets | écrire et lire chaque format ; validation `rkyv` comprise | octets, temps d'écriture et de lecture ; choix du format cuit |
| `bench/validation-assets` | projets synthétiques tirés par graine, 10⁴ et 10⁵ assets ; 20 règles d'essai (taille, nom, parent, champ requis) | (1) `asset.validate {scope: project}` à magasin vide ; (2) même commande sans changement ; (3) une règle changée ; (4) pendant que l'éditeur tourne une vue animée | temps, actions lancées, images de l'éditeur au-delà de la cible |
| `bench/import-alembic` | un cache de géométrie public d'environ 2 Gio (topologie constante), un groom public (courbes), sous licence admise | `import.files` de chaque cas ; `skinned` à 16, 32, 64 os ; même fichier dans l'app de référence | temps, pic mémoire, erreur en mm de `skinned`, images de l'éditeur au-delà de la cible |

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | À quoi | Coût | Décision demandée |
|-------|--------|------|-------------------|
| Historique de FSEvents et journal NTFS non lus | EX-43 les permet en accélérateur | aucun mesuré ; le programme vivant et le passage périodique (partie 011, §3.15) rattrapent | si `bench/balayage-demarrage` manque sa cible, un lot les ajoute par une précision de ce texte |
| `getattrlistbulk` non employé dans la première version | état de l'art (`006-…` §4) | 38 à 42 % de CPU de balayage (bancs tiers) | crate-frontière seulement si le banc montre un gain au-delà du bruit |
| Codeur Opus et autres codecs de son | T-AUD-5 MUST de P4, « segments au cook » | la sorte `sound` écrit du PCM jusqu'au cuiseur de l'audio | le design audio (P6) |
| Une sorte `tolerant` | DEC-328 (identité d'une machine à l'autre) | cache local seulement pour elle | publiée, avec son plan ; aucune n'est prévue parmi les sortes de ce design ; l'ASTC final le devient si R-3 se vérifie |
| ASTC avec RDO depuis un commit, pas une version publiée | stack : des versions publiées | une source épinglée | **décidé** : DEC-344 |

### 13.2 Risques

| Id | Risque | Moyen de le lever |
|----|--------|-------------------|
| R-1 | `notify` 9.0.0 ne remonte pas tous les drapeaux de perte de FSEvents | essai sur la machine de mesure en saturant la file ; notre file pleine et toute erreur de `notify` ouvrent déjà un balayage borné ; sinon, une précision de ce texte demande une lecture de FSEvents à nous (crate-frontière) |
| R-2 | les objets ISPC précompilés d'`intel_tex_2` manquent pour une architecture (ARM64 sous Windows, Linux ARM64) | l'encodeur est bloqué et dit sur cette architecture ; la CI de cette architecture cuit pour elle ; `bc7e` compilé par `ispc` en repli si le banc le prend |
| R-3 | astcenc avec LZ-RDO n'est pas identique à l'octet entre fils ou architectures (passes « par morceaux indépendants » avec histoires tirées au hasard, d'après son auteur) | `bench/encodeurs-textures` le mesure ; s'il ne l'est pas, la sorte passe `tolerant` pour l'ASTC final (écart publié) et la question revient |
| R-4 | passer les entrées par fichiers du magasin coûte plus que la mémoire partagée pour de petites actions | `bench/cuisson-vide` et `bench/cmp-cuisson` publient le coût par action ; si besoin, les petites sorties voyagent dans l'enveloppe du transport (précision de ce texte) |
| R-5 | changer un commentaire d'un cuiseur recuit toute sa sorte (empreinte du code) | coupure précoce dès la première sortie égale ; le coût est publié par `bench/cook-incremental` |
| R-7 | l'aperçu à mode fixe sur la carte est trop pauvre pour juger une matière | l'aperçu n'est qu'un aperçu, remplacé par N1 ; le banc publie l'écart |
| R-8 | le type de volume sous Windows (réseau ou local) ne se lit pas sans appel natif | repli : un chemin UNC est réseau, une lettre est locale ; dit au statut ; une crate-frontière si le banc montre des faux « local » |
| R-9 | `t3dd_geometry` appelle une fonction transcendante de la bibliothèque standard | vérifié au lot `registre-cuisson-maillages` ; sinon, demande à son design |
| R-12 | le lecteur Alembic à nous lit mal un fichier exporté par un outil peu courant | `alembic_import_matches_reference_tool` sur un corpus public de plusieurs outils ; l'écart est publié ; la bibliothèque C++ reste l'oracle |
| R-13 | une règle de validation du projet lit hors de `CookInputs` (fichier, réseau) | impossible par le contrat : le travailleur hermétique (§3.22) refuse ; l'essai `rule_reads_only_cook_inputs` le prouve |
| R-10 | `fbx-rs` (0.1.4, jeune) lit mal un fichier qu'ufbx lit bien | `fbx_import_matches_reference_scenes` sur un corpus public ; l'écart est publié ; si le banc montre un manque, la question revient au mainteneur avec la mesure (DEC-083 : une voie sans `unsafe` d'abord) |
| R-11 | un brevet du RDO (US 2024/0378756) couvre la voie de `bc7enc_rdo` ou d'astc-encoder | lecture des revendications par le conseil avant les lots des encodeurs (§8 de la tête, « Brevets cherchés ») ; repli : RDO éteint par défaut, dit au rapport |

### 13.3 Ce que ce design demande aux autres designs

Voir la partie 009, §2.8 (017, shaders, scène, éditeur, workspace, `t3dd_project`, interface en jeu,
designs de P5, P6 et P8). S'y ajoutent, pour l'agent qui conduit :

| Fichier | Demande |
|---------|---------|
| `tools/crates.tsv` | **rien à l'agent qui conduit** : DEC-226 donne la ligne d'une crate au lot qui la crée ; `registre-cuisson-encodeurs-natifs` écrit celle de `t3dd_texture_encode_bridge` (couche 5) et régénère la carte des crates dans le même commit ; les lots qui écrivent les premiers fichiers de `t3dd_asset`, `t3dd_cook`, `t3dd_import` (`registre-cuisson-format`, `registre-cuisson-service`, `registre-cuisson-import`) mettent à jour la colonne design de leur crate vers la tête de ce design, et `registre-cuisson-service` la description de `t3dd_cook` : « Cook service, content-addressed actions, team cache, packaging, hot reload orchestration » |
| `tools/frontieres-autorisees.txt` | une ligne neuve (`t3dd_texture_encode_bridge`), dossier fait (§10 de la tête), écrite par l'agent qui conduit seul (DEC-086) |
| contrôle de conformité | la règle d'hermétisme des cuiseurs (partie 009, §2.8) |
| CI | une étape `cook-verify` (cuisson vérifiée de l'exemple, chaque nuit, sur ARM et x86-64, `cook.compare`) ; une étape `asset-validate` (`asset.validate {scope: project, fail_on: error}` sur l'exemple, à chaque lot) |

### 13.4 Questions pour le mainteneur

Aucune ne reste. DEC-344 a tranché les cinq questions du brouillon : C et C++ compilés par `cc` dans
leur crate-frontière ; `compress_to` fourni par 017 (option `encode`) ; astc-encoder épinglé au commit
qui porte le RDO ; textures HDR en BC6H et en ASTC HDR ; programme de cuisson actif 30 minutes après la
fermeture de l'éditeur, réglable. Les avis du conseil en brevets (§8 de la tête) ne sont pas des
questions au mainteneur : ils gardent les lots nommés (§14.5).

### 13.5 Ce qui n'a pas pu être vérifié

- Aucun chiffre n'est mesuré sur ce moteur ; les chiffres d'Epic viennent d'une transcription automatique
  (`004-…` §1.1).
- Les drapeaux de perte de FSEvents à travers `notify` 9.0.0 (R-1).
- La livraison d'événements FSEvents pour un dossier protégé sans consentement, et sur un partage SMB.
- L'identité à l'octet d'astc-encoder avec LZ-RDO (R-3) ; la présence des objets ISPC d'`intel_tex_2`
  pour chaque architecture (R-2).
- La chaîne complète des licences d'`exr`, `openusd`, `rkyv`, `ddsfile`, `hyper` : lue au niveau de la
  crate ; `cargo deny` au lot.
- L'absence de fonctions transcendantes dans `t3dd_geometry` (R-9).
- La forme de la tuile éparse standard de l'ASTC 6×6 sous Vulkan et Metal (partie 014, §3.43.1).
- La portée exacte des revendications des brevets du §8 de la tête : lue en mots simples, à confirmer par le conseil.

## 14. Découpage en lots

Chaque lot vit dans son arbre et sur sa branche (DEC-062) ; un fichier n'a qu'un lot propriétaire ;
un dossier `**` d'un lot ne contient aucun fichier d'un autre. `A` = `crates/t3dd_asset`,
`C` = `crates/t3dd_cook`, `I` = `crates/t3dd_import`, `E` = `crates/t3dd_editor`,
`S` = `crates/t3dd_shader_build`. **`tools/` n'est écrit que par l'agent qui conduit**, sauf la ligne
de `tools/crates.tsv` d'une crate, écrite par le lot qui la crée ou en écrit les premiers fichiers
(DEC-226) ; un lot **demande** sa ligne de `tools/frontieres-autorisees.txt` dans son rapport.

### 14.0 Les fichiers à lignes partagées

Quelques fichiers reçoivent une ligne de plusieurs lots (une dépendance, une ligne `mod`). Chacun a **un
lot propriétaire**, qui le crée ; un autre lot n'y ajoute que **sa ligne**, nommée ci-dessous, par
exception dite à son départ et relue par la conformité (la forme que le design des shaders emploie
pour `xtask/Cargo.toml`). Des lots parallèles peuvent ajouter chacun leur ligne au même fichier : chaque
ligne a sa place réservée (dépendances et lignes `mod` triées par nom), le lot qui fusionne le second
rebase sur `develop` et garde les deux lignes, et la conformité vérifie qu'aucune autre ligne n'a changé.

| Fichier | Propriétaire (crée) | Lignes ajoutées par d'autres lots |
|---------|---------------------|-----------------------------------|
| `C/Cargo.toml` | `registre-cuisson-service` | une ligne de dépendance par lot qui en ajoute une : `redb` (`registre-cuisson-identite-et-index`), `notify`, `file-id` (`registre-cuisson-surveillance`), `reflink-copy` (`registre-cuisson-actions`), `hyper` et `[[bin]] t3dd-cook-cache` (`registre-cuisson-cache-equipe`), `t3dd_texture_encode_bridge` et `t3dd_gpu` sous `preview_gpu` (`registre-cuisson-textures`), `t3dd_geometry` (`registre-cuisson-maillages`), `t3dd_scene` (`registre-cuisson-scenes`) |
| `C/src/lib.rs` | `registre-cuisson-service` | une ligne `mod` par lot pour son dossier (`identity`, `registry`, `view`, `collections`, `watch`, `scan`, `planner`, `store`, `workers`, `kinds`, `verify`, `team_cache`, `release`, `devtable`, `import`, `link`, `thumbs`, `validate`, `skin_decompose`) |
| `C/src/settings/mod.rs`, `C/src/commands/mod.rs` | `registre-cuisson-service` | une ligne `mod` par lot pour son fichier de réglages et de commandes |
| `C/src/kinds/mod.rs` | `registre-cuisson-actions` (la table des sortes du programme) | une ligne `mod` et une ligne d'enregistrement par lot de sorte (`texture`, `mesh`, `scene`, `sound`, `font`, `text_table`, `request_trace`, `geometry_cache`, `hair_curves`) |
| `I/Cargo.toml`, `I/src/lib.rs`, `I/src/translators/mod.rs` | `registre-cuisson-import` | `I/Cargo.toml` (`vdb-rs`) et `I/src/translators/mod.rs` (`mod particles_json;`, `mod vdb;` et leur enregistrement) : lot `particules-caches` de 026 (R-PTC-8, partie 009 §2.13) ; `I/src/translators/mod.rs` (`mod alembic;` et son enregistrement) : lot `registre-cuisson-import-alembic` |
| `E/Cargo.toml` | (lots de l'éditeur, P3) | `t3dd_cook` sous l'option `view` : une ligne, par `registre-cuisson-vignettes` (le premier lot de ce design qui touche l'éditeur) |
| `E/src/lib.rs` et `E/src/panels/mod.rs` | (lots de l'éditeur, P3) | `mod thumbnails;` (`registre-cuisson-vignettes`) ; `mod browser_source;` et `mod cooking;` (`registre-cuisson-editeur`) ; `mod validation;` (`registre-cuisson-validation`) |
| `E/src/panels.rs` | (lots de l'éditeur, P3) | la ligne qui branche la source `asset` du navigateur (`registre-cuisson-editeur`) |
| `crates/t3dd_project/src/create.rs` | (lots de P1) | la ligne des motifs de `.gitattributes` (`registre-cuisson-identite-et-index`) |
| `examples/p4-assets/Cargo.toml`, `examples/p4-assets/src/main.rs` | celui des lots `stream-exemple` (017) et `registre-cuisson-exemple` qui part le premier, et crée l'exemple | `mod cooking;` et la dépendance `t3dd_cook` sous `link` (`registre-cuisson-exemple`) ; `mod loading;` (017) |
| `S/Cargo.toml` | (lot du service de compilation de 013) | retrait de la dépendance `notify` de l'option `service` (`registre-cuisson-raccord-shaders`) |

### 14.1 Les lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `registre-cuisson-format` | identités de paquet, réexports (`AssetHandle`, `BlockCodec`, `Conditioning`), conversion avec `DocumentKey`, table des sortes et emplacement de la moitié runtime, contrat `CookKind` et ses types, conteneur (lecture, écriture sous `write`), transformation de préparation et ses vecteurs, registre embarqué, fichiers de langue | `A/**` hors de `A/src/rules/**` (dont `A/tests/data/conditioning/**`), `bench/cuisson-formats/**` | designs validés de P1 et P2 ; lot `io-socle` de 017 (qui déclare `BlockCodec` et `Conditioning` dans `t3dd_io`) ; lot `p4-espace-de-travail` de 017 (seul propriétaire du `Cargo.toml` racine, qui y écrit aussi les clés de ce design, partie 009 §2.8) | essais du lot ; `bench/cuisson-formats` publié |
| `registre-cuisson-service` | programme `t3dd-cook`, verrou, transport, travaux longs, arrêt | `C/Cargo.toml`, `C/src/lib.rs`, `C/src/main.rs`, `C/src/service/**`, `C/src/settings/mod.rs`, `C/src/settings/service.rs`, `C/src/commands/mod.rs`, `C/src/commands/service.rs`, `C/tests/service/**` | `registre-cuisson-format` ; `core-lancements-ponctuels` (`t3dd_process_transport`) | `one_service_per_project`, `idle_service_does_no_work` |
| `registre-cuisson-identite-et-index` | fichier d'identité, index, persistance, vues, requêtes, collections (seul écrivain), résolution des documents ; motifs de `project.create` | `C/src/identity/**`, `C/src/registry/**`, `C/src/view/**`, `C/src/collections/**`, `C/src/settings/registry.rs`, `C/src/commands/asset.rs`, `C/tests/registry/**`, `bench/index-assets/**` ; ses lignes du §14.0 | `registre-cuisson-service` | essais du lot ; `bench/index-assets` publié |
| `registre-cuisson-surveillance` | balayage, règle de la même seconde, surveillance par plateforme, passages périodiques bornés (macOS, Linux, Windows), accalmie, fin d'écriture, dossiers protégés, volumes réseau, abonnements (`watch.subscribe`) | `C/src/watch/**`, `C/src/scan/**`, `C/src/settings/watch.rs`, `C/src/commands/watch.rs`, `C/tests/watch/**`, `bench/balayage-demarrage/**`, `bench/surveillance-pertes/**`, `bench/date-taille-meme-seconde/**` | `registre-cuisson-identite-et-index` | essais ; trois bancs publiés ; R-1 tranché |
| `registre-cuisson-actions` | actions, clés, empreintes calculées (script de build), traces, suspension, coupure précoce, révisions, durabilité, travailleurs, magasin, éviction, commandes du magasin (`lookup`, `stage`, `commit`), `cook.why`, `cook.request` | `C/build.rs`, `C/src/planner/**`, `C/src/store/**`, `C/src/workers/**`, `C/src/kinds/mod.rs`, `C/src/settings/cook.rs`, `C/src/commands/cook.rs`, `C/tests/planner/**`, `bench/cuisson-vide/**`, `bench/cuisson-coupure-precoce/**` | `registre-cuisson-identite-et-index` | essais ; deux bancs publiés |
| `registre-cuisson-raccord-shaders` | le service des shaders passe par `watch.subscribe` et range ses travaux dans le magasin ; retrait de ses trois réglages de surveillance et de sa dépendance `notify` ; `shader_build.job_cache.dir` remplacé par le magasin, son dossier partagé en lecture par `cook.store.shared_read_dir` | dans `t3dd_shader_build` : le fichier de la surveillance du service et celui du cache des travaux (`S/src/service/watch.rs`, `S/src/job_cache.rs`, ou les fichiers qui portent ces deux rôles au moment du lot, nommés à son départ), `S/tests/common_watch.rs` ; sa ligne du §14.0 ; la précision aux §3.11 et §3.12 de `013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md` | `registre-cuisson-surveillance`, `registre-cuisson-actions` ; le lot du service de compilation de 013 fusionné | `shader_service_uses_common_watch`, `shader_jobs_live_in_store` ; `bench/shader-rechargement` (013) ne recule pas au-delà du bruit |
| `registre-cuisson-livraison` | clôtures, composantes, ordre, compression (`compress_to` de 017), dictionnaires, chiffrement, signature, table de développement, manifeste, paquet de démarrage, étendues témoin, rapport | `C/src/release/**`, `C/src/devtable/**`, `C/src/settings/release.rs`, `C/src/commands/release.rs`, `C/tests/release/**`, `bench/cmp-cuisson/**` | `registre-cuisson-actions` ; lot `io-zstd-c` de 017 (`compress_to`, DEC-344) | essais ; `bench/cmp-cuisson` publié |
| `registre-cuisson-reproductibilite` | mode vérifié, comparaison des manifestes, contrôle et scellé de la livraison | `C/src/verify/**`, `C/src/commands/verify.rs`, `C/tests/verify/**`, `bench/cuisson-reproductibilite/**` ; demande l'étape `cook-verify` de la CI | `registre-cuisson-livraison` (les manifestes de `cook.release` que `cook.release.seal` compare) | essais ; taux d'identité publié |
| `registre-cuisson-cache-equipe` | client, serveur `t3dd-cook-cache`, signature, politique, coupure du magasin lent | `C/src/team_cache/**`, `C/src/bin/cook_cache.rs`, `C/src/settings/team_cache.rs`, `C/src/commands/team_cache.rs`, `C/tests/team_cache/**`, `bench/cuisson-cache/**` | `registre-cuisson-reproductibilite` | essais ; banc publié |
| `registre-cuisson-encodeurs-natifs` | crate-frontière des encodeurs, compilée par `cc` (DEC-344) | `crates/t3dd_texture_encode_bridge/**`, sa ligne de `tools/crates.tsv` (DEC-226) ; **demande** sa ligne de `tools/frontieres-autorisees.txt` | avis du conseil sur R-11 | `encoders_identical_across_threads` ; R-2, R-3 tranchés au banc |
| `registre-cuisson-textures` | sorte `texture` : trois niveaux, aperçu à mode fixe sur la carte (shader Slang à nous), mips, disposition en tuiles, formats par profil, HDR, préparation choisie par étendue | `C/src/kinds/texture/**`, `C/shaders/texture_preview.slang`, `C/src/settings/texture.rs`, `C/tests/texture/**`, `bench/encodeurs-textures/**` | `registre-cuisson-actions`, `registre-cuisson-encodeurs-natifs` | essais ; banc publié |
| `registre-cuisson-import` | programme `t3dd-import`, tous les traducteurs (FBX par `fbx-rs`) sauf Alembic, graphe neutre, recette, étapes, réimport, réserve d'importeurs | `I/**` hors de `I/src/translators/alembic/**` et `I/tests/alembic/**` ; `C/src/import/**`, `C/src/settings/import.rs`, `C/src/commands/import.rs`, `C/tests/import/**`, `bench/import-isole/**` | `registre-cuisson-actions` | essais ; `bench/import-isole` publié |
| `registre-cuisson-maillages` | sorte `mesh` par `t3dd_geometry` ; sources triangulées gardées | `C/src/kinds/mesh/**`, `C/tests/mesh/**` | `registre-cuisson-import` | essais |
| `registre-cuisson-scenes` | sorte `scene` (forme résolue, tranches, format choisi par banc), paquets générés ; précision du texte de `006-scenes-et-sauvegarde` | `C/src/kinds/scene/**`, `C/tests/scene/**` ; la précision dans `006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md`, §3.10 | `registre-cuisson-actions`, `registre-cuisson-format` (`bench/cuisson-formats`) | essais |
| `registre-cuisson-sons-polices-textes` | sortes `sound`, `font`, `text_table`, `request_trace` ; sorte d'essai du parent manquant | `C/src/kinds/sound/**`, `C/src/kinds/font/**`, `C/src/kinds/text_table/**`, `C/src/kinds/request_trace/**`, `C/tests/kinds_misc/**` | `registre-cuisson-import` | essais |
| `registre-cuisson-banc-recuisson` | le banc du brief : recuisson d'une texture, d'un maillage, d'une scène | `bench/cook-incremental/**` | `registre-cuisson-textures`, `registre-cuisson-maillages`, `registre-cuisson-scenes` | `bench/cook-incremental` publié, seuil du §12.1 |
| `registre-cuisson-rechargement` | module `cook_link` : événements, fusion, remontage de la table, `stream.replace`, cuisson à la volée | `C/src/link/**`, `C/src/settings/link.rs`, `C/src/commands/link.rs`, `C/tests/link/**` | `registre-cuisson-livraison` ; lot `stream-remplacement` de 017 | essais ; `bench/rechargement` (017) publié avec ce lot |
| `registre-cuisson-vignettes` | cache de vignettes, action `thumbnail`, vue hors écran de l'éditeur | `C/src/thumbs/**`, `C/src/commands/thumb.rs`, `C/tests/thumbs/**`, `E/src/thumbnails/**` ; ses lignes du §14.0 | `registre-cuisson-textures` | `thumbnail_follows_output_hash` |
| `registre-cuisson-editeur` | source `asset` du navigateur, recherche, collections (par les commandes du service), dépôt, panneau « Cuisson », lignes d'inspecteur ; précision du texte de `009-editeur` | `E/src/browser_source/**`, `E/src/panels/cooking/**`, `E/tests/cooking/**` ; ses lignes du §14.0 ; la précision dans `009-editeur/011-editeur-surface-de-commande.md` | `registre-cuisson-identite-et-index`, `registre-cuisson-vignettes` | parité des commandes (C-8) ; `browser_query_off_ui_thread`, `drop_refused_before_drop`, `collection_name_has_one_writer` |
| `registre-cuisson-validation` | contrat `AssetRule`, action de validation, quatre moments, gravités, exceptions par asset, commandes `asset.validate.*`, panneau des problèmes | `A/src/rules/**` (et sa ligne `mod rules` de `A/src/lib.rs`), `C/src/validate/**`, `C/src/settings/validate.rs`, `C/src/commands/validate.rs`, `C/tests/validate/**`, `E/src/panels/validation/**`, `bench/validation-assets/**` ; lignes `mod` du §14.0 (`C/src/lib.rs`, `C/src/settings/mod.rs`, `C/src/commands/mod.rs`, `E/src/panels/mod.rs`) ; demande l'étape `asset-validate` de la CI | `registre-cuisson-actions`, `registre-cuisson-livraison` (refus à la livraison), `registre-cuisson-editeur` | `unchanged_asset_is_not_revalidated`, `changed_rule_revalidates_its_kinds_only`, `waiver_needs_a_reason`, `rule_reads_only_cook_inputs`, `save_never_waits_for_validation` ; banc publié |
| `registre-cuisson-import-alembic` | lecteur Ogawa à nous, schémas, lecture par plages, quatre façons d'importer, pas `skin_decompose`, sortes `geometry_cache` et `hair_curves` à données brutes | `I/src/translators/alembic/**`, `C/src/kinds/geometry_cache/**`, `C/src/kinds/hair_curves/**`, `C/src/skin_decompose/**`, `I/tests/alembic/**`, `bench/import-alembic/**` ; lignes `mod` et d'enregistrement de `I/src/translators/mod.rs` et `C/src/kinds/mod.rs` ; ligne `mod skin_decompose` de `C/src/lib.rs` ; la déclaration du pas `skin_decompose` dans le module de la sorte `mesh` (ligne partagée, relue par `registre-cuisson-maillages`) | `registre-cuisson-import`, `registre-cuisson-maillages` | `alembic_import_matches_reference_tool`, `alembic_reads_by_ranges`, `hdf5_alembic_refused_with_code` ; banc publié |
| `registre-cuisson-exemple` | moitié cuisson de `examples/p4-assets` | `examples/p4-assets/src/cooking.rs`, `examples/p4-assets/tests/cooking.rs` ; ses lignes du §14.0 | `registre-cuisson-rechargement` | l'exemple se pilote au terminal |

Ordre conseillé : `registre-cuisson-format` → `registre-cuisson-service` →
`registre-cuisson-identite-et-index` → (`registre-cuisson-surveillance`, `registre-cuisson-actions`
en parallèle) → (`registre-cuisson-raccord-shaders`, `registre-cuisson-livraison`,
`registre-cuisson-import`, `registre-cuisson-encodeurs-natifs`, `registre-cuisson-scenes` en
parallèle) → `registre-cuisson-reproductibilite` (après la livraison, dont il compare les manifestes)
→ les sortes, le cache d'équipe, les vignettes → `registre-cuisson-banc-recuisson` (après les
textures, les maillages et les scènes) → `registre-cuisson-rechargement`, `registre-cuisson-editeur` →
`registre-cuisson-exemple`.

### 14.2 Quel lot livre quelle commande

Chaque commande de la partie 015 a un seul lot, qui écrit sa déclaration dans son fichier de commandes
et son essai de parité.

| Lot | Commandes |
|-----|-----------|
| `registre-cuisson-service` | `cook.service.status`, `cook.service.stop`, `cook.paths.get`, `cook.path.force` |
| `registre-cuisson-identite-et-index` | `asset.get`, `asset.list`, `asset.find`, `asset.deps`, `asset.referrers`, `asset.orphans.list`, `asset.snapshot.get`, `asset.create`, `asset.rename`, `asset.move`, `asset.delete`, `asset.restore`, `asset.identity.renew`, `asset.ids.check`, `asset.collection.*` (`create`, `rename`, `delete`, `add`, `remove`, `set_query`, `get`, `list`) |
| `registre-cuisson-surveillance` | `asset.scan`, `watch.status`, `watch.subscribe`, `watch.rescan`, `watch.pending.list` |
| `registre-cuisson-actions` | `cook.status`, `cook.plan`, `cook.run`, `cook.request`, `cook.why`, `cook.output.get`, `cook.store.status`, `cook.store.evict`, `cook.store.clear`, `cook.store.lookup`, `cook.store.stage`, `cook.store.commit`, `cook.session.export` |
| `registre-cuisson-livraison` | `cook.release`, `cook.release.report`, `cook.report` |
| `registre-cuisson-reproductibilite` | `cook.verify`, `cook.compare`, `cook.release.control`, `cook.release.seal` |
| `registre-cuisson-cache-equipe` | `cook.team_cache.status`, `cook.team_cache.push` |
| `registre-cuisson-import` | `import.importers.list`, `import.can_accept`, `import.files`, `import.reimport`, `import.recipe.get`, `import.recipe.set`, `import.graph.get` |
| `registre-cuisson-vignettes` | `thumb.get`, `thumb.put`, `thumb.request` |
| `registre-cuisson-rechargement` | `cook_link.status` |
| `registre-cuisson-validation` | `asset.validate`, `asset.validate.rules`, `asset.validate.report`, `asset.validate.waive`, `asset.validate.unwaive` |

### 14.3 Quel lot déclare quels réglages

| Lot | Réglages |
|-----|----------|
| `registre-cuisson-service` | `cook.service.*`, `cook.thread_class`, `cook.workers.*`, `cook.editor_reserved_cores` |
| `registre-cuisson-identite-et-index` | `registry.*`, `asset.find.batch` |
| `registre-cuisson-surveillance` | `scan.*`, `watch.*` |
| `registre-cuisson-actions` | `cook.store.*` |
| `registre-cuisson-reproductibilite` | `cook.verify.*`, `cook.release.require_control` |
| `registre-cuisson-cache-equipe` | `cook.team_cache.*`, `cook_cache.max_bytes`, `cook.release.team_cache` |
| `registre-cuisson-livraison` | `cook.release.*` (sauf ceux des autres lignes), `cook.pack.*` |
| `registre-cuisson-textures` | `cook.texture.*`, `cook.release.texture_level` |
| `registre-cuisson-import` | `import.*` (dont `import.recipe.<format>`, `import.image.usage_rules`), sauf `import.alembic.*` |
| `registre-cuisson-import-alembic` | `import.alembic.*` |
| `registre-cuisson-validation` | `asset.validate.*` |
| `registre-cuisson-scenes` | `cook.scene.*` |
| `registre-cuisson-sons-polices-textes` | `cook.sound.*`, `cook.font.*`, `cook.text.*` |
| `registre-cuisson-rechargement` | `cook_link.*` |
| `registre-cuisson-vignettes` | `thumb.size_px`, `editor.thumbnails.*` |

### 14.4 Écarts au brief

| Point du brief | Ce que fait ce design | Pourquoi |
|----------------|-----------------------|----------|
| « Designs à produire : `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` » | ce design en tient lieu, au format des dossiers de P1 ; les manifestes des trois crates nomment `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` : le lot `registre-cuisson-format` demande leur nouvelle colonne design | format des specs du dépôt (DEC-323) |
| simplificateur à nous, conçu dans `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` | déjà conçu et validé dans `014-rendu-de-la-scene` (`t3dd_geometry`) ; appelé ici | un seul endroit pour le commun (DEC-072) |
| le raccord de `t3dd_ui` par un texte validé de `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` | demandé à son design, qui est en brouillon : une précision de son texte suffit | DEC-322 : une précision s'écrit dans le texte du design |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` | tenu par 017 | partage du §2.5 de la partie 009 |

### 14.5 Ce qui attend un avis ou un autre lot

| Lot | Attend | Si l'attente dure |
|-----|--------|-------------------|
| `registre-cuisson-encodeurs-natifs` | ligne de `tools/frontieres-autorisees.txt` ; avis du conseil en brevets sur le RDO (R-11) | les sortes partent avec N0 et sans RDO ; dit au statut et au rapport |
| `registre-cuisson-raccord-shaders` | le lot du service de compilation de 013 fusionné | le service des shaders garde sa surveillance jusque-là ; la promesse de 013 est tenue au lot |
| `registre-cuisson-rechargement` | lot `stream-remplacement` de 017 fusionné | aucun rechargement à chaud ; la cuisson marche |
| `registre-cuisson-scenes` | `bench/cuisson-formats` | `rkyv` validé en défaut |
