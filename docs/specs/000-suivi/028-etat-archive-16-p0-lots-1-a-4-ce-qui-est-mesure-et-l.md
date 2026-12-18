# Archive de l'état du projet — partie 16/19
Index : [ETAT-archive.md](001-etat-archive.md)

## P0 : lots 1 à 4, ce qui est mesuré et livré (ex-sous-sections de « Où on en est »)

### Lot 3 : ce qui est mesuré

C-1, médianes de 5 essais, commit `25c918e`, toolchain 1.99.1, séries lancées par la
commande du banc (`bench/temps-de-build/measure.sh`). Machine de référence sur secteur, en
mode haute performance, **mais pas au repos** : les applications du mainteneur étaient
ouvertes et n'ont pas été fermées ; chaque série est partie sous une charge totale de
400 %, après 10 à 170 s d'attente, et la charge est remontée jusqu'à 756 % autour de
plusieurs séries. Le squelette est vide : ce sont des lignes de base, pas une épreuve.

| Charge | À froid | Incrémental | Sans changement | Fichiers |
|--------|--------:|------------:|----------------:|----------|
| moteur : `cargo build` simple, aucun exécutable lié (ce que C-1 chronomètre) | 0,611 s | **0,110 s** | 0,057 s | `bench/resultats/P0/build-time-moteur-*.json` |
| exemple : `-- --package p0-profilage --features instrumentation`, un exécutable lié | 4,454 s | 0,178 s | 0,030 s | `bench/resultats/P0/build-time-exemple-*.json` |

C-1 est tenu (seuil : 5 s). **Le bruit est fort**, et il est mesuré : entre séries
identiques de la même nuit, les médianes diffèrent jusqu'à 16 % pour le build à froid de
l'exemple, 11 % pour son incrémental, et de 21 à 34 % pour les builds du moteur, tous sous
la seconde. Aucun écart plus petit ne se lit, et aucun choix ne repose sur un tel écart.
Un seul gain du lot dépasse le bruit : les crates des scripts de build compilées sans
optimisation (−29 % sur le build à froid de l'exemple).

Choix sortis des mesures : éditeur de liens d'Apple, rien à configurer (`lld` ne lisait pas le
SDK de macOS 27 en 1.99.1 ; en 1.100.0, un programme d'essai lie, `bench/resultats/P1/lieurs-1.100.txt`, gain à chiffrer en P1 ; ce fichier est un essai, pas une mesure : à retirer selon DEC-131, par le mainteneur) ; pas de Cranelift (nightly, plancher de CPU refusé, gain à froid non
établi, perte en incrémental sur la charge du moteur) ; aucune liaison dynamique activée ;
profil dev inchangé sauf les crates des scripts de build ; toolchain épinglée à 1.99.1 en P0, à 1.100.0 depuis P1 (DEC-118) ;
seul le plancher `apple-m1` activé. Détail, commandes et commits :
`bench/temps-de-build/README.md` et
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, §3.5.

### Lots 2 et 4 : ce qui est livré

