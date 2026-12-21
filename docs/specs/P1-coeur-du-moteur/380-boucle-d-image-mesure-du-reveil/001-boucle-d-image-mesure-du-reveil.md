# 380 — `frame-attente-mesure`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : Boucle d'image : mesure du retard du réveil

## Contenu

[`frame-attente-mesure`](../../P1-coeur-du-moteur/002-boucle-d-image) (inscrit le 2026-12-19, choix du mainteneur) — mesurer le retard du réveil du conducteur (A22.6, `014-decoupage-en-lots.md`) ; vu par `frame-echeance-au-repos-sure` : jusqu'à 100 ms de retard sous la charge de fils de même classe

## Ce que ce banc mesure

- **Choix du mainteneur (2026-12-21) : la passe en deux temps.** A22.7 promet 10⁵ attentes par voie. Le banc fait d'abord 1 000 attentes par voie, pour toutes les voies. Il fait ensuite 10⁵ attentes, seulement pour les voies qui tiennent déjà le budget à 1 000. La promesse reste ; 10⁵ attentes partout prendraient environ 4,6 jours par commande.
  - *Précision (lot `frame-attente-mesure`)* : une voie est une forme dans une classe du thread qui attend (W5 en `critical`, par exemple). Elle « tient le budget » quand Q-W1 la dit tenue (`budget_by_form`, `holds` vrai) ; un budget non mesuré ne passe pas. La deuxième passe met 10⁵ attentes dans chaque série, échéance relative et grille, sous les trois charges. Le nombre est le réglage `T3DD_PREP_FRAME_A_SECOND_PASS_WAITS`, défaut 10⁵. Durée estimée : environ 12 h 30 par voie retenue et par commande, en plus des 4 h 25 de la première passe (fiche du banc `prep-frame-attente`).
- **Choix du mainteneur (2026-12-21) : l'énergie par image se mesure sans droits d'administrateur.** Le banc lit l'énergie de son propre processus. Il passe par une crate déjà sûre, de licence admise. Sans telle crate, il passe par la crate-frontière de la plateforme, avec le dossier de l'`unsafe`. La promesse B8 reste.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
