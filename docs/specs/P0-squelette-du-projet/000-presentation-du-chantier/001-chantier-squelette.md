# P0 — Squelette du workspace

| | |
|---|---|
| **But** | Un workspace où l'on itère vite, instrumenté dès le premier commit, dont le temps de build est mesuré. |
| **Spec d'entrée** | `docs/specs/000-etudes/008-modules-et-build/etude-reference.md` |
| **Design à produire** | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (léger : il consigne les choix, il est remis avec le rapport) |
| **Crates** | `t3dd_profiling`, une crate d'outillage `xtask` à créer |
| **Porte** | **STOP-P0** : rapport déposé, puis arrêt. P1 ne démarre qu'après accord. |
| **Particularité** | P0 est dispensé de la porte « design validé avant code » (DEC-013). |

## Ce qui est déjà fait

La préparation a livré (DEC-002) :

- le workspace Cargo, 62 crates vides, chacune avec son chantier, sa couche et son design
  déclarés (`tools/crates.tsv`, `docs/regles/crates.md`) ;
- les profils `dev`, `release` (imposé par le brief) et `profiling` ;
- la stack imposée centralisée dans `[workspace.dependencies]` ;
- la CI (`.github/workflows/ci.yml`), le contrôle de licences (`deny.toml`), le contrôle
  de conformité (`tools/check-conformite.sh`) ;
- la vérification locale : `cargo check`, `cargo fmt --check` et `cargo clippy` passent ;
- la CI a tourné une fois, avec succès, sur le premier commit ;
- la stack entière a été résolue une fois hors du workspace : elle tient ensemble, et ses
  licences sont connues (`docs/regles/04-stack-imposee.md`, « Licences admises »).

## Ce qu'il reste à faire