Lot 2 : la crate d'outillage `xtask`, sans dépendance. `cargo xtask build-time
cold|incremental|no-change` mesure sur une copie du workspace et écrit un résultat
`t3dd.build-time.v1` avec sa provenance (commit, fichiers modifiés et leur empreinte,
machine, toolchain, éditeur de liens, configuration de Cargo, variables d'environnement,
alimentation, état thermique avant et après) ; `cargo xtask crate-graph` refuse une
dépendance vers une couche supérieure, un cycle, une table, une carte et des manifestes
qui ne concordent pas, et tout paquet pris par un chemin hors du workspace. Lot 4 :
`tools/check.sh`, le script unique des contrôles d'un lot, que la CI appelle étape par
étape ; la CI sur macOS, Ubuntu et Windows ; `deny.toml`, liste blanche inchangée.

| Contrôle sur `develop` après les deux fusions (commit `7962888`) | Résultat |
|-------------------------------------------------------------------|----------|
| `tools/check.sh` : format, lints sans et avec toutes les features, tests sans et avec, documentation, conformité, licences, graphe de crates, profil release | toutes les étapes passent, avertissements refusés |
| `cargo test --workspace` | 143 tests, dont 102 de `xtask` ; 147 avec l'instrumentation |
| `tools/check.sh build-time-tool` | les trois mesures tournent de bout en bout sur le vrai workspace, un essai chacune ; aucun de ces chiffres n'est une mesure |
| Dossier personnel dans les résultats | absent des trois résultats |

Limites de la relecture, à connaître :

- Lot 2 : plafond de trois tours atteint. Les dix corrections du troisième tour et les
  neuf de la conformité n'ont pas été relues par un tour de plus ; elles ont passé les
  contrôles ci-dessus.
- Lot 4 : la correction du troisième tour (un commentaire) et les six retouches de la
  conformité n'ont pas été relues par un tour de plus. Rien de son workflow n'a encore
  tourné sur GitHub, ni sous Linux, ni sous Windows : la CI le dira à la fin du chantier.
- Lot 3 : plafond de trois tours atteint. Les dix corrections du troisième tour et celles
  de la conformité (six corrections, sept remarques) n'ont pas été relues par un tour de
  plus ; l'agent qui conduit le chantier en a relu le diff, et elles ont passé les
  contrôles. Les séries publiées sortent de la version `2f6a5f7` de la commande du banc,
  retouchée trois fois depuis sans reprise des séries (voir « Choix faits en l'absence du
  mainteneur »).
- Lot de correction `lot/P0-test-couleur` : un tour, arrêt sur un tour propre.
- 84 cas rares sont notés dans `.claude/full-review-notes.md` (hors dépôt), non corrigés.

Contrôles sur `develop` après la fusion du lot 3 (commit `f6f4eeb`) : `tools/check.sh`
passe en entier ; 143 tests sans l'instrumentation, 147 avec, comme avant le lot, qui
n'ajoute aucun test.

Écrit sur `develop` depuis : la page de manuel de `cargo xtask` et de `tools/check.sh`
(`docs/help/en/tools/workspace-tools.md`), demandée par la conformité du lot 2 ; les fichiers de
règles qui listaient les commandes de contrôle une par une renvoient à `tools/check.sh`.

### Lot 1 : ce qui est livré, et ce qui reste à écrire ailleurs

Livré : la crate `t3dd_profiling` (zones CPU, timelines GPU, tracés, marque de fin de
frame, nom de thread ; coût nul sans la feature `instrumentation`, prouvé par
`tests/zero_cost.rs`) et l'exemple `examples/p0-profilage`. Aucun `unsafe`, aucune crate
inscrite dans `tools/frontieres-autorisees.txt`.

| Contrôle après la fusion du lot 1 | Résultat |
|-------------------------------------|----------|
| `cargo fmt --all --check` | passe |
| `cargo clippy --workspace --all-targets`, sans et avec `--features p0-profilage/instrumentation` | passe, aucun avertissement |
| `cargo test --workspace` | passe, 41 tests |
| `cargo test --workspace --features p0-profilage/instrumentation` | passe, 45 tests, dont l'échange initial avec un profileur |
| `tools/check-conformite.sh` | 0 erreur, 0 avertissement ; licences vérifiées à la main par la conformité (50 paquets, tous en liste blanche), puis par `cargo-deny` 0.21.0, installé le 2026-11-17 : le contrôle passe |
| Captures sans fenêtre avec `tracy-capture` 0.14.1 | 19 traces sur 19 complètes (autant de zones « frame » que de frames jouées) : 13 avant les retouches de la conformité, 6 sur le dernier commit du lot |

Limite de la relecture : le plafond de trois tours a été atteint. Les corrections du
troisième tour et les quatre retouches de la conformité n'ont pas été relues par un tour
de plus ; elles ont passé les contrôles et les captures ci-dessus.

Relevé par la conformité du lot 1, et écrit depuis dans `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (§3.2, §5, §6, §10) :

- le dossier DEC-083 de l'arrêt propre du client Tracy et du verrou des événements GPU,
  avec ses sources ;
- les threads que Tracy crée hors de l'ordonnanceur en build instrumenté ;
- les verrous pris sur le chemin d'une frame en build instrumenté (un par marque de
  frame, quatre par zone GPU), à déclarer comme exception de l'instrumentation ;
- l'option `ondemand` coupée : sans profileur connecté, la mémoire d'un build
  instrumenté croît sans limite ;
- les 200 ms de calibration au démarrage d'un programme instrumenté ;
- une timeline Metal porte l'étiquette Vulkan dans le profileur ;
- la citation de `tracy-client` et de `tracy-client-sys` (C++ et `unsafe` chez eux) ;
- la méthode de capture : l'exemple d'abord, l'outil de capture ensuite.

Demandé au lot 4 (CI), et fait par lui avec `--all-features` : lancer aussi `cargo clippy`
et `cargo test` sur le build instrumenté, sans quoi il n'est jamais compilé ni testé en CI. `cargo-deny` est installé sur la machine (0.21.0).


