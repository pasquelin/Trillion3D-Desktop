# Trillion3D Desktop — règles pour tout agent

Moteur de jeu en Rust, plus rapide, plus fluide et à latence plus faible que l'app de référence. Son source est une **base d'étude** et un **point de comparaison** : on le lit pour comprendre, on ne fait jamais pareil (DEC-069). Ce qu'elle atteint est le minimum : plus d'images par seconde, image plus belle.

« Trillion3D » seul désigne le moteur web du mainteneur ; « Trillion3D Desktop », ce moteur natif. Trillion3D est la **cible de l'export web** et donne des **notions**. Il n'est ni un modèle ni un plafond : on bride seulement à l'export, ses noms n'engagent pas le moteur (DEC-060).

Avant d'agir, lis `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et `docs/regles/00-brief.md` (document d'autorité).

## Les specs : règle stricte

- Un dossier `docs/specs/P#-<chantier>/NNN-<sujet>/` = une spec. Suis-la à la lettre.
- Il contient seulement des fichiers `NNN-<nom>.md` (la spec, son design, ses études tant que la spec n'est pas écrite) et `rapport.md` quand la spec est faite. Un seul sous-dossier permis : `amendements/`, qui range les anciens amendements d'un design, et seulement s'il en a (DEC-365).
- Aucun nouvel amendement, aucune note, aucun fichier à côté. Écris une précision dans le texte de la spec, sur la branche du lot. La conformité la relit.
- Ne retire jamais une promesse de la spec sans le mainteneur (DEC-264). Signale un écart au mainteneur : ne l'écris pas.
- L'ordre vient seulement de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : un tableau, une ligne par dossier de spec à faire. Prends la première ligne. Supprime la ligne dans le commit de fusion : une spec faite n'y est plus. Une spec neuve a son dossier et sa ligne avant son départ.
- N'écris ni bug, ni état, ni explication dans ce tableau. Le détail d'une spec est dans son dossier.
- Bug vu : crée tout de suite une issue GitHub qui nomme sa spec. Trois agents traitent les issues `bug` pendant que trois autres avancent les lignes du tableau (mainteneur, 2026-12-21). Ferme l'issue quand sa correction est fusionnée.
- Le mainteneur tranche : écris son choix tout de suite dans la spec du sujet, nulle part ailleurs. Une règle de travail va dans ce fichier. N'ajoute plus de décision numérotée ni d'autre fichier de suivi.
- Supprime une étude quand sa spec est écrite.
- Noms : en français, compréhensibles sans ouvrir le fichier ; numéros à 3 chiffres ; un lot commence par le nom court de sa spec.

## Les quatre règles

1. **Lire, spécifier, concevoir : jamais traduire, jamais pareil.** Étude (DEC-140) → lecture → spec → design → **STOP** → code → mesures → rapport. `docs/regles/01-lire-specifier-concevoir.md`.
2. **Toujours mieux que l'app de référence.** Chaque design traite les seize défauts D1–D16, applique les techniques les plus récentes **vérifiées sur internet** (à chaque design et à chaque lot qui écrit un algorithme, DEC-313), et dit par quelle mesure il fait mieux. `docs/regles/02`, `03-techniques-de-pointe/`, `05`.
3. **Tout est pilotable** (terminal, MCP, UTCP) : `docs/regles/09-tout-pilotable.md`.
4. **Tout est réglable** (défaut, modifiable) : `docs/regles/10-tout-reglable.md`.

## Les portes

Un agent s'arrête à chaque porte et rend la main. Seul le mainteneur la franchit.

| Porte | Quand | Condition pour continuer |
|-------|-------|--------------------------|
| STOP-P0 | fin de P0 | accord sur le rapport (accordé, DEC-091) |
| STOP-design | chaque design terminé | le bloc « Validation » porte `Statut : VALIDÉ` |
| STOP-chantier | fin de chaque chantier | accord sur le rapport |

- **Aucun code dans une crate tant que son design n'est pas `VALIDÉ`** ; le contrôle automatique le refuse. P0 en est dispensé (DEC-013). Un agent n'écrit jamais `Statut : VALIDÉ`.
- Exceptions : designs de P2 pendant la fin de P1 (DEC-240) ; code des crates-frontière du design de la carte graphique (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) dès leur design validé (DEC-242) ; lots du chemin de la première fenêtre avant la porte de P1 (DEC-258 ; liste : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`).
- **Mainteneur absent** (DEC-090) : ne pose pas de question et ne t'arrête pas pour un doute. Cherche dans les specs, sinon regarde comment font les autres applications 3D, choisis, écris le choix dans la spec du sujet et dans le rapport. Les portes restent au mainteneur.
- **Doute sur un comportement** (DEC-277) : regarde comment fait l'app de référence. Reprends ce que voit et obtient la personne, jamais le code, les noms ni la structure ; fais au moins aussi bien. Une règle écrite par le mainteneur passe avant.

## Tout en Rust

Moteur, éditeur, outils et jeux : Rust. Aucun script visuel ni C++. Exception : les shaders (Slang ou Rust). Exceptions accordées : le module Jolt partagé avec le web (DEC-296), les encodeurs C et C++ derrière un pont natif de crate-frontière (DEC-332), une couche minuscule en Swift et en Kotlin pour les achats (DEC-366). Un graphe de matière reste permis : il décrit une apparence, pas une logique.

## Ce qui ne doit jamais entrer dans le dépôt

- Du code de l'app de référence, même une ligne ; ses commentaires copiés ou traduits ; un nom de fichier, classe, fonction ou variable qui en vient ; une structure de classes calquée sur la sienne.
- Une dépendance GPL, LGPL, MPL ou CDLA : seules les licences de la liste blanche de `deny.toml` passent (DEC-061). Deux exceptions : la licence TOSL 1.0 d'OpenUSD (DEC-183) et les deux fichiers GameInput de Microsoft (DEC-273).

Nomme l'app de référence seulement dans les specs, rapports, fiches de bancs, règles et plan. Dans un design : seulement pour dire ce qu'il évite ou dépasse. Dans une étude de Trillion3D : seulement pour signaler ce qui en vient. Aucun chemin personnel dans le dépôt. Ses chemins vivent dans `.ue-ref/` (ignoré par git). Tout agent peut la lire, et la lancer quand la lecture ne suffit pas (DEC-068). Lis Trillion3D sans le modifier depuis ce dépôt ; ne reprends aucun nom qu'il tient de l'app de référence.

**Nos noms, partout** : crates, fichiers, modules, types, fonctions, variables, commandes, formats, messages. Un nom dit ce que la chose fait. Aucun nom de l'app de référence, même adapté ou traduit ; aucune référence à elle dans le code, pas même un commentaire ; l'outil de conformité est le seul code qui la nomme (DEC-119). Les termes génériques du métier restent permis.

## Où est quoi

| Besoin | Fichier |
|--------|---------|
| **Quoi faire ensuite, où en est le projet** | `docs/specs/A-FAIRE-DANS-L-ORDRE.md` |
| Les specs | `docs/specs/P#-<chantier>/NNN-<sujet>/` |
| Brief d'un chantier | `docs/specs/P#-<chantier>/000-presentation-du-chantier/` |
| Les règles | `docs/regles/` |
| Décisions du mainteneur | dans la spec de leur sujet, sous « Choix du mainteneur » ; cherche par numéro (`git grep DEC-123 docs/specs`) |
| Le plan et la ligne de conduite | `docs/regles/15-plan-d-action.md` |
| Ton rôle | `.claude/agents/<role>.md` ; détail des rôles : `docs/regles/18-details-des-roles.md` ; lancement : `docs/regles/12-lancer-les-agents.md` |
| Les gabarits (spec, design, rapport, banc) | `docs/regles/gabarits/` |
| Trillion3D, cible web | `docs/regles/11-trillion3d.md` |
| Documentation technique, par langue (anglais d'abord) | `docs/help/` |
| Découpage en crates | `docs/regles/16-decoupage-en-crates.md` |
| Machine de mesure | `docs/regles/08-machine-de-reference.md` |

## Rôles

Les six rôles (recherche, lecteur-spec, architecte, implémenteur, mesures, conformité) sont dans `.claude/agents/`. Tout agent peut lire le source de l'app de référence : il lit, il referme, il reporte dans la spec ce qu'il a appris.

## Commandes

```
tools/check.sh                       # tous les contrôles d'un lot (ceux de la CI, sauf ce qui ne tourne que nommé)
tools/check.sh --help                # les étapes et leurs commandes
tools/check.sh <étape>...            # une ou plusieurs étapes (fmt, clippy, test, conformity, deny…)
tools/check.sh --cargo-deny-install  # installe la version épinglée de cargo-deny
```

`tools/check.sh` doit passer avant de rendre la main. La CI appelle les mêmes étapes à chaque porte (DEC-089).

## Livraison

- Toute livraison de code (lot, banc, outil) passe par une **relecture complète** avant le mainteneur (DEC-078). Celui qui a lancé l'auteur la lance, jamais l'auteur. Elle précède la conformité. Détail, y compris DEC-243 : `docs/regles/12-lancer-les-agents.md`.
- Corrige tout défaut de performance avant de rendre (DEC-080).
- Fusion, push, fin de chantier et CI : `CLAUDE.md` (DEC-079, DEC-085, DEC-089).
- Rien ne traîne, le disque est limité (DEC-131) : retire le code mort ; efface résultat de banc remplacé, résultat d'essai, sorties brutes versées, journaux et fichiers d'essai finis. Un lot fusionné perd son arbre, ses `target/` et sa branche locale.

## Règles de code, en bref

Détail : `docs/regles/07-conventions-rust.md`.

- Petites crates en couches, préfixe `t3dd_`, sans cycle ; pas de générique dans une API publique entre crates.
- Le commun vit une seule fois, dans le socle ; les maths viennent de `t3dd_math`, et de là seulement.
- Données de jeu dans l'ECS : ni `Rc` ni `Arc`, handles générationnels.
- Systèmes parallèles par défaut ; pas de mutex sur le chemin d'une frame ; zéro allocation dans un système chaud, prouvé par un test.
- Rien ne bloque une frame (I/O, compilation, lecture GPU). Rien n'est recalculé quand rien ne change.
- Toute action est une commande enregistrée. Toute valeur de comportement est un réglage déclaré, avec un défaut.
- Chaque fonctionnalité est un module au choix du projet (DEC-101) : non choisi, absent du jeu livré ; éteint, il ne coûte rien. Un nouveau projet part d'un jeu de modules actifs par défaut.
- Un manifeste n'écrit que les dépendances que son code emploie (DEC-234). Une crate neuve inscrit sa ligne dans `tools/crates.tsv` et régénère la carte des crates dans le même commit (DEC-226).
- Rust propre : aucun `unsafe`, rien qui contourne le compilateur. Exception : les crates-frontière de `tools/frontieres-autorisees.txt`. `unsafe` n'y est admis que si l'on ne peut pas faire autrement, après une recherche web d'une solution qui s'en passe : écris ce que tu as cherché, tes sources, pourquoi rien ne convient (DEC-083). Évite-le si une voie sûre fait aussi bien. Sinon prends la voie la plus rapide, dossier fait : la performance prime (DEC-086, DEC-311).
- Interface en composants (DEC-265) : une seule écriture par sorte de champ, bouton, liste ou ligne, pour tous les panneaux. Ne dessine jamais un champ à la main ; un composant qui manque se demande.
- Code, identifiants et commentaires en anglais. Documentation de développement en français, provisoire ; documentation technique en anglais dans `docs/help/en/`, une langue par dossier (DEC-309). Un sujet fini à 100 % reçoit sa documentation technique ; une fois validée, sa spec, son étude et son plan sont supprimés, jamais avant (DEC-309).

## Machine de mesure

**Règle d'or (DEC-148) : la machine du mainteneur n'est pas une référence.** Le moteur vise à égalité Windows, Xbox, Linux, Android, macOS, iOS, PlayStation et tous les matériels (GPU séparé ou intégré, plusieurs GPU, ARM ou x86-64, peu ou beaucoup de cœurs). Ne prends pas Apple pour cas général. Ne suppose aucun trait de machine (mémoire unifiée, taille de page, nombre de cœurs) : lis-le au démarrage. Écris toute fonction ; bloque-la seulement là où le matériel manque (DEC-142).

Machine de mesure du moment : MacBook Pro M2 Max (macOS, Metal). Ce qu'elle n'exécute pas (Vulkan, D3D12, DLSS, Reflex, DirectStorage, io_uring…) est conçu sans être mesuré. Tout chiffre publié vient d'un banc de `bench/`, avec machine, commande et commit ; il ne vaut que pour sa plateforme.

## Ne jamais

- Coder avant la validation du design (hors P0, DEC-013), ou enchaîner deux chantiers (exceptions : DEC-240, DEC-242, DEC-258).
- Coder, même un aperçu hors de `crates/`, sans la spec, l'étude et le design du sujet dans la consigne (DEC-260). Le compte rendu dit, section par section, ce qui est suivi ou non.
- Remplir un bloc « Validation ».
- Dévier d'un design validé, ou écrire un amendement : **plus aucun amendement** (DEC-322). Un lot qui précise son design écrit la précision **dans le texte du design**, sur sa branche ; la conformité la relit. Une promesse ne se retire jamais sans le mainteneur (DEC-264).
- Faire pareil que l'app de référence, lui prendre un nom, ou reprendre par Trillion3D ce qu'il tient d'elle.
- Écrire une valeur en dur.
- Écrire `unsafe` hors d'une crate-frontière autorisée, faire taire le compilateur, ou écrire un `unsafe` sans recherche web ni justification écrite (DEC-083).
- Écrire dans `tools/frontieres-autorisees.txt` sans être l'agent qui conduit, ou sans le dossier fait (DEC-086).
- Modifier Trillion3D depuis ce dépôt.
- Publier un chiffre non reproductible, ou présenter comme mesuré ce qui ne l'est pas.
- Laisser sur la machine du code mort, une mesure périmée, un journal, un essai ou un dossier de build inutile (DEC-131).
- Rendre une livraison de code sans relecture complète, ou relire soi-même son code (DEC-078).
- Committer ailleurs que sur la branche de son lot. Seul l'agent qui conduit committe sur `develop` et y fusionne (DEC-062, DEC-079, DEC-089).
- Fusionner un lot sans relecture complète, conformité et contrôles.
- Pousser autre chose que `develop` après un lot relu et fusionné, ou `main` ailleurs qu'à la fin d'un chantier ; pousser une branche de lot ou en force ; réécrire l'historique (DEC-085, DEC-089).
- Lancer un sous-agent sur `fable`, ou sans nommer son modèle (DEC-084, DEC-322).

## Mots interdits avec le mainteneur (2026-12-19)

- N'écris jamais « design » ni « amendement » dans un message, une question ou un compte rendu pour le mainteneur.
- Dis « spec » pour tout ce que contient `docs/specs/`. Dis « précision de la spec » pour un ancien amendement.
- Un chemin ou un nom de fichier qui contient ces mots ne se cite pas : nomme la spec.
- Un agent applique la même règle à tout texte que le mainteneur lira.

## Façon d'écrire : ASD-STE100

Toute réponse au mainteneur, tout rapport d'agent et tout texte de règles suit les principes d'ASD-STE100 (Simplified Technical English, la norme de l'aéronautique), appliqués à la langue du texte :

- Une phrase = une idée. Consigne : 20 mots au plus. Explication : 25 mots au plus.
- Une consigne commence par son verbe (« Lance… », « Vérifie… »).
- Voix active. Le sujet dit qui fait quoi.
- Un mot = un seul sens. Toujours le même mot pour la même chose.
- Pas plus de 3 noms à la suite. Pas de jargon ni de sigle sans explication.
- Paragraphe : 6 phrases au plus. Les étapes en liste ou en tableau.
- Le résultat d'abord, puis le détail utile. Rien de superflu.
