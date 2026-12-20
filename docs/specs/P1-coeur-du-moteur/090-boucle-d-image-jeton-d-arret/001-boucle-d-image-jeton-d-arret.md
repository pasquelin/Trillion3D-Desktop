# 090 — `frame-jeton-arret`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : ExternalClockSource::run reçoit &DedicatedContext ; l'enveloppe StopToken de t3dd_frame es

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-jeton-arret`
- **Contenu** : `ExternalClockSource::run` reçoit `&DedicatedContext` ; l'enveloppe `StopToken` de `t3dd_frame` est retirée (`002-boucle-d-image/008-api-publique.md` A20.191, `ordonnanceur.md` amendement [`030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom`](../005-ordonnanceur-de-taches/amendements/030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom.md) point 19) ; environ 40 lignes
- **Fichiers possédés** : `crates/t3dd_frame/src/clock_source/mod.rs` ; `crates/t3dd_frame/tests/l2_common/source.rs` et les essais qui l'emploient
- **Dépend de** : `frame-L2` ; après `frame-L3b` et `frame-L4`, pour ne pas croiser leurs fichiers
- **Critère de fin** : les essais des sources d'horloge tournent sur un fil dédié d'un ordonnanceur que l'essai démarre ; `tools/check.sh`
- **Tests et bancs portés** : pas lancé ; hors du chemin de la première fenêtre ; **fusionné le 2026-12-09** : un tour de relecture complète, propre ; conformité sans écart ; `tools/check.sh` passé en entier

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
