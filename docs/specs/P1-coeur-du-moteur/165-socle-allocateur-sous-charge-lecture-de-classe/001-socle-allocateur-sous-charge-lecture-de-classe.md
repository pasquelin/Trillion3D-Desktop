# 165 — `alloc-sous-charge-2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un fil lit sa classe avant de la changer pour la première fois : la première lecture garde

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `alloc-sous-charge-2` (créé par le conducteur le 2026-12-10, seconde allocation sans trace d'`alloc_frame` ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere` (archive))
- **Contenu** : **un fil lit sa classe avant de la changer pour la première fois** : la première lecture garde 32 octets sur le fil (la liaison du système, construction d'essai, Apple) ; faite après une classe basse, sous charge, elle tombait dans une image ; `pose_by` et `ready_by` (une seule écriture) la font avant, et un ouvrier la fait avec ce qu'il garde, dans l'attente bornée du démarrage
- **Fichiers possédés** : `crates/t3dd_topology/src/system/{posing,mod}.rs`, `src/class.rs`, `src/lib.rs`, `Cargo.toml` ; `crates/t3dd_tasks/src/participant/{worker,mod}.rs`
- **Dépend de** : `alloc-sous-charge` fusionné (fait)
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : `the_class_read_back_after_the_first_pose_allocates_nothing` ; **fusionné le 2026-12-10** : relecture complète, conformité finale et ses retouches, l'ancien texte `054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere` (archive) validé par le conducteur ; mesuré : 32 passages d'`alloc_frame` sous une charge de 121 à 155, aucune fenêtre qui alloue ; `tools/check.sh` passé sauf deux essais sous charge, verts seuls

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
