# 334 — `porte-chargement-modules`

- **Famille** : P3
- **État** : FUSIONNÉ le 2026-12-18
- **Ce que c'est** : la liste de chaque forme remise à shader, la porte attendue avant mark_loading_done

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 5
- **Lot** : `porte-chargement-modules`
- **Design** : `core.md` (§15.88, point 5) ; `012-graphe-de-rendu`)
- **Ce qu'il apporte à l'image** : la liste de chaque forme remise à `shader`, la porte attendue avant `mark_loading_done`
- **Attend** : `core-porte-de-chargement`, `gpu-L6`, `graphe-L1`, `graphe-compilation-de-fond`, `shader-L1`
- **Sans le mainteneur ?** : oui

## Précisions écrites par le lot (2026-12-18)

Ces précisions remplacent l'ancien amendement render-graph 5 (DEC-322). Aucune promesse n'est retirée (DEC-264). Aucun réglage, commande, sujet, code d'erreur ni dépendance neufs ; aucun `unsafe`.

1. **Ce que le lot fait.** Le module `gpu` s'inscrit aux réveils de la fenêtre de chargement (`loading_watch`). Il appelle `GpuDevice::mark_loading_done` à la première fermeture. `render_graph` prend une retenue et dépose chaque forme compilée ou lâchée dans le dépôt `render.shape_pipelines`. `shader` prend une retenue, admet chaque liste (`admit_shape`) et relâche chaque forme lâchée (`release`). Il dit `done(e)` quand aucun paquet n'est demandé ni lu et que sa porte est vide. Un hôte qui installe `shader` finit donc son chargement (essai `host_with_shader_ends_its_loading`).
2. **Le nom du dépôt et ses deux valeurs vivent dans `t3dd_gpu`** (`SHAPE_PIPELINES_DEPOT`, `ShapePipelines`, `ShapeReleased`, `src/pipeline/shape_list.rs`), écrits une fois. `render_graph` et `shader` les lisent sans dépendre l'un de l'autre.
3. **La fenêtre se lit à chaque point de service.** Tant que la fenêtre `e` est ouverte, `render_graph` compte les sorties dont une compilation est en vol ou attend sa pose. Il dit `done(e)` une fois, quand ce compte est nul et qu'il ne doit plus rien au dépôt. Une sortie ouverte après l'ouverture de la fenêtre la retient donc aussi. Après ce `done`, rien ne la rouvre.
4. **Une compilation interrompue pendant une fenêtre est relancée une fois par sortie et par fenêtre.** Interrompue une seconde fois, elle n'est plus relancée et ne retient plus la fenêtre (D16). La forme d'avant reste. Appui : la borne de relances des superviseurs (Erlang/OTP, *Supervisor Behaviour*, « maximum restart intensity », erlang.org, lu le 2026-12-18).
5. **Les variantes gardées n'existent pas encore** (lot `graphe-variantes`). Une forme remplacée est lâchée aussitôt, et déposée lâchée après la forme neuve : un pipeline commun aux deux ne reste jamais sans propriétaire chez `shader`. Essai : `dropped_variant_is_posted_released`. Le propriétaire tient sur 64 bits : 8 de préfixe (`t3dd_gpu::OwnerHead::RenderGraph = 0x01`, `Fixed (format)`), 20 de place de sortie, 36 de numéro de forme, jamais réemployé.
6. **Un refus de `admit_shape` doit se voir** (`shader.unknown_pipeline`, `shader.no_device`). La forme refusée n'est pas admise et ne retient rien. **Décision de l'agent qui conduit (2026-12-18)** : un compteur `shapes_refused` dans `shader.status`, avec le code du dernier refus. Il ne crée aucune surface neuve. Une personne le voit dans l'état du module. Un sujet `shader.shape_refused` est écarté : ce serait une surface de plus. Aucun appelant d'aujourd'hui ne produit ce cas. **Écrit** : `admit_shape` compte chaque refus (`ShaderCounts::shapes_refused`, `last_shape_refusal`) au point de service. Il fait une addition et copie un code statique, sans allocation. Rien ne passe dans l'image. `shader.status` les rend (`shapes_refused`, `last_shape_refusal`, absent avant le premier refus). Essai : `refused_shape_is_counted`. Appui (DEC-313) : un compteur croissant à chaque échec, rendu à 0 avant le premier (Prometheus, *Instrumentation*, « Failures » et « Avoid missing metrics », prometheus.io/docs/practices/instrumentation, lu le 2026-12-18).
7. **Le module qui s'arrête dépose ses formes lâchées** dans son `stop`, autant que la boîte en tient. Ce qu'elle ne tient pas part avec le module. `shader` garde alors des propriétaires sans forme, jusqu'à sa propre relance. **Le preneur qui s'arrête réveille les déposants.** Fenêtre ouverte, `render_graph` garde la valeur que le dépôt plein lui a rendue. Il ne dit pas `done` tant qu'il la garde. Quand `shader` s'arrête (éteint, panique, relance), l'hôte réveille chaque déposant de ses dépôts (`Board::loading_life_ended`). `render_graph` lit alors qu'aucun preneur ne tourne. Il lâche ce qu'il gardait et peut dire `done`. Coût : une demande de service par déposant, à la fin d'une vie seulement, jamais dans l'image. Essai : `full_depot_poster_is_woken_when_its_taker_stops`.
8. **Le point de service sans tableau des sorties** (`graph_compiler` absent) lit quand même la fenêtre et le dépôt. Il dit `done(e)` quand aucune sortie n'attend, et dépose ce qu'il doit.
9. **Fichiers hors de la liste du design, par exception** : `crates/t3dd_gpu/src/lib.rs` (réexportation) ; `t3dd_gpu/src/module/tests_loading.rs` ; `t3dd_render_graph/src/{lib.rs, loading_tests.rs, graphs_tests.rs, graphs.rs}` ; `t3dd_shader/src/{lib.rs, loading_tests.rs, sealed_tests/loading.rs, sealed_tests/mod.rs, module.rs, module/tests.rs, commands/mod.rs, system.rs}` (`system.rs` : le compteur du point 6) ; `t3dd_shader/src/sealed_tests/system.rs` (une aide d'essai rendue visible) ; `crates/t3dd_module/src/host/board.rs` (le réveil du point 7) et son essai dans `crates/t3dd_module/tests/cases/loading.rs` ; l'aide d'essai partagée `SilentLoadingRelay` dans `crates/t3dd_module/src/test_support.rs` (une seule écriture, sous les deux barrières de la règle 07) ; les pages d'aide `docs/help/en/rendering/shaders.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, `docs/help/en/gpu-and-display/gpu.md`.
10. **Un essai ne sépare pas sa faute.** `shader_wakes_on_the_last_creation_end` passe aussi sans le réveil de `watch_pipeline_ends_for` : la fin de la construction de la table des variantes sert aussi le module. L'essai garde la preuve de bout en bout. `module_woken_at_each_pipeline_end` (`gpu-pipelines-vie`) prouve ce réveil seul.
11. **Coût.** Dans l'image : rien. Au service de `render_graph` : trois lectures atomiques quand rien ne change ; une boîte et une copie de la liste par forme, seulement avec un preneur. Au service de `shader` : une prise sans verrou dans la file du dépôt, deux lectures de la porte. Au service de `gpu` : une lecture atomique de la fenêtre et du drapeau de l'appareil.

**Défauts.** D6 : `mark_loading_done` vient seulement à la fermeture, après la porte de `shader`. D13 : rien n'attend dans l'image. D16 : sans preneur, rien n'est fait ; une compilation qui panique est relancée une fois par fenêtre. D4 : aucune allocation dans l'image. Les autres : sans objet.

**État de l'art (DEC-313), vérifié le 2026-12-18.** Le suivi d'achèvement avant la transition d'état, sans minuterie, reste la forme courante en Rust : `iyes_progress` et `bevy_asset_loader` (docs.rs). Godot précompile les pipelines au chargement et s'appuie sur des « ubershaders » pour le reste (*Reducing stutter from shader compilations*, docs.godotengine.org). Aucune technique plus récente ne remplace ces mécanismes pour ce lot.

## Rapport

Le lot tient les points 1 à 11 ci-dessus. Ce qu'il change :

| Crate | Ce qui change |
|-------|---------------|
| `t3dd_gpu` | le dépôt des formes et ses deux valeurs (`shape_list.rs`) ; `gpu` appelle `mark_loading_done` à la première fermeture de la fenêtre de chargement |
| `t3dd_render_graph` | la fenêtre lue à chaque point de service ; `done` dit une fois ; une compilation interrompue relancée une fois par sortie et par fenêtre ; les formes lâchées déposées à l'arrêt |
| `t3dd_shader` | les formes prises après le suivi de la fin du chargement ; le compteur `shapes_refused` et le code du dernier refus dans `shader.status` |
| `t3dd_module` | les déposants d'un dépôt réveillés quand son preneur s'arrête |

**Vérification.**
- Relecture complète : deux tours.
  - Le tour 1 a nettoyé le code (une aide d'essai, une expression de relance, `owed` vidé une fois, l'horloge lue seulement avec un compilateur). Il a trouvé deux défauts réels : une forme prise après la fin du chargement entrait dans la porte ; un déposant n'était pas réveillé quand son preneur s'arrêtait. Les deux sont corrigés, chacun avec un essai vu en échec d'abord.
  - Le tour 2 n'a trouvé aucun défaut réel. Deux cas théoriques, liés au lot `gpu-L9` (plusieurs cartes), sont notés pour ce lot.
- Conformité : aucun écart majeur ; quatre écarts mineurs (commentaires, longueur de phrases), tous corrigés.
- `tools/check.sh` passé le 2026-12-18, essais scellés des shaders compris ; étapes `fmt`, `doc`, `conformity`, `hardcoded` repassées après les retouches de commentaires.
