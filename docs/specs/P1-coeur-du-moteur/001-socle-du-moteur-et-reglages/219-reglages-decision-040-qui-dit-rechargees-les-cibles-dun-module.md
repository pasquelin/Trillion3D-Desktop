# reglages — amendement 40
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 40, « Qui dit rechargées les cibles d'un module » (2026-12-10 ; écrit par l'implémenteur de `lot/modules-ressources-rechargees`, partie de `develop` à `3cb15723f`, d'après la conformité de `presentation-L1` ; **validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, leurs retouches relues par lui, la conformité finale et ses retouches** ; jumeau de `core.md` §15.50 ; aucune promesse retirée (DEC-264), aucun `unsafe`, aucun réglage, aucune commande ni aucun code d'erreur neufs)** : le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le défaut.** Le §3.10 dit qu'au rechargement de la cible « le registre fait de la valeur résolue la valeur qui tourne et l'annonce », mais pour une cible d'un module (`reload(resource("…"))` d'un de ses réglages, `reload(module)`) personne ne disait la cible rechargée : seuls le conducteur et le nœud S3 (graphe de pas) poussaient `Reloaded`. La valeur attendait pour toujours | §3.10 |
| 2 | **Qui le dit.** Le module, par son contrat (`core.md` §15.50) : il apprend la valeur qui attend (`RunningModule::settings_waiting`, lu par le nœud S3 dans `pending_common_reloads`, ou dans le registre à son installation), refait sa ressource avec elle, puis dit la cible rechargée (`ModuleOpener::say_reloaded`) ; le nœud S3 pousse `Reloaded { target, module: Some(<le module>), track: None }`. **Le registre ne change pas** : `apply_reload` compare déjà la cible et le module, et `track: None` vaut pour chaque contexte où la valeur attend, le commun compris | §3.10 ; `core.md` am. 52 |
| 3 | **Un module qui ne dit rien laisse la valeur en attente** : `setting.get` donne la valeur qui tourne et celle qui attend, `setting.pending.list` la ligne du réglage avec ce qu'elle attend (`resource <nom>` ou `module`) ; c'est le comportement du §3.10, qui ne change pas | §3.10, §9 |
| 4 | **Une aide d'essai** : `t3dd_settings::test_support::pending_rows(service) -> Vec<(String, String)>`, le nom et ce qu'attend (`waits_for`) chaque ligne que rend `setting.pending.list` (`observe::pending_list`, la même écriture que la commande, rendue visible aux seules aides d'essai) : ce que lisent les essais de `core.md` §15.50 point 11 | `crates/t3dd_settings/src/test_support.rs`, `src/commands/mod.rs` |
| 5 | **Le lot** : `modules-ressources-rechargees` (ses fichiers sont dans `core.md` §15.50 point 12) | §14 |

