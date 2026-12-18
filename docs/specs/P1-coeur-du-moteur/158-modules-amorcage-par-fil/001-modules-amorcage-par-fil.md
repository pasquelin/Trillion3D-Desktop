# 158 — `modules-amorcage`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un module inscrit sa tâche d'amorçage par PrepareContext::enlist_priming ou DedicatedConte

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `modules-amorcage` (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 54 ; **sur le chemin de la première fenêtre, DEC-258**)
- **Contenu** : un module inscrit sa tâche d'amorçage par `PrepareContext::enlist_priming` ou `DedicatedContext::enlist_priming` (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 142, `ordonnanceur.md` amendement [`030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom`](../005-ordonnanceur-de-taches/amendements/030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom.md) point 15) ; tenu par le compilateur, sans refus à l'exécution ; rien au registre de l'arrêt (point 85) ; environ 60 lignes
- **Fichiers possédés** : `crates/t3dd_module/src/prepare.rs` (la méthode) ; exceptions : `crates/t3dd_tasks/src/threads.rs` (`DedicatedContext::enlist_priming`) et `crates/t3dd_tasks/src/opener.rs` ; et, exception de fichier donnée le 2026-11-30 à l'arrêt de l'auteur, `crates/t3dd_module/src/opener.rs` pour un seul accès interne à la crate (`pub(crate)`, de `ModuleOpener` à son `TaskOpener`), sans lequel `PrepareContext` ne peut pas déléguer comme le point 54 le dit : rien de public ne change ; et, exception de fichier donnée le 2026-11-30 après la relecture complète (un essai recopiait la mise en place des essais de la crate), `crates/t3dd_module/tests/cases/priming.rs` (neuf) et sa ligne dans `crates/t3dd_module/tests/cases/mod.rs`, où vit l'essai de la méthode ; et, exception donnée le 2026-12-01 après la conformité finale, `docs/help/en/scheduler/scheduler.md`, pour décrire l'inscription depuis la préparation et depuis un fil du module
- **Dépend de** : `core-L6`, `tasks-amorcage`
- **Critère de fin** : les essais de `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 142 ; `tools/check.sh`
- **Tests et bancs portés** : tests des deux crates ; `gpu-L3` l'attend ; **écrit le 2026-11-30** (branche `lot/P1-modules-amorcage`) ; relecture complète : premier tour propre, ses constats faibles fermés par l'auteur ; conformité finale du 2026-12-01 : oui après retouches, ses quatre mineurs fermés et relus (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 283 validé) ; **fusionné le 2026-12-01 (`b5971f35`)** : contrôle complet passé sur `8f56af1c` (17 étapes), étape `mobile-targets` rouge pour ses deux seules causes connues (`mimalloc` pour iOS, le kit Android) ; **suite notée, sans lot** : les deux lignes de journal d'un amorçage dans `crates/t3dd_tasks/src/priming.rs` écrivent « of the module » suivi d'un blanc pour un fil sans module ; elles diront « of no module » au prochain lot qui touche ce fichier

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
