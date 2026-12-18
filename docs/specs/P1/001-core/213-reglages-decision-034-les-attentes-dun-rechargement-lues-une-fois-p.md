# reglages — amendement 34
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](README.md)

**Amendement 34, « Les attentes d'un rechargement lues une fois par les essais » (2026-12-08 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-6` ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète de la branche, sa conformité et `tools/check.sh`** ; amendement de précision de l'amendement 33 ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`, rien de ce que la crate livre ne change)** : **`t3dd_settings::test_support` gagne `reload_waits(service, target)`** (les attentes de `target` que le dernier lot du service a dites : chaque monde et la valeur qui attend). Les essais du service dans la crate (`commands/service.rs`, `waits_of`) et l'essai d'intégration `commands_service` (`scene_waits`) l'écrivaient chacun ; ils la prennent. Le statut et le bloc « Validation » ne changent pas.

