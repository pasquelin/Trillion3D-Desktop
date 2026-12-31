# 189 — `socle-commandes-memoire`

- **Famille** : P1
- **État** : FAIT (fusionné le 2026-12-24)
- **Ce que c'est** : les quatre commandes du socle que core-L7b n'écrit pas, chacune telle que le §9 de 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `socle-commandes-memoire` (neuf, 2026-12-05 ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4` (archive) point 4 ; P1, avant la porte de P1, hors du chemin de la première fenêtre)
- **Contenu** : les quatre commandes du socle que `core-L7b` n'écrit pas, chacune telle que le §9 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` la promet : `memory.arena.list` (les comptes de l'arène de chaque worker publiés dans sa place à la fin d'une étape, `Scheduler::arena_list`) ; `memory.pool.list` (un annuaire des pools de `t3dd_alloc`, aucune écriture de plus par insertion ni par retrait, aucun verrou ; les vivants publiés par le propriétaire à son point de service) ; `memory.trim` (la demande posée, le vidage au nœud S5 du lot qui suit : `World::trim`, puis l'étape `trim` de chaque module en marche ; la réponse quand le vidage est fait, jamais en bloquant un lot ; dans un hôte sans piste, les arènes et `allocator`) ; `memory.pressure.simulate` (un alias : les fonctions de commande `simulate_facts` et `clear_facts` de `t3dd_settings/src/commands/session.rs` rendues publiques, garde `development_only` comprise ; `none` par `clear_facts` ; annulation `undone_by = result`) ; un maillon qui manque dans `t3dd_frame`, `t3dd_module`, `t3dd_ecs` ou `t3dd_engine/src/run/**` hors de son exception s'arrête au départ, il ne s'écrit pas hors des fichiers du lot ; la réponse de `memory.trim` porte ce que rend un vidage de service (magasins, monde, emplacements de l'anneau), que `frame-vidage` n'écrit qu'au journal (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A37)
- **Fichiers possédés** : `crates/t3dd_engine/src/engine_commands/memory.rs` (neuf) ; dans `engine_commands/mod.rs`, la ligne `mod` et les quatre entrées du jeu ; `crates/t3dd_tasks/src/participant/worker.rs` (trois écritures), `crates/t3dd_tasks/src/participant/mod.rs` (les trois compteurs de `SlotState`), `participant/scheduler.rs` (`arena_list`), `lib.rs` ; `crates/t3dd_alloc/src/pool/directory.rs` (neuf), `pool/mod.rs`, `lib.rs` ; `crates/t3dd_settings/src/commands/session.rs` (les deux fonctions rendues publiques) et, s'il le faut, `service.rs` ; par exception, dans `crates/t3dd_engine/src/run/source.rs`, la demande `ServiceDemand::TRIM` levée par la commande et le retour du nœud S5 à la réponse différée ; ses essais ; le second qui fusionne reprend `develop` et porte l'accord
- **Dépend de** : `core-L7b` et `tasks-fin-sans-blocage` fusionnés ; jamais en même temps que `reglages-ecriture-admin` ni `commandes-plan-de-confirmation` (`session.rs`) ; avec `frame-L9` (`engine_commands/mod.rs`), le second qui fusionne reprend `develop` ; son rang, après ce qui est en cours, est un choix du plan (DEC-266)
- **Critère de fin** : `tools/check.sh` ; les quatre commandes répondent dans un hôte sans piste et dans un hôte à conducteur ; l'écart suivi de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` fermé ; chaque essai vu rouge sur sa faute posée ; `l2_no_allocation::a_warm_scheduler_allocates_nothing` toujours vert ; les trois écritures de l'arène faites seulement quand un compte change
- **Tests et bancs portés** : `memory_trim_then_status_shows_what_each_owner_gave_back`, `a_simulated_pressure_trims_every_running_module`, `arena_list_reads_every_worker`, `pool_list_names_every_pool_by_tag`, `publishing_pool_counts_costs_nothing_per_insert`, `pressure_simulate_is_fact_simulate`, `memory_trim_allocator_is_refused_while_release_is_never`, `memory_trim_dry_run_frees_nothing`, `memory_trim_in_a_host_without_a_track_says_each_scope`, `pressure_simulate_none_gives_the_reading_back` ; les quatre noms ajoutés à `the_foundation_commands_answer_in_every_host`

## Précisions de la spec (2026-12-23)

### Fichiers possédés en plus, et pourquoi

| Fichier | Raison |
|---------|--------|
| `crates/t3dd_frame/src/conductor/service.rs`, `conductor/mod.rs` (l'export), `service/nodes.rs`, `Cargo.toml` (`public-deps`) | le lot de service porte la portée demandée et rapporte ce que chaque propriétaire a rendu (`LotTrim`) ; sans ce maillon, la réponse n'a rien à dire. Seule exception accordée dans `t3dd_frame` |
| `crates/t3dd_module/src/service.rs` | le nœud du vidage des modules suit la portée et écrit dans la même réponse |
| `crates/t3dd_engine/src/boot/mod.rs` | une ligne : la file des demandes (`TrimAsks`) publiée avec le registre, sans état global au processus |
| `crates/t3dd_engine/src/boot/facts.rs`, `run/pressure.rs`, `service_only/mod.rs` | le fait `memory.pressure` donné au service des réglages est le niveau **lu**. Le niveau simulé y prenait sa place, et `none` rendait la simulation |
| `crates/t3dd_engine/src/run/sink.rs`, `service_only/mod.rs` | les valeurs de `memory.*` remises à la file, et la pression suivie dans un hôte sans piste |
| `crates/t3dd_alloc/src/settings.rs`, `trim.rs`, `pressure.rs` | `memory.trim.on_pressure` et `memory.trim.scope_on_pressure` gardés en vigueur, lus sans verrou au retour du lot |
| `crates/t3dd_alloc/src/account.rs`, `pool/blocks.rs` | un compte relu de l'annuaire des pools ; les emplacements retirés d'un bloc rendu gardés en un nombre, pour qu'une croissance ne relise pas chaque emplacement |
| `crates/t3dd_tasks/src/participant/attached.rs`, `preparation/helpers.rs`, `preparation.rs` (l'essai) | le fil attaché, le gardien du temps et les aides de préparation terminent aussi une étape d'arène |
| `crates/t3dd_settings/src/commands/mod.rs`, `set.rs`, `admin_writes.rs` | les fonctions partagées rendues publiques : effet, plan et contrôle de confirmation |
| les essais de ces crates | |

### `memory.trim`

- Une aide de préparation et le gardien du temps terminent aussi une étape d'arène : une demande de vidage y est servie.
- C'est un travail de fond (`phase = background`). Il dort pendant le vidage ; aucun lot ne l'attend. L'arrêt du moteur ou une annulation lui répond comme à tout travail.
- Les demandes sont servies une à une, dans leur ordre. Deux portées différentes reçoivent chacune leur réponse. Une demande de plus que 64 en attente est refusée.
- Un vidage des modules que le budget du lot coupe reprend au lot suivant. La réponse attend la fin et compte chaque lot une fois.
- Une portée sans tampons laisse les emplacements libres de l'anneau. Une portée sans pools laisse les blocs des magasins. Un vidage après une pointe garde son comportement et ne répond à personne.
- Les octets des arènes ne sont pas dans la réponse : chaque worker vide la sienne à la fin de son étape ou à son repos. `parts` dit `asked` ; `memory.arena.list` montre le résultat.
- Le vidage au repos est neuf. Il sert une demande dans un hôte qui ne joue aucune image.
- Le conducteur appelle `Scheduler::advance_stage` à chaque cycle qui reprend un lot (demande 317). Un worker qui ne se repose jamais vide donc son arène avant sa tâche suivante. Plusieurs lots revenus au même cycle ne font qu'une fin d'étape.
- Le plan rend `bytes_removed` à zéro. L'estimation est dans `changes`, car `Plan` n'a pas de champ propre pour elle. La spec 186 ajoute ce champ.

### La pression

- Une montée de pression déclenche un vidage. Une pression qui dure n'en déclenche pas d'autre. Une montée de `warning` à `critical` en déclenche un second.
- Une pression qui oscille ne déclenche qu'un vidage par fenêtre `memory.arena.high_water_window_s` (10 s par défaut). Un retour au même niveau, ou à un niveau plus bas, attend la fin de la fenêtre. Le premier lot principal qui suit vide alors, si la pression dure encore. Un niveau plus haut vide tout de suite.
- Un niveau lu qui change pendant une simulation est donné au service des réglages. `none` rend donc le dernier niveau lu.
- Un vidage de pression refusé parce que trop de demandes attendent est redemandé par le lot suivant. Un vidage perdu est redemandé par le premier lot principal qui suit la fin de la fenêtre, si la pression dure encore.
- La lecture au retour du lot principal n'emploie que des lectures atomiques. Un hôte sans piste la fait à la fin de son lot.
- Une portée `allocator` refusée est remplacée par `all`, et le journal le dit.
- Un hôte qui démarre efface un niveau simulé resté d'un hôte précédent du même processus.

### `memory.pressure.simulate`

- Une seule valeur simulée. `setting.fact.simulate` et `setting.fact.clear` changent aussi celle que lisent les vidages.
- Un fait `memory.pressure` simulé qui n'est pas un niveau est refusé (`setting.argument_invalid`).
- Le résultat rend `previous`, le niveau simulé d'avant ou `none`. La déclaration `undone_by = result` n'est pas encore écrite : son mécanisme arrive avec la spec 186, qui la posera sur cette commande.

## Rapport

Les quatre commandes `memory.arena.list`, `memory.pool.list`, `memory.trim` et `memory.pressure.simulate` répondent dans un hôte avec ou sans piste.

- **Relecture complète** : faite par un agent neuf, trois tours, le dernier sans défaut réel. Elle a corrigé les réponses perdues, l'arrêt trop lent, les vidages répétés d'une pression qui oscille et les arènes jamais vidées des aides de préparation.
- **Conformité** : faite par un autre agent neuf. Le code est conforme, avec deux promesses en partie tenues, portées à la spec 186 : `undone_by = result` et les octets du plan dans leur champ.
- **Contrôles** : GitHub vert sur macOS, Linux et Windows (passages 51508348565 et 51508348893, tête `49d8c298b`).
- **Essais vus rouges** : huit, sur leur faute posée. `a_trim_never_served_is_lost_and_one_too_many_is_refused` n'a pas été vu rouge.
- **Fait depuis** : un worker qui ne se repose jamais vide son arène à la fin d'une étape (demande 317) ; les deux essais qui manquaient sont écrits (demande 318).
- **Reste** : `memory.pool.list` rend une liste vide tant qu'aucun module ne crée de pool. Le premier qui en crée un appelle `Pool::publish_counts` à son point de service.
- **Non mesuré** : aucun banc n'a tourné. Le coût dans une image est prouvé par lecture et par essais.
