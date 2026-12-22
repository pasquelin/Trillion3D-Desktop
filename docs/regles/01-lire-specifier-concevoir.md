# Règle n°1 — Lire, spécifier, puis concevoir (jamais traduire)

> Autorité : `docs/regles/00-brief.md`. Ce fichier précise la règle et la rend vérifiable.
> En cas de contradiction, le brief l'emporte, sauf sur une décision du mainteneur qui
> l'amende : la décision l'emporte (« Choix du mainteneur » des specs, en-tête du brief).

## 1. Principe

Le source de l'app de référence est une **base d'étude**, rien d'autre. On le lit pour
comprendre comment un problème a été abordé, ses cas limites et ses pièges, dans un seul
but : **faire mieux**. On ne fait jamais pareil.

L'app de référence a deux rôles dans ce projet, et seulement deux : **objet d'étude** (les specs) et
**point de comparaison** (les bancs et les rapports). Il n'est ni un modèle, ni une source
de noms, ni une source de code.

Quatre interdits absolus :

1. Traduire un fichier C++ ligne à ligne ou classe par classe vers Rust.
2. Faire entrer dans le dépôt du code, des commentaires, des noms de fichiers internes
   ou des structures de classes de l'app de référence.
3. Écrire du code d'un sous-système avant que son design soit validé par le mainteneur.
   Seul le chantier P0, qui n'a pas de design à valider, en est dispensé (DEC-013).
4. Donner à quoi que ce soit dans le moteur un nom venu de l'app de référence, ou y faire référence à
   l'app de référence : fonctions, variables, types, fichiers, crates, commandes, messages
   (DEC-018).

Et une obligation : **toujours faire mieux.** Chaque design dit en quoi son système fait
mieux que l'app de référence, et par quelle mesure on le constatera. « Aussi bien » n'est pas un
objectif ; « pareil » n'est pas recevable.

## 2. Le cycle, étape par étape

Chaque sous-système passe par ces étapes, dans cet ordre, sans en sauter. Une étude de
recherche sur internet (étape 0, DEC-140) précède la lecture des specs de chaque chantier ;
elle n'est pas une porte.

| # | Étape | Produit | Qui | Porte de sortie |
|---|-------|---------|-----|-----------------|
| 0 | Étudier l'état de l'art sur internet (DEC-140) | `docs/specs/P#-…/NNN-<sujet>/NNN-etude-<sujet>.md` (dans le dossier de la spec), datée et sourcée | recherche | — |
| 1 | Lire les fichiers de l'app de référence concernés | trace locale `.ue-ref/lecture/<systeme>.md` | lecteur-spec | — |
| 2 | Spécifier | `docs/specs/P#-<chantier>/NNN-<sujet>/` | lecteur-spec | relecture de conformité |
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

| Contenu | Dépôt (versionné) | `.ue-ref/` (local, ignoré par git) |
|---------|-------------------|-------------------------------------|
| Code C++ ou shader de l'app de référence, même une ligne | interdit | interdit (on ne recopie pas, on pointe) |
| Commentaires de l'app de référence recopiés ou traduits | interdit | interdit |
| Noms de fichiers et chemins internes de l'app de référence | interdit | autorisé |
| Noms de classes, fonctions, champs, variables de console de l'app de référence | interdit | autorisé |
| Hiérarchies de classes, listes de membres | interdit | interdit |
| Noms publics de systèmes et de fonctionnalités (TaskGraph, RDG, la géométrie virtualisée de l'app de référence, l'éclairage global de l'app de référence, World Partition, Iris, le moteur physique de l'app de référence, script visuel…) | autorisé | autorisé |
| Noms de modules (Core, RHI, RenderCore, Renderer, l'éditeur de l'app de référence…) | autorisé | autorisé |
| Description d'un comportement en mots propres | **attendu** | — |
| Valeurs par défaut, seuils, tailles observés (« 2 frames de retard par défaut ») | autorisé, comme fait de comportement | — |

Conséquences pratiques :

- Une spec ne contient **aucun** extrait de C++, aucun pseudo-code calqué sur une fonction
  l'app de référence, aucun nom de fichier. Elle décrit des comportements.
- Pour retrouver où un comportement a été lu, on consulte la trace locale
  `.ue-ref/lecture/<systeme>.md`, qui n'est jamais versionnée.
- Un design peut contenir des esquisses de signatures **Rust**. Jamais de C++.

### Où l'app de référence peut être cité

| Endroit | L'app de référence peut-il y être cité ? |
|---------|------------------------------|
| `docs/specs/` : l'étude | oui, c'est leur objet |
| `docs/specs/`, fiches et résultats de `bench/` : la comparaison | oui, comme point de comparaison chiffré |
| `docs/regles/`, `docs/specs/`, `.claude/agents/`, `AGENTS.md`, `README.md` : l'organisation de l'étude | oui |
| Les designs (dossiers des specs) | seulement pour dire ce que le design évite ou dépasse ; jamais comme vocabulaire du système conçu |
| Les études de Trillion3D (dans le dossier de leur spec) | seulement pour signaler ce que Trillion3D tient de l'app de référence, et qui ne se reprend pas (T3D-10) ; ces documents décrivent notre propre moteur web et citent librement ses noms |
| `crates/`, `examples/`, code des bancs : **le moteur** | **jamais** |
| `docs/help/` : la documentation d'utilisation | **jamais** |

