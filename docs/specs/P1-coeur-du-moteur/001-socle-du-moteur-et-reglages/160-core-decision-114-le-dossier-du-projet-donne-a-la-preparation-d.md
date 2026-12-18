# core — amendement 114
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 114, « Le dossier du projet donné à la préparation d'un module »** — **validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`** (2026-12-17 ; écrit par l'implémenteur de `lot/shader-L1`, à la demande de l'agent qui conduit (relecture de conformité, point M2) ; numéro vérifié le 2026-12-17 : `develop` s'arrête à 110, 111 et 112 sont pris, 113 est pris par l'arbre du lot `editeur-grille-propre` (`git for-each-ref`, les arbres de `.claude/worktrees/`), aucun 114 nulle part). Jumeau : `shaders-et-pipelines.md` amendement 3, point 30 (b). **Aucune promesse retirée** (DEC-264) : un ajout au §4 de `core.md`, sur `PrepareContext`. Le statut et le bloc « Validation » ne changent pas.

Le réglage `shader.package.dir` promet, vide, « la sortie de la préparation du projet » (§9 de `shaders-et-pipelines.md`). Un module ne connaît pas le dossier de son projet : `PrepareContext` (§4) donne les registres gelés, l'ordonnanceur et les faits, pas ce dossier. Tant qu'il manque, `shader.package.dir` vide ne lit rien à l'ouverture (amendement 3 de `shaders-et-pipelines.md`, point 28).

| # | Ce qui s'ajoute | Où |
|:--:|-----------------|----|
| 1 | **`PrepareContext::project_folder(&self) -> Option<&Path>`** : le dossier du projet que l'hôte ouvre, lu une fois au démarrage de l'hôte et porté par `PrepareInputs` ; `None` pour un hôte sans projet (un outil, un essai). Une lecture : aucune entrée-sortie, aucune allocation. | §4, `crates/t3dd_module/src/prepare.rs` |
| 2 | **L'hôte le donne** : l'éditeur et le jeu remplissent `PrepareInputs` avec le dossier du projet qu'ils ont ouvert ; un hôte sans projet laisse `None`. Aucun module ne lit un chemin du système pour le deviner. | §3.7, `crates/t3dd_module/src/host.rs` |
| 3 | **Essais** : `a_module_reads_the_folder_of_its_project` (le dossier donné à l'hôte est celui que lit la préparation ; `None` sans projet). | `crates/t3dd_module/tests/` |
| 4 | **Coût** : un chemin gardé par l'hôte ; rien sur le chemin d'une image. | — |

**Lots.** Le code de cet amendement est le lot **`module-dossier-du-projet`** (P2, le socle des modules), qui part une fois l'amendement validé. Le lot **`shader-dossier-du-projet`** applique ensuite la règle de `shader.package.dir` vide (lire les paquets dans la sortie de la préparation du projet, à l'ouverture du module) ; il dépend de `module-dossier-du-projet` et de la sortie de la préparation que nomme `shader-build-L1`.

**Alternatives rejetées.** (1) **Un fait de la machine** (`fact_names`) : un fait décrit la machine et l'hôte, pas un document ouvert ; un projet changé à chaud ne serait pas un fait. (2) **Une variable d'environnement** : un chemin implicite, que rien ne vérifie. (3) **Le dossier courant du processus** : faux dès qu'un hôte est lancé d'ailleurs.
