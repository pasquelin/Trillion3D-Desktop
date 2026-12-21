# 033 — `ordonnanceur-L0`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : manifestes des deux crates (DEC-234 : métadonnées seulement, chaque lot ajoute ses dépenda

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ordonnanceur-L0`
- **Contenu** : manifestes des deux crates (DEC-234 : métadonnées seulement, chaque lot ajoute ses dépendances ; `ordonnanceur.md` amendement [`002-ce-que-le-lot-l0-a-trouve`](../005-ordonnanceur-de-taches/amendements/002-ce-que-le-lot-l0-a-trouve.md)), naguère « toutes les dépendances de tous les lots » ; seconde passe : `rustix` (Linux)
- **Fichiers possédés** : `crates/t3dd_topology/Cargo.toml`, `crates/t3dd_tasks/Cargo.toml`
- **Dépend de** : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` validé ; `core-L0`, `core-L0b` ; `core-L4`, `core-L5`
- **Critère de fin** : `tools/check.sh`, `cargo deny`
- **Tests et bancs portés** : contrôles

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
