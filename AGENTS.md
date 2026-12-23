# Trillion3D Desktop — règles pour tout agent

Moteur de jeu en Rust, plus rapide, plus fluide et à latence plus faible que l'app de référence. Son source est une **base d'étude** et un **point de comparaison** : on le lit, on ne fait jamais pareil (DEC-069). Ce qu'elle atteint est le minimum.

« Trillion3D » seul désigne le moteur web du mainteneur ; « Trillion3D Desktop », ce moteur natif. Trillion3D est la **cible de l'export web** et donne des **notions**, ni un modèle ni un plafond : on bride seulement à l'export, ses noms n'engagent pas le moteur (DEC-060).

Avant d'agir, lis `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et `docs/regles/00-brief.md` (document d'autorité).

## Interdits absolus

1. Coder avant la validation du design, ou enchaîner deux chantiers. Le contrôle automatique le refuse. Exceptions : P0 (DEC-013) ; « Les portes ».
2. Coder, même un aperçu hors de `crates/`, sans la spec, l'étude et le design du sujet dans la consigne (DEC-260). Le compte rendu dit, section par section, ce qui est suivi.
3. Remplir un bloc « Validation » ou écrire `Statut : VALIDÉ` (exception : « Les portes »).
4. Dévier d'un design validé, ou écrire un amendement : il n'y en a plus (DEC-322). Retirer une promesse d'une spec ou d'un design sans le mainteneur (DEC-264).
5. Faire pareil que l'app de référence : copier une ligne de son code, copier ou traduire ses commentaires, calquer sa structure de classes.
6. Lui prendre un nom (fichier, classe, fonction, variable, crate, commande, format, message), même adapté ou traduit ; la citer dans le code, même en commentaire ; reprendre par Trillion3D ce qu'il tient d'elle. Seul l'outil de conformité la nomme (DEC-119).
7. Ajouter une dépendance dont la licence n'est pas dans la liste blanche de `deny.toml` : GPL, LGPL, MPL et CDLA sont refusées (DEC-061). Exceptions : `docs/regles/04-stack-imposee.md`.
8. Écrire un chemin personnel dans le dépôt.
9. Écrire une valeur en dur. Toute valeur de comportement est un réglage déclaré, avec un défaut.
10. Écrire `unsafe` hors d'une crate-frontière de `tools/frontieres-autorisees.txt`. Écrire un `unsafe` sans recherche web ni justification écrite (DEC-083). Faire taire le compilateur : aucun `#[allow]` ; `#[expect]` avec sa raison, seulement si l'avertissement ne peut pas se corriger.
11. Écrire dans `tools/frontieres-autorisees.txt` sans être l'agent qui conduit, ou sans le dossier de l'`unsafe` fait (DEC-086).
12. Modifier Trillion3D depuis ce dépôt.
13. Publier un chiffre non reproductible, ou présenter comme mesuré ce qui ne l'est pas.
14. Laisser sur la machine du code mort, une mesure périmée ou remplacée, un résultat d'essai, une sortie brute déjà versée, un journal, un fichier d'essai fini ou un dossier de build inutile : le disque est limité (DEC-131).
15. Rendre une livraison de code sans relecture complète, ou relire soi-même son code (DEC-078).
16. Committer ailleurs que sur la branche de son lot. Seul l'agent qui conduit committe sur `develop` et y fusionne (DEC-062, DEC-079, DEC-089).
17. Fusionner un lot sans relecture complète, conformité et contrôles.
18. Pousser `develop` sans être l'agent qui conduit, ou avant un lot relu et fusionné. Pousser `main` ailleurs qu'à la fin d'un chantier. Pousser en force, réécrire l'historique (DEC-085, DEC-089). Un auteur ou un relecteur pousse seulement la branche `lot/…` de son lot, pour son contrôle sur GitHub (mainteneur, 2026-12-22).
19. Lancer un sous-agent sur `fable`, ou sans nommer son modèle (DEC-084, DEC-322).

## Les specs : règle stricte

- Un dossier `docs/specs/P#-<chantier>/NNN-<sujet>/` = une spec. Suis-la à la lettre.
- Il contient seulement des fichiers `NNN-<nom>.md` (spec, design, études) et `rapport.md` quand la spec est faite. Seul sous-dossier permis : `amendements/`, pour les anciens amendements d'un design, s'il en a (DEC-365).
- Aucune note, aucun fichier à côté. Écris une précision dans le texte de la spec ou du design, sur la branche du lot ; la conformité la relit. Signale un écart au mainteneur : ne l'écris pas.
- L'ordre vient seulement de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : un tableau, une ligne par dossier de spec à faire. Prends la première ligne. Supprime-la dans le commit de fusion. Une spec neuve a son dossier et sa ligne avant son départ. N'écris ni bug, ni état, ni explication dans ce tableau.
- Bug vu : crée tout de suite une issue GitHub qui nomme sa spec. Trois agents traitent les issues `bug`, neuf autres avancent les lignes du tableau (mainteneur, 2026-12-22). Ferme l'issue quand sa correction est fusionnée.
- Le mainteneur tranche : écris son choix tout de suite dans la spec du sujet, nulle part ailleurs. Une règle de travail va dans ce fichier. N'ajoute ni décision numérotée ni fichier de suivi. Une étude reste jusqu'à la documentation technique validée de son sujet (DEC-309).
- Noms : en français, compréhensibles sans ouvrir le fichier ; numéros à 3 chiffres ; un lot commence par le nom court de sa spec.

