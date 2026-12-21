# 124 — `prep-image-par-image`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : neuf

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Banc** : `prep-image-par-image`
- **Neuf ou complément** : neuf
- **Design qui le demande** : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 (DEC-181)
- **Question** : `lockstep` donne-t-il la même image au bit près à chaque lancement, sans saut sur 10⁵ images, N instants dans l'obturateur
- **Fiche** : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (fiche neuve)
- **Qui attend ses réponses** : aucun lot (DEC-223) : mesuré après la validation (TM-F3) ; `frame-L2` code le cycle `lockstep` sur sa forme écrite

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
