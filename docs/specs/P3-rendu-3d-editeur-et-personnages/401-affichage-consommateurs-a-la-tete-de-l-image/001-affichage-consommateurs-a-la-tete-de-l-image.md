# 401 — `present-consommateurs`

- **Famille** : P3
- **État** : FAIT, fusionné le 2026-12-22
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
- **Fichiers** : la liste exacte est en PC.16, en deux temps (la boucle d'image, puis la fenêtre)
- **Dépend de** : `frame-consommateurs`, `graphe-sortie`
- **Critère de fin** : PC.17 (les essais et leurs fautes) et PC.18
- **Débloque** : la spec 238 du plan (`rendu-L1` l'attend)

## La précision PC

**État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Le texte complet est dans la spec de la présentation,
[partie 024, « Les consommateurs nourris à la tête de l'image »](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md) (PC.1 à PC.19).

En bref :

- Le crochet de tête de la fenêtre applique les réglages, calcule l'instant affiché, puis nourrit les consommateurs. Le plan des passes vient après.
- L'instant vient du retard mesuré. Son état vit dans l'entrée de l'étage : il survit à un graphe neuf, sans verrou.
- Un module s'inscrit à chaque fenêtre neuve. Plusieurs modules peuvent suivre les fenêtres.
- Un consommateur garde les mouvements d'une image perdue et les applique à la suivante.
- Une panique d'un consommateur ne fait jamais rejeter une forme.

**Les défauts D1 à D16** sont en PC.12, les techniques connues en PC.14, les solutions écartées en PC.15.

## Dépendances, vérifiées dans git et dans le code le 2026-12-21

| Ce qu'il faut | État |
|---|---|
| `frame-consommateurs` | **fusionné** (`a9925f1a0`) : `feed_consumers` existe, personne ne l'appelle hors des essais |
| `frame-canaux-modules` | **fusionné** (`10b44e7ab`) |
| `frame-graphe-remplace` (spec 400) | codé sur sa branche, non fusionné : **retient le temps 1** |
| `graphe-sortie` (spec 345) | en cours sur sa branche : **retient le temps 2** |
| `frame-calage-images` (spec 289) | pas fait ; **ne retient pas ce lot** (PC.5) |
| PC | écrite et validée le 2026-12-21 |

## Attend

- Aucune question au mainteneur : l'ordre 3 du chemin de la première image dit « Sans le mainteneur ? : oui ».
- La validation de PC revient à l'agent qui conduit (DEC-233).
- Le lot passe **avant** la spec 335 : les deux touchent les mêmes fichiers de `t3dd_present`.

## Rapport

Lot `present-consommateurs`, en deux temps, fusionné le 2026-12-22.

- **Fait** : la tête du graphe de l'image nourrit les consommateurs à l'instant affiché. Un module s'inscrit à chaque fenêtre neuve.
- **Relecture complète et conformité** : faites par un relecteur neuf ; ses corrections sont dans le lot. La principale : après la panique d'un consommateur, chaque piste donne une publication complète. Le dernier correctif et la résolution de la fusion de `develop` n'ont pas eu de second relecteur.
- **Essais** : les 1253 essais des crates touchées passent sous macOS. Sous Linux, 19 essais de `t3dd_present` échouent, dont trois de cette spec : demande 119, cause non trouvée pour 14 d'entre eux.
- **Sans essai direct** : l'appareil perdu ou remplacé, et le rechargement de `render_graph`, avec un consommateur (PC.8). Le relecteur n'a pas revu rouges les essais de l'auteur, ni les trois qu'il a ajoutés pour PC.8.
- **À mesurer** : PC.13, sur une machine au calme (`bench/frame-pipeline`).
