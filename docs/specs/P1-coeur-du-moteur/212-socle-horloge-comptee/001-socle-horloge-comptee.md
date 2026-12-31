# 212 — `horloge-comptee`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : neuf le 2026-11-30 (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 223 (4)) : un compteur des lectures de Mon

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `horloge-comptee`
- **Contenu** : neuf le 2026-11-30 (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 223 (4)) : un compteur des lectures de `MonotonicClock` sous une option d'essai de `t3dd_base`, pour prouver par un essai que l'hôte des modules au repos ne lit aucune horloge ; **hors du chemin de la première fenêtre**
- **Fichiers possédés** : `crates/t3dd_base/src/time.rs` et ses lignes de `Cargo.toml` ; par exception : `crates/t3dd_module/tests/cases/host.rs` (le compte ajouté à l'essai du repos) ; la ligne de dépendance d'essai de `crates/t3dd_module/Cargo.toml` (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 234 (i))
- **Dépend de** : `core-L6b`, `copies-modules`
- **Critère de fin** : `tools/check.sh`
- **Tests et bancs portés** : `serving_at_rest_allocates_nothing` compte zéro lecture d'horloge au repos

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
