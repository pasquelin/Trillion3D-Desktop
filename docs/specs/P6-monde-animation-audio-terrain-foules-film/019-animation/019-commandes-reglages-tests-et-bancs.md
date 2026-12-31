# Animation — 9. Surface de commande, réglages … 12. Plan de tests et de mesures
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaine réservé `anim` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3), à son module.
Chaque commande est déclarée une fois (macro de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), exposée au terminal, à MCP et à UTCP
(PIL-2) ; l'éditeur n'appelle qu'elles (PIL-3). Les commandes qui écrivent l'état du jeu sont appliquées
à la frontière du pas (PIL-10) ; celles qui écrivent un document passent par les transactions (PIL-9).
Une IA qui joue s'en sert pendant une partie (PIL-13) ; les commandes marquées « test » sont absentes
d'une sortie « production ».

### 9.1 Lire

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `anim.skeleton.list` | filtre de nom | squelettes résidents : nom, os, niveaux, empreinte | — | non | — |
| `anim.skeleton.get` | squelette, os facultatif | arbre des os, niveaux, os virtuels, os de combat, miroir, modèle d'objectifs | — | non | — |
| `anim.clip.list` | squelette, filtre | clips : nom, cadence, durée, octets, rapport, résidence | — | non | — |
| `anim.clip.get` | clip | en-tête, événements, marques, fenêtres, contacts, bornes | — | non | — |
| `anim.clip.error_report` | clip | erreur par os et par échantillon sur la coque, os les plus coûteux | — | non | — |
| `anim.program.list`, `anim.program.get` | programme | états, transitions, champs, couches, opérations par niveau, registres | — | non | — |
| `anim.character.list` | filtre (niveau, programme, rôle) | personnages animés : entité, niveau, programme, état | — | non | — |
| `anim.character.get` | entité | classe A complète, niveau, rôle, lots, transition, action | — | non | — |
| `anim.character.pose` | entité, espace (`local`, `model`, `world`), os facultatifs | pose des os demandés (pour une IA : lire l'effet de ce qu'elle a fait, PIL-4) | — | non | — |
| `anim.state.get` | entité, machine | état, transition, requêtes en file | — | non | — |
| `anim.character.trace` (test) | entité, pas | trace par pas (§3.43) ; allume la trace de ce personnage | — | non | — |
| `anim.authority.history` (test) | entité, pas | anneau de classe A | — | non | — |
| `anim.match.explain` (test) | entité | dernière requête, coût par trait, gagnant, raison | — | non | — |
| `anim.stats` | famille facultative | par famille : personnages servis, descendus, durée, quota, voies sautées, transitions, résidus, sondes, lancements GPU | — | non | — |
| `anim.crowd.stats` | — | figurants par niveau, coût GPU, seaux, replis | — | non | — |
| `anim.face.stats` | entité facultative | contrôles actifs, coût | — | non | — |
| `anim.status` | — | modules pris et allumés, largeur SIMD lue, chemins (calcul, repli), limites GPU lues, squelettes en repli | — | non | — |

### 9.2 Agir sur un personnage (jeu, mode Play, IA qui teste)