## Les quatre règles

1. **Lire, spécifier, concevoir : jamais traduire, jamais pareil.** Étude (DEC-140) → lecture → spec → design → **STOP** → code → mesures → rapport. `docs/regles/01-lire-specifier-concevoir.md`.
2. **Toujours mieux que l'app de référence.** Chaque design traite les seize défauts D1–D16, applique les techniques les plus récentes **vérifiées sur internet** (à chaque design et à chaque lot qui écrit un algorithme, DEC-313), et dit par quelle mesure il fait mieux. `docs/regles/02`, `03-techniques-de-pointe/`, `05`.
3. **Tout est pilotable** (terminal, MCP, UTCP) : `docs/regles/09-tout-pilotable.md`.
4. **Tout est réglable** (défaut, modifiable) : `docs/regles/10-tout-reglable.md`.

## Les portes

Un agent s'arrête à chaque porte et rend la main. Seul le mainteneur la franchit ; l'agent qui conduit, seulement par la délégation écrite sous « Validation ».

| Porte | Quand | Condition pour continuer |
|-------|-------|--------------------------|
| STOP-design | chaque design terminé | le bloc « Validation » porte `Statut : VALIDÉ` |
| STOP-chantier | fin de chaque chantier | accord sur le rapport |

- **Exceptions** (DEC-240, DEC-242, DEC-258) : `docs/regles/15-plan-d-action.md`.
- **Validation** : un sous-agent n'écrit jamais `Statut : VALIDÉ`. Seul l'agent qui conduit valide une spec RELUE, par délégation du mainteneur (`docs/regles/19-conduire-le-travail.md`).
- **Mainteneur absent** (DEC-090) : ne pose pas de question et ne t'arrête pas pour un doute. Cherche dans les specs, sinon regarde comment font les autres applications 3D, choisis, écris le choix dans la spec du sujet et dans le rapport. Les portes restent au mainteneur.
- **Doute sur un comportement** (DEC-277) : aucune question au mainteneur (mainteneur, 2026-12-21). Regarde comment fait l'app de référence. Reprends ce que voit et obtient la personne, jamais le code, les noms ni la structure ; fais au moins aussi bien. Une règle écrite par le mainteneur passe avant.
- **Simple, et pilotable par une IA** (mainteneur, 2026-12-23) : fais plus simple que l'app de référence et que les autres moteurs du marché. Pour chaque lot de l'éditeur, le relecteur vérifie trois points. Un débutant trouve le geste sans aide. Une IA fait la même action par une commande (MCP, UTCP) et en lit l'effet. L'interface n'a aucun doublon : elle emploie seulement des composants réutilisables (DEC-265).

## Tout en Rust

Moteur, éditeur, outils et jeux : Rust. Aucun script visuel ni C++. Exception : les shaders (Slang ou Rust). Exceptions accordées : `docs/regles/04-stack-imposee.md`. Un graphe de matière reste permis : il décrit une apparence, pas une logique.

## L'app de référence et nos noms

- Nomme l'app de référence seulement dans les specs, rapports, fiches de bancs, règles et plan. Dans un design : seulement pour dire ce qu'il évite ou dépasse. Dans une étude de Trillion3D : seulement pour signaler ce qui en vient.
- Ses chemins vivent dans `.ue-ref/` (ignoré par git). Tout agent peut lire son source, et la lancer quand la lecture ne suffit pas (DEC-068). Il lit, il referme, il reporte dans la spec ce qu'il a appris.
- Trillion3D se lit depuis ce dépôt, sans modification (interdit 12).
- **Nos noms, partout** : crates, fichiers, modules, types, fonctions, variables, commandes, formats, messages. Un nom dit ce que la chose fait. Les termes génériques du métier restent permis.

## Où est quoi

