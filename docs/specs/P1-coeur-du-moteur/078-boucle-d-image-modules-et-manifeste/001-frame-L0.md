# 078 — `frame-L0`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : modules déclarés, fichiers vides (dont ceux de L9), manifeste (DEC-234 : métadonnées et op

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/038-lots-lignes-de-tableau-id.md`

- **Id** : `frame-L0`
- **Contenu** : modules déclarés, fichiers vides (dont ceux de L9), manifeste (DEC-234 : métadonnées et options `paired-tracks` et `rollback`, vides ; chaque lot ajoute ses dépendances, `rustix` avec `frame-L2` ; `frame.md` amendement 2), naguère « manifeste complet » ; coquilles `src/pacing/`, `src/clock_source/` (à `frame-L2`), `src/family/` (à `frame-L3`)
- **Fichiers possédés** : `crates/t3dd_frame/Cargo.toml`, `src/lib.rs`
- **Dépend de** : `frame.md` validé ; `core-L0b` (seconde passe : `rustix`) ; `core-L1`, `L3`, `L4` ; `core-L5`
- **Critère de fin** : `tools/check.sh`
- **Tests et bancs portés** : —

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
