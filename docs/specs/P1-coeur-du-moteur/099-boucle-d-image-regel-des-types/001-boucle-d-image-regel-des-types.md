# 099 — `frame-regel`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : point 4 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 (`004-monde-entites-et-composants` 44.1 (b)) : world.types.reload 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-regel` (créé par le conducteur le 2026-12-09, demandes de la précision 44 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `002-boucle-d-image/014-decoupage-en-lots.md` A40.5)
- **Contenu** : point 4 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 (`004-monde-entites-et-composants` 44.1 (b)) : `world.types.reload` dans un hôte qui tourne, le regel hors liaison, fait au service ; et les trois charges que lui reporte `004-monde-entites-et-composants` 79.1 (point 4, point 1) : **lever `ecs.binding_open`** (le refus de `world.types.reload` sur un monde lié et de son essai à blanc ; essai `types_reload_with_a_binding_waits_for_its_service`, qui attend alors le service au lieu du refus), **remettre la mise en file** (`World::ask_rekey`, `WorldCells::types_waiting`, `World::types_reloaded`, `scheduled: true` dans `TypesReloadResult` ; essai `types_reload_in_a_running_host_rekeys_at_the_service`), **rappeler `name_relation_keys` après `apply_rekey`**, par une entrée interne de `t3dd_ecs` ou par l'ouverture qu'il faudra, pour qu'un type de lien ajouté par un regel prenne la règle réglée (essai `a_link_type_added_by_a_reload_takes_its_set_rule`) ; page du manuel `docs/help/en/frame/frame.md`, après `frame-mondes-pretes`
- **Fichiers possédés** : `crates/t3dd_frame/src/conductor/cycle.rs`, `crates/t3dd_frame/src/conductor/lot.rs`, `crates/t3dd_frame/src/conductor/service.rs`, `crates/t3dd_frame/src/service/birth.rs`, `crates/t3dd_frame/src/service/nodes.rs` (S6), `crates/t3dd_frame/src/service/mod.rs`, `crates/t3dd_frame/src/service/rekey.rs` (neuf), `crates/t3dd_frame/src/commands/declared.rs` et `crates/t3dd_frame/src/commands/board.rs`, `crates/t3dd_frame/tests/rekey.rs` (neuf) ; par exception, `crates/t3dd_engine/src/run/source.rs`
- **Dépend de** : `frame-mondes-pretes`, `ecs-L8b` (premier temps seul, `004-monde-entites-et-composants` 76.1, validé : `prepare_rekey`, `apply_rekey`, la demande et l'issue dans le monde), `facade-pour-le-monde` (les déclarations publiées) ; `doublons-9-en-jeu`, `doublons-9-fiabilite` et `doublons-10a` (`crates/t3dd_engine/src/run/source.rs`)
- **Critère de fin** : —
- **Tests et bancs portés** : `types_reload_in_a_running_host_rekeys_at_the_service` ; `a_refused_reload_keeps_the_graphs_and_the_world_and_is_said` ; `the_rekey_pause_is_one_lot_of_rekey` ; `types_reload_is_refused_in_a_running_pair` ; `a_link_type_added_by_a_reload_takes_its_set_rule` ; **pas lancé**

## Rapport

**Fait.**

- `world.types.reload` marche dans un hôte qui tourne. L'appel répond `scheduled: true` ; `ecs.binding_open` ne le refuse plus.
- La façade recompile les graphes de la piste à côté de l'image, puis le point de service prépare les clés, puis un lot de regel échange tout.
- Un refus garde le monde, ses clés et ses graphes. `world.status` et l'événement `world.types_reloaded` le disent.
- Un type de lien ajouté prend la règle de son réglage (`World::follow_relation_keys`, qui rappelle `name_relation_keys`).
- `frame.status` dit `rekeys` et `rekey_pause_ns_max`.
- L'aide le décrit : `docs/help/en/frame/frame.md`, « The reload of the types ».

**Précisions et sources.** Elles sont écrites dans `002-boucle-d-image`, après A40.4.

**Hors des fichiers possédés.**

| Fichiers | Pourquoi |
|----------|----------|
| `t3dd_ecs` : `commands/`, `entity/world.rs`, `registry/error.rs`, `settings/relation.rs` et leurs essais | la mise en file, le refus levé, le refus `GraphsNotBuilt`, la règle des liens |
| `t3dd_tasks` : `graph/compile.rs`, un essai de `graph/api.rs` | savoir qu'aucun ouvrier ne tient plus un graphe |
| `t3dd_module` : `host/recipe.rs`, `host/worlds.rs`, `host/mod.rs` et leurs essais | la recette des graphes d'un rechargement ; `types_changed`, sans appelant, devient `reload_types` |
| `t3dd_frame` : `conductor/cycle/rekey.rs` (neuf), `service/template.rs`, `step/boundary.rs`, les formes et essais de `frame.status` | l'échange, et la demande de service posée par le nœud 1 |

**Essais.** Chacun a été vu rouge sous sa faute.

| Essai | Faute posée |
|-------|-------------|
| `types_reload_in_a_running_host_rekeys_at_the_service` (1 et 4 ouvriers, même résultat) | le refus `ecs.binding_open` remis |
| `types_reload_with_a_binding_waits_for_its_service`, `types_reload_waits_while_a_share_lives` | la même |
| `a_refused_reload_keeps_the_graphs_and_the_world_and_is_said` (six refus) | l'issue du refus non gardée |
| `the_rekey_pause_is_one_lot_of_rekey` | un second lot de regel |
| `types_reload_is_refused_in_a_running_pair` (une vraie paire, option `paired-tracks`) | la paire non lue au point de service |
| `an_exchange_that_waits_holds_its_track_alone_and_ends` | l'échange refusé une fois, jamais relancé |
| `a_stop_during_an_exchange_gives_the_modules_back` | le paquet gardé à l'arrêt |
| `a_panic_of_an_observer_at_its_new_keys_ends_the_reload_all_the_same` | l'issue non gardée au lot suivant |
| `a_link_type_added_by_a_reload_takes_its_set_rule` | les noms des liens non relus |
| `every_graph_of_the_track_takes_the_new_keys` | les autres graphes non installés |
| `a_cycle_without_a_reload_allocates_nothing` | une liste faite à chaque cycle |
| `a_reload_of_the_types_waits_for_the_window_to_close` | la fenêtre de retour en arrière non lue à la préparation |
| `a_cleared_slot_keeps_its_place` | un graphe dit libre trop tôt |
| `the_graphs_of_a_reload_carry_its_types_and_end_with_its_refusal` (façade) | le refus non dit à l'hôte |
| `a_reload_of_another_world_brings_its_graph_of_service` (façade) | le graphe de service oublié |
| `a_reload_whose_graphs_cannot_be_built_is_said_to_its_world` (façade) | le refus de compiler non dit ; le refus perdu avec son lot |
| `a_reload_whose_graphs_are_never_taken_is_said_to_its_world` (façade) | le refus des graphes non dit au monde |
| `a_reload_given_up_with_an_installation_refused_is_said_to_its_world` (façade) | le refus des graphes, rendu avec celui d'une installation, non dit au monde |
| `the_host_follows_the_types_of_a_world_whose_graph_of_steps_is_refused` (façade) | les types en place non dits à l'hôte |

**Contrôles sur GitHub (`tools/check.sh --lot`, Linux).** Vert : 53113368554 (`1be7b23`), 53117610521 (`ce9a410`, Linux et macOS). Fautes vues rouges sur Linux : 53114931299, puis à la relecture 53124273785 et 53130428456 (branches jetables supprimées).

**Limites.**

- L'hôte d'aujourd'hui publie ses déclarations une seule fois, au démarrage. Un rechargement y répond donc `rekeyed: false`. Un type neuf viendra de l'échange du code du jeu (P7), qui publiera un autre gel.
- L'hôte ne forme encore aucune paire. Sa recette ne compile pas le graphe de service qui vérifie une paire (`ServiceVariant::CheckedGroup`) : l'hôte qui formera une paire devra l'apporter à un rechargement.
- Un graphe de pas que le monde refuse deux fois après l'échange laisse la piste sans pas. Le journal le dit. Le même rechargement ne la répare pas : le monde a déjà ces types. Le prochain graphe de pas la répare : un module ou un réglage le demande.
- La façade ne compile pas d'autre graphe que celui de pas et celui de service. Une piste qui en a un autre (la resimulation) refuse le rechargement tant que sa façade ne l'apporte pas (`CompiledTypes::with_more`).
- L'absence de verrou sans rechargement se lit dans le code : une comparaison par cycle. Aucun essai ne compte les verrous du conducteur.
- Aucune durée n'est mesurée par un banc. En jeu, `t3dd frame status` donne la plus longue pause.

Relecture complète et conformité : à faire par l'agent qui conduit.
