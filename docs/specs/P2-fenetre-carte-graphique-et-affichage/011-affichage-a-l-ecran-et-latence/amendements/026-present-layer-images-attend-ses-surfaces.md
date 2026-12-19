# `present.layer_images` attend ses surfaces

Spec : [`001-mires-sommaire-et-validation.md`](../001-mires-sommaire-et-validation.md) · amendement 26 de cette spec.

**Précision, « `present.layer_images` attend ses surfaces » (2026-12-10 ; **validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, leurs retouches relues par lui, la conformité finale et ses retouches** ; jumeau de `core.md` amendement [`050-un-module-dit-qu-une-de-ses-ressources-est-rechargee`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md) point 9 ; aucune promesse retirée (DEC-264), aucun `unsafe`, aucun réglage neuf)** : le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le nombre d'images posé suit la valeur qui attend** : le nombre d'images de la couche posé pour les surfaces (`Handoff::set_layer_images`) est celui du choix effectif de `present.layer_images`, celui qui attend s'il en est un, sinon celui qui tourne ; chaque fil de présentation refait sa surface faite avec un autre nombre, à un tour sans image en attente. Détail : `core.md` amendement [`050-un-module-dit-qu-une-de-ses-ressources-est-rechargee`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md) point 9 | §3.12, §9 (ligne `present.layer_images`) |
| 2 | **`present.layer_images` ne tourne qu'une fois toutes les surfaces refaites** : le module dit la cible `surface` rechargée quand chaque sortie dont le fil tourne tient une surface faite au nombre voulu ; jusque-là, `setting.pending.list` montre la valeur en attente. Détail : `core.md` amendement [`050-un-module-dit-qu-une-de-ses-ressources-est-rechargee`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md) point 9 | §3.7, §9 |