| # | Tâche | Détail | Sert |
|---|-------|--------|------|
| 1 | **Tracy CPU** | `t3dd_profiling` enveloppe `tracy-client` : zones, tracés, noms de threads, marqueur de frame. Coût nul quand l'instrumentation est désactivée à la compilation. | brief |
| 2 | **Tracy GPU** | L'API des zones GPU à horodatage est définie ici ; elle sera branchée sur Metal en P2, quand la couche GPU existera. Le rapport dit clairement ce qui est livré et ce qui attend P2. | brief |
| 3 | **Mesure du temps de build** | Crate `xtask` : build à froid, build incrémental après modification d'une crate feuille, build sans changement. Médiane de 5 essais, résultat en JSON. Tâche de CI associée : l'outil y tourne de bout en bout, un essai par mesure, sans qu'aucun chiffre en soit une mesure (`08-machine-de-reference.md`). | C-1 |
| 4 | **Itération en dev** | Mesurer, puis choisir : éditeur de liens, backend Cranelift, liaison dynamique des crates du moteur. Chaque choix porte son chiffre. Sur macOS, mold n'existe pas : comparer l'éditeur de liens Apple et lld. | D14, D10 |
| 5 | **Niveaux de CPU** | Produire un build au plancher `apple-m1` et un build au niveau de la machine ; décrire le mécanisme de sélection au lancement. Le niveau x86-64-v3 est décrit, non mesuré. | T-BUILD-2 |
| 6 | **Toolchain** | Rester sur la version stable et épingler la version exacte dans `rust-toolchain.toml`. Chiffrer ce que la version expérimentale ferait gagner : le mainteneur décide sur ces chiffres. | DEC-045 |
| 7 | **Graphe de crates vérifié** | Un test échoue si une crate dépend d'une couche supérieure ou si un cycle apparaît. | D14, EX-1 de la spec |
| 8 | **Profil release** | Vérifier que le profil imposé compile et mesurer sa durée, pour savoir ce que coûtera un build de banc. Le profil retire les symboles (DEC-067) : vérifier que l'exécutable n'en contient plus, et que le profil `profiling` les garde pour Tracy. | T-BUILD-1, DEC-067 |
| 9 | **CI et licences** | GitHub Actions, dépôt privé (DEC-043, DEC-044) : le workflow a déjà tourné une fois sur le squelette. Installer `cargo-deny` localement ; ajouter à la CI l'outil de mesure du temps de build, lancé de bout en bout sans valeur de mesure, et le build du profil release. Deux points relevés à la relecture du 2026-11-16, à régler ici : la CI pose les options du compilateur par une variable d'environnement, qui remplace celles de `.cargo/config.toml` (le niveau de CPU `apple-m1` n'y est donc pas appliqué) ; elle ne se déclenche que sur `main` et sur les demandes de fusion, et `main` n'avance qu'à la fin du chantier, avant la porte : la CI tourne alors une fois (DEC-089). | DEC-043, DEC-061, DEC-062 |
| 10 | **Exemple** | `examples/p0-profilage` : un programme minimal qui émet des zones et un marqueur de frame visibles dans Tracy. | livrable |
| 11 | **Arbres de travail** | Les lots s'implémentent chacun dans son arbre de travail git (DEC-062), donc chacun avec son dossier de build. Mesurer le coût d'un premier build dans un arbre neuf, et dire s'il faut un cache de build partagé entre arbres. | DEC-062, D14 |

## Défauts visés

| Défaut | Ce que P0 doit montrer |
|--------|------------------------|
| D14 | Petites crates, graphe en couches vérifié, build incrémental mesuré sous le seuil. |
| D10 | La boucle modification → exécutable est chiffrée, et le choix d'itération en dev est fait. |
| D5 | Aucune étape de génération de code séparée avant la compilation : les macros dérivées restent dans des crates `*_macros`. |

Les défauts locaux `BLD-F1` à `BLD-F11` de la spec reçoivent chacun une réponse dans
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`.

## Critères mesurés

| Critère | Seuil | Remarque |
|---------|-------|----------|
| C-1 | < 5 s | Sur le squelette vide, le chiffre sera trivial : il sert de ligne de base. Le rapport publie aussi le build à froid et le build sans changement. La vraie épreuve viendra avec le code de P1. |

## Surface de commande

Le registre de commandes n'existe pas encore (il est conçu en P1). En attendant, tout ce
que P0 livre respecte déjà l'esprit de la règle n°3 : l'outillage se lance depuis le
terminal, sans interaction, et rend ses résultats en JSON. Il sera rattaché au registre
en P1.

## Points d'attention tirés de la spec

- l'app de référence règle son build pour le rebuild complet distribué, pas pour l'itération locale :
  ici, l'itération locale est le critère.
- Dans l'app de référence, l'itération à chaud la plus aboutie n'existe pas sous macOS : il n'y a pas
  de référence à égaler sur la machine de référence, le terrain est libre.
- Les rappels de cycle de vie des modules de l'app de référence varient selon le scénario de
  chargement. Si le rechargement à chaud est préparé dès P0, son contrat doit être unique.
- Le changement de disposition d'un type pendant un rechargement est le cas difficile :
  le design le nomme, même s'il ne le résout qu'en P7.

## Déroulé

1. Lire `docs/specs/000-etudes/008-modules-et-build/etude-reference.md` et ce brief.
2. Faire les tâches 1 à 11, dans l'ordre du tableau « Ordre et fichiers » ci-dessous.
   P0 n'a pas de porte « design validé » : l'implémenteur suit ce brief
   (`.claude/agents/implementeur.md`, « Exception : le chantier P0 »).
3. Rédiger `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` : choix faits, chiffres, alternatives rejetées,
   réponse à chaque `BLD-F#`, sections « Défauts évités » et « Techniques appliquées ».
4. Lancer `tools/check.sh`. La CI ne part que
   sur `main` et sur une demande de fusion : l'agent qui conduit le chantier fusionne
   `develop` dans `main` et pousse `main` à la fin du chantier, avant la porte ; il
   regarde le résultat, corrige si elle échoue, et l'écrit dans le rapport (DEC-089).
5. Rédiger `docs/specs/000-suivi/RAPPORT-P0.md` selon le gabarit.
6. Mettre à jour `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.
7. **STOP.** Rendre la main au mainteneur.

## Ordre et fichiers

P0 n'a pas de design pour fixer les fichiers de chaque lot : ce tableau en tient lieu.
**Une ligne est un lot** : un agent, un arbre de travail, une branche (DEC-062). Les lots
se fusionnent dans l'ordre. Chaque lot livré passe par la relecture complète (DEC-078),
puis par la conformité et les contrôles ; l'agent qui conduit le chantier le fusionne
alors dans `develop`, sans attendre de demande (DEC-079, DEC-089).

Un lot peut démarrer pendant la relecture et la correction du précédent, quand il ne
dépend pas de son code (DEC-082). Il part alors du dernier `develop`. Ce qu'il partage avec
le lot en relecture se limite à deux inscriptions, la liste des membres de `Cargo.toml` et
`Cargo.lock` : l'agent qui conduit le chantier les raccorde à la fusion. Le lot 2 démarre
ainsi pendant la relecture du lot 1. Une mesure de temps de build, elle, se fait toujours
seule sur la machine, sans autre compilation (`bench/README.md`) : le lot 3 attend la
fusion du lot 2, dont il utilise l'outil, et une machine où plus rien ne compile.

| Ordre | Lot et branche | Tâches | Fichiers possédés |
|:---:|----------------|--------|-------------------|
| 1 | `lot/P0-profilage` | 1 et 2 (Tracy), 10 (exemple) | `crates/t3dd_profiling/`, `examples/p0-profilage/`, l'inscription de l'exemple dans les membres du workspace, `Cargo.lock` |
| 2 | `lot/P0-outillage` | 3 (outillage de mesure), 7 (test du graphe de crates) | la crate `xtask`, son inscription dans les membres du workspace, l'alias dans `.cargo/config.toml`, `Cargo.lock` |
| 3 | `lot/P0-mesures` | 4, 5, 6, 8, 11 : les mesures et les choix qui en sortent, une à la fois | `Cargo.toml` (profils), `.cargo/config.toml` (éditeur de liens, niveaux de CPU), `rust-toolchain.toml`, les résultats dans `bench/resultats/P0/` |
| 4 | `lot/P0-ci` | 9 (CI et licences) | `.github/workflows/ci.yml` ; `deny.toml`, sans allonger la liste blanche des licences : seul le mainteneur le fait (DEC-061) |

Les mesures du lot 3 se font avec l'outil du lot 2 : chaque chiffre vient d'une commande
rejouable. `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` et le rapport s'écrivent sur `develop`, après la
fusion du dernier lot, par l'agent qui clôt le chantier.

Le contrôle de conformité a été durci à la relecture du 2026-11-16. La seule crate
dispensée de la porte « design validé » est `t3dd_profiling`, inscrite dans une liste
figée du script : passer une autre crate à « P0 » est une erreur. `xtask` et l'exemple,
hors de `crates/`, n'attendent pas de design, mais restent soumis aux contrôles de
vocabulaire et de code propre.

## Terminé quand

- [ ] Tracy affiche les zones de l'exemple ; l'instrumentation désactivée ne coûte rien.
- [ ] Le temps de build est mesuré par une commande et publié.
- [ ] Le choix d'itération en dev est fait, chiffres à l'appui.
- [ ] Le test du graphe de crates passe.
- [ ] `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` et `docs/specs/000-suivi/RAPPORT-P0.md` sont déposés.
- [ ] `tools/check.sh` passe ; la CI passe sur `main` à la fin du chantier, avant
      la porte (DEC-089).
- [ ] Les choix du lot 3 (éditeur de liens, niveaux de CPU, profils, tâches 8 et 11) sont
      faits, chacun avec sa mesure.
- [ ] La CI fait tourner l'outil de mesure du temps de build de bout en bout, sans rien en
      publier comme mesure, et construit le profil release ; `cargo deny` tourne en local
      par `tools/check.sh` ; une branche de lot ne passe pas la CI : elle passe
      `tools/check.sh` avant sa fusion (DEC-089).
