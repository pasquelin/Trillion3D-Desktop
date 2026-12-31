# 110 — `reglages-cle-au-milieu`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la dérivation Settings sait placer la clé d'un réglage à clé au milieu de son nom (frame.f

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-cle-au-milieu` (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 3, 2026-11-27)
- **Contenu** : **la dérivation `Settings` sait placer la clé d'un réglage à clé au milieu de son nom** (`frame.family.*.budget_permille`, `module.*.initial_state`) : une seule étoile, un segment entier, refus à la compilation sinon ; rien ne change pour un réglage dont la clé est à la fin ; rien ne change à l'exécution. La forme de l'attribut se fixe par amendement à son départ, sur la proposition de son auteur. Aucun nombre en dur ; **forme fixée** (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 4, 2026-11-27) : `name = "…"` dans l'attribut, sept refus à la compilation
- **Fichiers possédés** : **fixés à son départ** (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 4) : dans `crates/t3dd_settings_macros/src/` : `attrs.rs`, `expand.rs`, `lib.rs` (la doc), `expand/tests.rs` (une ligne de module et les deux textes attendus qui changent), `expand/tests/key_in_name.rs` (neuf : les refus) ; `crates/t3dd_settings/tests/derive_key_in_name.rs` (neuf : le cas accepté) ; un paragraphe de `docs/help/en/settings/settings.md` ; jamais `crates/t3dd_settings/tests/derive_settings.rs` (tenu par `reglages-defaut-par-cle`) ; **à sa reprise de `develop`, après la fusion de `reglages-defaut-par-cle`** (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 4 (f)) : `crates/t3dd_settings/tests/derive_settings.rs` (pour y prendre les deux aides du module commun, rien d'autre) et le module commun des tests qui les reçoit ; **fait à sa reprise de `develop`** (conformité finale, 2026-11-27) : une parenthèse du paragraphe du manuel écrit par `reglages-defaut-par-cle` (elle contredisait la règle : le paragraphe renvoie maintenant à la section « The files », où la règle est dite une fois) ; dans `expand/tests.rs`, le test renommé `keyed_former_name_holds_its_key_once`, étendu à trois anciens noms ; `crates/t3dd_settings/tests/derive_common/mod.rs` est le module commun des tests
- **Dépend de** : `reglages-defaut-par-cle` fusionné d'abord (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 4 (f)) ; avant `frame-L3b` et `core-L6`
- **Critère de fin** : ses tests ; `dev.hardcoded.check` sur ses fichiers ; `tools/check.sh`
- **Tests et bancs portés** : `keyed_name_with_the_key_in_the_middle`, `keyed_name_with_two_stars_is_refused` ; à la reprise : `keyed_default_of_a_key_in_the_middle_is_given_and_explained`, `keyed_default_of_a_key_in_the_middle_is_refused_at_freeze` (les seuls qui passent par la dérivation de bout en bout, tant que l'hôte d'essai des commandes déclare `lane.*.weight` à la main : voir `essais-communs`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
