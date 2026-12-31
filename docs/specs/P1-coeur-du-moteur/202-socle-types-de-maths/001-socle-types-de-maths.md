# 202 — `core-L2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : nos types de maths sur glam, séries wide (DEC-123), quatre méthodes réécrites (DEC-122) ; 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `core-L2`
- **Contenu** : nos types de maths sur glam, séries `wide` (DEC-123), quatre méthodes réécrites (DEC-122) ; DEC-136 : fonction aléatoire à compteur, garanties de l'option `deterministic` ; seconde passe : largeur des lots figée et `mul_add` des séries interdit sous `deterministic` (T-CPU-13) ; **troisième passe** : `WorldAffine` et `camera_relative`, la seule réduction vers `f32` (T-MON-2) ; le module `draw`, Philox 4×32-10, le seul générateur (T-MON-7, T-EFX-25) ; `camera_relative_error_bounded`, `counter_random_matches_fixture` sur les valeurs publiées, `counter_draw_order_independent` ; **l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive)** : `color::ColorCurve` retirée, `TransferCurve` reçue de `t3dd_base` et ses calculs par `TransferMath` ; sous `deterministic`, `libm` (option `libm` de glam et appels directs), les fonctions transcendantes écrites à la main retirées ; repère et projection de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/007-core-t3dd-math-ce-dont-le-moteur-a-b.md` §3.11.2 ; `projection_convention_holds`, `deterministic_transcendentals_error_published`
- **Fichiers possédés** : `crates/t3dd_math/**`
- **Dépend de** : `core-L0` ; `prep-maths` et sa rotation (reçus) ; **l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive)** : `core-L1` (le nom `TransferCurve`) et `core-L0b` (la clé `libm`) ; le lot en cours garde sa branche et ne termine ces deux points qu'après leur fusion
- **Critère de fin** : règles de §3.11 ; exactitude ; aucune dépendance vers `trillion3d-math` ; `deterministic_has_no_mul_add`
- **Tests et bancs portés** : tests de la crate ; banc à `core-L9`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
