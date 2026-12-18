# 064 — `ecs-commutateurs`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : deux accès de requête lisent le commutateur d'un type avec la ligne : Switch<T> (lecture) 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/034-lots-lignes-de-tableau-modules-ressources.md`

- **Id** : `ecs-commutateurs` (`ecs.md` amendement 31 point 21, 2026-11-28)
- **Contenu** : **deux accès de requête lisent le commutateur d'un type avec la ligne** : `Switch<T>` (lecture) et `SwitchMut<T>` (lecture et bascule) et leurs vues (`SwitchRun`, `SwitchRunMut`, `SwitchRow`, `SwitchRowMut`), facultatifs comme `Option<&T>` ; un bloc sans ligne allumée ni marquée ne coûte aucun test par ligne ; le filtre sur le même type lit le bloc que l'accès a emprunté ; aucun nombre en dur ; aucune allocation ; **point 23** (2026-11-28, conformité courte) : la déclaration par l'aide des accès, aucune copie ; une ligne hors de la suite se lit éteinte
- **Fichiers possédés** : `crates/t3dd_ecs/src/query/switch.rs` (neuf), deux lignes de `src/query/mod.rs`, `tests/switch_*.rs` (point 25 (c)), une section de `docs/help/en/world/queries.md` ; **point 23** : dans `src/query/access.rs`, `declare_one` et `first` ouverts au module, la doc de `RowAccess` et la note de son message d'erreur ; **point 25** : les lignes de `src/query/walk.rs` et de la règle de bascule qui deviennent une seule source ; **point 27 (b)** : la tête du module de `src/query/mod.rs` et d'`access.rs`, `ONE_TYPE` ouverte au module
- **Dépend de** : rien en vol : part de `develop` ; avant le nœud 9 de `frame-L4`
- **Critère de fin** : ses tests ; zéro allocation prouvée ; zéro refus au contrôle des valeurs en dur
- **Tests et bancs portés** : `switch_reads_with_the_row`, `switch_of_an_absent_type_is_off`, `switch_shares_the_block_of_its_filter`, `switch_mut_marks_once`, `switch_accesses_are_read_and_write`, `switch_walk_allocates_nothing`, les refus à la compilation ; **le 2026-11-28** : premier tour de relecture sans défaut grave ni moyen, corrigé (`3026e1a6`) ; **second tour propre** ; conformité finale « conforme après retouches » (`ecs.md` amendement 31 point 27) ; **fusionné le 2026-11-29** (`14c3cd40`, le 83ᵉ lot)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
