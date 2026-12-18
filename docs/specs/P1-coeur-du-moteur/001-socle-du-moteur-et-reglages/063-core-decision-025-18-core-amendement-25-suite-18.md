# core — amendement 25, suite 18
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

Réglages ajoutés au §9 (`EngineCoreSettings`) :

| Réglage | Type | Défaut et origine | Bornes | Unité | Portée ; sources | Prise d'effet |
|---------|------|-------------------|--------|-------|------------------|---------------|
| `engine.project_dir` | chemin | le dossier de travail du processus au lancement (`std::env::current_dir`), `machine = none` ; `reasoning:` un hôte lancé dans son projet le trouve sans option, comme `cargo` | un dossier lisible ; sinon le démarrage est refusé, le chemin dans le message | — | moteur ; session seulement (`--project`, `--set`) : un fichier du projet ne peut pas désigner le projet | au démarrage (`reload(host)`) |
| `engine.service_only.lot_budget_us` | entier | règle dérivée : la période d'un pas de `frame.sim.rate_hz` résolu, en microsecondes, arrondie vers le bas (8 333 µs à 120 pas par seconde), `reads = [frame.sim.rate_hz]`, `machine = none` ; `reasoning:` un hôte sans piste sert ses commandes au rythme d'un hôte qui en a une | 1 à 1 000 000 (au-dessus d'une seconde, une réponse attendrait plus qu'une personne ne patiente ; le premier élément d'une passe part toujours, budget épuisé ou non) | µs | moteur, projet, session | au lot suivant |
| `engine.service_only.drain_retry_us` (points 266 et 267) **— remplacée par l'amendement 35 point 3 (d)** : renommé `engine.post_retry_us` (domaine `engine`, `EngineSettings`), l'ancien nom lu par `renamed_from` ; même règle, mêmes bornes ; sert aussi à la reprise d'un poste refusé par la façade de l'hôte à pistes, et prend effet au refus suivant dans les deux hôtes | entier | règle dérivée : la plus grande de `engine.service_only.lot_budget_us` et de 100 (la borne basse : la règle reste dans les bornes, REG-6), `reads = [engine.service_only.lot_budget_us]`, `machine = none` ; `reasoning:` un refus de poser le vidage du journal vient d'une étagère `Service` ou d'une réserve pleine, que les workers vident en une période de lot ; plus court, la boucle se réveille pour un nouveau refus | 100 à 1 000 000 | µs | projet, session | à la décision de dormir suivante |

Lots (remplacent la ligne L7 du §14) :

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L7a façade, registre d'abord | points 2 à 11 ; `HostLaunch`, `start`, `RunningHost`, `ServedBy` (esquisses ci-dessous) | dans `crates/t3dd_engine` : `src/lib.rs` (il y déclare `pub mod run;` et crée `src/run/mod.rs`, un commentaire de module, à `L7b` dès sa fusion), `src/boot/**`, `src/settings/**`, `src/tasks/**`, `src/service_only/**`, `src/host/**`, `src/stop.rs`, `tests/l7a_*.rs`, ses lignes de `Cargo.toml` et l'option `descriptions` (DEC-234) ; `examples/p1-settings-host/**` (`Cargo.toml`, `src/main.rs`, `README.md`, `tests/mcp_settings.rs`) et son entrée dans `members` du `Cargo.toml` racine ; `docs/help/en/commands-and-automation/settings-host.md` (neuve ; la ligne de `docs/help/en/README.md` par l'agent qui conduit) ; **exceptions écrites** : la ligne `DETERMINISTIC_BUILT` de `crates/t3dd_math/src/lib.rs` et la ligne `DESCRIPTIONS_BUILT` de `crates/t3dd_reflect/src/lib.rs` | L5 ; `reglages-L4b`, `commandes-L11`, `ordonnanceur-L5` (fusionnés) ; `commandes-L4d` (`commandes.md` amendement 33) ; les lots de levée `levee-base`, `levee-math`, `levee-alloc`, `levee-journal-collections-profiling`, `levee-reflect`, `levee-settings`, `levee-command`, `levee-mcp-utcp`, `levee-tasks`, `levee-ecs-a`, `levee-frame` ; **pas** `frame-L3`, L6, L8, `commandes-L3`, `levee-scene`, `levee-project` | les tests ci-dessous ; `cargo tree -p p1-settings-host -e normal` ne tient ni `rmcp`, ni `tokio`, ni `hyper`, ni `clap` ; aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; `tools/check.sh` |
| L7b façade, le reste | ce que la ligne L7 du §14 garde hors des points 2 à 11 : la création du conducteur, son attache, ses `ServiceHooks` (qui appellent l'application du socle de `L7a` au point de service, et `World::apply_rules` sur les mondes rentrés quand `ecs.*` change), la première image, `initial_frame_period` (`ordonnanceur.md` amendement 26 point 9) ; les modules (`declare` dans l'ordre du tri, leurs ensembles inscrits par là, `prepare`, `install`, arrêt) ; `engine.role`, ses refus, les pistes d'un rôle par commande, l'option `multiplayer-test` de l'exemple ; le fait `memory.copy_saturation_threads` (rangé dans `os.user_cache_dir`) ; les capacités de l'hôte ; `link` selon le profil ; les commandes du socle (`journal.*`, `memory.*`, `error.*`, `name.*`, `engine.*`, `profiling.status`, `profiling.trace.*`) ; l'exemple `p1-simulation` et ses coquilles (table du §14) ; C-2 ; `check_presence` ; `directory_bytes_reported` ; `engine_role_needs_what_it_needs` ; la fermeture du conducteur dans l'ordre d'arrêt (point 10) ; **les commandes d'état de la boucle** (point 289, 2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité) : `FRAME_SET` donné au registre et le lecteur du tableau (`StatusReader`) publié avant le gel, le tableau donné au conducteur (`set_status_board`) avant sa première image, dans un hôte qui fait tourner un conducteur seulement ; **le nom du projet donné au registre des commandes** avant le gel (`RegistryBuilder::project`, point 290, 2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité) | `crates/t3dd_engine/src/run/**` (coquille de `L7a`), `tests/l7b_*.rs`, ses lignes de `Cargo.toml` (DEC-234) ; dans `examples/p1-simulation` : `Cargo.toml`, `src/main.rs`, `README.md`, `src/engine_modules.rs`, `tests/alloc_frame.rs`, `tests/alloc_per_task.rs`, `tests/frame_status.rs` (point 289), les coquilles des autres lots jusqu'à sa fusion, et l'entrée de l'exemple dans `members`. Exceptions du point 289 : dans `crates/t3dd_engine/src/boot/mod.rs`, la liste des jeux donnés au registre et celle des valeurs publiées, avec la création du tableau ; une phrase de `docs/help/en/frame/frame.md`. Exception du point 290, dans le même fichier : l'appel de `RegistryBuilder::project` avant le gel, la fonction qui tire le nom du dossier du projet et son essai. Fichier de la façade qu'un autre lot possède : `crates/t3dd_engine/src/profiling_trace.rs` (les dix commandes `profiling.trace.*` et leurs réglages, `workspace.md` amendement 30 points 4, 6 et 10 ; dix, `pause` et `resume` comprises, amendement 25 point 270), au lot `profilage-traces`, qui prend aussi, par exception, la ligne qui l'inscrit dans `src/lib.rs`, après la fusion de `L7b` s'il est ouvert | `L7a` ; L5, L6, L8 ; `ordonnanceur-L5` ; `frame-L3` ; `commandes-L3` (son premier pas du second temps suffit ; `RegistryBuilder::project`, point 290) ; `levee-ecs-b` (`World::apply_rules`) ; `levee-project` (la marque lit `descriptions`) ; `frame-L6a` (point 289) | C-2, les deux tests ; `engine_role_needs_what_it_needs` ; `project.module.check_presence` ; `directory_bytes_reported` ; `frame_status_answers_through_the_host_registry` (point 289) ; `the_registry_names_the_project_of_the_host` et `a_project_name_that_is_no_text_is_replaced` (point 290) ; aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main |

Tests de `L7a` : dans `crates/t3dd_engine/tests/l7a_*.rs`, `boot_order_holds` (les horloges avant tout fil, les faits lus une fois, le gel avant l'ordonnanceur, l'ordonnanceur avant les valeurs du socle), `every_declared_set_inscribed_once`, `key_declared_twice_names_both_sets`, `command_line_wins_over_files`, `file_value_out_of_bounds_reported_with_its_range`, `foundation_settings_take_effect_at_the_next_lot` (mémoire, journal, noms, commandes, ordonnanceur), `reload_host_setting_waits_for_the_next_launch`, `kept_settings_resolve_without_their_reader` (`frame.*`, `ecs.*`), `build_settings_read_and_refused_on_write`, `topology_reread_only_when_its_settings_differ`, `scheduler_has_no_frame_period_without_a_track`, `energy_state_follows_power_facts`, `service_only_loop_sleeps_at_rest`, `service_only_lot_allocates_nothing_when_nothing_changes`, `service_only_lot_budget_follows_its_setting`, `registry_ends_on_facade_thread`, `pending_user_files_written_at_stop` ; dans `examples/p1-settings-host/tests/mcp_settings.rs`, le programme lancé en sous-processus comme le fait un client : `mcp_lists_describes_and_reads_every_setting`, `mcp_write_refused_without_a_grant`, `mcp_written_setting_reads_back_with_its_source` (lancé avec `--grant control`), `project_file_checked_at_start`, `stdout_holds_only_mcp_messages`, `host_stops_when_input_ends`.

Esquisses de signatures (aucun corps) :

```rust
/// What the program of a host gives the facade at launch.
pub struct HostLaunch {
    pub kind: HostKind,
    pub profile: HostProfile,
    pub arguments: Vec<String>,
    /// The sets of the crates the facade does not link (`mcp.*` for the settings host).
    pub sets: &'static [&'static SettingSetDecl],
}

/// Steps 1 to 6 of §3.7: clocks, facts, registry, files, freeze, scheduler, socle values.
pub fn start(launch: HostLaunch) -> Result<RunningHost, EngineError>;

impl RunningHost {
    /// Runs `serve` on a dedicated thread of role `Service` and the service-only loop on the
    /// calling thread, until `serve` returns; then stops in order (point 10).
    pub fn serve_without_track(self, serve: Box<dyn FnOnce(ServedBy) -> std::io::Result<()> + Send>) -> std::process::ExitCode;
}

/// What a server of the host receives.
pub struct ServedBy { /* the frozen registry, an agent source, dedicated threads, resolved sets */ }
impl ServedBy {
    pub fn commands(&self) -> Arc<Registry>;
    pub fn agent_source(&self) -> CallSource;
    pub fn spawn_dedicated(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> std::io::Result<()>;
    pub fn resolved(&self, set: &'static SettingSetDecl) -> Box<dyn Reflect>;
}
```

