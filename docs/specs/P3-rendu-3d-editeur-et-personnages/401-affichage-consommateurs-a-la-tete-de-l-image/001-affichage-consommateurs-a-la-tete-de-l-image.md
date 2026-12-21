# 401 — `present-consommateurs`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : les mouvements pris à la tête de l'image

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md` (ordre 3 : `present-consommateurs`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/011-decoupage-en-lots.md` (dépendance de `rendu-L1`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/010-ecarts-risques-et-questions.md` (ligne 179 : demande F-R3 côté `present`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/009-decoupage-en-lots.md` (ligne 69 : lot cité, sans description)

- **Lot** : `present-consommateurs`
- **Contenu** : `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (F-R3, côté `present`) : « la tête du graphe de l'image (`OutputHooks::head`) appelle les consommateurs des emplacements **avant `PlanImageTask`**, pour que les faits du processeur soient à jour quand le plan éteint les passes ». Son code est un lot court de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, après `frame-consommateurs` et `graphe-sortie` (§14.1).
- **Ce qu'il apporte à l'image** : les mouvements pris à la tête de l'image
- **Fichiers** : non dit dans le découpage
- **Dépend de** : `frame-consommateurs`, `graphe-sortie`
- **Critère de fin** : non dit dans le découpage
- **Débloque** : la spec 238 du plan (`rendu-L1` l'attend)

## Attend

- Aucune question au mainteneur : l'ordre 3 du chemin de la première image dit « Sans le mainteneur ? : oui ».
- La demande F-R3 est « non écrite » : l'agent qui conduit l'écrit et la valide (DEC-233). `P-R3`, elle, est validée par le mainteneur (question 12 du §13.4) : elle concerne `present-passe-finale`, pas ce lot.
- `frame-consommateurs` : **fusionné** (`a9925f1a0`, vérifié le 2026-12-21). `ImageInput::feed_consumers(instant)` existe ; ce lot l'appelle. `graphe-sortie` est la spec 345 (ordre 236 du plan).

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
