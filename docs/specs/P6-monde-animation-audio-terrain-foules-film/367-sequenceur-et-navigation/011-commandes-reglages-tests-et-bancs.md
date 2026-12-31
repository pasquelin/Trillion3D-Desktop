# Séquenceur et film — 9. Surface de commande et réglages ; 12. Tests et bancs (partie 5)
Index : [Sommaire et validation](006-sequenceur-et-film-sommaire-et-validation.md)

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Toute action et tout état ; terminal, MCP et UTCP par le
registre unique de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`. Rien n'est accessible par la seule interface graphique.

**Domaines.** Le module `sequence` possède le domaine `sequence`. Le module `film` possède le domaine
`film` et reçoit le sous-domaine `render.job`, cédé par le module `render` (DEC-360 ; une ligne de
`CEDED_SUBDOMAINS`, `crates/t3dd_command/src/grammar.rs` ; demande au §13) : `T-FILM-11` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.7.1 nomment déjà `render.job.*`. Les verbes d'un travail (`job.status`, `job.wait`, `job.cancel`,
`job.pause`, `job.resume`, `job.list`) sont ceux de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : ce design n'en ajoute aucun.

### 9.1 Lectures

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `sequence.list` | `document?` | séquences connues, lecteurs de la scène, état de chacun | aucun | non | — |
| `sequence.status` | `player` | état, instant (et code temporel), vitesse, tours restants, version du plan, écritures réfléchies, genres inconnus, tours sautés, plans à l'antenne | aucun | non | — |
| `sequence.get` | `document` | frise, liaisons, pistes, sections, objets apportés | aucun | non | — |
| `sequence.fields` | `entity` | champs animables : type, défaut, bornes, unité, espace de couleur, sens (T3D EX-22) | aucun | non | — |
| `sequence.evaluate` | `document`, `at`, `fields?` | valeurs à l'instant, sans jouer ni écrire (« interrogation sans lecture ») | aucun | non | — |
| `sequence.events.list` | `document`, `from`, `to`, `direction` | événements de l'intervalle, dans l'ordre total (§3.6) | aucun | non | — |
| `sequence.views` | — | table des plans par vue (§3.8) | aucun | non | — |
| `render.job.plan` | arguments de `submit` | essai à blanc : avertissements, régimes d'état, encodeurs, espace disque, mémoire, cadence fille | aucun | non | — |
| `render.job.frames` | `job` | fiches : images valides, manquantes, fausses | aucun | non | — |
| `render.job.outputs` | `job` | fichiers produits, codec pris, recette | aucun | non | — |
| `film.encoders.list` | — | encodeurs du système : codec, profils, définition maximale, matériel ou logiciel, conteneur | aucun | non | — |
| `film.status` | — | hôtes `film` vivants, cartes, processus, mémoire, avertissements (pas de processus enfant, etc.) | aucun | non | — |

### 9.2 Transport (commandes de jeu datées, `play = input`, rejouées)

| Commande | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|----------|-----------|----------|-------|:---:|-----------------|
| `sequence.play` | `player`, `from?`, `speed?` | état | lance ou reprend | non | `sequence.started` |
| `sequence.pause` | `player` | état | tient la tête | non | `sequence.paused` |
| `sequence.stop` | `player`, `end_mode?` | état | arrête ; rend ou garde l'état d'avant | non | `sequence.stopped` |
| `sequence.seek` | `player`, `at` | instant | saut sans événement | non | `sequence.jumped` |
| `sequence.step` | `player`, `images` (signé) | instant | avance d'images entières, sans événement | non | `sequence.jumped` |
| `sequence.shuttle` | `player`, `speed` (signée) | état | lecture à vitesse variable, deux sens | non | — |
| `sequence.play_to` | `player`, `at` | instant | joue jusqu'à l'instant, émet le chemin | non | événements du chemin |
| `sequence.finish` | `player` | état | va à la fin, émet le chemin, puis tient ou rend ; aussi en pause | non | `sequence.finished` |
| `sequence.range.set` | `player`, `from`, `to` | plage | bornes de lecture | non | — |
| `sequence.speed.set` | `player`, `speed` (rapport) | vitesse | — | non | — |
| `sequence.shot.next`, `sequence.shot.previous` | `player` | plan | saut au plan voisin | non | `sequence.jumped` |
| `sequence.events.mute_until` | `player`, `at` | — | masque les clés jusqu'à l'instant | non | — |

### 9.3 Édition du document (commandes d'outil, transactions, annulables)

| Commande | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|----------|-----------|----------|-------|:---:|-----------------|
| `sequence.create` | `path`, `rate`, `start`, `end`, `working_scene?` | document | crée le document | non | `scene.changed` |
| `sequence.binding.add`, `.set`, `.remove` | `document`, `name`, `target`, `frame` | liaison | — | `remove` : oui (ses pistes partent) | `scene.changed` |
| `sequence.track.add`, `.remove` | `binding`, `component`, `field`, `kind` | piste | — | `remove` : oui | `scene.changed` |
| `sequence.key.set`, `.move`, `.remove` | `track`, `at`, `value`, `kind?`, `slopes?`, `handles?` | clé | une transaction ; un glissement fusionne (`absorb`) | `remove` : non (annulable) | `scene.changed` |
| `sequence.keys.scale`, `.flatten`, `.straighten`, `.reverse` | `keys`, paramètres | clés | réécrit des clés ; aucune unité persistante (§2.9) | non | `scene.changed` |
| `sequence.keys.reduce` | `keys`, `tolerance` | clés retirées | réduction de 019 §3.37 | non | `scene.changed` |
| `sequence.keys.bake` | `track`, `rate` | clés | échantillonne une piste | non | `scene.changed` |
| `sequence.buffer.store`, `.swap` | `tracks` | tampon | tampons de courbes de l'utilisateur, hors du document | non | — |
| `sequence.section.add`, `.set`, `.remove` | `track`, `genre`, `at`, `length`, `fields` | section | — | `remove` : non | `scene.changed` |
| `sequence.subsequence.add` | `track`, `document`, `at`, `offset`, `scale` | section | cycle refusé | non | `scene.changed` |
| `sequence.take.add`, `.set` | `section`, `document?`, `index?` | prise | version d'une sous-séquence | non | `scene.changed` |
| `sequence.shot.add` | `track`, `camera`, `at`, `length`, `view?`, `blend?` | section | — | non | `scene.changed` |
| `sequence.event.add`, `sequence.command.add` | `document`, `at`, `name` ou `line`, `payload?` | clé | — | non | `scene.changed` |
| `sequence.marker.add`, `.remove` | `document`, `at`, `name` | repère | — | non | `scene.changed` |
| `sequence.compile` | `document` | version du plan | force la compilation | non | `sequence.plan_swapped` |
| `sequence.preview.open`, `.close` | `document` | monde d'évaluation | naît ou meurt | non | — |
| `sequence.record.start`, `.stop` | `sources`, `document` | prise | compte à rebours, puis enregistrement | non | `sequence.recording` |
| `sequence.exchange.import_otio`, `.export_otio` | `path`, `document` | rapport (ce qui ne passe pas) | lit ou écrit un montage | `import` dans un document existant : oui | `scene.changed` |

### 9.4 Film

| Commande | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|----------|-----------|----------|-------|:---:|-----------------|
| `render.job.submit` | §3.10 | `JobId` | travail de fond reprenable | non (`replace = true` écrase des sorties : oui, confirmation) | `job.progress`, `render.job.stage`, `render.job.frame_written` |
| `render.job.refine` | `job`, `temporal`, `spatial` | `JobId` | ajoute des échantillons ; réécrit les sorties | oui (confirmation) | idem |
| `render.job.verify_frame` | `job`, `image` | égal ou écart (octets, FLIP) | refait l'image dans un processus neuf | non | `render.job.frame_verified` |
| `render.job.clean` | `job` | octets libérés | efface points de contrôle et fichiers de travail | oui | — |

Rien ne se cache : une action qui ne peut pas être exposée n'existe pas. L'éditeur n'appelle que ces
commandes (§9, « Dans l'éditeur », dans la tête).

### 9.5 Événements du domaine

| Événement | Sens |
|-----------|------|
| `sequence.started`, `.paused`, `.stopped`, `.finished` | transport |
| `sequence.jumped` | saut, avec les deux instants |
| `sequence.loops_skipped` | tours franchis au-delà de la borne, comptés |
| `sequence.write_overridden` | un champ piloté a été réécrit après la séquence |
| `sequence.net_corrected` | un client a sauté pour rejoindre le serveur |
| `sequence.asset_late` | un asset d'une section n'était pas résident à temps |
| `sequence.plan_swapped` | un plan neuf joue, tête gardée |
| `sequence.recording` | enregistrement : départ, fin, prise |
| `render.job.stage` | étape d'un travail (`prepare`, `state`, `images`, `audio`, `encode`, `finish`) |
| `render.job.frame_written` | une image et sa fiche sont écrites |
| `render.job.frame_verified` | résultat d'une vérification |
| `film.encoder_fallback` | un codec de repli choisi par la personne a été pris |

Les **événements d'une séquence** destinés au jeu (§3.6) ne sont pas des événements de commande : ce
sont des messages du monde (DEC-339). Un agent les lit par `sequence.events.list` ou en s'abonnant au
sujet `sequence.event` (marque `test`).

### 9.6 Deux appels, tels qu'un agent les écrit

Soumettre un film (réponse : un `JobId`, puis `job.progress`) :

```json
{ "command": "render.job.submit",
  "args": { "sequence": "6f1c0e5a9b2d4c7e8f00112233445566",
            "range": { "shots": ["sh010", "sh020"] },
            "rate": "24000/1001", "view": null, "size": [3840, 2160],
            "samples": { "temporal": 16, "spatial": 4 },
            "passes": ["rgba", "depth", "id.object"],
            "outputs": { "image": "exr", "video": "prores" },
            "dry_run": false } }
