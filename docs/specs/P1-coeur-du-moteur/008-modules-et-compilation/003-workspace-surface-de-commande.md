# workspace — 9. Surface de commande … Dans l'éditeur
Index : [workspace.md](001-workspace-sommaire-et-validation.md)

## 9. Surface de commande

Le registre de commandes n'existe pas encore (P1, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`). Tout ce que P0 livre se
lance depuis le terminal, sans interaction, écrit sa progression et ses erreurs sur la
sortie d'erreur, et sort avec un statut stable : 0 succès, 1 échec, 2 ligne de commande
non comprise. Les mesures de `xtask`, sa vérification du graphe et l'exemple répondent en
JSON ; **les scripts de contrôle et les aides répondent en texte** (écart à PIL-6, §13).
*L'§15 (§15.8, §15.12) remplace cette surface en P1 : commandes `dev.*` du
registre (quinze, table du §15.12, dont `dev.module_presence.check` et
`dev.settings_coverage.check` derrière les étapes du même nom), enveloppe JSON, statuts de
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1 ; `bench/temps-de-build/measure.sh` et `tools/check.sh conformity`
deviennent `dev.build_time.run_series` et le binaire `conformity-check` ; leurs réglages
passent au registre (§15.12), sauf les listes qui disent une règle du mainteneur, écrites
dans le code.*

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `cargo xtask build-time <cold\|incremental\|no-change>` | `--trials`, `--profile`, `--modified-crate`, `--allow-dependents`, `--build-dir`, `--keep-build-dir`, `--output`, arguments de Cargo après `--` | JSON `t3dd.build-time.v1` | copie le workspace et le construit dans son dossier | non : n'efface que son propre dossier, reconnu à son marqueur | progression sur la sortie d'erreur |
| `cargo xtask crate-graph` | — | JSON ; chaque violation a un identifiant stable | aucun | non | violations sur la sortie d'erreur |
| `cargo xtask help` | — | texte | aucun | non | — |
| `bench/temps-de-build/measure.sh` | dossier de résultats, nom de série, mesure, options de l'outil, arguments de Cargo | JSON de l'outil ; relevé des conditions et journal en texte | refuse si la machine ou l'arbre ne s'y prête pas, attend une machine calme, lance une série | non : refuse un nom de série déjà pris | — |
| `tools/check.sh [étape…]` | noms d'étapes ; `--help` ; `--cargo-deny-install` | texte | lance les contrôles | non | — |
| `tools/check.sh conformity` | — | texte | aucun | non | — |
| `cargo run -p p0-profilage -- [options]` | `--frames`, `--frame-micros`, `--workers`, `--work-steps`, `--wait-for-profiler-ms`, `--profiler-poll-ms` (au moins 1, amendement [`036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples`](amendements/036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples.md)), `--help` | une ligne JSON | joue une boucle de frames instrumentée | non | — |

Ce qui n'est pas encore exposé, et remonte à P1 :

