# reglages — amendement 35
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 35, « Une liste de notes des essais » (2026-12-08 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-7` ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète de la branche, sa conformité et `tools/check.sh`** ; aucune promesse retirée, DEC-264)** : les aides d'essai de la crate (`test_support`, derrière l'option `test-support` et les assertions de débogage) gagnent `notes_json(count)`, une liste de `count` textes courts en JSON, assez longue pour atteindre un plafond de listes. Elle remplace les deux écritures de la même liste, dans les essais des commandes des réglages (`notes_list`) et dans l'essai du plafond des listes au lancement du moteur (`notes`). Rien ne change hors des essais. Le statut et le bloc « Validation » ne changent pas.

