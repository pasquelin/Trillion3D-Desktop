# Trillion3D Desktop — règles pour tout agent

Moteur de jeu en Rust, conçu pour être plus rapide, plus fluide et à plus faible latence
que l'app de référence. Le source de l'app de référence est une **base d'étude** et un **point de
comparaison**, rien d'autre : on le lit pour comprendre comment mieux faire. On ne fait
jamais pareil, on fait toujours mieux, et rien dans le moteur ne porte un nom de l'app de référence.
Ce que l'app de référence atteint est le minimum à faire : le moteur doit rendre plus d'images par
seconde que lui, pour une image plus belle (DEC-069).

Dans tout le dépôt, « Trillion3D » seul désigne le moteur web du mainteneur et son
éditeur ; « Trillion3D Desktop » désigne ce moteur natif.

Trillion3D, le moteur web, a deux rôles : il est **la cible de l'export
web**, comme le serait une autre plateforme de sortie, et il **donne des notions**
(difficultés déjà rencontrées, niveaux de rendu, style d'interface). Il n'est ni un modèle
ni un plafond : le moteur natif doit être bien plus puissant, on ne bride qu'à l'export,
et ses noms n'engagent pas le moteur — la correspondance se fait à l'export (DEC-060).

Document d'autorité : `docs/regles/00-brief.md`. Cette page en est le résumé opérationnel.
Avant d'agir, lis aussi `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : il dit où en est le projet et quoi faire ensuite.

## Les quatre règles

| # | Règle | Détail |
|---|-------|--------|
| 1 | **Lire, spécifier, concevoir — jamais traduire, jamais pareil.** Chaque système suit : étude de recherche (DEC-140) → lecture → spec → design → **STOP** → code → mesures → rapport. | `docs/regles/01-lire-specifier-concevoir.md` |
| 2 | **Toujours mieux que l'app de référence, dans tous les cas.** Chaque design traite les seize défauts D1–D16, applique les techniques les plus récentes — **vérifiées sur internet à chaque design, amendement de méthode et lot qui écrit un algorithme (DEC-313)** —, et dit par quelle mesure il fait mieux. L'app de référence est le minimum : plus d'images par seconde, pour une image plus belle. | `docs/regles/02-defauts-a-eviter.md`, `docs/regles/03-techniques-de-pointe/00-sommaire.md`, `05-criteres-chiffres.md` |
| 3 | **Tout est pilotable.** Toute action du moteur se joue depuis un terminal, par MCP et par UTCP. | `docs/regles/09-tout-pilotable.md` |
| 4 | **Tout est réglable.** Rien n'est en dur : toute valeur a un défaut et se modifie. | `docs/regles/10-tout-reglable.md` |

## Les portes

Un agent s'arrête à chaque porte et rend la main. Seul le mainteneur la franchit.

Quand le mainteneur dit qu'il s'absente, l'agent ne pose pas de question et ne s'arrête
pas pour un doute (DEC-090) : il cherche dans les specs, à défaut il regarde comment font
les autres applications 3D, il choisit et il consigne son choix dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`
et dans le rapport. Les portes restent au mainteneur, absent ou non.

En cas de doute sur un comportement, que le mainteneur soit là ou non, l'agent cherche
comment fait l'app de référence et prend la même logique (DEC-277) : ce que voit et obtient la
personne, jamais le code, les noms ni la structure, et toujours au moins aussi bien. Une
règle écrite par le mainteneur passe avant.

| Porte | Quand | Condition pour continuer |
|-------|-------|--------------------------|
| STOP-P0 | fin de P0 | accord du mainteneur sur le rapport de P0 (accordé, DEC-091) |
| STOP-design | chaque design terminé | le bloc « Validation » du design porte `Statut : VALIDÉ` |
| STOP-chantier | fin de chaque chantier | accord du mainteneur sur le rapport |

**Aucun code dans une crate tant que son design n'est pas `VALIDÉ`.** Le contrôle
automatique le refuse. Seul P0 en est dispensé : il n'a pas de design à valider
(DEC-013). Un agent n'écrit jamais `Statut : VALIDÉ`. Dans
`tools/frontieres-autorisees.txt`, seul l'agent qui conduit le chantier écrit, une fois
le dossier de l'`unsafe` fait (DEC-086).

## Tout en Rust

Le moteur, l'éditeur, les outils et les jeux créés avec le moteur s'écrivent en Rust.
Aucun script visuel, aucun C++. Seule exception : les shaders, qui
s'écrivent en Slang ou en Rust, au choix du projet. Un graphe de matière reste permis :
il décrit une apparence, pas une logique.

## Ce qui ne doit jamais entrer dans le dépôt

- Du code de l'app de référence, même une ligne ; des commentaires de l'app de référence recopiés ou traduits.
- Des noms de fichiers, de classes, de fonctions ou de variables de l'app de référence.
- Une structure de classes calquée sur l'app de référence.
- Une dépendance GPL, LGPL, MPL ou CDLA : seules les licences permissives de la liste
  blanche de `deny.toml` sont admises (DEC-061).

L'app de référence n'est cité que là où il est étudié ou comparé : les specs, les rapports, les
fiches de bancs, les règles et le plan ; dans un design, seulement pour dire ce qu'il
évite ou dépasse ; dans une étude de Trillion3D, seulement pour signaler ce qui en vient.
Les chemins de son source vivent dans `.ue-ref/`, ignoré par git. Le lire est permis à
tout agent ; le lancer sur la machine de mesure aussi, quand la lecture ne suffit pas
à comprendre un fonctionnement d'ensemble (DEC-068).

Trillion3D se lit aussi, et ne se modifie jamais depuis ce dépôt. Rien n'oblige à
reprendre ses noms : le moteur a les siens (DEC-060). Ceux que Trillion3D tient de l'app de référence
n'entrent jamais.

## Nos noms, partout

Tout ce qui appartient au moteur porte un nom à nous : crates, fichiers, modules, types,
fonctions, variables, commandes, formats, messages. Aucun nom venu de l'app de référence, même adapté
ou traduit ; aucune référence à l'app de référence dans le code, pas même un commentaire. Un nom dit
ce que la chose fait. Les termes génériques du métier restent permis.

## Où est quoi

| Besoin | Fichier |
|--------|---------|
| **Quoi faire ensuite, et où en est le projet** | `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : une case par spec, la première non cochée d'abord ; rien d'autre ne décide de l'ordre |
| Les specs | `docs/specs/P#-<chantier>/NNN-<sujet>/` : seulement des fichiers `NNN-….md` (la spec ; tant qu'elle n'est pas écrite, l'étude qui servira à l'écrire) et `rapport.md` quand elle est faite ; plus aucun amendement (ordre du mainteneur du 2026-12-18) |
| Le brief d'un chantier | `docs/specs/P#-<chantier>/000-presentation-du-chantier/` |
| Une étude, un design, un rapport | une étude : `docs/specs/P#-<chantier>/NNN-<sujet>/NNN-etude-<sujet>.md`, dans le dossier de sa spec ; un design : le fichier `*-sommaire-et-validation.md` de la spec et ses parties numérotées, dans le même dossier ; un rapport : `rapport.md` dans ce dossier (le rapport d'un chantier : `docs/specs/P#-<chantier>/000-presentation-du-chantier/rapport.md`) |
| Le brief d'origine | `docs/regles/00-brief.md` |
| Les règles | `docs/regles/` |
| Les décisions et les questions ouvertes | `docs/regles/13-decisions.md` (une ligne par décision) ; le texte intégral : `docs/regles/14-decisions-texte-complet.md` |
| Le plan et la ligne de conduite | `docs/regles/15-plan-d-action.md` |
| Ton rôle | `.claude/agents/<role>.md` ; leur lancement : `docs/regles/12-lancer-les-agents.md` |
| Les gabarits (spec, design, rapport, banc) | `docs/regles/gabarits/` |
| Trillion3D, la cible web : des notions | `docs/regles/11-trillion3d.md` |
| La documentation technique, rangée par langue (anglais d'abord) | `docs/help/` |
| Le découpage en crates | `docs/regles/16-decoupage-en-crates.md` |
| La machine de mesure | `docs/regles/08-machine-de-reference.md` |

## Rôles

| Rôle | Écrit |
|------|-------|
| recherche | études de l'état de l'art, sur internet (DEC-140) |
| lecteur-spec | specs, études de Trillion3D |
| architecte | designs |
| implémenteur | code et tests d'un lot validé |
| mesures | bancs et rapports |
| conformité | relectures |

Tout agent peut lire le source de l'app de référence pour comprendre. Il lit, il referme, il ne fait
jamais pareil, il n'emprunte aucun nom, et il reporte dans la spec ce qu'il a appris.

Détail et consignes de lancement : `docs/regles/12-lancer-les-agents.md`.

## Commandes

```
tools/check.sh                       # tous les contrôles d'un lot : ceux de la CI, sauf ce qui ne tourne que nommé
tools/check.sh --help                # les étapes et leurs commandes
tools/check.sh <étape>...            # une ou plusieurs étapes (fmt, clippy, test, conformity, deny…)
tools/check.sh --cargo-deny-install  # la commande qui installe la version épinglée de cargo-deny
```

`tools/check.sh` doit passer avant de rendre la main ; la CI appelle les mêmes étapes, à chaque porte
(DEC-089).

## Livraison

Chaque livraison de code — un lot, un banc, un outil — passe par une **relecture
complète** avant d'être rendue au mainteneur (DEC-078). Des agents qui n'en ont rien écrit
la nettoient, y cherchent les bugs et les ressources jamais rendues ; les défauts réels
sont corrigés, puis les corrections sont relues à leur tour ; après trois tours, seul un
défaut qui donne un résultat faux, un plantage ou un coût pendant le jeu relance un tour
complet, et l'agent qui conduit relit lui-même la correction d'un défaut faible (DEC-243).
Elle précède la relecture de
conformité et ne la remplace pas. C'est l'agent qui a lancé l'auteur du code qui la
lance, jamais l'auteur.

Les performances y sont prioritaires (DEC-080) : un défaut de performance relevé se
corrige avant de rendre, il ne part pas dans une note.

Rien ne traîne sur la machine, dont le disque est limité (DEC-131) : le code mort se
retire à chaque livraison ; un résultat de banc remplacé, un résultat d'essai et les
sorties brutes d'un résultat versé s'effacent ; les journaux, diffs et fichiers d'essai
d'une étape s'effacent à sa fin ; un lot fusionné perd son arbre de travail, ses
dossiers de build (`target/`) et sa branche locale (déjà dans `develop`).

Un lot relu — relecture complète, conformité, contrôles — est fusionné dans `develop` par
l'agent qui conduit le chantier, sans attendre de demande (DEC-079), puis `develop` est
poussé (DEC-085, DEC-089). `main` est la branche de la CI : à la fin de chaque chantier,
avant la porte, l'agent y fusionne `develop` et pousse `main` ; il regarde la CI, corrige
si elle échoue, et écrit le résultat dans le rapport (DEC-089).

Détail : `docs/regles/12-lancer-les-agents.md`, « La relecture complète d'une livraison ».

## Règles de code, en bref

Détail : `docs/regles/07-conventions-rust.md`.

- Petites crates en couches, préfixe `t3dd_`, sans cycle ; pas de générique dans une API
  publique entre crates.
- Ce qui est commun vit dans le socle, à un seul endroit : les maths viennent de
  `t3dd_math`, et de là seulement.
- Données de jeu dans l'ECS : pas de `Rc` ni d'`Arc`, handles générationnels.
- Systèmes parallèles par défaut ; pas de mutex sur le chemin d'une frame.
- Zéro allocation dans un système chaud, prouvé par un test.
- Rien ne bloque une frame : ni I/O, ni compilation, ni lecture GPU.
- Rien n'est recalculé quand rien ne change.
- Toute action est une commande enregistrée.
- Rien en dur : toute valeur de comportement est un réglage déclaré, avec un défaut.
- Chaque fonctionnalité est un module que le projet choisit (DEC-101) : non choisi, il
  n'est pas dans le jeu livré ; choisi mais éteint, il ne coûte rien. Un nouveau projet
  part d'un jeu de modules actifs par défaut.
- Du Rust propre : aucun `unsafe`, rien qui contourne le compilateur. Seule exception :
  les crates-frontière inscrites dans `tools/frontieres-autorisees.txt`.
  `unsafe` n'y est admis que si l'on ne peut pas faire autrement, justifié par écrit,
  après une recherche sur le web d'une solution qui s'en passe (DEC-083). Un gain de
  vitesse ne le justifie qu'en dernier recours, mesure à l'appui (DEC-086).
- L'interface s'écrit en composants (DEC-265) : chaque sorte de champ de saisie, de bouton, de
  liste ou de ligne n'a qu'une écriture, que tous les panneaux emploient ; un panneau ne dessine
  jamais un champ à la main, et un composant qui manque se demande, il ne se réécrit pas sur place.
- Code, identifiants et commentaires en anglais. Documentation de développement en
  français, provisoire ; documentation technique en anglais, dans `docs/help/en/` (une langue par dossier, DEC-309).

## Machine de mesure

**Règle d'or (DEC-148) : la machine du mainteneur n'est pas une référence.** Le moteur vise
toutes les plateformes à égalité — Windows, Xbox, Linux, Android, macOS, iOS, PlayStation —
et tous les matériels : GPU séparé ou intégré, plusieurs GPU, ARM ou x86-64, peu ou
beaucoup de cœurs. Aucun design ne prend Apple pour cas général ni ne suppose un trait de
la machine (mémoire unifiée, taille de page, nombre de cœurs…) : tout se lit au démarrage.
Aucune fonction n'est absente parce qu'une machine ne la porte pas : elle est écrite, et
bloquée seulement là où le matériel manque (DEC-142).

La machine de mesure du moment est un MacBook Pro M2 Max (macOS, Metal) : c'est là que
tournent les bancs. Ce qu'elle n'exécute pas (Vulkan, D3D12, DLSS, Reflex,
DirectStorage, io_uring…) est conçu sans être mesuré, jusqu'à une machine qui le mesure.
Tout chiffre publié vient d'un banc de `bench/`, avec la machine, la commande et le
commit ; un chiffre d'une plateforme ne vaut pas pour une autre.

## Ne jamais

- Coder avant validation du design (hors P0, DEC-013), ou enchaîner deux chantiers. Seule
  exception, décidée par le mainteneur : les designs de P2 s'écrivent pendant la fin de P1
  (DEC-240) ; son code attend la validation de chaque design et la porte de P1, sauf celui
  des crates-frontière de `gpu.md`, qui part dès ce design validé (DEC-242). Et les lots du
  chemin de la première fenêtre partent avant la porte de P1 (DEC-258) : leur liste est dans
  `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`.
- Coder quoi que ce soit, même un aperçu provisoire hors de `crates/`, sans la spec, l'étude et le
  design de son sujet dans la consigne (DEC-260) : les specs se respectent ; le compte rendu dit
  section par section ce qui est suivi et ce qui ne l'est pas encore.
- Remplir un bloc « Validation ».
- Dévier d'un design validé, ou écrire un nouvel amendement : **plus aucun amendement** (ordre du mainteneur du 2026-12-18). Un lot qui doit préciser son design écrit la précision **dans le texte du design lui-même**, sur sa branche, et la conformité la relit ; une promesse ne se retire jamais sans le mainteneur (DEC-264).
- Faire pareil que l'app de référence, ou donner à quoi que ce soit un nom de l'app de référence ; reprendre par
  Trillion3D un code, une architecture ou une valeur qu'il tient de l'app de référence.
- Écrire une valeur en dur.
- Écrire `unsafe` hors d'une crate-frontière autorisée, ou faire taire le compilateur.
- Écrire ou demander un `unsafe` sans avoir cherché sur le web une solution qui s'en
  passe, ou sans justification écrite (DEC-083).
- Écrire dans `tools/frontieres-autorisees.txt` sans être l'agent qui conduit le
  chantier, ou sans le dossier fait (DEC-086).
- Modifier Trillion3D depuis ce dépôt.
- Publier un chiffre non reproductible, ou présenter comme mesuré ce qui ne l'est pas.
- Laisser sur la machine du code mort, une mesure périmée, un journal, un essai ou un
  dossier de build qui ne sert plus (DEC-131).
- Rendre une livraison de code sans sa relecture complète, ou relire soi-même le code
  qu'on a écrit (DEC-078).
- Committer ailleurs que sur la branche de son lot, dans son arbre de travail (DEC-062).
  Seul l'agent qui conduit le chantier committe sur `develop` et y fusionne un lot
  (DEC-079, DEC-089) ; jamais un implémenteur, ni sur `develop` ni sur `main`.
- Fusionner un lot qui n'a pas passé sa relecture complète, la conformité et les
  contrôles.
- Pousser autre chose que `develop` après un lot relu et fusionné (DEC-085, DEC-089), ou
  `main` à la fin d'un chantier ; pousser une branche de lot, pousser en force, ou
  réécrire l'historique.
- Lancer un sous-agent sur le modèle de la session principale, ou sans nommer son modèle
  (DEC-084).

## Façon d'écrire : ASD-STE100

Toute réponse au mainteneur, tout rapport d'agent et tout texte de règles suit les principes
d'ASD-STE100 (Simplified Technical English, la norme de l'aéronautique), appliqués à la langue du texte :
- Une phrase = une idée. Consigne : 20 mots au plus. Explication : 25 mots au plus.
- Une consigne commence par son verbe (« Lance… », « Vérifie… »).
- Voix active. Le sujet dit qui fait quoi.
- Un mot = un seul sens. Toujours le même mot pour la même chose.
- Pas plus de 3 noms à la suite. Pas de jargon ni de sigle sans explication.
- Paragraphe : 6 phrases au plus. Les étapes en liste ou en tableau.
- Le résultat d'abord, puis le détail utile. Rien de superflu.
