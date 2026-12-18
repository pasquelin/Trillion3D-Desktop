# 248 — `commandes-L15`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les fichiers de commandes.md amendement [`041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent`](../007-commandes-et-pilotage/amendements/041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent.md) point 1

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-L15`
- **Contenu** : `commandes.md` amendement [`038-les-arrets-de-l-auteur-de-core-l6-la-portee-admin`](../007-commandes-et-pilotage/amendements/038-les-arrets-de-l-auteur-de-core-l6-la-portee-admin.md), tel que le précisent `commandes.md` amendement [`041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent`](../007-commandes-et-pilotage/amendements/041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent.md) points 1 et 2 : `ADMIN_SWITCHED`, `RegistryBuilder::admin_switched`, l'attribut `switches_module` et sa vérification à l'étape 4 ; `WaitOn::Ending` ; le retrait du refus temporaire (point 49) ; la page du manuel mise à jour ; `commandes.md` amendement [`041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent`](../007-commandes-et-pilotage/amendements/041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent.md) point 4 (a) et (b) ; s'ajoute : le mot atomique des capacités, `Registry::set_capabilities`, et la lecture de la porte (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 159) ; essai `capabilities_follow_the_installed_modules`
- **Fichiers possédés** : les fichiers de `commandes.md` amendement [`041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent`](../007-commandes-et-pilotage/amendements/041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent.md) point 1
- **Dépend de** : `core-L6` ; `commandes-sources` (le fichier `registry.rs`)
- **Critère de fin** : `command-parity` ; `tools/check.sh`
- **Tests et bancs portés** : `switching_an_admin_module_needs_admin`, `switching_a_plain_module_needs_no_admin`, `an_ending_wait_answers_on_its_event`, `an_ending_wait_says_pending_at_its_deadline` ; avant la porte de P1 ; **pas lancé** ; ligne refaite le 2026-11-29 (`commandes.md` amendement [`041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent`](../007-commandes-et-pilotage/amendements/041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent.md)) ; **2026-12-01** : part après la fusion de `commandes-reprise-panique` (mêmes `context.rs`, `jobs.rs`, `gate.rs`), et après celle de `commandes-reprise-une-place` (mêmes `jobs.rs`, `gate.rs`, `context.rs`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
