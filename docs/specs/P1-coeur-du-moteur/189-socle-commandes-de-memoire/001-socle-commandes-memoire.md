# 189 — `socle-commandes-memoire`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : les quatre commandes du socle que core-L7b n'écrit pas, chacune telle que le §9 de core.md

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/050-lots-lots-inscrits-le-2026-11-30-apr.md`

- **Id** : `socle-commandes-memoire` (neuf, 2026-12-05 ; `core.md` amendement 30 point 4 ; P1, avant la porte de P1, hors du chemin de la première fenêtre)
- **Contenu** : les quatre commandes du socle que `core-L7b` n'écrit pas, chacune telle que le §9 de `core.md` la promet : `memory.arena.list` (les comptes de l'arène de chaque worker publiés dans sa place à la fin d'une étape, `Scheduler::arena_list`) ; `memory.pool.list` (un annuaire des pools de `t3dd_alloc`, aucune écriture de plus par insertion ni par retrait, aucun verrou ; les vivants publiés par le propriétaire à son point de service) ; `memory.trim` (la demande posée, le vidage au nœud S5 du lot qui suit : `World::trim`, puis l'étape `trim` de chaque module en marche ; la réponse quand le vidage est fait, jamais en bloquant un lot ; dans un hôte sans piste, les arènes et `allocator`) ; `memory.pressure.simulate` (un alias : les fonctions de commande `simulate_facts` et `clear_facts` de `t3dd_settings/src/commands/session.rs` rendues publiques, garde `development_only` comprise ; `none` par `clear_facts` ; annulation `undone_by = result`) ; un maillon qui manque dans `t3dd_frame`, `t3dd_module`, `t3dd_ecs` ou `t3dd_engine/src/run/**` hors de son exception s'arrête au départ, il ne s'écrit pas hors des fichiers du lot ; la réponse de `memory.trim` porte ce que rend un vidage de service (magasins, monde, emplacements de l'anneau), que `frame-vidage` n'écrit qu'au journal (`frame.md` amendement 37)
- **Fichiers possédés** : `crates/t3dd_engine/src/engine_commands/memory.rs` (neuf) ; dans `engine_commands/mod.rs`, la ligne `mod` et les quatre entrées du jeu ; `crates/t3dd_tasks/src/participant/worker.rs` (trois écritures), `crates/t3dd_tasks/src/participant/mod.rs` (les trois compteurs de `SlotState`), `participant/scheduler.rs` (`arena_list`), `lib.rs` ; `crates/t3dd_alloc/src/pool/directory.rs` (neuf), `pool/mod.rs`, `lib.rs` ; `crates/t3dd_settings/src/commands/session.rs` (les deux fonctions rendues publiques) et, s'il le faut, `service.rs` ; par exception, dans `crates/t3dd_engine/src/run/source.rs`, la demande `ServiceDemand::TRIM` levée par la commande et le retour du nœud S5 à la réponse différée ; ses essais ; le second qui fusionne reprend `develop` et porte l'accord
- **Dépend de** : `core-L7b` et `tasks-fin-sans-blocage` fusionnés ; jamais en même temps que `reglages-ecriture-admin` ni `commandes-plan-de-confirmation` (`session.rs`) ; avec `frame-L9` (`engine_commands/mod.rs`), le second qui fusionne reprend `develop` ; son rang, après ce qui est en cours, est un choix du plan (DEC-266)
- **Critère de fin** : `tools/check.sh` ; les quatre commandes répondent dans un hôte sans piste et dans un hôte à conducteur ; l'écart suivi de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` fermé ; chaque essai vu rouge sur sa faute posée ; `l2_no_allocation::a_warm_scheduler_allocates_nothing` toujours vert ; les trois écritures de l'arène faites seulement quand un compte change
- **Tests et bancs portés** : `memory_trim_then_status_shows_what_each_owner_gave_back`, `a_simulated_pressure_trims_every_running_module`, `arena_list_reads_every_worker`, `pool_list_names_every_pool_by_tag`, `publishing_pool_counts_costs_nothing_per_insert`, `pressure_simulate_is_fact_simulate`, `memory_trim_allocator_is_refused_while_release_is_never`, `memory_trim_dry_run_frees_nothing`, `memory_trim_in_a_host_without_a_track_says_each_scope`, `pressure_simulate_none_gives_the_reading_back` ; les quatre noms ajoutés à `the_foundation_commands_answer_in_every_host`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
