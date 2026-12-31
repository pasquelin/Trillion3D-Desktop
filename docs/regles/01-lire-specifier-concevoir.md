# Règle n°1 — Spécifier, puis concevoir (jamais traduire)

> Autorité : `docs/regles/00-brief.md`. Ce fichier précise la règle et la rend vérifiable.
> En cas de contradiction, le brief l'emporte, sauf sur une décision du mainteneur qui
> l'amende : la décision l'emporte (« Choix du mainteneur » des specs, en-tête du brief).

## 1. Principe

Le moteur part de nos exigences. Une étude apporte ce que disent les sources publiques :
articles de recherche, normes, documentation des systèmes et des bibliothèques employées.

Quatre interdits absolus :

1. Traduire un fichier C++ ligne à ligne ou classe par classe vers Rust.
2. Faire entrer dans le dépôt du code, des commentaires, des noms de fichiers internes
   ou des structures de classes d'un autre moteur.
3. Écrire du code d'un sous-système avant que son design soit validé par le mainteneur.
   Seul le chantier P0, qui n'a pas de design à valider, en est dispensé (DEC-013).
4. Donner à quoi que ce soit dans le moteur un nom venu d'un autre moteur, ou en écrire un :
   fonctions, variables, types, fichiers, crates, commandes, messages, textes (DEC-018).

Et une obligation : **tenir des critères chiffrés.** Chaque design dit quels critères son
système tient, et par quelle mesure on le constatera. « Sans doute assez rapide » n'est pas
recevable.

## 2. Le cycle, étape par étape

Chaque sous-système passe par ces étapes, dans cet ordre, sans en sauter. Une étude de
recherche sur internet (étape 0, DEC-140) précède la lecture des specs de chaque chantier ;
elle n'est pas une porte.

| # | Étape | Produit | Qui | Porte de sortie |
|---|-------|---------|-----|-----------------|
| 0 | Étudier l'état de l'art sur internet (DEC-140) | `docs/specs/P#-…/NNN-<sujet>/NNN-etude-<sujet>.md` (dans le dossier de la spec), datée et sourcée | recherche | — |
| 1 | Relire les exigences et l'étude du sujet | les questions à trancher | architecte | — |
| 2 | Spécifier | `docs/specs/P#-<chantier>/NNN-<sujet>/` | architecte | relecture de conformité |
| 3 | Concevoir | le design, dans le dossier de la spec (`*-sommaire-et-validation.md` et ses parties) | architecte | relecture de conformité |
| 4 | **STOP** | bloc « Validation » du design rempli | **mainteneur**, ou l'agent qui conduit par délégation (`docs/regles/19-conduire-le-travail.md`) | statut `VALIDÉ` |
| 5 | Implémenter puis mesurer | code, tests, exemple, bancs, `rapport.md` dans le dossier du chantier (`docs/specs/P#-…/000-presentation-du-chantier/`) | implémenteur, mesures | relecture complète du code (DEC-078), relecture de conformité, critères chiffrés |

Règles de passage :

- Pas de design sans spec relue. Pas de code sans design `VALIDÉ`, hors P0 (DEC-013).
- Un agent ne remplit jamais le bloc « Validation » et ne change jamais un statut en
  `VALIDÉ`. Il s'arrête et rend la main.
- On n'enchaîne jamais deux chantiers sans validation du rapport du précédent.
- Le texte est muet sur un détail : l'agent écrit la précision dans le texte, sur la branche du lot ; la conformité la relit.
- Le texte est faux, ou une promesse ne tient pas : l'agent s'arrête, décrit l'écart et rend la main. Un retrait de promesse se demande au mainteneur (DEC-264).

## 3. Provenance : ce qui peut entrer dans le dépôt

| Contenu | Dépôt |
|---------|-------|
| Code C++ ou shader d'un autre moteur, même une ligne | interdit |
| Commentaires d'un autre moteur, recopiés ou traduits | interdit |
| Noms d'un autre moteur : fichiers, classes, fonctions, réglages, systèmes | interdit |
| Hiérarchies de classes, listes de membres d'un autre moteur | interdit |
| Étude d'un autre moteur ou d'un autre logiciel | interdit |
| Articles de recherche, normes, documentation d'un système ou d'une bibliothèque employée | autorisé, source citée |
| Nos exigences, nos mesures, nos valeurs par défaut | **attendu** |

Conséquences pratiques :

- Une spec ne contient **aucun** extrait de C++. Elle décrit des comportements.
- Un design peut contenir des esquisses de signatures **Rust**. Jamais de C++.

