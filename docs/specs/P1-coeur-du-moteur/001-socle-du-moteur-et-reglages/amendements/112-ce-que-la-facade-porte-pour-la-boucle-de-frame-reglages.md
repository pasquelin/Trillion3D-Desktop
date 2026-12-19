# Ce que la façade porte pour la boucle de frame : réglages du loop, marge de minuterie, codes de commandes

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 112 de cette spec.

**Précision, « Ce que la façade du moteur porte pour la boucle de frame : les réglages du loop inscrits, la marge de minuterie suivie, les codes des commandes du moteur »** — validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`. (2026-12-17) **Aucune promesse retirée** (DEC-264), aucune dépendance neuve, aucun `unsafe`. Le statut et le bloc « Validation » ne changent pas. Ce point ne fait que renvoyer : le détail est dans `frame.md`.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les ensembles de réglages que la façade inscrit** pour un hôte qui mène la boucle : la liste `SETS_TO_RUN` de `t3dd_frame`, entière, l'essai de la façade qui vérifie que chacun a son lecteur (`frame.md` amendement 69 points 6 et 11) | `t3dd_engine/src/settings/mod.rs` |
| 2 | **La marge de minuterie et les réglages de l'attente suivis en marche** : la façade dépose un changement de `frame.wait.*`, `timer_slack_ns` compris, que la boucle prend à la frontière suivante (`frame.md` amendement 69 point 7 ; la marge prise seulement là où le système l'accepte, point 17 (e)) | `t3dd_engine/src/run/sink.rs`, `t3dd_engine/src/run/start.rs` |
| 3 | **Les codes des commandes du moteur** : les codes du contrôle d'une piste (`frame.control_*`) inscrits dans la table des codes de l'hôte (`frame.md` amendement 69 points 6, 7 et 17) | `t3dd_engine/src/engine_commands/codes.rs` |