- **L'état de l'instrumentation** (compilée ou non, profileur connecté, port d'écoute) :
  pas encore exposé. Il ne se lit que dans le code et dans la première ligne de l'exemple.
  Il deviendra une requête du registre.
- Le démarrage du client Tracy n'est pas une action : il démarre de lui-même, ou, sous Apple,
  le programme le démarre à son lancement (`t3dd_profiling::start_client`).
- Rattachement en P1 (PIL-1 à PIL-7) : chaque commande ci-dessus devient une commande du
  registre, décrite par schéma. Reportés à ce moment : un identifiant stable par erreur,
  émis en JSON ; des champs structurés dans chaque violation ; un délai maximal sur un
  build mesuré ; des événements (PIL-12) à la place des lignes de progression ; une
  sortie JSON pour les contrôles.

### Réglages

Le registre de réglages n'existe pas encore (P1, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`). En P0, chaque valeur de
comportement est une option avec son défaut, ou une valeur de configuration du build.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| feature `instrumentation` | booléen | coupée : coût nul par défaut (brief) | — | — | build | build | — |
| options du client Tracy | liste | `enable`, `only-localhost` : le protocole de capture n'a pas d'authentification ; sous Apple, `manual-lifetime` en plus (§5) | options de `tracy-client` | — | build | build | — |
| `TRACY_PORT` | entier | premier port libre à partir de 8086 : défaut du client | port TCP | — | session | démarrage | — |
| `--trials` | entier | 5 : C-1 se définit sur la médiane de 5 essais | ≥ 1 | essais | session | immédiat | — |
| `--profile` | texte | `dev` : C-1 se mesure en profil dev | profils du workspace | — | session | immédiat | — |
| `--modified-crate` | texte | la feuille du haut du graphe, lue par la mesure (amendement [`033-mesure-incrementale-d-une-crate-feuille`](amendements/033-mesure-incrementale-d-une-crate-feuille.md)) | membre par défaut, feuille sauf `--allow-dependents` | — | session | immédiat | — |
| `--allow-dependents` | booléen | non : C-1 porte sur une crate feuille | — | — | session | immédiat | — |
| `--build-dir` | chemin | `<dossier de build>/xtask/build-time` | vide ou marqué | — | session | immédiat | — |
| `--keep-build-dir` | booléen | non | — | — | session | immédiat | — |
| `--output` | chemin | sortie standard | — | — | session | immédiat | — |
| `T3DD_BENCH_LOAD_LIMIT_PERCENT` (`measure.sh`) | entier | 400 : quatre cœurs ; au-delà, les autres programmes prennent des cœurs performance de la machine, qui en a 8 sur 12 (raison écrite en tête du script) | — | % d'un cœur | session | immédiat | — |
| `T3DD_BENCH_WAIT_LIMIT_SECONDS` (`measure.sh`) | entier | 600 : attente la plus longue d'une machine calme | — | s | session | immédiat | — |
| `T3DD_BENCH_POLL_SECONDS` (`measure.sh`) | entier | 10 : pause entre deux regards sur la charge | ≥ 1 | s | session | immédiat | — |
| options de l'exemple | entiers | 300 frames de 16 667 µs (cinq secondes à 60 Hz), 2 threads de travail, 200 000 additions, aucune attente du profileur | 0 à `u32::MAX` | frames, µs, threads, additions, ms | session | immédiat | — |
| `T3DD_BUILD_TIME_TOOL_DIR` | chemin | `$TMPDIR/t3dd-build-time-tool` | — | — | session | immédiat | — |
| `CARGO_BUILD_WARNINGS` | texte | `deny`, posé par `tools/check.sh` | valeurs de Cargo | — | session | build | — |
| `CARGO_PROFILE_RELEASE_LTO`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS` | texte, entier | `off` et 16, posés par `ci.yml` pour la seule installation de `cargo-deny` : sa LTO complète serait lente à chaque passage sans cache | valeurs de Cargo | — | CI | build | — |
| `CARGO_DENY_VERSION` | texte | `0.21.0` : version vérifiée avec `deny.toml` | — | — | projet | CI | — |
| profil `dev` | table | `opt-level = 1`, tables de lignes, incrémental ; dépendances en `opt-level = 3` sans débogage : préparation (DEC-002), gardés sur la mesure (§3.5) | valeurs de Cargo | — | projet | build | — |
| `opt-level` de `cc`, `shlex`, `find-msvc-tools` en dev | entier | 0 : mesure (§3.5) ; à remesurer en P1 | 0 à 3 | — | projet | build | — |
| profils `release` et `profiling` | table | T-BUILD-1, DEC-067 ; `profiling` hérite du release et garde symboles et tables de lignes | valeurs de Cargo | — | projet | build | — |
| niveau de CPU | texte | `apple-m1` : plancher du brief (T-BUILD-2) | niveaux de LLVM | — | plateforme | build | — |
| toolchain | texte | `1.100.0` : DEC-118 ; les chiffres de P0 ont été pris en 1.99.1 (§3.5) | versions stables | — | projet | build | — |
| éditeur de liens en dev | choix | celui d'Apple, par défaut : mesure (§3.5) | — | — | plateforme | build | — |
| réglages de `deny.toml` | table | liste blanche (DEC-061) ; seuil de confiance 0,9 ; versions multiples : avertissement ; jokers refusés sauf chemins ; versions retirées refusées | — | — | projet | CI | — |
| délais des jobs de CI | entiers | 45, 20 et 120 minutes : n'arrêtent qu'un job bloqué | — | min | projet | CI | — |
| rétention des fichiers de CI | entier | 7 jours | — | jours | projet | CI | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `TRACY_RELEASE`, `TRACY_PROTOCOL_VERSION` | `0.14.1`, 82 | fixées par la version verrouillée du client ; le protocole est vérifié contre le client par un test |
| `TRACY_ADDRESS`, `TRACY_FIRST_PORT`, `TRACY_PORT_ATTEMPTS`, `TRACY_PORT_VARIABLE` | boucle locale, 8086, 20, `TRACY_PORT` | fixées par le client et par `only-localhost` |
| période du thread d'envoi ; périodes attendues à la sortie | 10 ms ; 2 | lues dans le client ; le nombre découle de sa boucle |
| profondeur de pile capturée par zone | 0 | l'échantillonnage des piles est coupé |
| numéros de requête GPU ; numéros par zone | 65 536 ; 2 | fixés par le protocole (16 bits) et par ce qu'est une zone |
| pause entre deux regards sur la connexion, dans l'exemple | 10 ms | ne borne que le retard à remarquer un profileur |
| format du résultat | `t3dd.build-time.v1` | identifiant de format |
| profondeur maximale du lecteur JSON | 64 | borne la récursion contre un document malformé |
| lignes de journal montrées par une erreur ; taille des blocs de lecture | 20 ; 8 Kio | présentation ; le journal complet reste sur disque. Candidats au registre en P1 |
| constantes FNV-1a, de calendrier, de colonnes d'aide | — | définitions et présentation |

### Dans l'éditeur

Sans objet : P0 précède le premier éditeur (P3b, DEC-063).

