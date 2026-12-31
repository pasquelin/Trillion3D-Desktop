# 299 — `metal-L2`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : —

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `metal-L2`
- **Design** : `010-carte-graphique/001-gpu-sommaire-et-validation.md` §14 et l'ancien texte `016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation` (archive) (le chemin `compose` sous Metal, venu de `metal-L1` par la décision du mainteneur du 2026-12-03)
- **Fichiers accordés en plus de la ligne du design** : —
- **État** : **pas lancé** : attend en plus `gpu-L4b` et `metal-pont-image-cible` ; critère de fin : en plus, `a_metal_compose_turn_allocates_nothing` et `bench/gpu-presentation-copie` lançable ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `021-ce-que-la-relecture-du-premier-temps-de-metal-l1-laisse` (archive) (validé par DEC-233) ligne 6 : retire le chemin bloqué `depth_texture_copy`, essai `rows_reach_a_depth_texture_through_the_realization` (les trois copies et la lecture d'une texture `depth32_float` arrivent, relues ; faute posée : le chemin bloqué laissé, l'essai tombe) ; récrit `a_row_step_past_the_largest_side_is_a_fault_before_a_blocked_path` sur une texture de couleur (ligne 5) ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `025-ce-que-le-second-temps-de-metal-l1-a-trouve-empreinte` (archive) ligne 2 : `indirect_batch_count_from_gpu` s'accorde sous Metal, son admission retirée de `refused_by_name` ; **`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure` (archive) ligne 4 (e) (brouillon)** : la surface hors écran sous Metal (des textures de la carte comme images, la copie de `present` vers elles), par exception dans `crates/t3dd_gpu_metal/src/surface.rs` ; l'admission du refus `gpu.surface.window_kind_unsupported` retirée du jeu de conformité ; **`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `028-le-second-temps-de-metal-l1-une-part-partagee` (archive) ligne 4 (brouillon)** : les trois cas de calcul de `folded_queue_wait_orders_the_tape_that_waits` (écriture par calcul relue par une copie, écriture par copie relue par un calcul, copie puis calcul qui lit ce qu'un rendu de la file attendue a écrit ; faute posée : la coupure de tête réduite à l'étage de copie) ; **`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse` (archive) ligne 1 (g) (brouillon)** : `a_kept_form_owing_a_cut_marks_the_next` joué sur la carte, Metal 4 et Metal 3, quand les formes gardées s'ouvrent sous Metal

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
