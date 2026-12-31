# 129 — `prep-ordonnanceur`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : remesure et complément

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Banc** : `prep-ordonnanceur`, remesure au calme et **complément de banc** (troisième passe ; mesure du commit `51bdf39`, versée en `6312072`, machine de mesure seulement)
- **Neuf ou complément** : remesure et complément
- **Design qui le demande** : `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25
- **Question** : machine calme, secteur branché, aucun autre programme (la mesure a tourné sous 125 à 427 % de charge étrangère), à une résolution qui rende le bruit lisible : **A**, la classe du service en **trois séries**, `economy`, `idle` et la combinaison (le drapeau « image en cours » du conducteur, la classe changée à la prise de tâche seulement si elle doit changer), avec le **coût d'un changement de classe** publié ; **A5, la sonde elle-même**, et son **taux de fausses alertes** en six cas : sans charge, avec charge, sous `-c utility`, sous `-b`, en basse consommation, lancement déjà bridé ; **B**, le réveil (5 µs, 50 µs) ; **B4**, l'étalonnage ; **C**, C3 en **deux séries**, l'actuelle et une à producteurs et consommateurs au plus égaux aux processeurs ; **D** ; **complément de fiche (DEC-223, sans nouveau banc)** : `prep-ordonnanceur` publie, par phase, la plus longue suite de sondes au-dessus du seuil de retour (TM-4), et sa fiche dit la condition de lecture d'`Aservice` (TM-1 : la part calculée au calme au moins égale à 0,38)
- **Fiche** : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (fiche, « À remesurer »)
- **Qui attend ses réponses** : après la validation, sans retenir de lot (DEC-223)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
