# 149 — `reglages-ecriture-directe`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : une écriture directe n'a qu'un juge : le contrôle d'avance sur les valeurs en marche dispa

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-ecriture-directe` (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md` point 55 (a), (b) et (g))
- **Contenu** : **une écriture directe n'a qu'un juge** : le contrôle d'avance sur les valeurs en marche disparaît de l'écriture, le jugement qui suit la série reste seul ; une écriture masquée répond `done` avec `setting.masked` ; une écriture juste sur la structure résolue n'est pas refusée ; une écriture admise paie un contrôle, pas deux ; rien de mort ne reste ; `setting.fact.list` rend un fait sous la forme que `--fact` relit ; un monde dont les valeurs imposées sont levées ne garde pas l'imposition d'avant (point 55 (g)). Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; **point 56** : l'essai à blanc rend le verdict de l'écriture, et sert de contrôle d'avance aux commandes qui écrivent un fichier du projet ou de la plateforme ; **point 57** : l'essai à blanc posé dans une passe juge en place, sans copie ; un ensemble jugé une fois par commande ; une valeur pour une autre plateforme jugée seule ; deux tests par la plateforme où l'on tourne ; **point 58** (premier tour de relecture) : un `auto` jugé comme une valeur, une valeur commune jugée aussi dans chaque contexte qui copie l'ensemble, le contrôle d'avance ne résout que ce qu'il juge, aucune libération dans la passe, le nom de plateforme refusé d'abord
- **Fichiers possédés** : `crates/t3dd_settings/src/registry/engine.rs` (l'écriture et son contrôle d'avance), `src/fact.rs`, `src/commands/**` pour la réponse de `setting.fact.list`, `tests/registry/**`, `tests/commands_calls/**`, `docs/help/en/settings/settings.md` si une phrase en dépend ; point 56 : `src/commands/project.rs` (le seul contrôle d'avance), `src/file/command_line.rs`, `src/file/mod.rs` (l'écrivain d'un fait), `crates/t3dd_mcp/src/settings.rs` (un test) ; point 57 : `tests/commands_calls/host.rs` (un ensemble d'essai qui admet la plateforme), `src/commands/forms.rs` (une description), `docs/help/en/settings/settings.md` ; `src/commands/set.rs` (la seule description de `setting.platform.set`, point 57 (c)) ; **exception du troisième tour** (2026-11-27) : `src/decl.rs` (le seul commentaire de doc de `SettingSetValue::read` : elle copie un texte ou une liste, un contrôle d'ensemble les lit par `value_as`) ; `src/registry/mod.rs`, `src/registry/publish.rs` (le seul remplacement du motif de libération par `release_into`, quatrième tour) ; **conformité finale** (2026-11-27) : `src/registry/build.rs` (les deux seuls appels de `check_value`, qui perd son paramètre de contexte devenu inutile)
- **Dépend de** : `levee-settings` ; en même temps que les refusions des autres levées (aucun fichier commun)
- **Critère de fin** : `cargo test -p t3dd_settings` ; `tools/check.sh`
- **Tests et bancs portés** : `a_masked_write_into_a_checked_set_is_done_and_says_masked`, `a_write_right_with_a_waiting_value_is_not_refused`, `a_listed_fact_reads_back`, `a_world_that_leaves_its_authority_keeps_nothing_of_it`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
