# 096 — `frame-L11`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : un nœud de famille redevient parallèle : la part d'un nœud est une fenêtre de rangs de sa 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-L11` (`002-boucle-d-image/007-temps-du-film-et-horloges.md` A13.73, 2026-11-27)
- **Contenu** : **un nœud de famille redevient parallèle** : la part d'un nœud est une fenêtre de rangs de sa première requête, avec un curseur par membre tenu par `FamilySteps` et avancé par le nœud 1 seul ; `StepQuota` planifie la fenêtre et `single_task` part ; le même monde sur toute machine et à tout nombre de participants ; « un pas sur n » reste par index (le passage aux rangs se tranche à P6d avec le banc des PNJ) ; signatures par amendement à son départ
- **Fichiers possédés** : à fixer à son départ (`src/family/**`, `src/step/boundary.rs`, `tests/l11_*.rs`)
- **Dépend de** : `frame-L3b` ; `ecs-L12` ; avant `frame-L9` (la remise du curseur au retour en arrière)
- **Critère de fin** : ses tests ; aucune allocation dans un pas ; `tools/check.sh`
- **Tests et bancs portés** : `family_window_same_rows_any_cut_and_workers`, `family_share_served_once_whatever_the_cut` (repris)

## Précision (2026-12-21, vue à la relecture de `ecs-L12`)

À écrire au départ de ce lot, avec les signatures :

- **Le curseur.** Il reste réduit au nombre de lignes de la requête. Le plan ne donne pas encore ce nombre au paramètre : ce lot le lui donne.
- **La prédiction.** Un système `predicted` qui écrit ne compte pas les mêmes rangs sur un client et sur l'autorité. Ce lot dit si une famille peut être `predicted`, et refuse le cas sinon.
- **Les changements.** Un changement hors de la fenêtre n'est plus vu ensuite, sauf avec `read_changes_since`. Une famille qui filtre les changements emploie cette lecture.
- **Les canaux.** Aucun changement : A57.9 interdit déjà `ChannelOut` dans une famille.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