### Nos noms

Tout ce qui appartient au moteur porte un nom à nous : crates, fichiers, modules, types,
fonctions, variables, commandes, formats, messages, libellés de l'interface.

- Un système du moteur a son nom, qui dit ce qu'il fait.
- Le code s'explique par lui-même et par son design.
- Les termes génériques du métier restent permis (render graph, meshlet, visibility
  buffer, ECS, culling…) : ils n'appartiennent à personne.
- Le contrôle de conformité refuse les noms qu'il connaît, dans tous les fichiers ; la
  relecture attrape le reste.

## 4. Qui écrit quoi

| Rôle | Écrit des specs | Écrit des designs | Écrit du code Rust |
|------|:---:|:---:|:---:|
| architecte | oui | oui | non (esquisses de signatures seulement) |
| implémenteur | écrit une précision dans le texte | écrit une précision dans le texte | oui |
| mesures | non | non | bancs et outils de mesure |
| conformité | relit | relit | relit |

Partage ce que tu apprends : écris-le dans la spec, avec sa source. Le design s'appuie sur
un document, pas sur un souvenir.

## 5. Contenu obligatoire d'une spec

Gabarit : `docs/regles/gabarits/spec.md`. Une spec décrit, en mots propres :

- responsabilités du système et son périmètre ;
- entrées, sorties, interfaces attendues par les autres systèmes ;
- un flux tracé de bout en bout ;
- invariants et cas limites ;
- coûts attendus : threads, synchronisations, allocations, indirections ;
- risques identifiés, reliés à D1–D16 (la règle n°2 de `docs/regles/00-brief.md`) quand ils
  s'appliquent ;
- comportements discutables à ne pas reproduire ;
- la barre à tenir : nos critères chiffrés ;
- exigences et questions pour le design, **sans proposer la solution**.

Une spec distingue toujours ce qui est **établi** de ce qui est **supposé** : toute
affirmation non vérifiée porte la mention `[à vérifier]`.

## 6. Contenu obligatoire d'un design

Gabarit : `docs/regles/gabarits/design.md`. Un design contient au minimum :

- **les critères que le système tient**, par des affirmations mesurables ;
- l'architecture Rust cible (crates, types, flux de données, threads), sous des noms à
  nous ;
- une section **« Défauts évités »** : la liste D1–D16 du brief cochée, aucune ligne supprimée,
  plus chaque risque local de la spec, avec la réponse apportée ;
- une section **« Techniques appliquées »** : les identifiants du dossier
  `docs/regles/03-techniques-de-pointe/` (table des parties : `00-sommaire.md`), leur niveau, leur statut sur la machine de
  référence ;
- les **alternatives rejetées** et pourquoi ;
- tout écart à la stack imposée, avec justification **chiffrée** ;
- le plan de tests et de mesures face aux critères ;
- le découpage en lots d'implémentation ;
- le bloc « Validation », laissé vide.

## 7. Portes STOP

| Porte | Quand | Ce que l'agent fait |
|-------|-------|---------------------|
| STOP-design | chaque doc de design terminé | passe le statut à `SOUMIS`, met à jour `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, s'arrête |
| STOP-chantier | fin de chaque chantier | dépose `rapport.md` (dossier de présentation du chantier), s'arrête ; le chantier suivant ne démarre qu'après accord |

Un design est validé quand son bloc « Validation » porte la ligne
`Statut : VALIDÉ`, la date et la décision du mainteneur. Le mainteneur l'écrit ; l'agent qui conduit l'écrit pour une spec RELUE, par délégation du mainteneur (`docs/regles/19-conduire-le-travail.md`, DEC-323, DEC-366). Un sous-agent ne l'écrit jamais.

## 8. Vérification automatique

Le contrôle de conformité (`tools/check.sh conformity`, commande `dev.conformity.check`) et
l'étape `deny` de `tools/check.sh` sont exécutés en CI et avant toute remise :

- aucun fichier C ou C++ dans le dépôt ;
- aucun extrait C++ dans `docs/` ;
- aucun nom refusé dans un texte ni dans un nom de fichier ;
- aucune crate ne contient de code tant que le design dont elle dépend n'est pas `VALIDÉ` ;
- toute licence absente de la liste blanche est refusée : GPL, LGPL, mais aussi MPL et
  CDLA (DEC-061 ; `cargo deny`, configuration `deny.toml`).

La vérification automatique ne remplace pas la relecture : elle attrape les fautes
grossières, pas une traduction déguisée. L'agent de conformité relit chaque spec et
chaque design avant soumission.