```

Lire l'état d'un lecteur :

```json
{ "command": "sequence.status", "args": { "player": "/Level/Intro/Player" } }
→ { "state": "playing", "at": { "value": 1442, "rate": "24000/1001" }, "timecode": "01:00:01;02",
    "speed": "1/1", "loops_left": 0, "plan_version": 7, "reflected_writes": 0,
    "unknown_section_genres": [], "loops_skipped": 0,
    "shots_on_air": [ { "view": "main", "shot": "sh020", "blend": 0.0 } ] }
```

Les champs non fiables (noms venus d'un document) sont marqués comme tels (PIL-9).

## Réglages

Règle : `docs/regles/10-tout-reglable.md`. Portées : M moteur, P projet, Pl plateforme, S scène, U
utilisateur, O sortie (`output`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 5). Prise d'effet : I immédiat, R
rechargement, B build.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `sequence.eval.block_channels` | entier | 256, à mesurer (`bench/sequenceur-pistes`) | 16 à 65 536 | canaux | M, P | R | — |
| `sequence.subsequence.max_depth` | entier | 16 (borne de la pile de l'éditeur, coût d'exécution indépendant) | 1 à 64 | niveaux | P | R | — |
| `sequence.range.max_hours` | entier | 48 (règle : deux fois la journée d'EX-1) | 1 à 240 | heures | P | R | — |
| `sequence.spawn.budget_per_step_us` | entier | 500, à mesurer (`bench/sequenceur-copie`) | 50 à 100 000 | µs | P, Pl | I | — |
| `sequence.events.max_loops_per_step` | entier | 4 (règle : un pas à 60 Hz couvre 4 tours d'une boucle de 4 ms ; au-delà, compté et dit) | 1 à 1 024 | tours | P | I | — |
| `sequence.events.ring` | entier | 1 024, à mesurer | 64 à 65 536 | messages | P | R | — |
| `sequence.verify_writes` | booléen | vrai dans la sortie « test », faux ailleurs (règle) | — | — | P | R | — |
| `sequence.net.max_correction_ms` | entier | règle : deux périodes du pas de la piste (16,7 ms à 120 Hz **[calcul]**) | 0 à 10 000 | ms | P | I | — |
| `sequence.preload.lead_s` | flottant | 2, à mesurer (`bench/sequenceur-prechargement`) | 0 à 60 | s | P, Pl | I | — |
| `sequence.autokey.mode` | choix | `off` (T3D §4.2 : désactivée par défaut, notion retenue) | `off`, `key`, `track`, `all` | — | U | I | — |
| `sequence.autokey.scope` | choix | `field` | `field`, `component`, `object` | — | U | I | — |
| `sequence.key.default_kind` | choix | `hermite` | genres de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | — | U, P | I | — |
| `sequence.record.countdown_s` | flottant | 3, valeur de départ à essayer auprès des utilisateurs | 0 à 30 | s | U | I | — |
| `sequence.record.rate` | `Rate` | la cadence du pas (019 §3.37 : à la cadence du moteur) | — | — | P | I | — |
| `sequence.exchange.rate_snap` | flottant | 0,001 (règle : 24000/1001 − 23,976 = 0,000024 **[calcul]** ; un « 23,976 » écrit est rattrapé, une vraie cadence voisine non) | 0 à 0,1 | images/s | U | I | — |
| `film.processes` | choix ou entier | `auto` : un par carte lue | 1 à 64 | processus | M | R | — |
| `film.samples.temporal` | entier | 8, à mesurer (`bench/film-accumulation`) | 1 à `film.samples.max_temporal` | échantillons | O | I | — |
| `film.samples.spatial` | entier | 4, à mesurer | 1 à 4 096 | échantillons | O | I | — |
| `film.samples.max_temporal` | entier | 256 (règle : `b = 8`, cadence fille sous 2³² à 24000/1001 et obturateur en demi-image, §3.12 **[calcul]**) | 1 à 4 096 | échantillons | P | R | — |
| `film.state.checkpoint_every` | choix ou entier | `auto` : une seconde de film | 1 à 100 000 | images | O | I | — |
| `film.state.preroll` | choix ou durée | `auto` : le plus long préchauffage déclaré par les modules `checkpointed` | 0 à 600 | s | O | I | — |
| `film.chunk_images` | choix ou entier | `auto` : `film.state.checkpoint_every` | 1 à 100 000 | images | O | I | — |
| `film.images_in_flight` | entier | 2 (règle : une image qui s'écrit pendant que la suivante se rend) | 1 à 8 | images | M | R | — |
| `film.residency.timeout_s` | entier | 120, à mesurer | 1 à 3 600 | s | O | I | — |
| `film.resume.verify` | choix | `hash` | `hash`, `size` | — | O | I | — |
| `film.accumulator.keep` | booléen | faux (règle : double le disque) | — | — | O | I | — |
| `film.output.size` | deux entiers | la définition de la vue rendue (règle) | 16 à 16 384 | pixels | O | I | — |
| `film.output.half` | booléen | faux | — | — | O | I | — |
| `film.output.compression` | choix | `zip` (DEC-358) | `zip`, `piz`, `dwab`, `none` | — | O | I | — |
| `film.output.preview_compression` | choix | `dwab` (DEC-358) | idem | — | O | I | — |
| `film.output.name_pattern` | texte | `{sequence}/{shot}/{pass}/{sequence}_{shot}_{frame}` | jetons de §3.10 | — | P, O | I | — |
| `film.video.codec` | choix | `none` : suite d'images seule | `none`, `h264`, `hevc`, `prores`, `av1_system`, `apv` | — | O | I | — |
| `film.video.fallback` | liste | vide (règle : aucun repli sans choix de la personne) | codecs | — | O | I | — |
| `film.video.output_profile` | choix | `sdr_rec709` | `sdr_rec709`, `hdr_pq` | — | O | I | — |
| `film.apv.enabled` | booléen | faux (DEC-358) | — | — | P | R | — |

**Défauts de champs de composant.** Les défauts de `sequence.player@1` (§3.7) sont déclarés par sa
réflexion, avec leur source : `autoplay = on_world_shown` (T3D S18), `loops = 0`, `speed = 1/1`,
`end_mode = keep` en jeu et `restore` dans l'aperçu (T3D §6, choix de l'éditeur de Trillion3D, retenu),
`view` vide (DEC-357), `priority = 0`, interrupteurs faux. Ce ne sont pas des réglages du moteur : ce sont
des valeurs du document, que la personne change par objet.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille de `SequenceEventRecord` | 40 octets | forme d'un message rangé dans un canal du monde ; un réglage changerait sa disposition |
| profondeur d'un chemin de champ du plan | 8 indices | forme d'une colonne du plan ; la réflexion n'a pas de chemin plus long dans les composants du moteur `[à vérifier au lot]` |
| base de la suite d'obturateur | 2 (van der Corput) | elle rend des fractions dyadiques exactes ; une autre base romprait l'exactitude des instants |
| identifiants des éléments Matroska | ceux de la RFC 9559 | norme |
| nom du genre de courbe `section` | `section` | texte du format, lu par tout document |

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-1 compilation | crates neuves petites, aucune générique publique | `dev.crate_graph.check` | règle du socle |
| C-2 zéro allocation | `sequence.write`, boucle des échantillons | `sequence_write_allocates_nothing`, `film_sample_loop_allocates_nothing` | 0 |
| C-4 parallélisme | écritures de 10⁵ canaux sur 1, 2, 4, N workers | `bench/sequenceur-pistes` | accélération publiée |
| C-5 repos | aucun lecteur actif : aucun nœud ; en pause : une comparaison | `idle_sequence_costs_nothing` | 0 nœud |
| C-10 images par seconde du film | images gardées par seconde de calcul, plan de 96 images | `bench/film-reprise` | publié ; aucune image jetée |
| C-11 image plus belle | erreur contre l'image de référence à 4 096 échantillons ; flou et profondeur exacts | `bench/film-accumulation` | courbe publiée |
| temps exact | `prep-temps-rationnel` (P1), plus instants d'obturateur sur 10⁶ images à 119,88 et 59,94 | `prep-film-temps-sous-echantillons` | 0 instant faux |
| reproductibilité | deux rendus, mêmes octets ; entre deux cartes, FLIP publié | `film_run_twice_same_bits`, `prep-film-math-sure` | 0 octet de différence sur un appareil |
| image N seule | image N seule contre image N après 0 à N − 1 | `prep-film-evaluation-pure` | mêmes octets |
| reprise | 100 coupures au hasard | `bench/film-reprise` | mêmes octets à la fin |
| sorties | débit EXR ZIP, PIZ, DWAB ; relecture identique | `prep-film-exr`, `bench/film-export` | relecture identique |
| encodeurs | ce qui existe par plateforme ; débit VideoToolbox | `prep-film-codecs-systeme` | publié (macOS mesuré) |

### 12.2 Essais

| Essai | Ce qu'il vérifie | Lot |
|-------|------------------|-----|
| `flattened_order_decides_priority` | la règle de priorité d'EX-7 | `sequenceur-document-et-plan` |
| `subsequence_cycle_refused_on_edit`, `subsequence_cycle_refused_on_load` | refus aux deux moments | idem |
| `time_map_never_overflows` | bornes de la composition | idem |
| `compile_touches_only_changed_tracks` | compilation par piste | idem |
| `sequence_write_precedes_anim_and_physics` | place dans le pas | `sequenceur-evaluation` |
| `sequence_write_allocates_nothing` | C-2 | idem |
| `idle_sequence_costs_nothing` | C-5 | idem |
| `prior_values_restored_on_stop` | EX-5 | idem |
| `evaluation_never_writes_document` | 019 EX-36, avec 019 `editor_never_writes_animated_state` | idem |
| `events_forward_reversed_equal_backward` | EX-4 | idem |
| `jump_emits_no_event`, `loop_loses_no_event` | EX-4, CL-4 | idem |
| `sequence_dated_command_applied_at_its_step` | réutilisé de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, avec une vraie base de séquence | idem |
| `head_is_a_pure_function_of_state_and_step` | EX-10 | idem |
| `presentation_event_same_key_after_resim` (de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, avec une vraie séquence) | un événement « présentation » réémis par une resimulation garde sa `PresentationKey` | idem |
| `two_views_two_shots`, `shot_blend_keeps_its_curve` | EX-8, EX-9 | `sequenceur-plans-et-vues` |
| `shot_with_camera_module_is_a_layer` | branchement à 029 | idem |
| `film_frame_n_alone_equals_frame_n_in_order` | EX-13 | `sequenceur-film-etats` |
| `state_regime_missing_refused` | DEC-358 | idem |
| `cosmetic_state_restored_from_film_checkpoint` | systèmes `cosmetic` à état de 019 : image n seule = image n dans l'ordre | idem |
| `shutter_instants_exact_on_child_rate` | §3.12 | `sequenceur-film-echantillons` |
| `refine_equals_one_go` | affinage | idem |
| `film_run_twice_same_bits` | DEC-201 | idem |
| `film_job_touches_no_global_setting` | EX-15 | `sequenceur-film-travail` |
| `frame_without_record_is_redone`, `recipe_mismatch_refuses_resume` | EX-14 | idem |
| `exr_round_trip_identical`, `exr_header_carries_recipe` | sorties | `sequenceur-film-sorties` |
| `encoder_fallback_is_reported` | EX-16 | idem |
| `matroska_written_is_read_by_reference_parser` | conteneur, contre un lecteur publié tenu dans le banc | idem |
| `otio_round_trip_public_timelines` | T-FILM-4 | `sequenceur-echange` |
| `timeline_never_follows_viewport_selection` | la frise ne montre ni ne cache une piste selon la sélection de la vue 3D (voie hors de US 7,805,678 B1, §2.9) | `sequenceur-editeur` |
| `t3d_s1_…` à `t3d_s22_…` | difficultés de Trillion3D (§2.11) | lots de chaque sujet |

**Exemple exécutable** : `examples/p6-film`, une séquence à deux plans et une caméra de cinéma, rendue
image par image en EXR, puis en vidéo par l'encodeur du système, pilotée seulement par commandes (brief
du chantier).

**Modules au choix (DEC-101).** `sequence_off_costs_nothing` : module pris, aucun lecteur, aucun nœud dans
le graphe et aucune mémoire hors du code ; `project.module.check_presence` sans `film` : aucun symbole de
`t3dd_film` ni des crates `film_video` dans le jeu livré. Le poids de `t3dd_sequence` dans un jeu livré,
avec et sans lui, est publié par `bench/sequenceur-pistes`.

### 12.3 Bancs préparatoires (seulement des bibliothèques tierces ou des appels de plateforme)

| Banc | Il décide | Mesure |
|------|-----------|--------|
| `prep-film-exr` | défaut de compression et débit | ZIP, PIZ, DWAB par `exr` 1.74.3 ; écriture et relecture identique, 4K |
| `prep-film-codecs-systeme` | encodeurs et conteneurs | débit VideoToolbox H.264, HEVC, ProRes ; liste par plateforme |
| `prep-film-ecriture-atomique` | coût de `persist.sync = full` | ms par image 4K sur le disque interne |
| `prep-film-math-sure` | mode de calcul Metal en film | deux lancements, mêmes octets ; coût de `safe` contre `fast` |

Les bancs qui demandent du code du moteur (`prep-film-evaluation-pure`, `prep-film-points-de-controle`,
`prep-film-accumulation`, `prep-film-ordre-evenements`, `prep-film-temps-sous-echantillons`) sont écrits
par les lots, sous `bench/`, et publiés avant la porte de fin de chantier.

### 12.4 Fiches des bancs du film

Chaque banc écrit sa fiche dans `bench/<nom>/` : machine, commande, commit, scène, règle de décision
(gabarit `docs/regles/gabarits/`). Ce qui suit fixe la scène et la règle ; les chiffres viennent des
bancs, jamais de ce design.

| Banc | Scène | Commande type | Règle de décision |
|------|-------|---------------|-------------------|
| `bench/sequenceur-pistes` | 200 pistes (le cas de T3D §5.2 : 120 courbes, 30 transformations, 20 booléens, 10 choix, 10 couleurs, 10 pistes d'événements), puis 10⁵ canaux | `cargo xtask bench sequenceur-pistes` | publie µs par image, par saut, par recompilation d'une piste ; `sequence.eval.block_channels` prend la valeur la plus rapide au-delà du bruit |
| `bench/sequenceur-copie` | scène d'essai de 019 ; `prep-grande-maquette` à 10⁶ objets en projection partielle | idem | publie mémoire et temps de naissance du monde d'évaluation ; règle : la naissance tient sous une seconde sur la scène d'essai, sinon la projection d'aperçu devient différée par défaut |
| `bench/sequenceur-prechargement` | séquence à 10 plans dont chaque plan charge 50 Mo | idem | `sequence.preload.lead_s` = la plus petite avance sans `sequence.asset_late` sur la machine de mesure, plus 50 % |
| `prep-film-evaluation-pure` | plan de 96 images avec squelette, particules à état, physique | idem | vérification, non comparaison : mêmes octets, sinon défaut du design corrigé dans son texte |
| `prep-film-points-de-controle` | idem, K de 6 à 240 images | idem | K par défaut = la valeur qui rend le rejeu moyen sous 10 % du temps de rendu d'une image, sinon une seconde de film |
| `prep-film-accumulation` | scène à flou rapide et profondeur de champ forte ; référence à 4 096 échantillons | idem | publie l'erreur selon K × S avec la gigue de la vue (032) ; fixe le défaut de `film.samples.temporal` et `film.samples.spatial` |
| `prep-film-ordre-evenements` | 10⁶ plages tirées au hasard sur une séquence à 10⁴ clés | idem | vérification : listes avant et arrière inverses, saut muet, aucun tour perdu |
| `prep-film-temps-sous-echantillons` | 10⁶ images à 60000/1001 et 120000/1001, K = 256 | idem | vérification : 0 instant faux |
| `bench/film-reprise` | plan de 96 images ; 100 coupures par arrêt du processus | idem | vérification des octets ; publie le temps réel par plan |
| `bench/film-accumulation` | idem `prep-film-accumulation` | idem | publie temps par échantillon, rendu compris et exclu, et erreur selon K × S |
| `bench/film-export` | 96 images 4K, couleur et trois passes | idem | publie le débit d'écriture et d'encodage par format et par codec |
| `bench/film-ferme` | 960 images, 1 puis 2 processus | idem | publie le débit ; P9 l'étend à N machines |

**Machine de mesure** : celle du moment (`08-machine-de-reference.md`). Les chemins Windows, Linux,
Android et consoles sont conçus sans être mesurés ; aucun chiffre de macOS n'est publié pour eux
(DEC-148).

### 12.5 Ce qui reste conçu sans être mesuré

- l'encodage par Media Foundation (Windows, Xbox), par Vulkan Video (Linux) et par MediaCodec (Android) ;
- le conteneur Matroska relu par d'autres lecteurs que celui du banc, sur Linux ;
- plusieurs processus sur plusieurs cartes (la machine de mesure n'en a qu'une) ;
- l'hôte `film` dans le processus de l'application sur iOS, iPadOS et Android ;
- la tolérance FLIP entre deux familles de cartes (une seule famille sur la machine de mesure) ;
- `persist.sync = full` sous Windows, où aucune synchronisation de dossier n'existe (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
  §3.4.1) : la reprise après une coupure de courant n'y est pas promise, seulement après l'arrêt du
  processus.

Chacun est écrit, compilé par la CI des trois systèmes, et bloqué de façon visible là où le matériel
manque (DEC-142).

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Aperçu de film** | laisser une séquence prendre la caméra de la vue | oui | personne | oui | tout | spec 367 (issue 331) |

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Séquence liée à l'essai** | commander la séquence du jeu depuis l'éditeur | oui | personne | oui | tout | spec 367 (issue 335) |
| **Caméras refaites à l'essai** | reconstruire les règles de caméra avant l'essai | oui | personne | oui | tout | (issue 335) |
| **Sortie de film par l'essai** | attendre avant d'écrire, et prendre la taille du film | 0 image | projet | oui | tout | spec 367 (issue 335) |

### Travail en équipe

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Prises enregistrées partagées** | partager l'enregistrement d'une séquence | oui | projet | oui | tout | spec 367 (issue 337) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Temps ralenti et enregistrement** | ralentir le jeu pendant un enregistrement | 1 | personne | oui | tout | spec 367 (issue 338) |

### Code du jeu, modules, scripts et IA

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Aperçu des tremblements de caméra** | montrer les tremblements dans la vue | non | personne | oui | tout | (issue 339) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Film calculé au lancement** | choisir séquence, images, format et qualité | aucun | personne | non : lu au lancement | tout | spec 367 (issue 340) |

### Casque et réalité mêlée

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Clés posées en casque** | écrire une clé à chaque geste | non | personne | oui | tout | spec 367 (issue 348) |

### Séquences, caméras et films

**But (issue 356), à prouver par un essai** : La personne monte une séquence image par image, puis calcule un film. Les réglages d'un film ne ralentissent pas le jeu.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Clés automatiques** | écrire une clé à chaque changement | non | personne | oui | tout | spec 367 (issue 356) |
| **Ce qui reçoit une clé** | choisir la valeur changée, son groupe ou tout | changée | personne | oui | tout | spec 367 (issue 356) |
| **Courbe d'une clé neuve** | choisir douce, droite ou par palier | douce | personne | oui | tout | spec 367 (issue 356) |
| **Changements permis** | choisir séquence, scène ou les deux | les deux | personne | oui | tout | spec 367 (issue 356) |
| **Clés inutiles retirées** | choisir la tolérance et la règle à la coupe | 0,001 | personne | oui | tout | spec 367 (issue 356) |
| **Objets créés par la séquence** | créer les caméras dans la séquence et choisir leur place | oui | personne | oui | tout | spec 367 (issue 356) |
| **Animations entre deux poses** | choisir la règle et permettre le dépassement | mélange | personne | oui | tout | (issue 356) |
| **Courbes toutes faites** | choisir, ranger et créer des courbes | livrées | personne, projet | oui | tout | (issue 356) |
| **Cadence et finesse du temps** | choisir cadence, finesse et horloge d'une séquence neuve | 30 images par seconde | projet | oui | tout | spec 367 (issue 356) |
| **Boucle** | jouer une fois, en boucle, ou la partie choisie | une fois | personne | oui | tout | spec 367 (issue 356) |
| **Tête de lecture** | choisir bornes, images entières et saut | images entières | personne | oui | tout | spec 367 (issue 356) |
| **Défilement pendant la lecture** | suivre la tête de lecture | oui | personne | oui | tout | spec 367 (issue 356) |
| **Vues vivantes pendant la lecture** | animer les vues et calculer en fond | oui | personne | oui | tout | spec 367 (issue 356) |
| **Valeurs après la fin** | garder la valeur ou revenir au départ | revenir | projet | oui | tout | spec 367 (issue 356) |
| **Séquence liée au jeu simulé** | commander la séquence pendant la simulation | oui | personne | oui | tout | spec 367 (issue 356) |
| **Aimantation dans une séquence** | accrocher clés, sections et tête de lecture | oui | personne | oui | tout | spec 367 (issue 356) |
| **Glisser dans une séquence** | choisir un rectangle ou un déplacement au glissement | rectangle | personne | oui | tout | spec 367 (issue 356) |
| **Écriture du temps** | choisir images, secondes ou code temporel | images | personne | oui | tout | spec 367 (issue 356) |
| **Barres et boutons** | montrer transport, plage, infos et panneau latéral | montrés | personne | oui | tout | spec 367 (issue 356) |
| **Couleurs et traits des pistes** | choisir couleurs, clarté et séparations | charte | personne | oui | tout | spec 367 (issue 356) |
| **Barres et courbes dans les pistes** | montrer barres de clés, de calques et courbes | barres | personne | oui | tout | spec 367 (issue 356) |
| **Bornes de lecture** | verrouiller la plage et la garder dans les sections | libre | personne | oui | tout | spec 367 (issue 356) |
| **Pistes** | choisir densité, largeur, colonnes et débogage | moyenne | personne | oui | tout | spec 367 (issue 356) |
| **Pistes ouvertes et choisies** | suivre le choix fait dans la scène | oui | personne | oui | tout | spec 367 (issue 356) |
| **Filtres de pistes** | choisir, lier et éteindre les filtres | aucun | personne | oui | tout | (issue 356) |
| **Repères** | montrer, verrouiller et colorer les images marquées | montrés | personne | oui | tout | spec 367 (issue 356) |
| **Images des pistes de caméra** | montrer une, plusieurs ou aucune, et leur taille | plusieurs | personne | oui | tout | (issue 356) |
| **Trajets** | montrer le chemin d'un objet, ses clés et ses couleurs | choisi | personne | oui | tout | spec 367 (issue 356) |
| **Navigation entre séquences** | montrer l'arbre, ses noms, couleurs et colonnes | caché | personne | oui | tout | (issue 356) |
| **Position et tailles gardées** | garder zoom, tailles et panneau de contenus | gardées | personne | oui | tout | (issue 356) |
| **Vue des courbes** | choisir réelle, rapportée à 1 ou empilée | réelle | personne | oui | tout | spec 367 (issue 356) |
| **Poignées de courbe** | montrer aucune, choisies ou toutes | choisies | personne | oui | tout | spec 367 (issue 356) |
| **Courbe avant et après les clés** | choisir constante, droite, boucle ou aller-retour | constante | personne | oui | tout | spec 367 (issue 356) |
| **Outils de courbe** | choisir déplacer, étirer, temps ou grille | déplacer | personne | oui | tout | (issue 356) |
| **Aides des courbes** | montrer bulles, valeurs, barres et copies | bulles | personne | oui | tout | (issue 356) |
| **Couleurs des courbes et des choix** | choisir une couleur par courbe et par groupe | charte | personne | oui | tout | (issue 356) |
| **Objets pris dans le jeu** | choisir objets, propriétés, objets créés et rayon | objets choisis | personne | oui | tout | (issue 356) |
| **Durée et cadence d'une prise** | choisir durée, cadence, boucle et attente | sans limite | personne | oui | tout | (issue 356) |
| **Nom et dossier d'une prise** | choisir noms, dossiers et enregistrement | livrés | projet | oui | tout | (issue 356) |
| **Animations d'une prise** | choisir réduction des clés, racine et code temporel | livrés | projet | oui | tout | (issue 356) |
| **Compte à rebours et cadence d'une prise** `sequence.record.countdown_s` | choisir attente, plein écran et fin | 4 s | personne | oui | tout ; la spec déclare 3 s, 4 s est exigé | (issue 356) |
| **Règles des prises du projet** | choisir horloge, code temporel et avis | horloge du jeu | projet | oui | tout | (issue 356) |
| **Images perdues pendant une prise** | montrer les images perdues et rattrapées | montrées | personne | oui | tout | (issue 356) |
| **Fiche d'une prise** | choisir description et noms du code temporel | vide | personne | oui | tout | (issue 356) |
| **Noms des plans** | choisir début, numéro, pas et dossiers | 0010 | projet | oui | tout | (issue 356) |
| **Commandes de corps échangées** | choisir plage, correspondance des noms et place des clés | toutes | personne | oui | tout | (issue 356) |
| **Import dans une séquence** | choisir échelle, axes, caméras et nom des objets | auto | personne | oui | tout | (issue 356) |
| **Export d'une séquence** | choisir plage, cadence, couches et choix seul | toute la séquence | personne | oui | tout | (issue 356) |
| **Capteur par défaut** | choisir la taille du capteur et sa liste | cinéma 16:9 | projet | oui | tout | spec 367 (issue 356) |
| **Objectif par défaut** | choisir longueur, ouverture et liste | 35 mm et 2,8 | projet | oui | tout | spec 367 (issue 356) |
| **Recadrages proposés** | choisir les formes d'image | livrées | projet | oui | tout | (issue 356) |
| **Rail et grue** | choisir l'aspect du rail et la vitesse montrée | livré | personne | oui | tout | (issue 356) |
| **Points d'un trajet de caméra** | montrer longueur, position et rotation, et choisir la courbe | courbe | personne | oui | tout | (issue 356) |
| **Caméras du jeu** | choisir visée, nombre de règles et portée de recherche | auto | projet | oui | tout | (issue 356) |
| **Atelier de règles de caméra** | montrer règles, passages, messages et couleurs | règles | personne | oui | tout | (issue 356) |
| **Taille et cadence du film** | choisir largeur, hauteur et images par seconde | 1920 × 1080, 24 | personne, projet | oui | tout | spec 367 (issue 356) |
| **Images à calculer** | choisir début, fin et temps avant la première image | toute la séquence | personne | oui | tout | spec 367 (issue 356) |
| **Format des images** | choisir format et compression | PNG | personne | oui | tout | spec 367 (issue 356) |
| **Couches séparées** | écrire lumière, profondeur ou masque à part, avec leur plage | aucune | personne | oui | tout | spec 367 (issue 356) |
| **Texte posé sur le film** | écrire plan, image et date | non | personne | oui | tout | spec 367 (issue 356) |
| **Programme séparé pour le film** | calculer dans un autre programme et fermer l'éditeur | non | personne | oui | tout | spec 367 (issue 356) |
| **Codage vidéo du film** | choisir programme, format et qualité | auto | personne | oui | tout | spec 367 (issue 356) |
| **Fin du calcul** | choisir montrer le dossier, jouer ou rien | montrer | personne | oui | tout | (issue 356) |
| **Flou d'objectif accumulé** | cumuler plusieurs images pour un flou exact | non | personne | oui | tout | spec 367 (issue 356) |
| **Séquences, valeurs avancées** | choisir affichage, sélection, calcul et contrôle | livrées | personne | oui | tout | spec 367 (issue 356) |
| **Courbes, valeurs avancées** | choisir cadrage, clés et finesse du tracé | livrées | personne | oui | tout | spec 367 (issue 356) |
| **Caméras du jeu, valeurs avancées** | choisir cadrage, collision et débogage | livrées | projet, scène | oui | tout | (issue 356) |
| **Film calculé, valeurs avancées** | choisir attente, tuiles et mémoire | auto | personne | oui | tout | (issue 356) |
| **Prises, valeurs avancées** | choisir réserve, écriture et contrôle | auto | personne | oui | tout | (issue 356) |

### Vidéo et média

**But (issue 357), à prouver par un essai** : Une vidéo se joue dans la scène ou l'interface sans arrêter le jeu. La personne choisit mémoire, codage et sources.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lecteur de vidéo** | choisir le lecteur, par plateforme | auto | projet, plateforme | oui | tout | (issue 357) |
| **Décodage par la carte** | employer la carte et réduire le retard | oui | projet, plateforme | oui | tout | (issue 357) |
| **Fils de décodage** | choisir leur nombre | auto | projet | oui | tout | (issue 357) |
| **Images lues d'avance** | choisir mémoire, part gardée et avance | 1 Go | projet | oui | tout | (issue 357) |
| **Copie légère d'une vidéo** | employer une version légère pendant le travail | non | personne, projet | oui | tout | (issue 357) |
| **Vidéo quand le jeu est caché** | mettre en pause, par plateforme | oui | projet, plateforme | oui | tout | (issue 357) |
| **Lecture dans l'atelier** | lire en avant ou en arrière, avec temps et textes | en avant | personne | oui | tout | (issue 357) |
| **Comparer deux images** | choisir zoom, miroir, grille et choix gardés | 100 % | personne | oui | tout | (issue 357) |
| **Composition d'images** | choisir la qualité et la bande de couleur codée | auto | personne | oui | tout | (issue 357) |
| **Lecture des films, valeurs avancées** | choisir réserve, avance, codage et reprise | auto | projet, plateforme | oui | tout | spec 367 (issue 357) |
| **Suites d'images, valeurs avancées** | choisir réserve, fils et finesse lue | auto | projet, plateforme | oui | tout | (issue 357) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Codage vidéo professionnel** | choisir format, fils et code temporel | auto | personne | oui | tout | spec 367 (issue 359) |

### Animation graphique

**But (issue 362), à prouver par un essai** : La personne anime titres, formes et copies pour une émission ou un menu. Ces outils sont un module que le projet peut éteindre.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Formes plates** | choisir rectangle, cercle, étoile, anneau, flèche ou trait | rectangle | personne | oui | tout | (issue 362) |
| **Formes en relief** | choisir cube, boule, cône, cylindre, anneau ou fond courbe | cube | personne | oui | tout | (issue 362) |
| **Lumières et caméras ajoutées** | choisir la sorte de lumière ou de caméra | lampe carrée | personne | oui | tout | (issue 362) |
| **Texte, vide, trajet et copies** | choisir l'objet ajouté | texte | personne | oui | tout | (issue 362) |
| **Objet créé** | choisir alignement et distance de la caméra | face à la caméra | personne | oui | tout | (issue 362) |
| **Copies et effets** | choisir objet, matière, couleurs et traînée réduite | cube | projet | oui | tout | (issue 362) |
| **Matière de texte et de masque** | choisir la matière de départ | livrée | projet | oui | tout | (issue 362) |
| **Repères de la vue graphique** | choisir lignes de guidage, couleurs, épaisseur et fichier | montrés | personne | oui | tout | (issue 362) |
| **Grille graphique** | choisir taille, trait, couleur et grille par point | éteinte | personne | oui | tout | (issue 362) |
| **Accrochage graphique** | choisir ce qui accroche et l'aspect de la marque | grille et objets | personne | oui | tout | (issue 362) |
| **Fond et image posée sur la vue** | choisir damier, image, opacité et étirement | damier | personne | oui | tout | (issue 362) |
| **Vue graphique** | choisir la vue, sa qualité et le passage d'une vue à l'autre | vue de la caméra | personne | oui | tout | (issue 362) |
| **Aides posées dans la vue** | choisir taille et images des repères | 1 | personne | oui | tout | (issue 362) |
| **Groupes** | garder la place, et entraîner les objets liés | oui | personne | oui | tout | (issue 362) |
| **Arbre graphique** | choisir couleurs, états montrés et suivi du choix | suivi | personne | oui | tout | (issue 362) |
| **Séquence graphique** | choisir cadence, début, fin et modèles | 60 images | projet | oui | tout | spec 367 (issue 362) |
| **Passages entre deux pages** | choisir modèle, enregistrement et débogage | livré | projet | oui | tout | (issue 362) |
| **Valeurs animées** | choisir source du temps et format des compteurs | temps du jeu | projet | oui | tout | (issue 362) |
| **Lecture seule de l'animation** | concentrer la fenêtre sur l'animation | non | personne | oui | tout | (issue 362) |
| **Aperçu d'une matière par calques** | choisir forme, taille, fond et animation | boule | personne | oui | tout | (issue 362) |
| **Application d'une matière par calques** | appliquer et compiler tout seul | oui | personne | oui | tout | (issue 362) |
| **Modèles de matière par calques** | choisir canaux, masques et effets | livrés | projet | oui | tout | (issue 362) |
| **Fenêtre d'une matière par calques** | choisir disposition et suivi du choix | suivi | personne | oui | tout | (issue 362) |
| **Titres et animation graphique, valeurs avancées** | choisir cache, accord des pages et texte | auto | projet, personne | oui | tout | (issue 362) |
