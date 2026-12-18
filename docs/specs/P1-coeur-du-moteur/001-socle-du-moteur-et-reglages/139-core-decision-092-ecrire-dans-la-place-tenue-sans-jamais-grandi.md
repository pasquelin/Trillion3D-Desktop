# core — amendement 92
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 92, « Écrire dans la place tenue, sans jamais grandir : `FrameBuffer::push_within_capacity` »** — **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre tours de relecture complète, la conformité du lot et sa relecture des reprises (`937ca22a8`)** (2026-12-14 ; écrit par l'implémenteur du lot `frame-canaux-modules`, branche `lot/frame-canaux-modules` ; **note jumelle de `frame.md` amendement 58 point 15 (b)**, exception hors du lot dans `crates/t3dd_alloc/src/frame_buffer.rs` ; numéro vérifié le 2026-12-14 sur `develop` (`7eaac546c`, 90 le plus haut) et dans l'historique de toutes les branches (91 pris par `lot/doublons-44-restes`) ; aucun lot en cours ne touche ce fichier ; **aucune promesse retirée (DEC-264)** : un ajout ; aucun réglage, code, commande ni dépendance neufs ; aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`pub fn push_within_capacity(&mut self, value: T) -> Result<(), T>`** sur `FrameBuffer` : ajoute la valeur seulement dans la place tenue, une comparaison, et la rend quand le tampon est plein ; jamais une croissance. **Pourquoi** (DEC-080) : un écrivain dont la place est réservée d'avance (une case d'un canal, réservée au plan) vérifiait la place puis appelait `push`, qui la vérifie encore : deux comparaisons par valeur, et une branche de croissance jamais prise. Une écriture par lot de valeurs n'est pas ajoutée : aucun appelant ne l'emploierait aujourd'hui. **Essai** : `a_push_within_capacity_never_grows` | §4 |