### Nos noms

Tout ce qui appartient au moteur porte un nom à nous : crates, fichiers, modules, types,
fonctions, variables, commandes, formats, messages, libellés de l'interface.

- Aucun nom de système, de fonctionnalité ou de type de l'app de référence, même adapté, préfixé ou
  traduit. Un système du moteur n'est pas « notre géométrie virtualisée » : il a son nom, qui dit ce
  qu'il fait.
- Aucun commentaire, aucune documentation de code qui renvoie à l'app de référence. Le code
  s'explique par lui-même et par son design.
- Les termes génériques du métier restent permis (render graph, meshlet, visibility
  buffer, ECS, culling…) : ils n'appartiennent à personne.
- Le contrôle de conformité refuse les noms de l'app de référence les plus reconnaissables dans le
  code et les noms de fichiers ; la relecture attrape le reste.

## 4. Qui lit le source, et pour quoi faire

Décision du mainteneur (DEC-017) : **tout agent peut lire le source de l'app de référence**, quel que
soit son rôle. C'est une base d'étude ouverte à tous, pour comprendre comment mieux
faire.

| Rôle | Lit le source de l'app de référence | Écrit des specs | Écrit des designs | Écrit du code Rust |
|------|:---:|:---:|:---:|:---:|
| lecteur-spec | oui, c'est son travail | oui | non | non |
| architecte | oui, pour comprendre et dépasser | écrit une précision dans le texte | oui | non (esquisses de signatures seulement) |
| implémenteur | oui, pour comprendre et dépasser | écrit une précision dans le texte | écrit une précision dans le texte | oui |
| mesures | oui, pour reproduire une scène de comparaison | non | non | bancs et outils de mesure |
| conformité | oui, pour vérifier qu'un travail ne copie pas | relit | relit | relit |

Lire donne des obligations :

1. **Comprendre, puis refermer.** On lit pour saisir le problème, la solution retenue et
   ses limites. On n'écrit jamais de Rust avec le C++ sous les yeux : ce serait traduire.
2. **Jamais pareil.** Si ce qu'on s'apprête à écrire a la structure de ce qu'on vient de
   lire, on n'a pas encore conçu. On repart des exigences, de l'ECS, de l'ordonnanceur,
   des techniques de pointe, et on cherche ce qui fera mieux.
3. **Nos noms.** Rien de ce qu'on a lu ne passe dans un identifiant (section 3).
4. **Partager ce qu'on apprend.** Un comportement découvert en lisant est reporté dans la
   spec, en mots propres, et dans la trace locale. La connaissance ne reste pas dans la
   tête d'un agent, et le design continue de s'appuyer sur un document, pas sur un
   souvenir de code.

**Lancer de l'app de référence est permis aussi (DEC-068).** Quand la lecture du source ne suffit pas à
saisir un fonctionnement d'ensemble, un agent peut ouvrir et exécuter l'app de référence sur la
machine de mesure pour l'observer. Les quatre obligations ci-dessus valent de la même
façon : on observe, on referme, on ne fait jamais pareil, on n'emprunte aucun nom, et ce
qu'on a appris va dans la spec. Modalités : `docs/regles/06-methode-de-lecture-de-l-app-de-reference.md`.

La porte de validation ne change pas : lire et observer sont libres, **coder attend
toujours un design validé**.

## 5. Contenu obligatoire d'une spec

Gabarit : `docs/regles/gabarits/spec.md`. Une spec décrit, en mots propres :

- responsabilités du système et périmètre lu ;
- entrées, sorties, interfaces attendues par les autres systèmes ;
- un flux tracé de bout en bout ;
- invariants et cas limites ;
- coûts observés : threads, synchronisations, allocations, indirections ;
- défauts identifiés, reliés à D1–D16 quand ils s'appliquent
  (`docs/regles/02-defauts-a-eviter.md`) ;
- comportements discutables à ne pas reproduire ;
- ce que l'app de référence fait bien : la barre à dépasser, pas un modèle à reproduire ;
- exigences et questions pour le design, **sans proposer la solution**.

Une spec distingue toujours ce qui a été **lu** de ce qui est **supposé** : toute
affirmation non vérifiée dans le source porte la mention `[à vérifier]`.

## 6. Contenu obligatoire d'un design

Gabarit : `docs/regles/gabarits/design.md`. Un design contient au minimum :

- **en quoi le système fait mieux que l'app de référence**, par des affirmations mesurables ;
- l'architecture Rust cible (crates, types, flux de données, threads), sous des noms à
  nous ;
- une section **« Défauts évités »** : la liste D1–D16 cochée, plus chaque défaut local
  de la spec, avec la réponse apportée ;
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

- aucun fichier C, C++ ou shader de l'app de référence dans le dépôt ;
- aucun extrait C++ ni chemin de l'app de référence dans `docs/` ;
- aucun nom de l'app de référence dans le code du moteur ni dans ses noms de fichiers ;
- aucune crate ne contient de code tant que le design dont elle dépend n'est pas `VALIDÉ` ;
- toute licence absente de la liste blanche est refusée : GPL, LGPL, mais aussi MPL et
  CDLA (DEC-061 ; `cargo deny`, configuration `deny.toml`).

La vérification automatique ne remplace pas la relecture : elle attrape les fautes
grossières, pas une traduction déguisée. L'agent de conformité relit chaque spec et
chaque design avant soumission.
