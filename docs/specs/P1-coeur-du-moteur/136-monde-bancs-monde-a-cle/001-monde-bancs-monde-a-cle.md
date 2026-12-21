# 136 — `prep-monde-cle`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : neuf

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Banc** : `prep-monde-cle` (troisième passe)
- **Neuf ou complément** : neuf
- **Design qui le demande** : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (T-MON-1)
- **Question** : clé de cellule sur 64 contre 128 bits, tableau contre table de hachage, 10⁶ cellules : recherches par seconde, mémoire, tri
- **Fiche** : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (fiche neuve, « `bench/prep-monde-cle/` »)
- **Qui attend ses réponses** : aucun lot (DEC-223) : `ecs-L3` code la clé de cellule sur 64 bits par défaut (DEC-217) ; le banc la confirme ou la change par amendement (TM-E7)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
