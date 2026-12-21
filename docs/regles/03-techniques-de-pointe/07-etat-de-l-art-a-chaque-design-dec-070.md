# Techniques de pointe à appliquer — partie 7/7
Index : [00-sommaire.md](00-sommaire.md)

## État de l'art à chaque design (DEC-070)

Une liste écrite un jour vieillit. **Chaque design** comporte donc un **état de l'art à sa
date**, dans sa section « Techniques appliquées » (confirmé par le mainteneur le
2026-11-16 : tous les designs, pas seulement ceux du rendu). Un design que le sujet ne
concerne pas écrit « sans objet » et la raison. L'état de l'art dit :

- les publications et présentations récentes du domaine, la documentation à jour des
  constructeurs et de l'API graphique, les versions courantes des outils imposés ;
- ce que chaque technique plus récente apporterait ici, en images par seconde ou en
  qualité d'image, et ce qu'elle coûte ;
- ce que le design en retient, avec la mesure qui le justifie ou le banc qui le montrera.

Les sources sont citées. Une technique plus récente et meilleure que celle de cette page,
écartée sans mesure ni raison, est un écart de design. Une technique retenue reçoit un
identifiant : l'architecte propose l'identifiant et la ligne dans son design ; une fois le
design validé, la ligne est ajoutée à cette page, à la demande du mainteneur.

Les lectures se font dans des sources publiques. Rien n'y change pour l'app de référence : ce qu'on y
a lu reste une base d'étude, et aucune technique n'entre sous un nom ou une forme qui en
vient (règle n°1).

## Mesurer avant la porte

Un design qui choisit par la mesure ne fait écrire aucun code du moteur avant sa
validation. Deux voies, et deux seulement :

| Voie | Quand | Qui, où |
|------|-------|---------|
| **Banc préparatoire** | la mesure ne porte que sur des bibliothèques tierces ou des appels de la plateforme : deux bibliothèques candidates, une capacité du GPU | un agent de mesures l'écrit dans `bench/`, à la demande de l'architecte ; il ne contient aucune logique du moteur et n'entre dans aucune crate ; un seul banc à la fois |
| **Banc annoncé** | la mesure demande du code du moteur | le design écrit le banc qui la montrera ; le choix est confirmé après l'implémentation, et changé par une précision du texte s'il le faut |

L'architecte n'écrit pas de code. Un banc préparatoire reste soumis au contrôle de
conformité : ni nom de l'app de référence, ni `unsafe`. *Règle proposée par un agent le 2026-11-16,
confirmée par le mainteneur le même jour (DEC-088).*

## Trillion3D

Les techniques de Trillion3D ne sont pas listées ici : ce sont des notions, décrites
dans le dossier de sa spec, sous `docs/specs/`. Le moteur natif vise plus haut ; chaque design dit ce qu'il en a
appris (`11-trillion3d.md`).

## Usage dans un design

La section « Techniques appliquées » liste **toutes** les techniques dont le chantier est
celui du design, plus celles des autres chantiers qu'il prépare. Pour chacune : appliquée
ou non, comment, et son statut. Elle contient aussi la table « État de l'art » (DEC-070).
Elle est suivie de la table « Notions tirées de Trillion3D » quand le design a des études
à lire. Une technique MUST du chantier absente de la première
version est un écart déclaré, jamais un oubli.
