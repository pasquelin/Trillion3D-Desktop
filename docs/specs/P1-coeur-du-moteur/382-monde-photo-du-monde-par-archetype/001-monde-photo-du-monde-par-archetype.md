# 382 — `ecs-L10c`

- **Famille** : P1
- **État** : EN PARTIE FAIT
- **Ce que c'est** : Monde : photo du monde pour le retour en arrière

## Contenu

Absent de la liste jusqu'au 2026-12-20. Table des lots de P1 : après `ecs-L10b` et `ecs-L8b`.

## Rapport

**En partie fait.** La photo complète et ses commandes ne sont pas codées. Les textes validés laissent six points ouverts : `002-monde-photo-complete.md` propose une réponse à chacun.

| Point (`004-monde-entites-et-composants` 75.16) | État | Preuve (`crates/t3dd_ecs/tests/l10c_photo.rs`) |
|--------------------------------------------------|------|------------------------------------------------|
| photo par ligne ou par bloc | fait | `photo_forms_agree` |
| étalonnage (`calibrate_photo`, `World::set_photo_costs`) | fait ; l'appel est à `frame-etalonnage-photo` | `the_costs_of_the_forms_are_timed_and_checked` |
| réglage `ecs.rollback.block_copy_margin` | fait | `the_margin_moves_the_choice_of_the_form` |
| liens prédits | fait | `predicted_link_accepted`, `relation_rollback_exact` |
| liens d'une entité ramenée | fait | `an_entity_brought_back_finds_its_links_not_predicted` |
| aucune allocation pour les liens, à l'écriture dans le pas comme à la photo | fait | `the_links_allocate_nothing_once_warm` |
| refus `ecs.rollback_cell_unavailable` | fait | `rollback_refused_when_cell_unavailable` |
| photo complète, sous `full-photo` | **pas fait** | — |
| commandes `world.rollback.photo.*` | **pas fait** | — |

**Choix pris.**

- Sans étalonnage, la photo garde ligne par ligne. Un type `replace_recorded` garde toujours ligne par ligne.
- Un lien prédit est gardé quand un de ses deux bouts est suivi. Un lien non prédit revient seulement avec une entité ramenée.
- Le plancher ne monte plus pour un lien défait par une destruction. Il monte encore pour un lien non prédit qui détruit sa source, fait sur une entité suivie.
- Des pas rejoués redonnent les mêmes liens aux mêmes handles. Seule une entité née dans ces pas renaît sous un handle neuf (`008-multijoueur-par-defaut-et-liens-entre-entites.md` §3.17.2) ; `relation_rollback_exact` vérifie les deux.
- Sans source de contenu (`World::set_cell_content`), le monde suppose que chaque cellule peut être redonnée.

**Limite connue.** Un système `cosmetic` peut détruire une entité hors simulation qui est la cible d'un lien prédit. Le contrôle lit seulement les types des archétypes.