| Besoin | Fichier |
|--------|---------|
| **Quoi faire ensuite, où en est le projet** | `docs/specs/A-FAIRE-DANS-L-ORDRE.md` |
| Les specs | `docs/specs/P#-<chantier>/NNN-<sujet>/` |
| Brief d'un chantier | `docs/specs/P#-<chantier>/000-presentation-du-chantier/` |
| Les règles | `docs/regles/` |
| Décisions du mainteneur | dans la spec de leur sujet, sous « Choix du mainteneur » ; cherche par numéro (`git grep DEC-123 docs/specs`) |
| Le plan et la ligne de conduite | `docs/regles/15-plan-d-action.md` |
| Conduire le travail (la session principale seulement) | `docs/regles/19-conduire-le-travail.md` |
| Ton rôle | `.claude/agents/<role>.md` ; détail des rôles : `docs/regles/18-details-des-roles.md` ; lancement : `docs/regles/12-lancer-les-agents.md` |
| Les gabarits (spec, design, rapport, banc) | `docs/regles/gabarits/` |
| Trillion3D, cible web | `docs/regles/11-trillion3d.md` |
| Documentation technique, par langue (anglais d'abord) | `docs/help/` |
| Découpage en crates | `docs/regles/16-decoupage-en-crates.md` |
| Machine de mesure | `docs/regles/08-machine-de-reference.md` |

## Commandes

```
tools/check.sh                       # le contrôle complet (GitHub le lance à chaque push de develop ou de main)
tools/check.sh --lot                 # le contrôle d'un lot : essais des crates touchées ; dépendantes compilées
tools/check.sh --lot --base <commit> # le même, depuis ce commit
tools/check.sh --help                # les étapes
tools/check.sh <étape>...            # fmt, clippy, test, conformity, deny…
tools/check.sh --cargo-deny-install  # installe cargo-deny
tools/check.sh --cargo-nextest-install  # installe cargo-nextest
```

`tools/check.sh --lot` doit passer avant de rendre un lot. GitHub le lance à chaque push de sa branche `lot/…`, sur macOS et Linux : pousse, puis lis le résultat (`gh run list --branch lot/<nom>`). Ne le relance pas sur la machine de travail. Chaque contrôle finit par la durée de chaque étape. La CI appelle toutes les étapes à chaque push de `develop` ou de `main`.

**Contrôle à trois niveaux (mainteneur, 2026-12-21 et 2026-12-22).** Ne refais jamais le même travail deux fois : c'est une priorité.

| Quand | Quoi | Qui |
|-------|------|-----|
| pendant le travail | sur la machine de travail : l'essai qu'on écrit, sa faute vue rouge, les essais sur la carte graphique | l'auteur |
| à chaque push de la branche du lot | `tools/check.sh --lot`, sur les machines de GitHub : essais des crates touchées ; leurs dépendantes seulement compilées | la CI ; l'auteur, puis le relecteur, lit le résultat |
| avant le push de `develop` | les lots prêts, réunis sur une branche, compilent ensemble | l'agent qui conduit |
| après chaque push de `develop` | le contrôle complet, sur les machines de GitHub | la CI |

**Les essais sur GitHub (mainteneur, 2026-12-22).** La machine de travail est partagée avec d'autres projets : compile le moins possible dessus.

1. Committe, fusionne `develop` dans ta branche, puis lance `git push origin lot/<nom>`. Avant l'envoi, cherche un chemin personnel, un secret ou un nom interdit : le dépôt est public.
2. Attends la fin par une commande de fond, qui regarde toutes les 60 s au plus. Lis un échec avec `gh run view <numéro> --log-failed`.
3. Un échec que `develop` a déjà sans ton lot n'est pas à toi : dis-le dans ton rapport, avec sa ligne d'erreur.
4. Lance sur la machine de travail seulement ce que GitHub ne sait pas faire : les essais sur la vraie carte graphique, les bancs, et l'essai seul dont tu veux voir la faute rouge. Au plus cinq compilations à la fois, tous agents compris.
5. Rends la tête poussée et le résultat de GitHub.

- La livraison n'attend pas le contrôle complet. Chaque échec de la CI reçoit une issue `bug`.
- La CI est verte avant une fusion dans `main`.
- `--lot` dit « full check needed before develop » si le lot touche un fichier commun (`Cargo.toml`, `Cargo.lock`, `tools/`…) : la CI fait ce contrôle après le push.
- Un lot qui ne compile pas avec les autres, ou dont les essais échouent, n'entre pas dans `develop` : corrige-le ou retire-le de la branche, puis relance seulement ce que la correction touche.
- Outils retenus, chacun gardé seulement si sa mesure montre un gain : `cargo-nextest`, moins d'informations de débogage dans les essais, étapes regroupées par profil pour compiler une fois, cache `sccache` entre arbres.

## Livraison

- Toute livraison de code (lot, banc, outil) passe par une **relecture complète** avant le mainteneur. Celui qui a lancé l'auteur la lance. Elle précède la conformité. Détail : `docs/regles/12-lancer-les-agents.md`.
- Corrige tout défaut de performance avant de rendre (DEC-080).
- Fusion, push, fin de chantier et CI : `docs/regles/19-conduire-le-travail.md` (DEC-079, DEC-085, DEC-089).
- Un lot fusionné perd son arbre, ses `target/` et sa branche locale.

## Règles de code, en bref

Détail et exceptions accordées : `docs/regles/07-conventions-rust.md`.

- Petites crates en couches, préfixe `t3dd_`, sans cycle ; pas de générique dans une API publique entre crates.
- Le commun vit une seule fois, dans le socle ; les maths viennent de `t3dd_math`, et de là seulement.
- Données de jeu dans l'ECS : ni `Rc` ni `Arc`, handles générationnels.
- Systèmes parallèles par défaut ; pas de mutex sur le chemin d'une frame ; zéro allocation dans un système chaud, prouvé par un test.
- Rien ne bloque une frame (I/O, compilation, lecture GPU). Rien n'est recalculé quand rien ne change.
- Toute action est une commande enregistrée.
- Chaque fonctionnalité est un module au choix du projet (DEC-101) : non choisi, absent du jeu livré ; éteint, il ne coûte rien. Un nouveau projet part d'une liste de modules actifs par défaut ; les autres restent éteints.
- Un manifeste n'écrit que les dépendances que son code emploie (DEC-234). Une crate neuve inscrit sa ligne dans `tools/crates.tsv` et régénère la carte des crates dans le même commit (DEC-226).
- `unsafe` : évite-le si une voie sûre fait aussi bien. Sinon, après une recherche web d'une solution qui s'en passe, écris ce que tu as cherché, tes sources et pourquoi rien ne convient. Prends alors la voie la plus rapide, dossier fait : la performance prime (DEC-086, DEC-311).
- Interface en composants (DEC-265) : une seule écriture par sorte de champ, bouton, liste ou ligne, pour tous les panneaux. Ne dessine jamais un champ à la main ; un composant qui manque se demande.
- Code, identifiants et commentaires en anglais. Documentation de développement en français, provisoire. Documentation technique en anglais dans `docs/help/en/`, une langue par dossier. Un sujet fini à 100 % la reçoit ; une fois validée, sa spec, son étude et son plan sont supprimés, jamais avant (DEC-309).

## Machine de mesure

1. **La machine du mainteneur n'est pas une référence (DEC-148).** Le moteur vise à égalité Windows, Xbox, Linux, Android, macOS, iOS, PlayStation et tous les matériels (GPU séparé ou intégré, plusieurs GPU, ARM ou x86-64, peu ou beaucoup de cœurs). Ne prends pas Apple pour cas général. Écris toute fonction ; bloque-la seulement là où le matériel manque (DEC-142).
2. Ne suppose aucun trait de machine (mémoire unifiée, taille de page, nombre de cœurs) : lis-le au démarrage (DEC-142).
3. Tout chiffre publié vient d'un banc de `bench/`, avec machine, commande et commit. Il ne vaut que pour sa plateforme.

La machine du moment et ce qu'elle n'exécute pas : `docs/regles/08-machine-de-reference.md`.

## Écrire au mainteneur

Mots interdits :

- N'écris jamais « design » ni « amendement » dans un message, une question ou un compte rendu pour le mainteneur.
- Dis « spec » pour tout ce que contient `docs/specs/`. Dis « précision de la spec » pour un ancien amendement.
- Ne cite pas un chemin ou un nom de fichier qui contient ces mots : nomme la spec.
- Un agent applique la même règle à tout texte que le mainteneur lira.

Toute réponse au mainteneur, tout rapport d'agent et tout texte de règles suit ASD-STE100 (Simplified Technical English, norme de l'aéronautique), appliqué à la langue du texte :

- Une phrase = une idée. Consigne : 20 mots au plus. Explication : 25 mots au plus.
- Une consigne commence par son verbe (« Lance… », « Vérifie… »).
- Voix active : le sujet dit qui fait quoi.
- Un mot = un seul sens. Toujours le même mot pour la même chose.
- Pas plus de 3 noms à la suite. Pas de jargon ni de sigle sans explication.
- Paragraphe : 6 phrases au plus. Les étapes en liste ou en tableau.
- Le résultat d'abord, puis le détail utile. Rien de superflu.

## Après un résumé du contexte

Ton contexte peut être résumé pendant un long travail. Ce fichier est alors rechargé ; les fichiers que tu avais lus ne le sont pas.

- Relis ta fiche de rôle et les fichiers de règles qu'elle nomme avant de continuer.
- Relis la spec de ton sujet avant d'écrire.
- Ne présente pas comme fait ce que tu ne retrouves pas : vérifie dans git et relance le contrôle.
