# 335 — `present-passe-finale`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la passe finale jouée dans l'image et copiée, en SDR

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 5
- **Lot** : `present-passe-finale`
- **Design** : `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (P-R3)
- **Ce qu'il apporte à l'image** : la passe finale jouée dans l'image et copiée, en SDR
- **Contenu** : le module `screen_pass` et sa passe `present.final` ; le shader et ses quatre transferts, `sdr` seul ouvert ; le réglage `present.final.tone_curve` ; un seul écrivain de l'image de sortie
- **Fichiers** : la liste exacte est en PF.18, en deux temps (sans shader compilé, puis avec)
- **Dépend de** : `graphe-sortie`, `present-consommateurs` (temps 1) ; `shader-build-L1` (temps 2)
- **Critère de fin** : PF.20 (les essais et leurs fautes) et PF.21
- **Débloque** : la spec 336 (`rendu-L1`)
- **Sans le mainteneur ?** : oui

## La précision PF

**État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Le mainteneur a déjà validé l'aspect par défaut
(question 12). Le texte complet est dans la spec de la présentation,
[partie 024, « La passe finale en SDR »](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md) (PF.1 à PF.22).

En bref :

- Le rendu calcule en lumière linéaire. La passe finale met cette image aux couleurs de l'écran, puis `present` la copie.
- La courbe neutre de Khronos est le défaut. Elle garde les couleurs peintes et adoucit les hautes lumières.
- Le producteur de l'image déclare la passe dans sa propre contribution.
- La forme dit qui remplit la fenêtre : la copie se tait quand la passe finale est là, et revient quand elle part.
- Les pipelines se créent au chargement. Changer de courbe n'en crée aucun.
- La passe vit dans une crate neuve : une fenêtre sans shader garde sa copie.

**Les défauts D1 à D16** sont en PF.14, l'état de l'art en PF.16, les solutions écartées en PF.17.

## Dépendances, vérifiées dans git et dans le code le 2026-12-21

| Ce qu'il faut | État |
|---|---|
| `shader-L1`, `metal-dessin`, `porte-chargement-modules` | **fusionnés** |
| `graphe-sortie` (spec 345) | en cours sur sa branche : **retient le temps 1** |
| `present-consommateurs` (spec 401) | pas fait : **passe avant**, mêmes fichiers |
| `shader-build-L1` (spec 332) | pas fait, attend lui-même le banc 324 : **retient le temps 2 seulement** (PF.19) |
| `gpu-empreinte` (G6) | non codé ; **ne retient pas ce lot** (PF.22), mais retient `rendu-L1` |
| PF | écrite et validée le 2026-12-21 |

## Attend

- Aucune question au mainteneur.
- La validation de PF revient à l'agent qui conduit. Elle demande de juger la crate neuve (PF.3).

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
