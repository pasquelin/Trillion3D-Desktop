# 345 — `graphe-sortie`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la fenêtre rendue par le graphe de rendu ; la demande P1

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/009-decoupage-en-lots.md` (table du §14, lot `graphe-sortie`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md` (ordre 2 ; « Sans le mainteneur ? » oui)

- **Lot** : `graphe-sortie`
- **Contenu** : `present` construit son graphe par `RenderGraphs` ; sa copie de la mire devient une contribution ; ses crochets ; la marge de bord dans `OutputDesc` ; `requires = ["gpu", "render_graph"]` ; `examples/p2-fenetre` passe par le graphe ; la composition reste sur le chemin `compose`
- **Fichiers** : la liste exacte est en P1.17, en deux temps (le graphe, puis la présentation)
- **Dépend de** : `graphe-L1`, `graphe-compilation-de-fond`, `presentation-L1`, `frame-graphe-remplace`
- **Critère de fin** : P1.18 (les essais et leurs fautes) et P1.19
- **Ce qu'il apporte à l'image** : la fenêtre rendue par le graphe (ordre 2, `render-graph.md`)
- **Débloque** : les specs 401 (`present-consommateurs`), 335 (`present-passe-finale`) et 336 (`rendu-L1`)

## La précision P1

**État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Le texte complet est en deux endroits :

- la fenêtre : spec de la présentation, [partie 024, « Le graphe de l'image construit par le graphe de rendu »](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md) (P1.1 à P1.20) ;
- le graphe : spec du graphe de rendu, [partie 005, « La sortie branchée sur `present` »](../012-graphe-de-rendu/005-api-publique.md) (R5.1 à R5.12).

En bref :

- `present` ouvre une sortie du graphe par fenêtre et y dépose une passe, `present.copy`.
- Le graphe de rendu compile en fond, garde les formes et refait un graphe. `present` dépose, le conducteur échange.
- L'image de sortie et l'image montrée sont lues à chaque image : une taille neuve ne compile rien.
- Une forme neuve est à l'essai jusqu'à sa première image. Deux images perdues de suite ramènent la forme d'avant.
- Les objets d'une forme remplacée tombent après la première image de la neuve.
- L'ancienne chaîne de `present` disparaît.

**Les défauts D1 à D16** sont en P1.15, l'état de l'art en P1.13, les solutions écartées en P1.16.

## Dépendances, vérifiées dans git et dans le code le 2026-12-21

| Ce qu'il faut | État |
|---|---|
| `graphe-L1` | **fusionné** (`101736b96`) |
| `graphe-compilation-de-fond` | **fusionné** (code `0ccdd96d1`) |
| `presentation-L1` | **fusionné** (`a2008b9ae`) |
| `frame-etages-en-marche` | **fusionné** (`fb44a9650`) |
| `gpu-porte-image` | **fusionné** (`14df4c6a0`) |
| `frame-graphe-remplace` (spec 400) | **codé sur sa branche** (tête `82b38d786`), non fusionné : **le seul lot qui bloque** |
| P1 et R5 | écrites, **à valider** |
| G6, l'empreinte d'une ressource (`gpu.md`) | absente du code ; **ne bloque pas ce lot** (R5.11) ; elle bloque la première forme du renderer et n'a pas de ligne au plan |

## Attend

- Aucune question au mainteneur : l'ordre 2 du chemin de la première image dit « Sans le mainteneur ? : oui ».
- La validation de P1 et de R5 revient à l'agent qui conduit.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