| Commande | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|----------|-----------|----------|-------|:---:|-----------------|
| `anim.play` | entité, lecteur, clip, départ, vitesse, fondu | accepté (pas d'application) | requête datée | non | `anim.player.started` |
| `anim.stop` | entité, lecteur, fondu | idem | idem | non | `anim.player.stopped` |
| `anim.action.play` | entité, clip, section, couche | idem | action jouée à la demande | non | `anim.action.started`, puis `anim.action.finished` |
| `anim.action.jump` | entité, section | idem | saut de section | non | — |
| `anim.state.force` | entité, machine, état ou requête | idem | **forcer une transition** (brief) | non | `anim.state.changed` |
| `anim.param.set` | entité, paramètre (nom ou indice), valeur | idem | écrit `AnimParams` | non | — |
| `anim.level.force` | entité, niveau ou `auto` | idem | force un niveau (aperçu, essai) | non | `anim.level.changed` |
| `anim.goal.set` | entité, objectif, cible, alpha | idem | écrit `GoalSet` | non | — |
| `anim.warp.set` | entité, cible, tick d'arrivée | idem | écrit `WarpTarget` | non | `anim.warp_refused` si refusée |
| `anim.ragdoll.choices.set` | entité, table de choix (actes et profils par état) ou aucune | idem | allume ou coupe le choix des actes (`RAGDOLL_ACT`) et des profils (`RAGDOLL_DRIVE`) par l'animation ; les réflexes sont ceux de la bibliothèque (DEC-362) ; le mode (`animated`, `driven`, `limp`, `asleep`) se change par `physics.ragdoll.set` de `027` | non | `anim.ragdoll.choices_changed` |
| `anim.leader.set` | suiveur, meneur ou rien | idem | partage de pose | non | — |
| `anim.face.set_control` | entité, contrôle, valeur | idem | écrit une case de contrôle | non | — |
| `anim.decal.add` | entité, os, position et direction dans le repère de l'os, taille, décalque (asset) | identité | ajoute un décalque en espace UV (§3.35.7) | non | `anim.decal.added` |
| `anim.decal.clear` | entité, décalque facultatif | — | efface | oui (essai à blanc) | — |
| `anim.decal.stats` | entité facultative | rendus-cibles employés, mémoire par personnage, cibles réutilisées | — | non | — |
| `anim.character.pause` (test) | entité, oui ou non | idem | fige la pose d'un personnage (aperçu) | non | — |

### 9.3 Éditer, cuire, recibler, enregistrer (outils, documents)

| Commande | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|----------|-----------|----------|-------|:---:|-----------------|
| `anim.clip.recook` | clip, réglages du codec | travail (commande longue) | recuit le clip | non | `job.progress`, `job.finished` |
| `anim.clip.event.add`, `anim.clip.event.remove` | clip, nom, genre, tick, masque, charge | identité | édite les événements du clip source | non (annulable) | — |
| `anim.edit.key_bone` | personnage de séquence, os, tick, composantes | clé | clé dans la couche active (§3.36) | non (annulable) | — |
| `anim.layer.add`, `anim.layer.merge`, `anim.layer.key_pass` | piste, couche | couche | couches de clés | `merge` : oui (essai à blanc) | — |
| `anim.edit.flatten` | section, nom du nouveau clip | travail | nouveau clip cuit | écrase : oui | `job.*` |
| `anim.edit.bake_to_layer` | section, tolérance | travail | clés de couche depuis un clip | non | `job.*` |
| `anim.program.compile` | programme | rapport d'erreurs ou empreinte | cuit le programme | non | `anim.program.compiled` |
| `anim.skeleton.set_combat_bone` | squelette, os, oui ou non | — | marque un os de combat, recuit | non (annulable) | — |
| `anim.retarget.pair` | carte, chaîne source, chaîne cible | confiance | apparie | non (annulable) | — |
| `anim.retarget.set_pose` | carte, squelette, pose | — | pose de reciblage | non (annulable) | — |
| `anim.retarget.preview` | carte, clip | — | aperçu dans la vue | non | — |
| `anim.retarget.cook` | carte, clips | travail | clips reciblés cuits | écrase : oui | `job.*` |
| `anim.match.build` | base | travail | construit la base de recherche | non | `job.*` |
| `anim.record.start` | entité, durée maximale, espace | identité d'enregistrement | réserve et enregistre | non | `anim.record.started` |
| `anim.record.stop` | identité, cible (nouveau clip ou existant) | travail | réduction, cuisson, écriture | écrase : oui | `job.*`, `anim.record.saved` |
| `anim.preview.set_level`, `anim.preview.set_param` | aperçu, valeur | — | réglage de l'aperçu de l'éditeur | non | — |

**Événements du domaine** (abonnement, PIL-12) : `anim.event` (un `AnimEventRecord`, filtrable par
entité et par identifiant), `anim.player.started`, `anim.player.stopped`, `anim.clip.finished`,
`anim.action.started`, `anim.action.finished`, `anim.state.changed`, `anim.level.changed`,
`anim.ragdoll.choices_changed`, `anim.warp_refused`, `anim.request_expired`, `anim.gpu_fallback`,
`anim.sequence_jump`, `anim.program.compiled`, `anim.record.started`, `anim.record.saved`.
Les contacts de pied (`AnimContactRecord`, §3.14) passent par le même abonnement, sujet
`anim.contact`, filtrable par entité et par matériau ; le son du pas les lit au pas suivant (`020-audio`). Aucun client
abonné : aucun coût (PIL-10). Tout ce que l'interface montre a sa commande : rien n'est accessible
uniquement par un panneau.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Domaine `anim.*` (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3) : ce qui touche la
classe A est `simulation` et `scope = track` ; ce qui touche la classe B est local, jamais `simulation`.
**Aucun budget ni aucune cadence de famille ici** : ils vivent sous `frame.family.<famille>.*`, déclarés
par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; ce module n'en pose que le défaut (table de §3.17 : `anim_pose` 120 ‰, `anim_solve`
60 ‰, `anim_match` 30 ‰, `anim_crowd` 60 ‰ ; cadences `anim_levels` `OneIn(4)`, `anim_match` 10 Hz).
« À mesurer » : le défaut est posé, son banc le confirme ou le change (DEC-223).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|---------------------|
| `anim.batch.lanes` | choix `auto`, 4, 8, 16 | `auto` : règle lue sur le matériel (largeur SIMD) | — | voies | moteur | rechargement | — |
| `anim.batch.lots_per_task` | entier ou `auto` | `auto` : règle de l'ordonnanceur | 1 à 256 | lots | moteur | immédiat | — |
| `anim.levels.threshold_px.0` | `f32` | 200, à mesurer (`bench/animation-foule`) | 1 à 4 096 | px | projet | immédiat | oui (bas : 300) |
| `anim.levels.threshold_px.1` | `f32` | 60, à mesurer | 1 à 4 096 | px | projet | immédiat | oui |
| `anim.levels.threshold_px.2` | `f32` | 4, à mesurer | 0 à 4 096 | px | projet | immédiat | oui |
| `anim.levels.hysteresis_permille` | entier | 150, à mesurer | 0 à 1 000 | ‰ | projet | immédiat | — |
| `anim.levels.down_delay_steps` | entier | 30 (un quart de seconde à 120 Hz), à mesurer | 0 à 1 200 | pas | projet | immédiat | — |
| `anim.levels.player_floor` | niveau | 0 (le joueur reste héros) | 0 à 3 | — | projet | immédiat | — |
| `anim.levels.cadence_steps.0` | entier | 1 (120 Hz) | 1 à 8 | pas | projet | immédiat | oui |
| `anim.levels.cadence_steps.1` | entier | 2 (60 Hz, DEC-339) | 1 à 8 | pas | projet | immédiat | oui (bas : 4) |
| `anim.levels.max_interp_error_m` | `f32` | 0,005, à mesurer (`prep-anim-interp-rendu`) | 0 à 0,1 | m | projet | rechargement des clips | — |
| `anim.levels.max_viewers` | entier | 4 | 1 à `MAX_VIEWERS` | vues | moteur | rechargement | — |
| `anim.role.weight.{player,companion,npc,extra}` | `f32` | 4 ; 2 ; 1 ; 0,5 | 0 à 100 | — | projet | immédiat | — |
| `anim.skeleton.max_lods` | entier | 4 | 1 à 8 | niveaux | projet | cuisson | — |
| `anim.combat.max_bones` | entier | 16 | 0 à `MAX_COMBAT_BONES` | os | projet ; `simulation` | rechargement | — |
| `anim.codec.shell_distance_m` | `f32` | 0,03 (mesure d'ACL : coque de 3 cm) | 0,001 à 1 | m | projet | cuisson | — |
| `anim.codec.critical_shell_m` | `f32` | 1,0 (ACL : 100 cm pour les os critiques) | 0,01 à 10 | m | projet | cuisson | — |
| `anim.codec.max_error_m` | `f32` | 0,0001 (ACL : 0,01 cm) | 0,000001 à 0,01 | m | projet ; plateforme | cuisson | — |
| `anim.codec.segment_samples` | entier | 16, à mesurer (`prep-anim-codec`) | 4 à 64 | échantillons | projet | cuisson | — |
| `anim.codec.archive` | choix `auto`, `always`, `never` | `auto` (§3.11) | — | — | projet | cuisson | — |
| `anim.codec.cpu_gpu_tolerance_m` | `f32` | 0,0001 | 0 à 0,01 | m | moteur (essai) | immédiat | — |
| `anim.cook.contact_speed_mps` | `f32` | 0,3 (Holden 2026 : 0,1 à 0,5) | 0,01 à 2 | m/s | projet | cuisson | — |
| `anim.cook.contact_height_m` | `f32` | 0,1 (même source) | 0,001 à 1 | m | projet | cuisson | — |
| `anim.cook.contact_vote_samples` | entier | 5 | 1 à 31 | échantillons | projet | cuisson | — |
| `anim.cook.retarget_contact_opt` | booléen | vrai (ReConForM) ; coûte du temps de cuisson | — | — | projet | cuisson | — |
| `anim.cook.skin_error_m` | `f32` | 0,0005, à mesurer | 0 à 0,01 | m | projet | cuisson | — |
| `anim.bounds.margin_permille` | entier | 50, à mesurer (essai des bornes) | 0 à 1 000 | ‰ | projet | cuisson | — |
| `anim.curves.game_outputs` | entier | 8 | 0 à `MAX_GAME_CURVES` | valeurs | projet | rechargement | — |
| `anim.program.max_blend_inputs` | entier | 8 | 2 à 32 | entrées | projet | cuisson | — |
| `anim.program.zero_weight` | `f32` ou `auto` | `auto` : `anim.codec.max_error_m / (π × portée du squelette)`, calcul du §3.15 (1,6 × 10⁻⁵ pour 0,1 mm et 2 m) | 0 à 0,01 | — | projet | cuisson | — |
| `anim.field.default_smoothing_ms` | entier | 100 | 0 à 2 000 | ms | projet | cuisson | — |
| `anim.state.request_queue` | entier | 8 | 1 à 64 | requêtes | projet ; `simulation` | rechargement | — |
| `anim.state.request_expiry_ms` | entier | 200 | 0 à 10 000 | ms | projet ; `simulation` | immédiat | — |
| `anim.state.max_chain_per_step` | entier | 2 | 1 à 8 | transitions | projet ; `simulation` | immédiat | — |
| `anim.transition.default_kind` | choix `inertial`, `dead_blend` | `inertial`, à trancher par `prep-anim-melange` | — | — | projet | cuisson | — |
| `anim.transition.pool_lanes` | entier ou `auto` | `auto` : 1/8 de la capacité du magasin | 1 à 65 535 | cases | projet | rechargement | — |
| `anim.budget.hysteresis_steps` | entier | 30 | 0 à 1 200 | pas | projet | immédiat | — |
| `anim.goals.max_per_character` | entier | 8 | 0 à `MAX_GOALS` | objectifs | projet | rechargement | — |
| `anim.solve.tolerance_px` | `f32` | 1 (DEC-339) | 0,1 à 16 | px | projet ; utilisateur | immédiat | oui (bas : 2) |
| `anim.solve.planted_floor_m` | `f32` | 0,002, à mesurer (`prep-ik-sol`) | 0 à 0,05 | m | projet | immédiat | — |
| `anim.solve.max_iterations.0`, `.1` | entier | 12 ; 4, à mesurer | 1 à 64 | itérations | projet | immédiat | oui |
| `anim.solve.full_body_max_iterations` | entier | 16, à mesurer | 1 à 64 | itérations | projet | immédiat | oui |
| `anim.solve.skip_ratio` | `f32` | 0,05 | 0 à 1 | — | projet | immédiat | — |
| `anim.solve.deterministic` | booléen | faux | — | — | projet | rechargement | — |
| `anim.solve.foot_lock_blend_ms` | entier | 100 | 0 à 1 000 | ms | projet | immédiat | — |
| `anim.solve.max_pelvis_drop_m` | `f32` | 0,05 | 0 à 0,5 | m | projet | immédiat | — |
| `anim.ground.max_probes_per_step` | entier | 512, à mesurer | 0 à 65 535 | sondes | projet ; plateforme | immédiat | oui |
| `anim.ground.probe_radius_m` | `f32` | 0,05 | 0 à 0,5 | m | projet | immédiat | — |
| `anim.ground.fade_speed_mps` | `f32` | 4 (article de 2017) | 0 à 50 | m/s | projet | immédiat | — |
| `anim.warp.max_speed_ratio` | `f32` | 1,5 ; 0 = sans borne | 0 à 10 | — | projet ; `simulation` | immédiat | — |
| `anim.warp.max_turn_rate_dps` | `f32` | 360 | 0 à 3 600 | °/s | projet ; `simulation` | immédiat | — |
| `anim.retarget.confidence_threshold` | `f32` | 0,7 | 0 à 1 | — | utilisateur | immédiat | — |
| `anim.ragdoll.choices` (table de choix : acte et profil de pilotage de `027` par partie, selon l'état ; les réglages des réflexes sont `physics.ragdoll.tune.*` de `027`, DEC-362) | table nommée | celle de Trillion3D au moment du chantier (DEC-134) | indices dans les tables de l'asset | — | projet | immédiat | — |
| `anim.face.zero_threshold` | `f32` | 1/1024 | 0 à 0,1 | — | projet | immédiat | — |
| `anim.match.neighbourhood_s` | `f32` | 0,333 (Traverse 2026, Holden) | 0 à 2 | s | projet | immédiat | — |
| `anim.match.continue_bias` | `f32` | 0,01, à mesurer | 0 à 1 | coût | projet | immédiat | — |
| `anim.match.urgent_turn_deg` | `f32` | 45 | 0 à 180 | ° | projet | immédiat | — |
| `anim.match.authoritative` | booléen | faux | — | — | projet ; `simulation` | rechargement | — |
| `anim.morph.zero_threshold` | `f32` | 1/1024 | 0 à 0,1 | — | projet | immédiat | — |
| `anim.morph.fade_out_ms` | entier | 50 | 0 à 1 000 | ms | projet | immédiat | — |
| `anim.crowd.max_players` | entier | 4 | 1 à 8 | lecteurs | projet | rechargement | oui (bas : 2) |
| `anim.skin.dual_quat_regions` | booléen | vrai : quaternions duaux actifs sur les régions que la cuisson détecte (DEC-349) ; faux les éteint | — | — | projet ; par asset | cuisson | — |
| `anim.crowd.far_footsteps_ambience` | booléen | vrai : pas des niveaux 2 et 3 remplacés par une ambiance de foule (DEC-349) | — | — | projet | immédiat | — |
| `anim.decal.target_px` | entier | 512, à mesurer (`prep-decalques`) | 64 à 4 096 | px | projet ; plateforme | immédiat | oui (bas : 256) |
| `anim.decal.max_targets` | entier | 32, à mesurer | 0 à 1 024 | rendus-cibles | projet ; plateforme | immédiat | oui |
| `anim.decal.max_bytes_per_character` | entier | 2 097 152 (une cible de 512 × 512 en 8 octets par texel) | 0 à 2³⁰ | o | projet | immédiat | oui |
| `anim.decal.max_per_character` | entier | 16 | 0 à 256 | décalques | projet | immédiat | — |
| `anim.crowd.transition_ms` | entier | 200 | 0 à 2 000 | ms | projet | immédiat | — |
| `anim.crowd.phase_buckets` | entier | 0 (éteint, DEC-349 ; allumé seulement si `bench/animation-foule` montre qu'il ne se voit pas) | 0 à 1 024 | seaux | projet | immédiat | oui |
| `anim.crowd.speed_jitter_permille` | entier | 50 | 0 à 500 | ‰ | projet ; `simulation` | immédiat | — |
| `anim.crowd.stride_match` | booléen | vrai | — | — | projet | immédiat | — |
| `anim.gpu.prefix_depth` | entier | 30 (arXiv 2505.06703, https://arxiv.org/html/2505.06703 §4, figure 4), à mesurer | 1 à 1 024 | niveaux | plateforme | immédiat | — |
| `anim.gpu.max_bones_cook` | entier | 1 024, à relire par plateforme | 64 à 65 535 | os | projet ; plateforme | cuisson | — |
| `anim.gpu.max_instants_per_image` | entier | 2 | 1 à 16 | instants | moteur ; session | immédiat | — |
| `anim.record.max_seconds` | entier | 60 ; 0 = jusqu'à l'arrêt | 0 à 86 400 | s | utilisateur | immédiat | — |
| `anim.record.tolerance_m` | `f32` | 0,0001 (celle du codec) | 0 à 0,01 | m | utilisateur | immédiat | — |
| `anim.record.keep_events` | booléen | vrai | — | — | utilisateur | immédiat | — |
| `anim.record.space` | choix `root`, `world` | `root` | — | — | utilisateur | immédiat | — |
| `anim.residency.idle_release_s` | `f32` | 30 | 0 à 3 600 | s | projet | immédiat | — |
| `anim.sequence.blend_in_ms` | entier | 200 | 0 à 5 000 | ms | projet | immédiat | — |
| `anim.debug.trace_steps` | entier | 120 | 1 à 7 200 | pas | utilisateur ; `only_in = test` | immédiat | — |
| `anim.debug.authority_history_steps` | entier | 240 | 1 à 7 200 | pas | utilisateur ; `only_in = test` | immédiat | — |

**Constantes gardées en dur, et pourquoi** :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `SKELETON_FORMAT_VERSION`, `CLIP_FORMAT_VERSION`, `SKIN_FORMAT_VERSION`, `FACE_FORMAT_VERSION`, `MATCH_FORMAT_VERSION`, `NETWORK_FORMAT_VERSION` | 1 | identifiants de format |
| `BONE_POSE_FLOATS` | 10 | invariant de structure (quaternion, translation, échelle) |
| `PARAM_VALUES` | 16 | largeur fixe de la colonne `AnimParams` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : colonnes `Copy` de largeur fixe) |
| `MAX_GOALS`, `MAX_FEET`, `MAX_VIEWERS`, `MAX_GAME_CURVES`, `MAX_COMBAT_BONES` | 16, 4, 8, 16, 32 | largeur fixe des colonnes ; la valeur employée est un réglage borné par elles |
| `SKIN_WEIGHT_SUM` | 255 | format des poids (somme exacte) |
| `SKIN_MAX_INFLUENCES` | 8 | format de la peau compacte (DEC-335) |
| `FACE_FACTOR_MAX` | 255 | index de colonne sur 8 bits (§3.29.2) |
| `CODEC_BIT_WIDTHS` | table de 0, 3 à 16, 23 bits | format du codec |
| `EVENT_RECORD_BYTES` | 48 | format du message (clé de présentation d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` comprise) |

## 12. Plan de tests et de mesures

Chaque chiffre vient d'un banc de `bench/`, lancé par une commande, avec machine, commande et commit
(`05-criteres-chiffres.md`). Ce que la machine de mesure du moment (MacBook Pro M2 Max, Metal) n'exécute
pas est **conçu sans être mesuré**. Un banc qui compare deux options suit la règle du bruit (DEC-103) et
« tout gain compte » (DEC-130).

### 12.1 Critères du chantier

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` zéro allocation | allocateur qui compte, autour de chaque système et de chaque passe de l'animation, après échauffement, à 1, 100 et 10 000 personnages, avec transitions, solveurs, visages, recherche | `anim_*_allocates_nothing` (un par système) | 0 |
| `C-3` zéro compilation après le chargement | compteur de la couche GPU pendant `bench/animation-foule` | idem | 0 |
| `C-5` scène immobile | personnages immobiles et monde en pause : CPU et GPU de l'animation | `bench/scene-immobile-cpu` étendu ; `still_character_costs_nothing_on_gpu` | 0 µs de calcul de pose et de peau |
| `C-6` régularité | écart type de l'intervalle d'images avec 1 000 personnages animés | `bench/animation-foule` | < 0,5 ms |
| `C-8`, `C-9` | parité des commandes et couverture des réglages | tests de parité du socle | 100 % |
| `C-10` images par seconde | N personnages du même squelette (150 os), mêmes clips, même locomotion, mêmes caméras ; images par seconde moyennes et 1 % le plus lent ; temps CPU et GPU de l'animation publiés à part | `bench/scene-personnages` (scène neuve), N = 10, 100, 1 000, 10 000 | budget à fixer par la mesure |
| `C-11` image plus belle | même scène : écart à l'image de référence ; plus : glissement des pieds (cm/s), pénétration du sol (cm), saut de pose aux transitions (degrés) | `bench/scene-personnages` | budget à fixer par la mesure, pour chaque valeur |
| coût par personnage (brief) | CPU et GPU en fonction du nombre de personnages, avec et sans niveaux | `bench/animation-foule` | publié |

**Réglages du banc** (`05-criteres-chiffres.md`) : réduction de fréquence **allumée**, budget d'animation allumé, chemin vectorisé allumé sur toutes les cibles ; la fiche du banc les écrit.

### 12.2 Bancs préparatoires (avant la validation des choix qu'ils tranchent)

| Banc | Ce qu'il mesure | Ce qu'il tranche |
|------|-----------------|------------------|
| `prep-anim-codec` | octets, rapport, erreur max et 99e centile sur la coque, µs par pose décodée ; notre codec contre ACL 2.2.0 sur les mêmes clips (corpus du banc : clips de 100STYLE, CMU, ACCAD, et des clips de jeu du projet) | `anim.codec.segment_samples` ; la parité visée |
| `prep-anim-codec-disque` | octets sur disque à erreur égale : notre archive, ACL 2.2 nu, ACL 2.2 plus zstd ; temps de transcodage par clip | `anim.codec.archive` |
| `prep-anim-eval-lots` | µs par personnage de 1 à 10 000, 1 à N cœurs, lots de 4, 8, 16 contre un personnage à la fois ; octets par personnage ; x86-64 et arm64 | `anim.batch.lanes`, tri des voies actives |
| `prep-anim-melange` | `Inertial` contre `DeadBlend` contre fondu : µs par transition, saut de position des pieds (cm), écart angulaire à une référence (degrés), transitions rapprochées | `anim.transition.default_kind` |
| `prep-anim-interp-rendu` | erreur de pose sur la coque (cm, par os) d'une interpolation de 30 et 60 Hz vers 120 Hz, clips lents et de combat | `anim.levels.max_interp_error_m`, cadences |
| `prep-anim-courbes` | ns par mélange à 8, 64, 800 courbes et 2, 4, 8 entrées : cases denses contre fusion par nom écrite par nous | preuve de DEC-339 (courbes) |
| `prep-anim-evenements` | ns par événement à 1 000 et 10 000 personnages ; perdus = 0 de 0,1 à 8 fois la vitesse et de 30 à 120 Hz ; ordre identique entre x86-64 et arm64 | preuve de DEC-339 (événements) |
| `prep-ik-solveurs` | µs par solveur et par lot de 1, 16, 64 ; itérations et résidu à 3, 10, 30, 100 m ; rig cuit contre une machine virtuelle écrite dans le banc | `anim.solve.max_iterations.*`, coûts déclarés |
| `prep-ik-sol` | erreur de hauteur du pied (mm) sur escalier, pente, terrain bruité, à trois vitesses : sonde avant, un pas de retard, prédictive, champ de hauteurs ; requêtes par seconde | `anim.ground.max_probes_per_step`, `anim.solve.planted_floor_m` |
| `prep-anim-physique-retard` | écart de pose entre zéro et un pas de retard avec la physique, sur une chute et un choc | une mesure versée à `027` pour `physics.ragdoll.near_distance_m` |
| `prep-poupee-trillion3d` | mêmes scènes de poupée active dans Trillion3D et chez nous (chute, choc, balle, se relever, s'accrocher) ; écart de pose | défauts des profils de poupée (DEC-134) |
| `prep-mm-recherche` | µs et mémoire par recherche : arbre kd, force brute SIMD, boîtes à deux niveaux, GPU ; base d'une heure à 30 Hz | méthode et cadence de `anim_match` |
| `prep-anim-appris-lot` | µs par personnage à 1, 64, 1 024 par lot ; CPU SIMD et GPU ; mémoire des poids | intérêt du lot |
| `prep-face-qmf` | octets et µs par visage : formes creuses contre QMF 8, 10,66, 16 bits ; CPU et GPU ; OpenRigLogic en comparateur | forme des formes de visage |
| `prep-skin-gpu` | ms de carte par million de sommets ; passes de rendu de 1 à 6 qui lisent les sommets ; personnage immobile | forme de la passe |
| `prep-skin-qualite` | écart au maillage de référence (mm) : peau linéaire contre quaternions duaux par région ; coût | régions par défaut |
| `prep-anim-gpu-arbre` | ms de carte et nombre de lancements : remontée par fil contre préfixes ; profondeurs 12, 30, 60, 120 ; 1 000 à 100 000 personnages | `anim.gpu.prefix_depth` |
| `prep-decalques` (partie « personnages ») | ms de carte par décalque, mémoire par personnage, plafond tenu, réutilisation des cibles | `anim.decal.*` |
| `prep-foule-vs-textures` | ms de carte et Mo à 1 000 et 10 000 figurants : clip compressé contre texture cuite | le repli et son seuil |
| `prep-anim-reciblage-contacts` | pénétration du sol, F1 des contacts de pied, glissement : reciblage cuit avec et sans optimisation de contacts | `anim.cook.retarget_contact_opt` |
| `prep-anim-budget` | sous charge croissante, la durée des familles reste sous leur budget, sans pic ; niveaux descendus | défauts des budgets de famille |
| `prep-anim-identite` | classe A identique entre x86-64 et arm64 sur 10 000 pas ; départage de la recherche | option `deterministic` |

### 12.3 Exemple exécutable

`examples/p6-personnage` (brief du chantier, nommé sans lettre) : un personnage qui marche, court,
saute et tombe en poupée active sur un terrain en pente et un escalier, pieds au sol, regard, un visage
qui parle (visèmes cuits), une foule de 1 000 figurants autour ; tout se lance et se pilote par le
terminal (`anim.play`, `anim.state.force`, `anim.param.set`, `anim.character.pose`, `anim.stats`).

### 12.4 Modules au choix (DEC-101)

`off_module_declares_nothing` pour `anim`, `anim_solve`, `anim_face`, `anim_match`, `anim_learned`,
`anim_crowd` ; poids de chaque module dans un jeu livré (octets du binaire avec et sans), publié par
`bench/animation-foule`.

### 12.5 La scène `bench/scene-personnages`

| Élément | Valeur |
|---------|--------|
| personnages | un squelette humain de 150 os, une peau de 30 000 sommets (8 influences au plus), tête sans visage animé pour la mesure de base, puis avec visage (variante) |
| clips | une locomotion (repos, marche, course, quatre directions) prise dans 100STYLE (CC BY 4.0, mention dans la fiche), cuite par notre cuiseur |
| programme | champ de mélange 2D, deux états (au sol, en l'air), transitions par inertialisation, pieds au sol par solveur à deux os, regard |
| comptes | 10, 100, 1 000, 10 000 personnages, sur un terrain plat et une pente ; caméra fixe puis travelling |
| réglages | défauts du projet, écrits dans la fiche (§12.1) |
| mesures | images par seconde moyennes et 1 % le plus lent ; temps CPU de l'animation par personnage ; temps GPU de pose et de peau ; mémoire de l'animation (pose, clips, peau) ; glissement des pieds ; pénétration du sol ; captures à côté de l'image de référence |
| machine | machine de mesure du moment ; tout chiffre porte machine, commande et commit |

Pour 10 000 personnages, les lointains passent à notre niveau 2.

### 12.6 Essais unitaires, par crate

| Crate | Essais (rappel des parties) |
|-------|------------------------------|
| `t3dd_math` (lot `animation-series-de-maths`) | `pose_lanes_same_bits_at_any_place`, `fk_matches_scalar_reference`, `quat_nlerp_lanes_shortest_path`, `deterministic_pose_lanes_same_bits_across_architectures` |
| `t3dd_animation` | §3.18.5, §3.35.4 ; `lod_change_rebuilds_nothing`, `clip_bounds_enclose_every_sample`, `archive_round_trip_bytes`, `cpu_gpu_decode_agree`, `events_never_mutate_during_step`, `class_a_identical_across_architectures`, `no_task_per_character`, `server_build_has_class_a_only`, `off_module_declares_nothing` |
| `t3dd_animation_solve` | §3.26.1 |
| `t3dd_animation_face`, `t3dd_animation_match`, `t3dd_animation_learned` | §3.29.1 |
| `t3dd_animation_cook` | `cook_is_byte_identical`, `toml_and_rust_programs_cook_alike`, `skin_weights_sum_exactly_one`, `gpu_limits_checked_at_cook`, `qmf_reconstruction_within_cook_error`, `visemes_cooked_without_network` |
| `t3dd_editor` (panneaux) | chaque geste d'un panneau appelle une commande (test de parité de l'interface, PIL-11) |

Les essais de carte tournent sur la machine de CI quand elle a une carte ; sinon ils sont compilés et
validés (DEC-142) et marqués « non exécuté ici » dans le rapport du lot.

### 12.7 Ce que le rapport du chantier publie pour l'animation

| Ligne du rapport | Source |
|------------------|--------|
| C-2, C-3, C-5, C-6, C-8, C-9 | essais et bancs de §12.1 |
| C-10 et C-11, par compte de personnages, en moyenne et sur le 1 % le plus lent | `bench/scene-personnages` |
| coût par personnage, CPU et GPU, avec et sans niveaux | `bench/animation-foule` |
| octets des clips face à ACL 2.2, en mémoire et sur disque | `prep-anim-codec`, `prep-anim-codec-disque` |
| glissement des pieds et pénétration du sol | `bench/scene-personnages` |
| événements perdus (0 attendu) | `prep-anim-evenements` |
| chaque « à mesurer » de ce design, avec sa valeur retenue | les bancs de §12.2 |
| ce qui est « conçu sans être mesuré » (plateformes, chemins) | table des chemins (§3.7.1) |

Un critère non mesuré est écrit « non mesuré » ; un critère manqué, « manqué », avec le chiffre et la
cause (`05-criteres-chiffres.md`, règle 6). Une cible de cette partie manquée ne fait pas échouer le
chantier ; elle est publiée avec ce qui manque pour l'atteindre (C-10, règle « plancher et cible »).

Les fiches des bancs suivent `docs/regles/gabarits/banc.md` ; chaque banc enregistre ses réglages effectifs
avec ses résultats (REG-10), et chaque résultat remplacé est effacé du dépôt (DEC-131).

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
| **Peau calculée sur la carte** | montrer les corps animés gardés en mémoire et leur coût | à la demande | personne | oui | tout | spec 019 (issue 331) |
| **Caméra qui suit le corps** | suivre la racine, un os, la boîte, ou rien | rien | personne | oui | tout | spec 019 (issue 331) |
| **Vitesse de lecture** | choisir la vitesse de l'animation montrée | 1 | personne | oui | tout | spec 019 (issue 331) |
| **Os montrés** | montrer tous les os, les os choisis, leurs noms, leurs poids et leurs couleurs | choisis | personne | oui | tout | spec 019 (issue 331) |
| **Pose montrée** | montrer la pose source, compressée, ajoutée ou sans adaptation | compressée | personne | oui | tout | spec 019 (issue 331) |
| **Déplacement du corps** | appliquer, boucler, ignorer ou dessiner le déplacement de l'animation | ignorer | personne | oui | tout | spec 019 (issue 331) |
| **Déformations de l'aperçu** | montrer les formes de déformation et leurs sommets | oui | personne | oui | tout | spec 019 (issue 331) |
| **Peau calculée au processeur** | comparer avec le calcul de la carte | non | personne | oui | tout | spec 019 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Corps animés** | montrer ou cacher les corps animés | montrés | personne | oui | tout | spec 019 (issue 332) |
| **Os** | montrer les os des corps | cachés | personne | oui | tout | spec 019 (issue 332) |

### Éditeur, contenus du projet

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Avis de réimport d'une animation** | prévenir quand la durée change | oui | personne | oui | tout | spec 019 (issue 334) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Os par sommet** | choisir le nombre d'os qui tirent un sommet | 4 | projet, plateforme | oui | tout | spec 019, 374 (issue 341) |
| **Peau calculée une fois** | garder la peau déformée pour les ombres et les rayons | auto | projet | oui | tout | spec 019 (issue 341) |
| **Formes de visage sur la carte** | calculer les formes de visage sur la carte et borner leur poids | oui | projet | oui | tout | spec 019 (issue 341) |
| **Niveaux de détail des corps** | choisir minimum, nombre gardé et chargement | auto | projet, plateforme | oui | tout | spec 019, 017 (issue 341) |
| **Animation des corps hors de l'image** | continuer, ralentir ou arrêter | ralentir | projet, scène | oui | tout | spec 019 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Palier des animations partagées** | choisir le nombre d'animations différentes par palier | auto | projet | oui | tout | spec 019 (issue 342) |

### Physique, collisions et tissu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Physique légère des animations** | choisir le pas minimal et la reprise | auto | projet | oui | tout | spec 019 (issue 344) |

### Animation, personnages et capture

**But (issue 355), à prouver par un essai** : La personne anime un corps et règle chaque aide montrée. Un personnage complet se fait avec des étapes claires.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Cadence des animations** | choisir la cadence et refuser les autres | 30 | projet | oui | tout | spec 019 (issue 355) |
| **Compression des animations** | choisir le seuil et refaire la compression | auto | projet | oui | tout | spec 019 (issue 355) |
| **Animation sur plusieurs fils** | calculer les corps en parallèle | oui | projet | oui | tout | spec 019 (issue 355) |
| **Gauche et droite** | choisir les noms qui se répondent dans un miroir | _l et _r | projet | oui | tout | spec 019 (issue 355) |
| **Valeurs portées par les os** | nommer ces valeurs et choisir leur mélange | aucune | projet | oui | tout | spec 019 (issue 355) |
| **Corps déformé par défaut** | choisir la déformation de départ | livrée | projet | oui | tout | spec 019 (issue 355) |
| **Changements appliqués à l'import** | lancer des changements choisis sur chaque animation | aucun | projet | oui | tout | spec 019 (issue 355) |
| **Fondu entre deux animations** | choisir la durée par défaut | 0,2 s | projet | oui | tout | spec 019 (issue 355) |
| **Choix d'une pose par recherche** | choisir la mémoire et les poses montrées | auto | projet | oui | tout | spec 019 (issue 355) |
| **Choix d'une animation par tableau** | choisir la sorte de tableau créée | simple | personne | oui | tout | (issue 355) |
| **Aimantation entre deux corps** | garder l'écart, choisir position, rotation et taille | toutes | personne | oui | tout | (issue 355) |
| **Couleurs des os** | choisir couleur d'un os simple, choisi, parent ou éteint | charte | personne | oui | tout | (issue 355) |
| **Attaches montrées** | montrer attaches du corps, de la forme ou aucune | attaches actives | personne | oui | tout | spec 019 (issue 355) |
| **Filtre de l'arbre des os** | aplatir, cacher les parents et ouvrir au choix | aplatir | personne | oui | tout | (issue 355) |
| **Dessin des os** | montrer aucun, choisis, parents ou tous | choisis | personne | oui | tout | spec 019 (issue 355) |
| **Couleurs des os et des axes** | choisir couleurs, longueur et épaisseur | charte | personne | oui | tout | (issue 355) |
| **Décor de l'aperçu d'un corps** | choisir sol, lumière, grille et caméra | livré | personne | oui | tout | (issue 355) |
| **Règle de temps** | montrer images, secondes, pourcentage et clés | images | personne | oui | tout | spec 019 (issue 355) |
| **Vitesse de lecture de l'aperçu** | choisir de 0,1 à 10 | 1 | personne | oui | tout | spec 019 (issue 355) |
| **Documents d'animation** | ouvrir chaque animation dans un onglet neuf | non | personne | oui | tout | (issue 355) |
| **Corps d'aperçu d'un autre personnage** | permettre un corps ou une peau différents | oui | personne | oui | tout | (issue 355) |
| **Commandes du corps montrées** | montrer, cacher ou poser devant la scène | montrées | personne | oui | tout | spec 019 (issue 355) |
| **Axes et points vides montrés** | montrer axes au choix, points vides et taille des axes | axes au choix | personne | oui | tout | spec 019 (issue 355) |
| **Glisser une commande** | choisir l'effet d'un glissement, le repère et ce qui se choisit | déplacer | personne | oui | tout | spec 019 (issue 355) |
| **Plusieurs corps ensemble** | montrer tous les corps, les choisis ou leurs parties | choisis | personne | oui | tout | (issue 355) |
| **Arbre des commandes** | ranger par partie, aplatir, suivre le choix | suivre | personne | oui | tout | (issue 355) |
| **Sortes montrées dans l'arbre des commandes** | montrer os, commandes, références et prises | toutes | personne | oui | tout | (issue 355) |
| **Vue en schéma** | montrer le schéma et les seules prises vides | montré | personne | oui | tout | (issue 355) |
| **Remise à zéro à la compilation** | remettre commandes, pose et file d'attente | oui | personne | oui | tout | (issue 355) |
| **Bornes d'un graphe de commandes** | choisir la mémoire du calcul et l'annulation des poses | auto | personne | oui | tout | (issue 355) |
| **Poses gardées** | choisir les dossiers des poses et leur miroir | dossier du projet | projet | oui | tout | (issue 355) |
| **Graphe des commandes** | choisir compilation, enregistrement, recherche et éclairage des liens | automatique | personne | oui | tout | (issue 355) |
| **Transfert entre deux corps** | montrer réglages, variables et valeurs changées | réglages | personne | oui | tout | spec 019 (issue 355) |
| **Outils directs sur la forme** | choisir forme, groupe, peau, sculpture ou os | forme | personne | oui | tout | (issue 355) |
| **Peinture des poids** | choisir pinceau, force, miroir, couleurs et bords | moyen | personne | oui | tout | spec 019 (issue 355) |
| **Valeurs d'animation** | choisir chiffres après la virgule et lignes ouvertes | 3 | personne | oui | tout | (issue 355) |
| **Dessin sur la vue** | choisir couleur, épaisseur et précision du trait | charte | personne | oui | tout | (issue 355) |
| **Scène d'interaction entre corps** | montrer poses d'entrée, cibles et critères | ensemble actif | personne | oui | tout | (issue 355) |
| **Graphe de données de forme** | calculer tout seul ou à la demande, et montrer la durée | tout seul | personne | oui | tout | (issue 355) |
| **Nouvel atelier d'animation** | choisir colonnes, filtres, onglets et compilation | livrés | personne | oui | tout | (issue 355) |
| **Export de plusieurs animations** | remplacer, garder les liens et les ajouts | remplacer | personne | oui | tout | (issue 355) |
| **Dossiers récents d'animation** | garder les dossiers ouverts | gardés | personne | oui | tout | (issue 355) |
| **Personnages à pièces variables** | compiler tout seul, attendre ou refuser dans l'éditeur | tout seul | personne | oui | tout | (issue 355) |
| **Import d'un visage** | partir d'une forme, d'un personnage ou d'un modèle | modèle | personne | oui | tout | (issue 355) |
| **Export d'un personnage** | exporter forme, matières ou fichier de dessin | aucun | personne | oui | tout | (issue 355) |
| **Étape du personnage** | choisir corps, tête, yeux, dents, cils, peau, maquillage ou tenue | tête | personne | oui | tout | (issue 355) |
| **Vue du personnage** | choisir visage, corps, mains, pieds ou loin | visage | personne | oui | tout | (issue 355) |
| **Accessoires et tenues** | porter, retirer et préparer un accessoire | aucun | personne | oui | tout | (issue 355) |
| **Lumière et qualité de l'atelier** | choisir décor de lumière, finesse et textures | studio | personne | oui | tout | (issue 355) |
| **Textures de peau calculées** | choisir le modèle et le nombre de fils | auto | personne | oui | tout | (issue 355) |
| **Dossiers et noms des personnages** | choisir noms, dossiers et reprise d'un ancien personnage | livrés | projet | oui | tout | (issue 355) |
| **Assemblage du personnage** | appliquer et refaire l'aperçu à chaque changement | oui | personne | oui | tout | (issue 355) |
| **Jeu d'acteur calculé** | montrer image, points, courbes, profondeur et deux vues | deux vues | personne | oui | tout | (issue 355) |
| **Visage pris par une caméra** | prendre tête, rotation et image de contrôle | tête | personne | oui | tout | (issue 355) |
| **Sources de mouvement** | choisir les sources et l'ensemble du départ | aucune | projet, personne | oui | tout | (issue 355) |
| **Lien direct avec les sources** | choisir délais, rythme et reprise | auto | projet | oui | tout | (issue 355) |
| **Images reçues mises en ordre** | choisir réserve, attente et correction d'horloge | auto | projet | oui | tout | (issue 355) |
| **Couleurs d'état du mouvement reçu** | choisir couleurs et taille du texte | charte | personne | oui | tout | (issue 355) |
| **Programme de réception** | choisir cadence, copies, reprise et mémoire | 60 images | personne | oui | tout | (issue 355) |
| **Trace du mouvement** | montrer le trajet d'une commande dans le temps | non | personne | oui | tout | spec 019 (issue 355) |
| **Import des visages mesurés** | choisir axes, unités, niveaux et données gardées | livrés | projet, personne | oui | tout | (issue 355) |
| **Animations, valeurs avancées** | choisir calcul en parallèle, cadence, mélange et compression | auto | projet, plateforme | oui | tout | spec 019 (issue 355) |
| **Recherche de mouvement, valeurs avancées** | choisir méthode, tri et débogage | auto | projet, personne | oui | tout | spec 019 (issue 355) |
| **Budget des animations, valeurs avancées** | choisir durée, priorités et cadence | 1 ms | projet, plateforme | oui | tout | spec 019 (issue 355) |
| **Commandes de corps, valeurs avancées** | choisir calcul, contrôle et physique | auto | projet, personne | oui | tout | spec 019 (issue 355) |
| **Graphes de calcul des corps, valeurs avancées** | choisir compilation et contrôle | auto | personne | oui | tout | spec 019 (issue 355) |
| **Déplacement des personnages, valeurs avancées** | choisir pas, pente, sol et débogage | livrées | projet, scène | oui | tout | spec 019 (issue 355) |
| **Personnages composés, valeurs avancées** | choisir mémoire, niveaux et textures | auto | projet, plateforme | oui | tout | spec 019 (issue 355) |
| **Visages et personnages réalistes, valeurs avancées** | choisir calcul, qualité et modèle | auto | projet, personne | oui | tout | (issue 355) |
| **Prise de mouvement, valeurs avancées** | choisir retard, réserve et envoi | auto | projet, personne | oui | tout | (issue 355) |
| **Contraintes entre objets, valeurs avancées** | choisir ordre, compensation et contrôle | auto | personne | oui | tout | spec 019 (issue 355) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Poids, os et formes de visage** | choisir corps, peau, attaches et formes | tous | personne | oui | tout | spec 019 (issue 360) |
| **Animations importées** | choisir plage, cadence, clés et courbes | toute la durée | personne | oui | tout | spec 019 (issue 360) |
| **Objet fixe changé en corps** | choisir squelette, os et noms | un os | personne | oui | tout | spec 019 (issue 360) |
