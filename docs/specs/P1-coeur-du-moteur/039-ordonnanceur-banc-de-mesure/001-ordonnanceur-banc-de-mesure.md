# 039 — `ordonnanceur-L6`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : banc bench/ordonnanceur, partie « canaux » comprise (DEC-136) ; seconde passe : parties « 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ordonnanceur-L6`
- **Contenu** : banc `bench/ordonnanceur`, partie « canaux » comprise (DEC-136) ; seconde passe : parties « queue », « domaines » (conçue), « repos », profils à 2, 4 et beaucoup de cœurs ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : partie « étalonnage » : un réveil après un court sommeil (B4)
- **Fichiers possédés** : `bench/ordonnanceur/**`
- **Dépend de** : `ordonnanceur-L5` ; **en brouillon (2026-12-02, `ordonnanceur.md` amendement [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](../005-ordonnanceur-de-taches/amendements/034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot.md) points 30 et 34)** : la fusion d'`ordonnanceur-banc-tir` et d'`ordonnanceur-banc-reprise`, qui créent `bench/ordonnanceur` avant la porte : il part après elles et garde leurs parties « tir » et « poser puis reprendre » et leur cadre commun ; la barre de D prend `forte` et `bevy_tasks` quand le complément D2nd de `prep-ordonnanceur` les a mesurés, sans attendre pour le reste (DEC-223, TM-8, TM-10)
- **Critère de fin** : budgets de §5 ; barre de D ; partie « canaux »
- **Tests et bancs portés** : banc, agent de mesures

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
