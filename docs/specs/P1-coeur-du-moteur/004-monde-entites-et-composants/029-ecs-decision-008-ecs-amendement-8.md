# ecs — amendement 8
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 8 (2026-11-23, validé par DEC-233)** : ce que `commandes-L1` demande à la réflexion.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | trois drapeaux de champ : `FieldFlags::UNTRUSTED` (texte venu d'un client, jamais recopié dans une description), `TRUSTED` (texte du moteur, sûr) et `PATH` (un chemin de fichier : la porte le refuse dans une commande de jeu) ; attributs de dérivation `untrusted`, `trusted`, `path`. `commandes-L1` écrit les drapeaux dans `crates/t3dd_reflect/src/desc.rs` ; `ecs-L2` écrit les attributs | §3.14, §4 |

