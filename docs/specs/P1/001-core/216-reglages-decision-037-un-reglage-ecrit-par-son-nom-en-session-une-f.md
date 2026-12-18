# reglages — amendement 37
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](README.md)

**Amendement 37, « Un réglage écrit par son nom en session, une fois pour les essais » (2026-12-08 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-10` ; **validé par le mainteneur le 2026-12-08, par questionnaire** ; amendement de précision, sur le modèle de l'amendement 29 ; aucune promesse retirée, DEC-264 ; rien ne change hors des essais)** : les aides d'essai de la crate (`test_support`, derrière l'option `test-support` et les assertions de débogage) gagnent `write_in_session(service, commands, name, value)` : elle écrit un réglage par son nom dans la portée de la session, exige que l'écriture soit acceptée (`Written(Ok)`) et ferme la passe. Elle remplace les deux écritures de ce geste dans les essais du module GPU (`ServingHost::change`) et dans ceux du module de l'entrée (`change`). Le statut et le bloc « Validation » ne changent pas.

