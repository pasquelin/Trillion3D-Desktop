# La longueur d'un envoi d'essai et le périphérique du module, écrits une fois dans les essais

Spec : [`001-gpu-sommaire-et-validation.md`](../001-gpu-sommaire-et-validation.md) · amendement 73 de cette spec.

**Précision, « La longueur d'un envoi d'essai et le périphérique du module, écrits une fois dans les essais »** — validé par le mainteneur le 2026-12-16 (questionnaire). (2026-12-16 ; jumeaux : `core.md` amendement [`106-une-seule-mesure-des-allocations-des-essais-et-la-poignee`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/106-une-seule-mesure-des-allocations-des-essais-et-la-poignee.md), `ecs.md` amendement 78, `commandes.md` [`010-commandes-api-publique.md` §4](../../../P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md), `ordonnanceur.md` amendement [`082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit`](../../../P1-coeur-du-moteur/005-ordonnanceur-de-taches/amendements/082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit.md), `reglages.md` amendement 70, `workspace.md` amendement [`058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois`](../../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois.md) ; **aucune promesse retirée** (DEC-264), aucun réglage, aucune commande, aucun code d'erreur, aucune dépendance neuve, aucun `unsafe` ; **aucun texte écrit ne change** ; **rien dans le livré** : une aide d'essai sous les deux barrières). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_gpu::test_support::length_of(bytes) -> u64`** (neuve, publique, sous les deux barrières du module) : la longueur d'un envoi comme un essai la compte. Les deux `fn length_of` (`src/retire/tests.rs`, `tests/objects_no_allocation.rs`) la prennent. | `crates/t3dd_gpu/src/test_support.rs` |
| 2 | **Interne aux essais** (aucune API) : `device_of(world)`, le périphérique du module tel que l'état du monde le donne, n'est plus écrit qu'une fois, dans `src/module/tests.rs` (`pub(crate)`) ; les essais de `src/pipeline/tests.rs`, qui prenaient déjà leurs aides de ce module, l'importent. | `crates/t3dd_gpu/src/{module,pipeline}/tests.rs` |
| 3 | **Coût** : aucun ; rien dans le livré. | — |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (une aide d'essai écrite une fois) ; l'implémenteur n'avait pas d'outil de recherche sur internet, et il n'y avait rien à y chercher.
