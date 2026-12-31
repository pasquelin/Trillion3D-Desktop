# 253 — `frame-L6`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : troisième relecture : la pause d'un groupe arrête ses pistes à un pas commun, frame.step a

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **49** : 52
- **le module réseau pris par défaut dans un nouveau projet, `server` non : tranché (DEC-147, question 13 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` close) ; sans effet sur l'ordre** : troisième relecture : la pause d'un groupe arrête ses pistes à un pas commun, `frame.step` avance tout le groupe (`frame-L6`, test `group_pause_stops_at_common_step`) ; la marche liée borne l'avance du miroir à deux lots, d'où la capacité de la `PairQueue` ; `frame.resim.enable` ne change pas le jeu et est refusée dans un groupe ; les marqueurs des options sont lus par leur code, un lot chacun (`commandes-L1`, `ecs-L3`, `ecs-L10`, `frame-L9`) ; DEC-168 (un miroir en P1, jeu entre deux ordinateurs sans serveur externe en P9) et DEC-169 (chargement dans une paire en pause) reportés ; aucune dépendance nouvelle
- **`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2, §3.12, §13** : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, §12, §14 ; `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16, §9.4 ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.1 ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.18

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
