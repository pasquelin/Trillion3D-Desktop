# 069 — `commandes-pour-le-monde`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : points 1 à 7 de commandes.md amendement 65 : ValueText (les valeurs d'un type nommé à l'ex

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/034-lots-lignes-de-tableau-modules-ressources.md`

- **Id** : `commandes-pour-le-monde` (créé par le conducteur le 2026-12-09, demandes de l'amendement 44 d'`ecs.md` ; `commandes.md` amendement 65 point 8)
- **Contenu** : points 1 à 7 de `commandes.md` amendement 65 : `ValueText` (les valeurs d'un type nommé à l'exécution), la conversion des places par la porte, les `args` imbriqués de `command.batch` et `command.call` en places, les mondes prêtés d'un passage (`lends_tracks`), le réglage `command.value_max_bytes` ; page du manuel `docs/help/en/world/world-commands.md` (la forme d'une valeur, le passage d'un monde à l'autre)
- **Fichiers possédés** : `crates/t3dd_command/src/value.rs` (neuf), `crates/t3dd_command/src/gate.rs`, `crates/t3dd_command/src/batch.rs`, `crates/t3dd_command/src/schema.rs`, `crates/t3dd_command/src/envelope.rs`, `crates/t3dd_command/src/registry.rs`, `crates/t3dd_command/src/decl.rs`, `crates/t3dd_command/src/context.rs`, `crates/t3dd_command/src/boundary.rs`, `crates/t3dd_command/src/lib.rs`, `crates/t3dd_command/src/settings.rs`, `crates/t3dd_command/src/tests/mod.rs`, `crates/t3dd_command/src/tests/values.rs` et `crates/t3dd_command/src/tests/lent.rs` (neufs) ; `crates/t3dd_command_macros/src/attrs.rs` et `crates/t3dd_command_macros/src/set.rs` (l'attribut `lends_tracks`) ; par exception, `crates/t3dd_engine/src/settings/command.rs` (la déclaration du réglage) et la ligne `serde_json` du `Cargo.toml` racine
- **Dépend de** : vérifiées par `git diff --name-only develop...<branche>` le 2026-12-09 : `P1-audit-macros` (`crates/t3dd_command_macros/src/attrs.rs`), `doublons-9`, `doublons-9-en-jeu`, `doublons-9-fiabilite` et `doublons-10a` (`src/tests/mod.rs`) ; **il part après la fusion de `commandes-L13`** (en cours ; fichiers communs : `crates/t3dd_command/src/boundary.rs`, `src/envelope.rs`, `src/registry.rs`, `src/lib.rs`, `src/tests/mod.rs`) **et ne tourne jamais en même temps que `commandes-L14`** (les mêmes, plus `src/context.rs`) **ni que `commandes-L15`** (`src/gate.rs`, `src/decl.rs`, `crates/t3dd_command_macros/src/set.rs`) (`ecs.md` amendement 76, validé) ; il n'a aucun fichier commun avec `ecs-L8b` (premier temps), qui part sans l'attendre ; il ouvre `ecs-L8b-valeurs` (`ecs.md` amendement 52 points 1 et 6 (b) (c)) ; il ne tourne en même temps ni qu'`ecs-L10a` ni que `facade-pour-le-monde` (la page `docs/help/en/world/world-commands.md` : le second part de la page du premier fusionné) ; il ouvre aussi `frame-mondes-pretes` (`frame.md` amendement 40)
- **Critère de fin** : les essais du point 7, `tools/check.sh`
- **Tests et bancs portés** : `a_value_slot_takes_any_json_and_gives_it_back` ; `a_value_past_its_bound_is_refused_at_its_field` ; `a_value_refused_names_its_path_inside_the_argument` ; `a_wide_integer_in_a_value_is_text` ; `a_command_without_value_slot_reads_as_before` ; `the_schema_of_a_value_slot_is_any_json` ; `nested_args_are_objects_never_texts` (gardé) ; `a_null_args_is_an_empty_object_and_a_list_is_refused` ; `a_move_dry_run_reads_both_lent_worlds` ; `lends_tracks_out_of_its_rules_is_refused_at_the_registration` ; `a_global_call_checks_its_tracks_at_acceptance` ; `a_call_whose_worlds_are_not_lent_waits_and_says_its_tracks` ; `global_calls_behind_a_waiting_move_keep_their_order` ; `a_track_closed_while_a_move_waits_ends_it_not_found` ; `nothing_is_read_when_no_call_lends` ; **pas lancé**

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
