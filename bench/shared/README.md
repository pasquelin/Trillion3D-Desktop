# La partie « machine » des bancs — `bench-runner`

Ce que tout banc qui tourne seul sur la machine de mesure doit faire, écrit une fois, en
Rust (DEC-100). Une bibliothèque, pas un banc : elle ne mesure rien. Elle sert aussi la
série de l'outil de temps de build (`dev.build_time.run_series`,
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §15.5), qui en prend les pièces au lieu de les réécrire.

**Membre du workspace** depuis le lot `core-LT2` de P1 : hors des couches, comme `xtask`
(`[package.metadata.t3dd]`, `kind = "tool"`), pas membre par défaut (`cargo build`, que
mesure C-1, ne la construit pas). Ses lints et sa version de `serde_json` sont ceux du
workspace ; ses tests passent avec ceux du workspace (`tools/check.sh`). Les projets de
`bench/`, hors du workspace, la prennent toujours par son chemin : Cargo lit les champs
qu'elle hérite dans son workspace à elle, ce que vérifie un build `--locked` de chaque banc
(`dev.bench.check`). Depuis ce lot, seul le lot d'outillage LT écrit ici ; un banc
qui a besoin d'y changer quelque chose le lui demande.

## Comment un banc s'en sert

1. Son projet dépend d'elle par chemin : `bench-runner = { path = "../shared" }`.
2. Son programme implémente le trait `Bench` (nom, fichier de résultat par défaut, commande
   de lancement, dossier de son manifeste, noms des programmes qu'il mesure, `settings`,
   `build`, `run`) et appelle `bench_runner::main(&mut mon_banc)` ; le nom, le dossier du
   manifeste, les programmes et, s'il ne dépend pas des réglages, le fichier de résultat
   s'écrivent par `bench_runner::bench_identity!` (voir « Ce qu'un banc n'écrit plus
   lui-même »).
3. Il se lance depuis la racine du dépôt :
   `cargo run --locked --manifest-path bench/<nom>/Cargo.toml --target-dir target/bench/<nom> -- [--trial] [--output <fichier>]`.

Exemple complet : `bench/prep-maths/src/main.rs`.

Des aides, dont un banc se sert s'il en a besoin ; elles ne changent rien aux autres :

- **Les petites pièces d'un banc et de son programme mesuré** (`src/lib.rs`), une écriture
  chacune, au lieu d'une copie par banc : `quantile(triées, q)`, le quantile `q` de valeurs
  triées, interpolé entre les deux rangs voisins ; d'une série vide, aucun : pas un nombre
  (`NaN`), que le JSON d'un résultat écrit `null`, à côté du compte de la série (un 0 se lirait
  comme une mesure) ; `mean(valeurs)`, la moyenne, de même `null` d'une série vide (comme la plus
  petite et la plus grande valeur que les résumés des bancs en écrivent) ;
  `ParamsReader::new(&json)` (`src/params_reader.rs`), la lecture des réglages qu'une commande
  donne à son programme mesuré (`--params`), ou `ParamsReader::from_source(&json, fichier)` pour
  des réglages lus dans un fichier, que ses erreurs nomment : `whole` (un nombre entier),
  `whole_u32`, `count` (un compte ou une taille en mémoire), `count_or_null`, `wholes`, `counts`,
  `number` et `numbers` (des nombres, entiers ou non), `flag` (oui ou non), `millis` et `micros`
  (une durée en millisecondes, en microsecondes), `millis_as_nanos` (une durée donnée en
  millisecondes, rendue en nanosecondes, au plus ce que tiennent 64 bits, par `millis_to_nanos`,
  la seule conversion des millisecondes en nanosecondes des bancs), `text` (un texte),
  `texts` (une liste de textes), `section` (un objet des réglages, lu de même) et `sections`
  (une liste d'objets), et pour un type propre au programme `field` (un champ) et `list` (une liste) ; un champ absent ou mal formé est une erreur qui le
  nomme par son chemin entier (`chunk.min_rows`, `b1_chunks[1].label`), une valeur d'une liste
  par son rang (`sizes[2]`), jamais un défaut du programme. Le ménage du 2026-12-11 y a réuni
  les lecteurs propres de `prep-pistes/timed`, `prep-memoire/kernels`,
  `prep-reglages-formats/work` et `prep-ecs/loops` ;
  `describes(décrit, attendu)`, interne à la crate, le contrôle d'un build tel que son banc
  l'a demandé (par `CpuLevel::check_release_with`) : la
  description tient chaque champ attendu, à toute profondeur (un champ absent n'est jamais tenu,
  même là où `null` ou `{}` est attendu), chaque banc donnant ses règles en
  données (`prep-maths`, `prep-memoire`, `prep-scene-formats`, `prep-ecs`, `prep-reglages-formats`,
  `prep-ordonnanceur`) ; `arguments::read_value(nom, texte)`, la seule lecture d'une valeur de la
  ligne de commande d'un programme mesuré (`Args`, et `TimedLaunch` par le même message) ; une
  seule coupe d'une liste, celle d'un réglage comme celle d'un mot d'un programme mesuré
  (`LIST_SEPARATOR`, chaque élément sans ses espaces ; la liste vide, ou `-`, admise sur une ligne
  de commande seulement, par `arguments::word_list`) ; `write_json` et `TimedLaunch::write`
  écrivent un JSON en flot par la même aide ; `write_hidden_json` (par `hidden_json`, interne), un JSON
  gardé comme un résultat (indenté, chemins personnels cachés : l'enveloppe, les résultats
  partiels de `prep-ecs` et `prep-memoire`) ; un fichier JSON se lit par une seule aide,
  `read_json` (`TimedLaunch::params_file`, le contrôle de `pair`, la sortie d'un programme
  mesuré, un résultat relu) ; `listed_wholes_from`, une liste d'entiers lue dans l'ordre donné,
  un entier répété gardé (des cas tour à tour : `prep-memoire`, `prep-ordonnanceur`), sous
  `wholes_from`, chaque entier une fois ;
  `sorted_wholes_from(nom, texte, plancher)`, une liste d'entiers dont l'ordre ne compte pas, lue dans un texte d'ailleurs que l'environnement (`prep-memoire`,
  `prep-reglages-lecture`, `prep-commandes-common` ; `sorted_wholes_setting`, de
  l'environnement, sert `prep-maths`) ; `bounded_real_setting` et `bounded_reals_setting`, un
  réglage d'un nombre ou d'une liste de nombres bornés des deux côtés (`prep-ecs`,
  `prep-commandes-recherche`) ; `names_given_in`, une liste de noms connus dans l'ordre donné
  (`prep-frame-attente`, `prep-ecs`, `prep-maths`, `prep-commandes-common`), sous
  `known_names_in`, dans l'ordre des noms connus (`ordonnanceur`, `prep-reglages-lecture`,
  `prep-pistes`, `prep-memoire`, `prep-scene-formats`), chacune rendant les noms connus
  eux-mêmes, sans copie ; `not_read_before(quoi)`, le refus d'une étape qui lit ce qu'une
  étape d'avant écrit, ce qui manque nommé (`read_before(case, quoi)`, la lecture d'une case
  qu'une étape d'avant remplit : les réglages, le niveau de CPU, un build) ;
  `launch_words(nom)`, les mots qui suivent Cargo pour lancer un banc depuis la racine (`run
  --locked --manifest-path bench/<nom>/Cargo.toml --target-dir target/bench/<nom> --`, le
  dossier de build sous `BENCH_TARGET`), la seule écriture de ce lancement : `dev.bench.run`
  lance ces mots, et `launch_line(nom)` les écrit en ligne pour `Bench::launch` (que seul
  `prep-ordonnanceur` redéfinit, en la faisant précéder de ce qu'il pose ; `dev.bench.check`
  refuse un autre corps, et une fiche dont un lancement verrouillé n'est pas cette ligne) ;
  `timing::warm_up_passes(passes, chauffe, passe_froide)`, interne à la crate, la seule boucle
  de chauffe des bancs (`warm_up_runs` pour des passes qui ne peuvent pas échouer) : une première passe, froide, puis
  des lots qui doublent jusqu'à la fin de la chauffe ; la passe froide hors de l'allure
  (`ColdPass::Apart`, `timing::warm_up` de `prep-pistes` et `prep-scene-formats`), hors de
  l'allure et suivie de lots chauds de 1, 2, 4… passes, un au moins (`ColdPass::ApartThenWarm`,
  `prep-ecs/loops`, qui prend ensuite l'allure que ses charges chronomètrent), ou comptée
  (`ColdPass::Counted`, `prep-maths/kernels`). Deux boucles restent à part, parce que ce qu'elles
  mesurent n'est pas une chauffe de cette forme et qu'elles y passeraient en changeant la mesure :
  `warm_up` de `prep-frame-attente/timed/src/memory.rs` garde chaque lot et prend le plus rapide
  des derniers, au-dessus d'une durée liée au pas de l'horloge (un lot froid ou arrêté laissé
  hors de l'allure) ; `calibrate` de `prep-reglages-formats/work/src/timing.rs` ne chauffe pas :
  il double un lot jusqu'à ce qu'un seul dure un échantillon, et prend l'allure de ce lot ;
  `build_description()`, ce pour quoi
  le programme mesuré a été compilé (`--describe` : assertions de débogage, stratégie de panique,
  architecture et quelques extensions de chaque architecture visée), que
  `CpuLevel::check_described` contrôle ; appelée dans le programme mesuré, elle décrit son build,
  Cargo compilant toutes les crates d'un build au même profil et aux mêmes drapeaux de cible ;
  `machine_facts()`, la machine telle que l'enveloppe d'un résultat l'écrit (`machine` : modèle,
  puce, cœurs, mémoire, système), la seule lecture de ces faits, pour l'enveloppe et pour un banc
  qui compare un résultat à cette machine ; `mode_setting(nom, essai, mesure, en_essai,
  plancher)`, un réglage entier dont le défaut dépend du mode, une mesure ou un essai
  (`prep-reglages-formats`, `prep-scene-formats`).
  Servent : `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies` (leurs commandes par `pair`, qui les appelle pour
  les deux, et leurs programmes `timed/`) ; `quantile`, la seule
  écriture du dépôt pour les bancs qui en dépendent : `prep-commandes-common`, `prep-ecs`,
  `prep-frame-attente` (`timed/`), `prep-maths`, `prep-memoire`, `prep-ordonnanceur` (sa
  commande et sa sonde), `prep-pistes`, `prep-reglages-formats`, `prep-reglages-lecture`
  (`timed/`), `prep-scene-formats`, `prep-temps-rationnel` (`timed/`). Le ménage du 2026-12-05
  a retiré leurs copies, qui rendaient pour une série vide les unes 0, les autres `NaN`, les
  dernières une panique ; les résultats versés avant gardent ce qu'elles y écrivaient (0 pour
  `earliness_ns` de `prep-frame-attente` quand aucun appel ne revient en avance).
  `ParamsReader::whole_u32`, un entier des paramètres sur 32 bits, refusé au-delà avec le même
  message partout, sert les programmes mesurés de `ordonnanceur`, `gpu-plan` et
  `gpu-encodage-copies`. `bounded_whole_setting` (un réglage borné des deux côtés) et `at_most`
  (le refus d'un réglage au-delà de sa borne) servent la commande de `gpu-encodage-copies` et
  celle de `ordonnanceur` (`at_most`).
  `ParamsReader` sert aussi les programmes mesurés de `prep-frame-attente`,
  `prep-reglages-lecture` et `prep-temps-rationnel` (qui y lit ses cadences par un trait à lui,
  `RateParams`) ; `build_description()` celui de `prep-temps-rationnel`. Les autres programmes
  mesurés partent de la description commune et y ajoutent ce que leur contrôle lit :
  `prep-pistes/timed` (`simd128`), `prep-reglages-lecture/timed` (`rcpc`, `lse`, les cœurs et la
  ligne de cache), `prep-frame-attente/timed` (l'attente active par défaut, les cœurs),
  `prep-maths/kernels` (`fp16`, `dotprod`, les calculs scalaires de glam), `prep-ecs/loops`
  (bevy en plusieurs fils, le compte des allocations), `prep-memoire/kernels` (l'allocateur, le
  pas de l'horloge, les lignes de cache), `prep-reglages-formats/work` (les options de kdl et du
  lecteur de TOML), `prep-scene-formats/work` (`simd`), la sonde de `prep-commandes-common`
  (le compte des allocations, l'horloge, les cœurs) ; `prep-ordonnanceur/probe` la donne telle
  quelle. Le ménage du 2026-12-11 a retiré leurs copies, qui ne décrivaient que `neon`, `bf16`
  et `i8mm` : leur `--describe` dit en plus la stratégie de panique, l'architecture et les
  extensions de x86-64, que leurs commandes ne lisent pas.

- **Un lancement d'un programme mesuré** (`src/launch.rs`), une écriture pour tous :
  `TimedLaunch::read(mots)` lit sa ligne de commande (`--describe`, et chacun des `mots`
  déclarés suivi de sa valeur ; tout autre mot est refusé, et un mot donné deux fois),
  `read_with_flags` y ajoute des drapeaux sans valeur (`--exactness` de `prep-maths/kernels`),
  par la règle de `arguments::Args`, une seule (`read_words` : « needs a value », « given
  twice », « is needed ») ; `describes`, `flag`, `given`, `text` (une valeur requise),
  `whole`, `count`, `counts` et `texts` (une valeur lue comme toute valeur d'un programme mesuré,
  une liste coupée comme toute liste des bancs), `params` (l'objet JSON de `--params`),
  `params_file` (l'objet JSON du fichier qu'un mot nomme, et ce nom, pour
  `ParamsReader::from_source` : `prep-ecs/loops`, `prep-memoire/kernels`), un JSON qui n'est pas
  un objet refusé, et `write` (un résultat écrit dans le fichier qu'un mot nomme, ou sur la
  sortie standard pour `-`, en flot par un tampon, jamais bâti en entier en texte d'abord ; une
  sortie fermée est une erreur, pas une panique) ; `answer(compilé, sortie, mesure)`, la seule
  forme d'un lancement : `--describe`, ou les réglages lus, mesurés, et le résultat écrit où dit
  `sortie` (`prep-pistes/timed`, `prep-reglages-lecture/timed`, `prep-frame-attente/timed`,
  dont la mesure écrit aussi `--raw`) ; `launch_result(compilé, réglages, mesure)`, interne à
  la crate, la seule forme du résultat d'un lancement (`compiled`, `params`, `result`) ;
  `printed_launch(mots, mesure)`, `answer` pour un programme qui imprime son résultat
  (`gpu-plan`, `ordonnanceur`, `gpu-encodage-copies`, `prep-temps-rationnel`) ; `program_exit(nom, issue)`, le statut de sortie d'un programme
  mesuré, son erreur écrite après son nom (`program_exit_with` pour un autre statut d'erreur,
  `checked_program_exit` pour un programme dont les charges contrôlent ce qu'elles calculent :
  1 pour un contrôle manqué, 2 pour une erreur). Servent tous les programmes mesurés qui
  dépendent de `bench_runner` ; restent à part `prep-reglages-formats/minimal` et le serveur
  d'écho de `prep-commandes-common`, dont un banc pèse le binaire et qui ne dépendent pas de
  `bench_runner`.

- **Le profil `release` épinglé** (`src/profile.rs`) : `PINNED_RELEASE`, le profil `release`
  du moteur (`Cargo.toml` de la racine, T-BUILD-1) sans `strip`, en réglages `--config` qu'un
  banc redonne à son build, un fichier de configuration de Cargo ne pouvant plus le changer ;
  `PINNED_RELEASE_STRIP`, `strip` en plus, pour un banc qui lit une taille ou garde chaque clé
  de son manifeste (`prep-ecs`, `prep-reglages-formats`, `prep-commandes-compilation`), qui
  prennent les deux ensemble par `pinned_release_stripped()`. L'essai
  `the_pinned_release_is_the_engine_s` le tient égal au profil de la racine (une clé épinglée
  que la racine n'écrit pas vaut le défaut de Cargo). `config_args(réglages)` les donne en
  arguments d'un build (`--config` devant chacun), une écriture pour tous les bancs. Servent : `prep-commandes-common` (et
  les bancs qui passent par lui), `prep-ecs`, `prep-frame-attente`, `prep-maths`,
  `prep-memoire`, `prep-ordonnanceur`, `prep-pistes`, `prep-reglages-formats`,
  `prep-reglages-lecture`, `prep-scene-formats`, `prep-temps-rationnel`. `PINNED_GAME_RELEASE`,
  le profil `game-release` du moteur (le `release`, mais une panique qui se déroule, DEC-204),
  épinglé de même, qu'un essai tient égal à la racine (`the_pinned_game_release_is_the_engine_s`) :
  servent `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies`, par leur `Frame` (`pair` le donne à leurs builds).
  `floor_cpu(configuration, cible)`, le plancher d'une cible dans `.cargo/config.toml` du dépôt
  (`REPOSITORY_CARGO_CONFIG`) : le dernier `target-cpu` de sa table `[target.<cible>]`, son nom entre
  guillemets ou non, les commentaires à part, comme le compilateur prend le dernier donné ; à
  défaut de `rustflags` dans cette table, le dernier de `[build]`, que Cargo ne lit qu'alors ;
  `None` quand rien n'en pose ou en pose un vide ; une erreur quand une table
  `[target.'cfg(…)']`, sous toute forme que TOML lui donne (clé pointée, table en ligne), peut
  décider du niveau, que cette lecture ne juge pas, ou quand le fichier n'est pas du TOML ; la seule lecture
  du plancher des bancs (`prep-commandes-compilation` pour ses builds `dev`,
  `prep-reglages-formats` pour son programme minimal, à l'hôte lu, `prep-frame-attente` dans un
  essai).
- **Les aides des essais des bancs** (`src/test_support.rs`, derrière deux barrières : l'option
  `test-support`, qu'un banc demande dans ses `[dev-dependencies]`, et les assertions de
  débogage, qu'aucun build d'une mesure n'a) :
  `pinned_profile_mismatch(manifeste, profil, épinglés)`, ce qui sépare les réglages épinglés
  de la table `[profile.<profil>]` d'un manifeste (`None` quand chaque clé écrite est épinglée
  à sa valeur, `strip` passé quand il n'est pas épinglé, quatre clés au moins ; un profil qui
  hérite, `inherits = "release"`, est lu effectif : ses lignes sur celles qu'il hérite ; ses
  tables d'un paquet ou des scripts de build, `[profile.<profil>.package."*"]`,
  `[profile.<profil>.build-override]`, sont lues et exigées comme ses lignes), que
  l'essai de chaque banc appelle sur le manifeste de son programme mesuré (`ordonnanceur` et
  `gpu-plan` sur leur `game-release`) ; `profile_table`, les lignes d'une table de profil ;
  `toolchain_mismatch(nom, manifeste, chaîne)`, ce qui sépare un projet d'un banc de la chaîne
  de la racine (son `rust-version`, le `majeur.mineur` du canal de `rust-toolchain.toml`) ou
  d'un refus des dépendances inutiles (`unused_dependencies = "deny"` dans sa table
  `[lints.cargo]`), `None` quand il tient les deux (`prep-pistes`, `prep-scene-formats`) ; `cpu_level(hôte, niveau, arch,
  extensions)`, un niveau fait à la main (son nom et `native` aux mêmes extensions, aucune au
  défaut, le compilateur ne connaissant que lui), `aarch64_level(niveau, extensions)` sur un hôte
  aarch64 d'Apple et `M2_FEATURES`, les extensions de ce niveau que la plupart des essais
  vérifient, et `described(arch, noms, posées, assertions)`, la description d'un build par son
  programme mesuré, auxquels un banc ajoute ses champs (`counts_allocations`, `panic`) ;
  `repository_root()`, la racine du dépôt, écrite une fois pour les essais des bancs, de
  `xtask` et de `tools/conformity` ; `TestFolder`, le dossier neuf d'un essai sous le dossier
  temporaire du système (`t3dd-bench-test-<essai>-<jeton>`, le jeton tiré pour lui, fait par
  `create_dir`, qui refuse un nom déjà là, rien d'effacé avant), retiré quand il part, l'essai
  passé ou non ; `isolated_git(dossier)`, git tel que les outils le lancent, sans la
  configuration de la personne qui lance les essais (`ABSENT_GIT_CONFIGURATION`), pour les
  essais de `xtask` et de `tools/conformity` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
- **Le générateur pseudo-aléatoire** (`SplitMix64`, `src/split_mix.rs`) : SplitMix64, la même
  suite pour une graine sur toute machine, écrit une fois. `new(état)` part de l'état donné (la
  graine, ou la graine mêlée à la façon du banc) ; `labelled(graine, étiquette)` donne un flux à
  chaque étiquette (la graine mêlée au pas du générateur, puis aux octets de l'étiquette par
  FNV-1a) ; `next_u64`, puis les tirages communs : `below(borne)` (le reste de la division ; 0 pour une borne nulle),
  `unit()` (les 53 bits du haut, dans `[0, 1)`), `shuffle(ordre)` et `order(n)` (Fisher et
  Yates, du dernier rang au premier, chaque rang par `below`). Les premières valeurs d'une
  graine connue sont fixées par un essai : un chiffre publié se tire de nouveau à l'identique.
  Ce qu'un banc en tire à sa façon (un entier par produit, un réel dans ses bornes, un mélange de
  sa graine) reste écrit chez lui, sur ce générateur. Servent : `prep-commandes-compilation`,
  `prep-commandes-mcp-liste` (`timed/`), `prep-commandes-recherche`, `prep-ecs` (sa commande),
  `prep-frame-attente` (sa commande et `timed/`), `prep-memoire` (sa commande et `kernels/`),
  `prep-ordonnanceur` (`probe/src/order.rs`, que sa commande inclut, et `probe/src/placement.rs`),
  `prep-pistes` (`timed/`), `prep-reglages-formats` (sa commande), `prep-reglages-lecture`
  (`timed/`), `prep-temps-rationnel` (`timed/`). Gardent leur écriture, faute de dépendre de cette
  bibliothèque : les programmes mesurés de `prep-ecs` (`loops/`), `prep-maths` (`kernels/`),
  `prep-reglages-formats` (`work/`) et `prep-scene-formats` (`work/`). Un programme mesuré prend
  cette bibliothèque par son seul côté commun (`default-features = false`, comme les programmes
  de `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies`, et `bench/timed-gpu`) : il n'ajoute
  alors aucune option à son `serde_json` (`preserve_order`, `float_roundtrip` sont celles du
  côté qui conduit un banc) ; ces quatre programmes pourraient donc la prendre ainsi, ce qui
  n'est pas fait.
- **La configuration de Cargo hors du dépôt** (`cargo_configuration_outside` du résultat,
  `src/cargo_configuration.rs`). Cargo fusionne, avec celle du dépôt, la configuration de chaque
  dossier au-dessus et celle de son dossier à lui (<https://doc.rust-lang.org/cargo/reference/config.html>).
  Le résultat nomme chacun de ces fichiers avec ses clés qui changent un build (tables `build`,
  `env`, `include`, `patch`, `paths`, `profile`, `target`, `unstable`), et la commande les dit au
  départ ; la liste est vide quand il n'y en a pas. Il dit leur place par rapport au dépôt
  (`../.cargo/config.toml`) ou au dossier de Cargo (`$CARGO_HOME/config.toml`), jamais un dossier de
  la personne, ni une valeur, ni l'adresse d'une source (`patch` seul). Un résultat versé avant ce
  champ ne l'a pas ; aucun lecteur ne le demande. Elle est dite, pas refusée : un arbre de travail
  placé sous le dépôt principal lit aussi la configuration de ce dépôt. La recherche de ces fichiers
  est écrite ici une fois ; `xtask` l'emploie.
- **Le lecteur TOML** (`toml_document`, sur `toml_parser`) : un document à plat, où toute forme
  d'une clé est la même clé. Le seul de l'outillage : le contrôle de conformité et `xtask` le
  prennent ici.
- **Le nom du résultat complet** (`Bench::full_output`). Une mesure dont les réglages choisissent le
  fichier (une partie, une variante) est refusée (sortie 2) quand `--output` donne le nom du
  résultat complet, par quelque chemin que ce soit, la casse du nom à part. Une mesure dont une
  liste de nombres (tailles, cadences, threads) omet une valeur de son défaut est refusée sous ce
  nom aussi, avec ou sans `--output` : `list_text` retient ces listes, et `--output` donne un autre
  nom. Une liste qui ajoute des valeurs au défaut garde le nom complet.
- **Le nom du résultat d'une variante** (`VariantOutput`, `src/variant.rs`). `main` demande le
  fichier de résultat après les réglages, sous une durée de vie `'static`. Un banc dont le nom
  dépend de ses réglages garde un `static OUTPUT: VariantOutput = VariantOutput::new("<nom
  publié>")`, le nomme une fois dans `settings` (`OUTPUT.name(&parties)`) et le rend dans
  `default_output` (`OUTPUT.get()`). Sans partie, le nom publié ; sinon chaque partie suit le
  nom publié après un tiret (`variant_name`) : une remesure ne prend jamais le nom d'un
  résultat publié. Servent : `prep-frame-attente`, `prep-commandes-reveil`,
  `prep-commandes-socket`, `prep-reglages-lecture`, `prep-temps-rationnel` (ses parties et ses
  réglages de couverture), `prep-pistes`, `prep-commandes-recherche`, `prep-commandes-compilation`,
  `prep-commandes-mcp-liste`, `prep-memoire`, `prep-ordonnanceur` et `prep-scene-formats`.
  `chosen_part` dit la partie d'un choix parmi des noms (les parties, les builds, les transports) :
  rien quand il les prend tous.
- **Le cadre des bancs à deux bâtis** (`src/pair/`, `bench_runner::pair`), écrit une fois pour
  les bancs qui mesurent des crates du moteur sur une tête contre sa référence : un banc décrit
  ses crates (`Frame::crates`, une ou plusieurs, quand le changement mesuré passe par leurs
  interfaces ensemble), son programme mesuré, ses variables, son profil épinglé et la stratégie
  de panique qu'il exige dans un `Frame`, ses seules données ; puis `Pair` fait les deux copies
  par `git archive` du commit du banc où ces crates seules sont remises, ensemble, de chaque
  commit (`make_copy` ; le résultat écrit l'arbre de chacune, `<crate>_tree`), les
  bâtit au niveau de CPU de la machine (`Frame::build_args`), vérifie ce pour quoi chacun a été
  compilé (`Frame::built_as_asked`), lance les deux bâtis en alternance, l'ordre de chaque paire
  inversé, la machine relevée autour de chaque lancement, puis lit les chemins, décide et écrit
  le résultat dans son ordre, une fois pour tous (`Pair::run` : `decision`, `paths`,
  `noise_rule`, `clock_step_ns`, `bench_commit`, `copies`, `toolchain`, `cpu_level`, `build`,
  `profile`, `compiled`, `launch_order`, `launches`), le banc n'y donnant que sa règle, ses mots
  et ses champs propres, aux places que `Fields` nomme ; `reading.rs` lit
  les lancements (p50 de tous les lots, p99 de chaque lancement, l'écart interquartile de la
  grandeur comparée, la règle du bruit au pas d'un chemin, `TickRule` : la résolution divisée par
  les unités d'un lot, ou multipliée par les lectures qu'une valeur somme) ; `control.rs` juge le
  contrôle « A contre A » et ses treize conditions ; `decide.rs` donne les issues 1 à 3, les mots
  des issues 1 et 2 restant ceux du banc (`Words`) ; `settings.rs` lit la tête, la référence (la
  base commune par défaut), le commit du banc, et refuse trop peu de lots ou de lancements pour
  un p99, et nomme le résultat d'une variante (`variant_parts`, `differing` : les réglages hors
  de leur défaut, les nombres de lots et de lancements compris). Servent : `ordonnanceur` et
  `gpu-plan` (une crate chacun), `gpu-encodage-copies` (trois : `t3dd_gpu`, `t3dd_gpu_metal`,
  `t3dd_metal_bridge`).

  Le cadre donne aussi, une fois pour tous :
  - **la partie commune de la commande** (`src/pair/command.rs`, `PairCommand`,
    `PairSettings`, `Rules`) : les réglages que le cadre emploie, gardés ; l'environnement des
    builds lu et écrit avec eux ; le fichier de résultat nommé d'après la variante ; les deux
    builds ; la mesure. Un banc n'y donne que ses noms, ses réglages lus, sa règle et ses
    `Fields` ; de sa règle de bruit, seulement ce qui lui est propre (`Rules::own_rule`), dont
    le cadre fait le texte entier, là où le résultat l'écrit (`noise_rule(propre)`). Servent : `ordonnanceur`, `gpu-plan`, `gpu-encodage-copies` ;
  - **les mots des issues 1 et 2 d'un banc qui ne cite aucun point de son design**
    (`Words::plain`, `src/pair/decide.rs`, essayés là). Servent : `gpu-plan`,
    `gpu-encodage-copies` (l'ordonnanceur cite son point 30 (e) et garde ses mots) ;
  - **le contrôle des parts d'une image** (`parts_fit`, `units`, `PROGRAM_THREADS`,
    `src/pair/settings.rs`) : des parts qui divisent les bandes, et pas plus de fils occupés (les
    parts et le fil du programme mesuré, `PROGRAM_THREADS`) que d'unités du processus (`units`,
    lu au départ, le programme relisant la topologie à chaque lancement). Servent : les commandes
    de `gpu-plan` et `gpu-encodage-copies` ; `PROGRAM_THREADS` sert aussi `bench/timed-gpu`, qui
    le relit dans chaque programme mesuré : un seul compte du fil du programme ;
  - **les aides d'essai** (`src/pair/test_support.rs`, sous les deux barrières des aides
    d'essai) : un chemin `one-shot` et ses lots, et le chemin d'un banc dont la valeur somme des
    lectures (`PathShape`, `launch_of`, `spread_lots`, `run_of`). Servent : les essais du cadre,
    de `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies`.

  **Les treize conditions d'un contrôle** (`src/pair/control.rs`). Une mesure dont les deux bâtis
  ont des crates différentes ne tranche qu'avec le contrôle « A contre A » de sa séance, lu au
  départ ; il ne la sert que si les treize conditions tiennent ; sinon la mesure s'écrit issue 3,
  le banc le dit dès son départ, et le résultat donne toutes les raisons, pas la première
  seulement. Chacune ne fait que refuser plus : au pire une séance rejouée, jamais un faux
  verdict.

  1. **Un fichier est nommé** par la variable du contrôle du banc (`T3DD_<BANC>_CONTROL`).
  2. **Il se lit** : il existe et c'est du JSON ; son chemin se lit depuis le dossier courant,
     comme `--output`.
  3. **C'est un résultat de ce banc** (`bench` vaut le nom du banc).
  4. **Il a tourné au même commit du banc que la mesure** (son `commit`) ; la mesure relit le sien
     sous le verrou de la machine, et s'arrête s'il a changé depuis ses réglages.
  5. **Il dit « contrôle passé »** : `result.decision.control.passed` vaut exactement vrai.
  6. **`bench/shared` ne l'a pas rangé en échec** : `integrity_problems` est une liste vide (une
     liste non vide dit que le commit ou l'arbre a changé, ou qu'un autre banc ou un programme
     mesuré tournait, pendant son lancement : `failed.json`) ; une enveloppe sans ce champ est
     refusée aussi.
  7. **Son lancement était au repos** selon `bench/shared` (`machine_at_rest` vrai) : ce verdict
     s'écrit après la décision du banc, si bien qu'un contrôle peut dire « passé » sans avoir été
     au repos ; un essai (`--trial`) ne sert donc jamais de contrôle.
  8. **Il écrit ses réglages par variable** (`bench_settings.settings_by_variable` est un objet) ;
     sans eux, une seule raison est donnée, pas une par réglage.
  9. **Sa référence est sa tête** : la variable de la référence y est écrite et vaut celle de la
     tête, deux commits résolus. C'est plus strict que « les mêmes crates des deux
     côtés » (toutes celles du cadre, chacune au même arbre), qui fait d'un lancement un
     contrôle : un lancement dont la référence est un autre commit aux mêmes crates se joue comme
     un contrôle, mais ne sert pas à une mesure.
  10. **Tous ses autres réglages par variable valent ceux de la mesure**, sauf la référence et le
      fichier du contrôle : la tête (donc « une autre tête »), et chaque réglage du banc, que sa
      fiche nomme ; chacun tel qu'en vigueur (un défaut écrit comme sa valeur ; la tête et
      la référence en commits, la branche de base sous son nom) ; un réglage absent d'un côté s'y
      lit nul.
  11. **Les réglages de la partie « machine » valent ceux de la mesure** (`settings` de
      l'enveloppe, contre ceux en vigueur au départ de la mesure : le facteur du bruit, la limite
      de charge et les niveaux de cœurs, l'attente, la limite thermique, les compilateurs admis).
  12. **Il est du jour de la mesure, en UTC** : le jour de son `date_utc` est le jour UTC du départ
      de la mesure (la fiche de chaque banc dit comment jouer la séance).
  13. **Il a tourné sur la même machine que la mesure** : le champ `machine` de son enveloppe,
      entier (le modèle, la puce, les cœurs de performance et d'efficacité, la mémoire, le
      système, sa version et sa construction), vaut ce que `bench/shared` lit de cette machine au
      départ de la mesure, par la même fonction que celle qui écrit l'enveloppe
      (`bench_runner::machine_facts`). Une mise à jour du système entre le contrôle et la mesure
      suffit donc à refuser le contrôle.

  Ce que la mesure lit en clair (ses réglages par variable, ceux de la partie « machine », sa
  machine) est comparé **sous le même masquage que l'enveloppe écrite** (`hidden_value` : le
  dossier personnel, les noms d'utilisateur, le dossier temporaire), sans quoi un dossier de travail
  ou une valeur relevée qui les contient ferait refuser toute mesure.

  Ce que la mesure garde du contrôle (sa date, son commit, sa tête, sa décision, ses p50 et p99
  par chemin) est écrit une fois, dans `result.decision.control.control` ;
  `bench_settings.control` nomme le fichier lu et dit où c'est (`kept_in`).

- **La règle du bruit** (`src/noise.rs`, DEC-103). Deux valeurs, chacune avec son écart
  interquartile, ne se départagent qu'au-delà de `noise_iqrs()` (2 par défaut : le réglage
  `dev.bench.noise_iqr_permille`, en millièmes, lu une fois par processus) fois le plus grand des deux
  écarts. Une seule définition (`rule`, privée), sous deux noms, selon ce que le banc compare :
  - **deux médianes** (`noise_gap`) : en plus, jamais quand les deux écarts sont nuls et que
    les médianes s'écartent de moins de 1,5 pas de l'horloge (`ONE_STEP_FACTOR`, le facteur du
    pas, public) : « below the clock's resolution », le pas donné par le banc. Les lectures sont
    des nanosecondes entières et le pas un réel (41,67 ns) : deux médianes à un seul pas l'une
    de l'autre s'écartent de 41, 42 ou 43 ns, et un écart de moins de 1,5 pas compte pour un pas
    au plus ; à deux pas (83 ns), l'écart se lit ;
  - **deux moyennes** (`noise_gap_of_means`) : pas de cas de l'horloge. Pourquoi, par DEC-103 :
    la règle ne tait un écart que là où la mesure ne peut pas le voir. Une médiane est une
    lecture, en pas entiers : sous un pas, elle ne voit rien. Une moyenne de beaucoup de
    lectures tombe entre les pas, juste à une petite part d'un pas (environ 1 % pour les
    moyennes de 10⁵ appels de `prep-frame-attente`, Q-W4) : un écart de 42 à 62 ns, et même
    sous un pas, s'y mesure. Le taire comme sous l'horloge cacherait une option plus rapide
    au-delà du bruit (DEC-130) ; le borner à un pas (`écart <= pas`) en cacherait encore
    jusqu'à un pas. Seuls les écarts interquartiles décident donc.

  Servent, la commande et le programme mesuré d'un banc : `prep-frame-attente` (et son
  programme `timed/`), `prep-commandes-reveil` (ses séries de contrôle), `noise_verdict` et
  `noise_gap_of` de `bench/prep-commandes-common/`, sans le pas de l'horloge, par lesquels passent
  `prep-commandes-mcp-liste`, `prep-commandes-socket` et `prep-commandes-compilation`,
  `prep-ordonnanceur` (`src/rules.rs` : médianes et moyennes, le pas que publie chaque partie,
  ramené à l'unité de ses chiffres ; et sa sonde, `probe/src/throttle.rs` : les médianes des
  durées de ses deux groupes, avec le pas), `prep-ecs` (`src/stats.rs` : médianes d'échantillons
  par unité, le pas divisé par les passes d'un échantillon et les unités d'une passe),
  `prep-memoire` (`src/main.rs` : médianes, la résolution de chaque grandeur pour pas ; aucun pas
  pour une part de l'empreinte), `prep-reglages-lecture` (`src/rules.rs` : médianes des durées de
  passe, le pas que lit chaque lancement), `prep-temps-rationnel` (`src/rules.rs` : les médianes du
  temps par appel, le pas de l'horloge divisé par les appels d'un échantillon), `prep-pistes`
  (`src/rules.rs` : médianes en ns par courbe, le pas divisé par les passes d'un échantillon et les
  courbes d'une passe, le plus grossier des deux cas), `prep-commandes-recherche` (`src/main.rs`,
  `synonyms_cost` : les médianes des recherches sans et avec synonymes, le pas que publie son
  programme mesuré), et, entre deux médianes sans pas de l'horloge, `prep-maths` (`src/main.rs`),
  `prep-reglages-formats` (`src/summary.rs`) et `prep-scene-formats` (`src/summary.rs`) ; et
  `pair` (`src/pair/reading.rs`, `gap_at`), qui l'appelle pour `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies`, au
  pas de chaque chemin (`TickRule`), et pour les contrastes d'`ordonnanceur`.

  Reste propre à un banc, déclarée comme telle : la variante de `compare_long` de la sonde de
  `prep-ordonnanceur` (`probe/src/throttle.rs`), qui n'appelle pas `noise_gap` (les rapports
  seuls, avec une marge pour l'horloge appliquée même quand les écarts ne sont pas nuls) ; elle lit
  les facteurs communs (`noise_iqrs()`, `ONE_STEP_FACTOR`) et le seuil commun (`noise_threshold`).
  `Gap::words` écrit le verdict : les deux cas qui ne départagent rien ont les mots de la règle,
  le banc nomme la valeur plus basse.

  Les mots de la règle sont écrits là aussi, une fois pour tous les bancs :
  - **les deux verdicts qui ne départagent rien**, `IN_THE_NOISE` (« in the noise ») et
    `BELOW_THE_CLOCK` (« below the clock's resolution »), ceux de `Gap::words`, pour un banc
    qui les compte ou les compare : `prep-ecs` (`src/stats.rs`, les comptes de Q-ECS1),
    `prep-frame-attente` (`src/rules.rs`, Q-W4), `prep-commandes-compilation` (sa lecture
    « in the noise »), `prep-ordonnanceur` (`src/rules.rs` : le cas de l'horloge en mots, la
    lecture de Q-S2, le choix de la file entre durées, sans pas de l'horloge, où ce qui ne se
    départage pas est toujours « in the noise »). Les phrases de `prep-ordonnanceur` qui
    commencent par ces mots et disent ensuite la règle de repli (« in the noise: fallback, … »)
    sont des phrases à lui : elles restent écrites dans le banc ;
  - **le seuil** publié à côté d'un verdict (`noise_threshold(iqr_a, iqr_b)`, `noise_iqrs()` fois
    le plus grand des deux écarts), celui que la règle lit : `prep-maths`, `prep-memoire`,
    `prep-reglages-formats`, `prep-scene-formats`, `prep-ordonnanceur` (`noise_threshold`,
    nommé `twice_the_larger_iqr` avant le 2026-11-19), `prep-temps-rationnel` (`src/rules.rs`, à
    côté de chaque cas de la règle 2), `prep-pistes` ;
  - **le texte de la règle** que le résultat écrit (`noise_rule`), ses facteurs lus ici :
    `noise_rule_text()` entre deux médianes sans pas de l'horloge (« DEC-103, the noise rule of
    bench_runner between two medians (noise_gap), no step of the clock given: a gap is read only
    past 2 times the larger interquartile range of the two; otherwise: in the noise ») :
    `prep-maths`, `prep-reglages-formats`, `prep-scene-formats`, tel quel ;
    `noise_rule_text_with_the_clock()` avec le pas (le même début, « the step of the clock
    given », puis « ; both ranges zero and the gap under 1.5 steps of the clock: below the
    clock's resolution ») : `prep-ecs`, `prep-memoire`, `prep-frame-attente`,
    `prep-ordonnanceur`, `prep-reglages-lecture`, `prep-temps-rationnel`, `prep-pistes` et les
    quatre premiers bancs de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`noise_rule` de `bench/prep-commandes-common/`),
    chacun suivi de ce qui est à lui (l'unité de son pas, la lecture des moyennes), et
    `prep-commandes-recherche` (la règle de `synonyms_cost`, suivie de « for information: no
    choice rests on it »). Quatre règles de décision publiées prennent aussi ce texte commun,
    entre parenthèses, au lieu de redire la règle : la lecture des séries de contrôle de
    `prep-commandes-reveil` (`rules.control_dec_130`) et celle des classes de
    `prep-frame-attente` (`class_rule`), avec le pas ; la règle (b) de `prep-commandes-socket` et la
    règle de `schemars` de `prep-commandes-compilation`, sans le pas. D'autres rappels, propres à
    leur banc, redisent la règle avec leurs mots, mais lisent son facteur dans `noise_iqrs()`, qui
    ne peut donc pas dériver : la règle du Q-ECS1 de `prep-ecs` (`src/stats.rs`), la note de Q-W4
    de `prep-frame-attente` (`src/rules.rs`), cinq règles de `prep-ordonnanceur` (`src/rules.rs` :
    `dec_130_queue_rule`, `dec_130_calibration_rule`, `dec_130_bar_rule`, et les lectures de
    Q-S1 et de Q-S2) et la variante `compare_long` de sa sonde
    (`probe/src/throttle.rs`, qui lit aussi `ONE_STEP_FACTOR`). La règle du rapport des niveaux de
    cette sonde (`probe/src/throttle.rs`, `read_level_ratio`) nomme la règle commune sans en
    redire le facteur.

  Les textes écrits avant ce partage (le 2026-11-19) différaient d'un banc à l'autre ; les
  résultats versés les gardent, la prochaine mesure écrit le texte commun.
- **Le pas de l'horloge** (`clock_step_ns`, `src/clock.rs`) : l'horloge (`Instant`) lue
  d'affilée jusqu'à ce qu'elle ait changé autant de fois que le banc le demande, puis la moyenne
  des changements d'un seul pas (au plus 1,5 fois le plus petit, `ONE_STEP_FACTOR`) : un réel.
  Une horloge de 24 MHz lue en nanosecondes change de 41 ou 42 ns, son pas est 41,67 ns ; le plus
  petit changement, 41, ferait juger au-delà du bruit deux médianes séparées d'un seul pas. La
  règle du bruit le lit. Sur une horloge plus fine que sa lecture, aucune lecture d'affilée ne la
  voit changer d'un seul pas : la fonction rend alors l'intervalle entre deux lectures
  distinctes, le plus petit écart qu'un banc puisse voir ; elle se lit sur chaque machine, rien
  n'est supposé (DEC-148). Une seule façon de le mesurer : `prep-frame-attente` (parties A, B et
  D), le programme mesuré commun des bancs de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`prep-commandes-common/probe`,
  `describe.clock_resolution_ns`), la sonde de `prep-ordonnanceur` (`probe/src/stats.rs`,
  `clock_step.step_ns`), la commande de `prep-ecs` (`result.clock_step_ns`), le programme
  mesuré de `prep-memoire` (`kernels/`, `compiled.clock_step_mean_ns`), celui de
  `prep-reglages-lecture` (`timed/`, `result.clock_step_ns` de chaque lancement), celui de
  `prep-temps-rationnel` (`timed/`, `clock_step_ns` de T1 et de T3) et celui de `prep-pistes`
  (`timed/`, `evaluate.clock_step_ns`).

  Le nombre de changements lus par défaut est `DEFAULT_CLOCK_STEP_CHANGES` (1 000) : assez pour
  voir bien des fois les deux lectures d'un pas qui n'est pas un nombre entier de nanosecondes
  (41 et 42 ns pour 41,67), dont la moyenne est le pas ; la lecture dure au moins 1 000 pas
  (environ 42 µs pour un pas de 41,67 ns), une fois, hors de ce qui est mesuré. C'est le défaut
  du réglage `T3DD_BENCH_CLOCK_STEP_CHANGES` (`dev.bench.clock_step_changes`, de 1 à 1 000 000), lu
  dans chaque processus d'un lancement par `clock_step_changes` (ou `Context::settings`). Le
  prennent : `prep-ecs`, le programme
  mesuré de `prep-memoire` (`kernels/`), celui de `prep-temps-rationnel` (`timed/`), celui des
  bancs de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`prep-commandes-common/probe`, qui dépend de cette bibliothèque),
  celui de `prep-pistes` (`timed/`), `prep-frame-attente` (défaut de son réglage
  `T3DD_PREP_FRAME_TICK_CHANGES`) et `prep-reglages-lecture` (défaut de
  `T3DD_PREP_REGLAGES_LECTURE_CLOCK_CHANGES`) ; ces deux bancs lisent leur réglage par
  `own_clock_step_changes`, dans les bornes du réglage commun, et refusent au départ (statut 2),
  par son nom, une valeur qui en sort. La sonde de `prep-ordonnanceur` en lit 10 000, son
  propre choix, pour une moyenne au centième de nanoseconde.
- **Les listes de variables, communes avec `xtask`** (`src/variables.rs`), une seule fois
  dans le dépôt : les variables qui changent un build (`BUILD_CHANGING_VARIABLES`, et les
  familles de `BUILD_VARIABLE_PREFIXES`, sauf `BUILD_PLACING_VARIABLES` : `CARGO_TARGET_DIR` et
  `CARGO_BUILD_TARGET_DIR` disent seulement où Cargo écrit, et `--target-dir`, que chaque banc
  donne, passe avant elles ; elles sont enregistrées, jamais refusées), celles qui le situent
  (`BUILD_SITUATING_VARIABLES`), celles des outils C d'un script de build
  (`C_BUILD_VARIABLES`), du partage des tâches avec un autre outil de build
  (`JOB_SHARING_VARIABLES`) et du journal de Cargo (`BUILD_LOG_VARIABLES`) ; aucun nom
  dans deux groupes (test `every_build_variable_is_in_one_list_only`). `xtask` enregistre
  dans un résultat toute variable de ces groupes qui est posée (`is_build_variable`) ; un
  banc refuse celles qui changent son build (`changes_a_build`) et enregistre celles qui le
  situent (`situates_a_build`), par `sort_environment`, une seule fois ici, et
  `build_environment_or_stop`, son arrêt (une erreur d'usage, « these variables would change
  <ce que dit le banc>; unset them: … ») écrit une seule fois aussi : il lit l'environnement
  du processus en un seul endroit et le passe à une fonction d'arrêt qui prend la liste des
  variables, celle que son essai lui donne en table, quel que soit le système ;
  `rust_build_environment_or_stop`, le même pour un banc qui ne construit que du Rust (refusées
  par `changes_a_build`, enregistrées par `situates_a_build`). Chaque banc n'y ajoute que ce que
  changeraient les variables refusées, en ses mots, et ses propres tests de variables pour
  `prep-memoire`, et `pair` (`Pair::build_environment`) pour `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies` : les refusées
  et les enregistrées sortent triées par nom, quel que soit l'ordre que donne le shell (les
  variables `T3DD_*` d'un résultat aussi). Ce qu'un
  banc qui ne construit que du Rust écarte volontairement est une liste à part, avec sa
  raison : `LEFT_OUT_BY_RUST_ONLY_BENCHES` (pas de C à construire, aucun outil de build à
  côté de Cargo, et le journal de Cargo ne compile rien d'autre) ; `prep-memoire`, qui
  construit des allocateurs en C, refuse en plus `C_BUILD_VARIABLES` et enregistre
  `JOB_SHARING_VARIABLES`. Aussi : les variables qui pointeraient git ailleurs
  (`GIT_REDIRECTING_VARIABLES`) et la ponctuation qu'un shell prend telle quelle
  (`SHELL_PLAIN_PUNCTUATION`). Les copies qui vivaient dans chaque banc et leurs tests
  d'égalité (`the_variable_lists_follow_xtask`, `the_lists_shared_with_xtask_are_the_same`)
  sont retirés.
- **La limite de charge** (`src/load_limit.rs`) : une règle sur les niveaux de cœurs lus
  sur la machine, jamais un nombre d'une machine (DEC-105, DEC-148). La charge que les
  autres programmes peuvent prendre sans toucher aux cœurs du niveau le plus rapide :
  100 % (un cœur) par cœur logique de tous les niveaux sauf le plus rapide ; sur une
  machine d'un seul niveau, ou dont le système ne donne pas les niveaux, 100 %.
  `load_limit_rule` l'écrit ; `machine_core_levels` lit les niveaux (`sysctl
  hw.nperflevels` et `hw.perflevel<n>.logicalcpu` sur les systèmes d'Apple ; sous Linux,
  des seuls cœurs en ligne (un cœur dont `online` vaut 0 est laissé de côté, sans faire
  échouer la lecture) : le type de chaque cœur quand le système le donne
  (`/sys/devices/cpu_core/cpus` et `/sys/devices/cpu_atom/cpus`, les puces hybrides
  d'Intel), sinon la capacité de chaque cœur, `cpu_capacity`, sinon sa fréquence la plus
  haute, les valeurs à `T3DD_BENCH_SAME_LEVEL_PERCENT` (10 % par défaut) près de la plus haute d'un niveau
  comptées dans ce niveau : quelques cœurs préférés qui montent un peu plus haut que les
  autres ne coupent plus un niveau en deux ; sous Windows et ailleurs, les niveaux ne sont
  pas lus : un seul niveau, donc 100 %). Des tests lisent un
  dossier `/sys` fait à la main, sur tous les systèmes. Ce que la règle donne : 400 % sur la machine de mesure du moment (8
  cœurs de performance, 4 d'efficacité), 100 % sur un seul niveau de 16 cœurs, 1 600 % sur
  une puce hybride de 8 cœurs de performance à deux fils et 16 d'efficacité. Le test
  `load_limit_rule_on_synthetic_machines` la joue sur les machines synthétiques des
  réglages. La même règle sert les bancs et la série de `xtask` ; le résultat écrit la
  limite en vigueur (`settings.load_limit_percent`), le réglage (`load_limit_setting` :
  `auto` ou le nombre donné) et les niveaux lus (`core_levels`).
- **Les pièces de la partie « machine »**, pour un appelant qui chronomètre lui-même
  (`Session`, `MachineSettings`) : `Session::open` prend le verrou et fait les refus,
  `settle` attend le calme et refait les refus, `finish` relève les conditions d'après et
  rend l'enveloppe, que `Finished::write` écrit sans jamais écraser un fichier.
  `MachineSettings::written` redonne chaque réglage comme sa variable le relirait (la série
  les écrit tous dans sa commande de rejeu) ; `shell_word` écrit un mot de commande pour un
  shell sans qu'aucun masque de `hide_personal` n'y reste nu (le dossier temporaire par sa
  variable, un mot qui tient le dossier personnel ou le nom d'utilisateur entre
  guillemets) ; `process_tree` donne un processus et tous ceux qu'il a lancés (la série
  arrête ainsi un essai trop long avec ses compilateurs) ; `Stop::told` ajoute une note à
  un arrêt, avant la raison qui finit un refus. `main`
  s'en sert autour d'un banc ; la série de `xtask` autour de ses builds.
- **Les réglages en vigueur, pour le banc** : `SETTINGS` donne chaque réglage de la partie
  « machine » avec sa variable, sa clé `dev.bench.*` et son défaut, écrit une seule fois ;
  le contexte d'un lancement porte les réglages lus (`Context::settings`). Un banc qui juge
  une partie de son lancement « au repos » la juge par eux et par la règle du lancement
  entier, écrite une fois : `Context::not_at_rest_around(partie, avant, après)` rend les
  raisons, vides au repos (un essai ; dans chaque relevé, une charge non lue ou à la limite ou
  au-delà, une pression thermique au-delà de la limite ou dont la lecture a échoué, un
  compilateur, Cargo ou un autre banc qui tourne ; une pression que le système ne donne pas ne
  compte pas, comme pour le lancement). Servent : `prep-ordonnanceur` (ses démarrages calmes)
  et `pair` (`Pair::launches`, chaque lancement des programmes mesurés d'`ordonnanceur` et de
  `gpu-plan`), jamais par une copie ;
  `prep-memoire` prend dans `SETTINGS` les réglages qu'il refuse pour ses compléments, et
  leurs défauts. Les copies et les tests qui lisaient le texte de cette bibliothèque sont
  retirés avec elles.
- **Le niveau de CPU de la machine** (`machine_cpu`, `CpuLevel`, `src/cpu.rs`), lu sur elle
  et jamais supposé (DEC-148). `machine_cpu(dossier)` lance le compilateur dans le dossier
  donné, pour que la toolchain soit celle du banc, et rend un `CpuLevel`. Les quatre lectures
  qui ne dépendent pas du nom du niveau partent ensemble ; celle au nom lu suit.
  - `version`, le texte de `rustc -vV` : un banc l'écrit comme sa toolchain au lieu de
    relancer le compilateur ;
  - `host`, la cible pour laquelle Cargo construit sans `--target` (ligne `host:` de ce
    texte) ;
  - `level`, le nom que le compilateur donne à `native` (`rustc --print target-cpus`,
    « (currently … ) ») : `apple-m2` sur le M2 Max de la mesure actuelle ;
  - `features`, les extensions de `native` lui-même (`rustc --print cfg -C target-cpu=native`),
    triées : celles que le compilateur détecte sur la machine et qu'il nomme (`--print cfg`
    ne liste pas les extensions instables, les `amx-*` par exemple). **Elles font foi** : `native`
    n'est pas seulement son nom (une machine virtuelle qui masque une extension, une extension
    coupée par le microprogramme, une puce hybride), et un build au nom seul pourrait recevoir
    une instruction que la machine n'a pas, ou rester sous son niveau réel ;
  - `arch` et `level_features`, l'architecture et les extensions du nom seul (lignes
    `target_arch` et `target_feature` de `rustc --print cfg -C target-cpu=<nom>`), triées, lues
    par `at_level(dossier, nom)`, la seule lecture d'un niveau par son nom, interne à la
    crate : celle du niveau de la machine, et, par `named`, celle d'un niveau qu'un banc nomme ;
  - `default_features`, les extensions du niveau par défaut du compilateur (`rustc --print
    cfg`, sans `target-cpu`), triées. Ce niveau est égal aujourd'hui au plancher de
    `.cargo/config.toml` pour cette cible (`apple-m1` pour `aarch64-apple-darwin`), par
    coïncidence : il n'est pas lu dans ce fichier. Un test,
    `the_floor_of_the_repository_is_the_compiler_s_default` (dans
    `bench/prep-frame-attente/src/main.rs`), garde cette coïncidence.

  `feature_gap()` rend l'écart entre `native` et son nom : `+extension` pour ce que `native`
  ajoute, `-extension` pour ce qu'il retire, triés par extension ; vide le plus souvent (vide sur
  le M2 Max de la mesure actuelle). `target_feature_flag()` l'écrit en drapeau du compilateur,
  `target-feature=<écart>` (les extensions jointes par des virgules), aucun quand l'écart est
  vide : la seule écriture de l'écart, celle de `rustflags_config()` et de
  `prep-commandes-compilation`, qui compose sa propre liste de drapeaux.
  `named(nom)` rend le niveau `nom` qu'un banc nomme, sur l'hôte lu, lu par le compilateur du
  dossier où le niveau de la machine l'a été (`read_in`) (ses extensions
  celles du nom, sans écart), refusé quand le compilateur ne le connaît pas (ni listé par `rustc
  --print target-cpus`, ni lu sans qu'il le nomme dans un avertissement : il prend sans le lister
  `apple-m1` à `apple-m3`, d'autres noms de niveaux qu'il liste, et ignore un nom inconnu en
  construisant à son défaut, sans échouer), quand c'est `native`, ou quand une de ses extensions
  manque à la machine ; un build au nom d'un niveau qui n'a pas été construit ne peut donc plus
  passer (DEC-148), et l'essai `a_level_the_compiler_does_not_know_is_refused` le tient. Pour un
  niveau que le banc fixe lui-même, un refus est un échec (sortie 1) ; pour un niveau qu'un
  réglage donne, `named_by_setting(réglage, nom)` en fait un arrêt d'usage (sortie 2) qui nomme
  le réglage (`T3DD_PREP_ECS_CPU`, `T3DD_PREP_COMMANDES_CPU`, qui y ajoute la sortie : le
  désactiver) ; un compilateur illisible reste un échec. Le niveau de la machine, déjà lu par
  son nom, n'est pas relu.
  `named_level(dossier, nom)` lit la machine puis ce niveau, en arrêt du banc : `prep-ecs`,
  `prep-memoire`, `prep-scene-formats`, `prep-ordonnanceur`, `prep-reglages-formats` ;
  `prep-maths` lit la machine une fois et chaque niveau de ses variantes une fois ; `Level` de
  `prep-commandes-common` et `prep-ecs` passent par `named_by_setting` pour le niveau de leur
  réglage.
  `CheckedBuild` (`src/checked_build.rs`) fait la suite « construire, demander au programme pour
  quoi il a été compilé, lire, contrôler, s'arrêter avec la raison », une fois pour ces bancs,
  `prep-commandes-common` et `TimedBuild::build_at_machine_level` (par qui passe `prep-pistes`),
  et rend `Built` : la description lue (`compiled`) et la ligne qui rejoue le build depuis la
  racine (`replay`, depuis le dossier `from_root` du programme, ou la ligne de Cargo seule) ;
  `Replays` garde ces lignes par variante (`prep-maths`, `prep-memoire`,
  `prep-reglages-formats`), une variante jamais construite refusée par `not_read_before` ;
  `described_build` lance un programme construit ailleurs pour qu'il se décrive, et le contrôle
  (`pair`) ; `printed_json(quoi, commande)` lit la sortie d'un lancement en JSON (`json_of`) ;
  `CpuLevel::build_named(quoi)` nomme un build avec son hôte et son niveau, dans ses messages ;
  `CpuLevel::toolchain()`, l'enregistrement de la toolchain d'un résultat (`rustc`, le texte que
  la lecture du niveau a déjà rendu, et `cargo -V` dans le dossier de cette lecture), écrit une
  fois pour tous les bancs. `TimedProgram` donne le build d'un programme mesuré
  (`build_args`, `program_path`, et `TimedBuild::build_at_machine_level`, qui garde la ligne
  qui le rejoue, `replay`) et celui de chacune de ses variantes, chacune dans son dossier
  (`variant_build_args`, `variant_path` : `prep-ecs`, `prep-scene-formats`,
  `prep-reglages-formats`). Les essais de la crate prennent leur dossier temporaire par
  `test_support::TestFolder`, effacé à sa fin, l'essai réussi ou non.
  `rustflags_config()` rend l'argument `--config` qui construit pour cet hôte avec les
  extensions de `native` : `target."<hôte>".rustflags=["-C","target-cpu=<nom>"]`, suivi, s'il
  y a un écart, de `"-C","target-feature=<écart>"`. Le build a ainsi les extensions de
  `native` que le compilateur nomme, par une ligne écrite qui ne dit pas `native` et se rejoue
  telle quelle ; le test `the_level_of_this_machine_is_read` le vérifie sur la machine, par
  `rustc --print cfg -C target-cpu=<nom> -C target-feature=<écart>` comparé à `features`, sans
  rien compiler. La clé est
  celle de l'hôte lu, entre guillemets pour rester une seule clé, jamais une cible écrite dans
  un banc. Un test
  (`cargo_takes_the_config_as_written`) vérifie seulement que Cargo accepte cette forme de
  `--config` ; que le niveau agisse, c'est le contrôle du build du banc qui le vérifie, à chaque
  lancement. `described_differing_from_default(décrit)` rend, parmi les extensions que décrit le
  programme mesuré, celles que
  `native` pose autrement que le défaut : un build contrôlé extension par extension ne prouve
  que le niveau a agi que par elles. `written(lu_dans)` rend ce que le résultat en écrit : les
  parties (dont `level_target_features` et `feature_gap`), la commande qui a lu chacune
  (`native_features_read_with` pour les extensions de `native`, `level_features_read_with`
  pour celles du nom), et le
  dossier où elles ont été lues, tel que le banc le nomme (`read_in`).
  `check_described(décrit)` compare à `arch` et à `features` (celles de `native`) ce que le
  programme mesuré dit avoir reçu (`target_arch`, et `target_features` : chaque extension qu'il
  décrit, présente ou non) : la même architecture ; chaque extension décrite présente si et
  seulement si `native` l'a ; l'une d'elles au moins présente, car une liste qui ne vérifie rien
  est refusée (sur une autre architecture, un niveau jamais appliqué passerait). C'est la partie
  commune du contrôle du build. `check_release_described(décrit)` la fait, puis refuse un build
  avec assertions de débogage (`check_no_debug_assertions`, « built with debug assertions »,
  seul pour un build WebAssembly, qui n'a pas de niveau à contrôler) : le contrôle d'un
  programme mesuré construit en `release`, écrit une fois ; `check_release_with(décrit,
  options)` y ajoute les options que le programme doit dire (`describes`), refusé « its options
  are not … » : `prep-ecs`, `prep-maths`, `prep-memoire`, `prep-scene-formats`,
  `prep-reglages-formats`, `prep-commandes-common` et `pair`. Chaque banc y ajoute le sien :
  `prep-frame-attente`, `prep-temps-rationnel`, `prep-pistes` rien de plus ;
  `prep-reglages-lecture`, une ligne de cache lue au départ qui tient dans l'alignement que le
  programme mesuré dit donner à ses sources (`lines_hold`, comme `prep-memoire`) ;
  `bench/prep-commandes-common/`, le compte des allocations tel que demandé ; `pair`
  (`Frame::built_as_asked`), pour `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies`, un profil qui se déroule. `written_with_default_check(décrit, lu_dans)` écrit le niveau
  (`written`) et si le contrôle du build distingue `native` du défaut
  (`level_checked_against_default`, `features_differing_from_default`, les extensions décrites
  que `described_differing_from_default` trouve posées autrement par les deux) : le
  `result.cpu_level` de `prep-frame-attente`, `prep-pistes`, `prep-reglages-lecture` et
  `prep-temps-rationnel`. Les essais de ces bancs fabriquent leur niveau et leur description
  par `test_support::aarch64_level`, `test_support::x86_64_level` (sous `cpu_level`) et
  `test_support::described` (option `test-support`). Ses messages : « built for the architecture
  <lue ou none>, not <arch> of the host <hôte> » ; « the program describes no target features » ;
  « these features are not as the level <nom> with its gap [<écart>] sets them: <extensions> » ;
  « none of the features the program describes (<extensions>) is on at the level <nom> with its
  gap: the check would check nothing; describe one of this architecture ». Sert
  aujourd'hui : `prep-frame-attente`, `prep-reglages-lecture`, `prep-temps-rationnel`, `prep-pistes`, et les quatre bancs de
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` par `bench/prep-commandes-common/` (`Level`, qui y ajoute le réglage
  `T3DD_PREP_COMMANDES_CPU` : un niveau donné, sur l'hôte lu, avec ses propres extensions lues
  par `named`, sans écart ; son refus nomme le réglage et garde son statut).

## Ce qu'un banc n'écrit plus lui-même (lot `doublons-42-bancs`)

Ce que plusieurs bancs écrivaient chacun, écrit une fois ici (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`,
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/219-reglages-decision-040-qui-dit-rechargees-les-cibles-dun-module.md`) :

- **Le nom d'un banc vient de son paquet.** `bench_identity!` écrit les méthodes de `Bench`
  qui ne font que nommer le banc : `name` (`env!("CARGO_PKG_NAME")`, que `main` tient égal au
  nom de son programme et `dev.bench.check` au nom de son dossier), `manifest_dir`
  (`env!("CARGO_MANIFEST_DIR")`, lus là où la macro est écrite : une fonction de cette crate
  ne les lirait pas), `programs`, et `default_output` quand le fichier ne dépend pas des
  réglages lus. `timed_program!(partie, paquets)` écrit le programme mesuré d'un banc
  (`bench/<banc>/<partie>`, `target/bench/<banc>-<partie>`, `<banc>-<partie>`), chaque nom par sa
  macro (`timed_folder!`, `timed_build_folder!`, `timed_program_name!`), que prennent aussi le
  `Frame` d'un banc à deux bâtis, `timed_build!` de `prep-commandes-common` pour ses builds, le
  dossier du build WebAssembly de `prep-pistes`, les témoins et les données d'un banc (le
  témoin de `prep-ordonnanceur`, le crate de `prep-ecs/derive`, le programme minimal de
  `prep-reglages-formats`, les feuilles de `prep-commandes-compilation`, le serveur d'écho,
  `ECHO_FOLDER` de `prep-commandes-common`, les données de `prep-commandes-recherche`) et le
  build de l'éditeur des bancs de l'éditeur ; un programme mesuré se nomme par
  `env!("CARGO_PKG_NAME")`. `result_file!(chantier)` et `result_file!(chantier, fin)` écrivent le
  fichier de résultat d'un banc (`bench/resultats/<chantier>/<banc><fin>.json`), `say!(…)` la
  tête d'une ligne de progrès (`<paquet>: …`), d'un banc comme d'un programme mesuré. `TimedProgram::part_command(racine, partie, réglages)` lance une
  partie du programme bâti ; `add_part(commande, partie, réglages)` ajoute la partie et ses
  réglages à toute autre commande (une variante, un programme sous un lanceur). `preparatory_cpu_level!` écrit `PREPARATORY_CPU_LEVEL` en texte, pour
  un nom de variante qui en est tiré (`prep-maths`).
- **Les règles des échantillons** : `least_in(essai, mesure)` (un dans un essai, `mesure` sinon :
  le seul choix entre les deux), `least_samples(essai)` (dix dans une mesure : médiane et
  intervalle interquartile), `LEAST_P99_SAMPLES` (100 : une valeur au moins au-delà d'un 99ᵉ
  centile ; la borne des lots d'un banc à deux bâtis et des séries des bancs de commandes) ;
  `quartiles(triées)` et `median_iqr(triées)` (les trois quartiles, la médiane et l'écart
  interquartile, une seule lecture pour tous les résumés) ; `written_median_iqr(résumé)` et
  `written_p50_iqr(résumé)` (la médiane et l'écart interquartile qu'un résumé écrit, sous
  `median` ou sous `p50`), `written_numbers(liste)` (les nombres d'une liste d'un résultat) ;
  `derived_or_whole(réglage)` (« auto » ou un entier d'un au moins).
- **Les mots des résultats et des lancements** : `NOT_MEASURED` (« not measured », l'ancien
  `GAP_NOT_MEASURED`), `BLOCKED_HERE` (« blocked here », interne au crate : `machine_blocked_here`
  l'écrit), `DESIGNED_NOT_MEASURED_HERE` (le champ d'un résultat qui liste ce que le design nomme
  et que la machine ne mesure pas), `THE_LAUNCH`, `DERIVED` (« auto » : une valeur lue sur la
  machine ou choisie par le banc), `PARAMS`, `OUTPUT_OPTION`, `PART_OPTION`, `DESCRIBE_OPTION`, `CARGO`,
  `PREPARATORY_CPU_LEVEL` (le niveau que nomment les demandes des bancs préparatoires),
  `GAME_RELEASE`, `PINNED_DEV`, `REPOSITORY_CARGO_CONFIG`, `WORD_BYTES` (le mot des bancs de
  `t3dd_gpu`, qu'un essai de `bench/timed-gpu` tient égal à `FILL_ALIGN` de `t3dd_gpu`, sur
  l'arbre courant seul), `P10`, `MEDIAN`, `LOWER_QUARTILE`, `UPPER_QUARTILE`, `P90`, `P95`, `P99`, `P999`, `WHOLE_PERCENT`, `SECONDS_PER_DAY`, `SECONDS_PER_HOUR`,
  `SECONDS_PER_MINUTE`, `PERFORMANCE_CORES_KEY` (la clé de `sysctl` des cœurs physiques du
  niveau le plus rapide) ; `case_not_measured(cas, pourquoi)` et `machine_blocked_here(machine,
  pourquoi)` (ce que le design nomme et que ce lancement ne mesure pas).
- **Les refus** : `unknown(sorte, nom)` et `unknown_among(sorte, nom, connus)` (« unknown part
  'x'; known: … »), `unknown_in_program(sorte, nom)` (« unknown part 'x'; see the head of
  src/main.rs », le refus d'un programme mesuré, qui liste ses mots en tête de son source), `read_before(case, THE_SETTINGS)` et `read_before(niveau, THE_CPU_LEVEL)`,
  `not_run(programme)` (un programme qui ne se lance pas), `failed_on(fichier)` partout, et
  `io_failed_on(fichier)` pour ce qui répond par des mots (un programme mesuré),
  `clock_step_or_refusal(changements)` (le pas de l'horloge, refusé sans changement demandé).
- **Les pièces** : `TimedBuild::with_build_environment` (sans rien garder), `cpu_level` et `result_with` (les
  champs d'un build d'un programme mesuré en tête du résultat), `timed_cargo` (le chronométrage
  d'un build de Cargo), `compiled_crates` (les crates d'un journal de Cargo), `paired_cases`
  (les cas de deux courses d'un même build appariés), `busy_rounds` et `ROUNDS_PER_LOOK` (le
  tronçon d'un fil de charge entre deux regards sur son arrêt), `CpuLevel::written_given` (le
  niveau écrit d'un niveau donné par un réglage, avec la façon dont son nom et ses traits ont été
  lus), `notified_thermal_level` (la pression thermique que publie macOS, lue d'un coup, pour un
  programme mesuré qui la lit entre ses séries : la même lecture que les conditions d'un
  lancement) ; dans `bench/timed-gpu`, `with_clock_step` (le pas de l'horloge lu une fois après
  les lots, donné à chaque chemin comme sa résolution, et écrit à côté).
- **Le cadre des bancs à deux bâtis** (`pair`) : `Session::open` (la tête, la référence, la
  ligne principale, le dossier de travail, le commit du banc), `Session::by_variable`,
  `Session::written`, `Session::same_crate` et `Session::control`, `Counts::read` (les lots, la
  chauffe, les lancements et la règle de la queue) avec `Counts::differing`,
  `Counts::write_by_variable`, `Counts::write_params` et `Counts::write_defaults` (les trois
  comptes écrits par le cadre, à leur place, avec les défauts du banc), `parts_fit` (qui lit
  lui-même les unités de la machine), `units_or_one` (les unités de la machine, une quand le
  système ne les dit pas : les fils qu'un banc prend quand on lui demande de les lire),
  `noise_rule(propre)`, interne au cadre (la règle d'un banc à deux bâtis : le texte commun, ce
  qui est propre au banc, puis la lecture des deux bâtis à p50 et à p99, écrite une fois, faite
  là où le résultat l'écrit),
  `DEFAULT_MAINLINE`, `LEAST_BANDS`, `LEAST_PARTS`, `LEAST_IMAGES`, `LEAST_WAIT_LIMIT_MS` ;
  `DEFAULT_EXECUTIONS` reste public dans `pair::settings`, sans être repris par `pair` : seul
  `Counts` l'écrit, mais la règle des valeurs en dur veut public le défaut d'un réglage ; dans `bench/timed-gpu`,
  `LotCounts::read` (les comptes d'un lot lus des réglages d'un programme mesuré) ; un `Frame` nomme aussi la variable de
  son dossier de travail (`work`) et celle de sa chauffe (`warmup_lots`) ; il ne nomme plus la
  marque de ses dossiers de lancement, tirée de son nom (`RunFolder::make_marked`).
- **Retirés** : `listed_in_source` et `string_in_source` (les listes qu'un banc tenait égales à
  celles de son programme mesuré par un essai sont désormais un seul fichier pris des deux
  côtés par `#[path]` : les candidats de `prep-commandes-reveil`, les serveurs de
  `prep-commandes-mcp-liste`, les classes de `prep-commandes-common`, les formes de
  `prep-scene-formats`, les noms des courses de la partie A de `prep-ordonnanceur`, les
  options de mimalloc de `prep-memoire`, les verdicts de dérive de `prep-frame-attente` ; et,
  du même geste, les noms des champs qu'un programme mesuré écrit et que son banc relit, les
  options qu'un banc donne à sa sonde et les identifiants des séries : `fields.rs`,
  `counters.rs`, `resources.rs`, `verdicts.rs`, `expected.rs`, `probe_options.rs`,
  `candidates.rs`, `series_ids.rs`),
  `busy_round` public (`busy_rounds` le prend), `pair::revisions`, `pair::bench_commit`,
  `pair::enough_for_a_tail` et `pair::CHECKED_BY_THE_TAIL` publics (pris par `Session::open`
  et `Counts::read`), `given_folder` public, `settings_read_before` (`read_before(case,
  THE_SETTINGS)` le remplace), le champ `TimedBuild::environment` (lu par personne),
  `LEAST_SAMPLES` et `LEAST_TRIAL_SAMPLES` publics (pris par `least_in` et `least_samples`).

## Le dossier de travail hors du dépôt

Un banc qui écrit hors du dépôt (des builds, des fichiers de mesure) prend son dossier d'un
réglage et passe par ce qui suit, la seule source de ce garde et de ce nettoyage pour les
bancs qui s'en servent (`prep-reglages-formats`, `prep-scene-formats`) :

- `bench_folder(racine, réglage, banc)` rend le dossier propre du banc, `<donné>/t3dd-<banc>`
  (`own_folder_name(banc)`, la seule écriture de ce nom, que `prep-commandes-common` prend
  aussi pour son dossier temporaire), le dossier donné lu par `given_folder` (interne) : le
  texte du réglage, ou le dossier temporaire du système quand il n'est pas posé, rendu absolu
  contre le dossier courant ; résolu par `resolved` et refusé par `in_repository` s'il est
  dans le dépôt : c'est ce dossier-là qui est contrôlé, celui que le banc crée et où il
  travaille (un lien de ce nom posé dans le dossier donné pourrait mener dans le dépôt).
- `RunFolder::make_marked(dossier du banc, banc)` crée le dossier du banc, y efface les
  dossiers de lancement qu'un lancement interrompu a laissés — ceux dont le nom commence par
  `run-` et qui tiennent le fichier `.<banc>-run` (jamais un dossier d'un autre nom, ni un
  dossier sans marque) —, puis crée le dossier de lancement `run-<numéro du processus>` et y
  écrit la marque dans la même étape : aucun dossier de lancement non marqué ne
  peut rester. Il est tenu dès le début : quelle que soit l'étape qui échoue, ce qui a été créé
  est effacé quand il est lâché. Lâché (`Drop`), il efface le dossier de lancement, puis les
  dossiers que la création a faits (`Resolved::remove_made`), dossier du banc compris s'il en
  est : **jamais un dossier du banc qui existait avant** (effacer la cible d'un lien de ce nom
  casserait le lien, et le refus d'un lien cassé bloquerait les lancements suivants). Sert :
  `pair` (`Pair::build`, pour `ordonnanceur`, `gpu-plan` et `gpu-encodage-copies`), `prep-reglages-formats`, `prep-scene-formats` (la règle des restes écrite une
  fois ; `prep-scene-formats` effaçait avant tout dossier `run-*`, marqué ou non).

- `resolved(chemin)` donne le dossier tel que le système le résoudra une fois ses dossiers
  manquants créés : composant par composant depuis la racine, un dossier existant sous sa
  forme canonique (liens suivis), un dossier manquant ajouté tel quel, `..` le parent de ce
  qui est déjà résolu. Elle **refuse un `..` qui suit un dossier manquant** : créer le chemin
  créerait ce dossier en passant et l'y laisserait (`<dépôt>/nouveau/../../dehors` laisserait
  `nouveau` vide dans le dépôt ; `<dehors>/manquant/../../<dépôt>` arriverait dans le dépôt).
  Un composant qui est là mais ne se résout pas (un lien qui ne mène nulle part, un fichier
  traversé, un dossier illisible) est **refusé tout de suite, avec sa vraie erreur** : seul
  un composant absent, sans rien à ce nom, est un dossier à créer.
  Les dossiers créés sont donc toujours les derniers composants du chemin rendu, que le banc
  garde comme son dossier. Elle rend une valeur `Resolved` : le dossier (`folder`) et le
  premier de ses dossiers qui n'existait pas encore (`first_missing`, absent quand le dossier
  existait), c'est-à-dire celui à partir duquel la création du dossier crée tout ce qui est
  dessous.
- `Resolved::remove_made()`, à la fin du lancement, efface ces dossiers créés, du plus profond
  à `first_missing`, **tant qu'ils sont vides** (un dossier qui contient quelque chose reste,
  et ceux du dessus avec lui), **jamais un dossier qui existait avant** ; un dossier déjà
  effacé est passé ; elle rend le nombre de dossiers effacés. `RunFolder` l'appelle : un
  dossier de travail donné qui n'existait pas ne reste pas vide sur la machine (DEC-131).
- `in_repository(racine, résolu)` dit si ce chemin est dans le dépôt : sa forme canonique
  commence par celle de la racine, **ou** l'un des dossiers existants qu'il traverse est le
  dossier de la racine, comparé par son identité (périphérique et numéro d'inode, sans
  `unsafe`). Une forme canonique ne ramène pas les deux noms d'un même dossier que macOS
  donne au volume des données (`/System/Volumes/Data/Users/…` est `/Users/…`) ; l'identité,
  si. Hors Unix, seule la forme canonique est comparée.

Les tests tiennent les cas d'un dossier manquant suivi de `..`, d'un lien, et, sur une
machine qui a ce second nom, le dépôt atteint par `/System/Volumes/Data` (lu à l'exécution,
aucun chemin de machine écrit dans le dépôt). `prep-reglages-formats` et `prep-scene-formats`
s'en servent.

## Ce qu'elle fait, dans l'ordre

1. Lit la ligne de commande (`--trial`, `--output <fichier>` ; `--output` sans fichier est
   une erreur d'usage), ses réglages (dont les niveaux de cœurs de la machine, quand la
   limite de charge est la règle) puis ceux du banc (`Bench::settings`) : un réglage
   incompris arrête tout (sortie 2) avant le verrou et le moindre build.
2. Trouve la racine du dépôt **depuis le manifeste du banc**, pas depuis le dossier courant :
   lancée depuis ailleurs, la commande mesure quand même la copie qu'elle nomme.
3. Normalise le chemin de sortie (`..` et `.` retirés) ; refuse un fichier qui existe déjà,
   et un essai écrit sous `bench/resultats/` ailleurs que dans `brut/`, les dossiers comparés
   tels que le système les résout (un lien, une autre casse ou un second nom mènent au même
   dossier). Sans `--output`,
   une mesure écrit dans le fichier par défaut du banc, un essai dans
   `bench/resultats/brut/<banc>/<date>/trial.json`.
4. Prend les verrous de la machine (voir « Un seul banc à la fois »).
5. Refuse si un autre banc tourne (`T3DD_BENCH_TOOLS`, l'outil de temps de build `xtask`
   par défaut), si un des programmes que le banc mesure tourne déjà (`Bench::programs` :
   un programme laissé par un lancement interrompu, par exemple après un arrêt forcé de la
   commande), si un compilateur ou Cargo tourne (`T3DD_BENCH_COMPILERS`, sauf ceux qui ont
   lancé le banc, et sauf `T3DD_BENCH_ALLOW_COMPILERS=1`), ou si l'arbre de travail a des
   changements ; lit le commit (`HEAD`) à ce moment, et la dernière entrée de son journal qui a
   changé de commit (`git reset --hard HEAD` ou `git checkout -b` n'en changent pas). Des
   processus que `ps` ne donne pas sont un refus à part (`load_unreadable`), jamais « un autre
   banc tourne ». Un lancement arrêté avant d'avoir rien écrit ne laisse pas de dossier brut vide.
6. Appelle `build` du banc, fait une pause (`T3DD_BENCH_COOLDOWN_SECONDS`) pour que la puce
   refroidisse, attend une machine calme (la charge totale des autres programmes, somme des
   `%cpu` de `ps`, sous une limite, au plus une attente maximale), puis refait les refus du
   point 5 ; une mesure est refusée aussi (`tree_changed`) quand le commit a changé depuis, même
   revenu à sa place : le journal de `HEAD` le dit, et le build a pu prendre l'autre commit.
7. Relève les conditions, appelle `run`, relève les conditions à nouveau. Le banc peut
   relever les conditions entre ses parties (`Context::machine.conditions()`).
8. Relit le commit, son journal et l'arbre, et regarde les programmes du point 5 : si le commit a
   changé (même revenu à sa place), si l'arbre est devenu sale (hors essai), si un autre banc ou un
   programme mesuré tourne à la fin, ou si les processus ne se lisent plus (le résultat le dit en
   ces mots), le résultat est rangé en échec dans le dossier brut
   (`failed.json`), jamais à la place du résultat (`integrity_problems`).
9. Écrit un seul JSON, **sans jamais écraser un fichier** apparu entre-temps
   (`create_new`) : son format (`t3dd.bench-run.v1`), banc, essai ou non, **`machine_at_rest`** et ses raisons, ce que le système ne donne pas (`not_read`), date, commit,
   changements de l'arbre, commande, variables `T3DD_*` posées, configuration de Cargo hors du dépôt
   (`cargo_configuration_outside`), machine et OS, réglages,
   programmes mesurés, attente, conditions avant et après, compilateurs vus avant et
   après, durées, et le résultat du banc. Le dossier temporaire du système (`$TMPDIR`) y
   est écrit `<temp>`, comme dans les messages du terminal (sous ses deux noms : tel que le
   système le donne et sous sa forme canonique, `/var/folders/…` et `/private/var/folders/…`
   sur macOS, là où il est un dossier entier, ni le début ni la fin d'un nom plus long), le
   dossier personnel `<home>`, chaque nom d'utilisateur (`USER` et `USERNAME`, le plus long d'abord)
   `<user>` là où il est un mot entier (jamais dans un commit ni dans un autre mot). Chaque texte est masqué avant que JSON ne l'écrive : une
   couleur de terminal ou un séparateur doublé ne cache pas un dossier. La racine d'un système ou
   d'un disque n'est pas un dossier à masquer, et le nom d'un champ garde le nom
   d'utilisateur ; les programmes des relevés de
   charge, par leur nom seul (voir « Les conditions relevées »). Une ligne d'avertissement le
   dit sur la sortie d'erreur quand la machine n'était pas au repos.
   Si le fichier ne peut pas être écrit, une copie est tentée dans le dossier brut
   (`unwritten.json`) ; le message d'erreur dit si elle a été écrite ou si le résultat est
   perdu.

La commande écrite dans le résultat (`command`) se lance depuis la racine du dépôt, dans un
shell POSIX (sh, bash, zsh : elle emploie `"$HOME"`, `${…:-…}` et `$(…)`) : le fichier de
sortie y est écrit relatif à la racine quand il est dessous, à partir de
`"$HOME"` quand il est sous le dossier personnel (masqué dans le résultat, la ligne reste
exécutable), à partir de `"${TMPDIR:-…}"` quand il est sous le dossier temporaire du système
(masqué `<temp>` dans le résultat ; quand `TMPDIR` n'est pas posé, la ligne prend le dossier
que le système prend alors : `$(getconf DARWIN_USER_TEMP_DIR)` sur macOS, `/tmp` ailleurs),
absolu sinon. Un chemin absolu qui contient le nom d'utilisateur reste masqué (`<user>`) :
le masquage passe avant le rejeu. Rien n'est jamais écrasé : rejouée
telle quelle après une mesure écrite, la commande est refusée (le résultat existe déjà,
sortie 3). Pour la rejouer, donner un autre `--output`, ou déplacer d'abord le résultat
existant.

Les conditions relevées : charge par `ps`, moyennes de charge sur 1, 5 et 15 minutes
(`sysctl -n vm.loadavg`), pression thermique (voir ci-dessous ; `pmset -g therm` est gardé,
mais ne dit rien sur cette machine), alimentation (`pmset -g batt`), mode d'énergie
(`pmset -g`), les programmes les plus actifs, les compilateurs qui tournent
(`compilers_running`), les autres bancs et les programmes mesurés qui tournent
(`benches_or_measured_programs_running` : un programme mesuré qui tourne n'est pas
forcément un autre banc).

**La pression thermique** (`src/thermal.rs`, DEC-148) se lit là où le système la donne,
jamais supposée :

- **macOS** : le niveau que publie le système (`notifyutil -g
  com.apple.system.thermalpressurelevel`), de 0 (nominale) à 4. Rien ne change sur macOS :
  une lecture qui échoue ne donne pas de niveau, et la machine n'est pas au repos.
- **Linux et Android** : chaque zone de `/sys/class/thermal/thermal_zone<n>` que le
  système refroidit. **Une zone est retenue dès qu'un appareil de refroidissement est rattaché à
  l'un de ses points de déclenchement `passive`** (`trip_point_<k>_type`) : un fichier
  `cdev<m>_trip_point` de la zone, en lecture seule, contient ce numéro `k` (il vaut `-1`
  quand rien n'est rattaché ; Linux, `Documentation/driver-api/thermal/sysfs-api.rst`). Sa
  température (`temp`) est alors comparée au **plus bas de ses points `passive`, rattaché
  ou non** (`trip_point_<k>_temp`, en millièmes de degré), là où le système commence à
  ralentir la machine pour la refroidir : sur les puces ARM pilotées par le régulateur de
  puissance du noyau, le premier point `passive` met le régulateur en route et n'a pas
  d'appareil rattaché ; le suivant en a un. Une zone qui atteint son point met la machine sous pression :
  niveau 1 (le premier au-dessus de « nominale » sur l'échelle du réglage) ; aucune : 0.
  Une zone sans aucun rattachement ne refroidit rien : ses points sont des seuils d'alerte,
  comme ceux des zones `x86_pkg_temp` des processeurs Intel (que `thermald` règle),
  `int340x` ou `iwlwifi` ; elle est laissée
  de côté. `acpitz` et les zones de l'arbre matériel (ARM, Android, Chromebook, Snapdragon)
  rattachent les leurs ; leurs points sont souvent inscriptibles, ce qui ne dit donc rien.
  Un point sous le zéro absolu (Linux y écrit un point qu'il n'a pas) n'est pas lu. Chaque
  zone retenue est écrite dans `thermal_zones`, avec sa température ou « temperature not
  read ». Des zones sont retenues, mais aucune température ne se lit : la lecture **a
  échoué**, comme une lecture ratée sous macOS ; la machine n'est pas au repos (« the
  thermal pressure … could not be read »).
- **Windows et tout autre système**, et Linux ou Android sans aucune zone retenue :
  **non lue**.

Une pression non lue **ne compte pas comme « pas au repos »** : les conditions disent
pourquoi (`thermal_pressure_unread`, avec le système : « not read on windows: … »), le
résultat le redit dans `not_read`, une ligne le dit sur la sortie d'erreur, et le
lancement continue. Chaque relevé dit aussi comment il a lu la pression
(`thermal_pressure_read_with`). Des tests lisent un dossier `/sys` fait à la main, sur
tous les systèmes.

Un relevé de charge ne garde que le **nom** d'un programme, jamais le chemin de son exécutable :
aucun chemin de la machine n'entre dans un fichier versé (`/Applications/…`,
`/opt/homebrew/Cellar/<version>/…`, un dossier personnel) ; DEC-103 demande seulement de relever
les processus actifs. Les programmes les plus actifs s'écrivent `<%cpu> <nom>`, le nom étant
celui du paquet d'application `.app` le plus proche qui contient le programme (`Safari.app` ; le
paquet dit ce qu'est le programme, son exécutable peut porter un nom générique, `Electron`),
sinon le dernier élément du chemin (`WindowServer`). Les compilateurs, les autres bancs et les
programmes mesurés qui tournent s'écrivent `<numéro> <nom>`, le nom par lequel ils sont
reconnus : le dernier élément du chemin, jamais le paquet (`clang`, pas `Xcode.app`), dans le
résultat comme dans les messages de refus. Le test `a_program_is_named_without_its_path` le
tient. Les résultats versés avant ce changement (le 2026-11-19), dans `bench/resultats/P1/`, gardent les
chemins des programmes qu'ils ont relevés ; ils ne sont pas réécrits, la prochaine mesure les
écrit sans.

`machine_at_rest` n'est vrai que si la charge était sous la limite au départ, qu'aucun
compilateur ni Cargo n'a été vu avant ni après, que la charge d'après est sous la limite,
et que la pression thermique n'a pas dépassé `T3DD_BENCH_THERMAL_PRESSURE_LIMIT` (0,
nominale, par défaut) avant et après, lue les deux fois, ou dite non lue par un système qui
ne la donne pas ; un essai n'est jamais au repos.

La date du résultat (`date_utc`) et celle du dossier brut d'un lancement s'écrivent en
Rust, par une seule fonction (`rfc3339_utc`, `src/date.rs`) : en UTC, au format RFC 3339 à
la seconde (`2026-11-20T01:30:00Z`) ; le nom du dossier est la même date sans ses
séparateurs (`20261120T013000Z`). Aucun programme n'est lancé pour la lire (le programme
`date` n'existe pas sous Windows). L'outil de temps de build écrit la date de ses mesures par
la même fonction.

Les sorties brutes d'un lancement vont dans `bench/resultats/brut/<banc>/<date>/`, ignoré
par git (`Context::raw`).

## Un seul banc à la fois

- **Entre bancs de cette bibliothèque, et avec la série de `xtask`** : un fichier,
  `t3dd-bench.flock` dans le dossier temporaire que donne le système (`machine_lock()`, par
  `std::env::temp_dir()` : `TMPDIR` sous macOS et Linux ; sous macOS, sans `TMPDIR` (une session
  `ssh`), le dossier que le système donne à l'utilisateur, celui de sa session ; le dossier
  temporaire de l'utilisateur sous Windows), le même sur tous les systèmes, verrouillé par
  le système (`std::fs::File::try_lock`, stable depuis Rust 1.89). Deux lancements
  s'excluent quand ils voient le même dossier temporaire : ceux d'un même utilisateur,
  `TMPDIR` laissé tel que le système le pose. Le système le rend à la
  fin du processus, quelle qu'elle soit (Ctrl-C ou arrêt forcé compris) : aucun verrou
  laissé par un mort. Le numéro du processus qui le tient est écrit à côté, dans
  `t3dd-bench.flock.pid`, par `MachineLock::take`, la seule prise de ce verrou, que la mesure du
  temps de build de `xtask` emploie aussi, pour le message de refus : sous Windows, un fichier verrouillé
  ne se lit pas par une autre poignée. À la fin normale d'un lancement, ce fichier est
  retiré quand le verrou est rendu, tant que le verrou est encore tenu. Après un Ctrl-C ou
  un arrêt forcé, il reste jusqu'au lancement suivant, qui le réécrit dès qu'il prend le
  verrou ; il n'est lu que pour le message d'un refus, et un refus dans l'instant qui suit la
  prise du verrou peut encore lire l'ancien numéro. Le chemin du verrou n'est pas un réglage : deux bancs réglés sur des chemins différents
  ne s'excluraient plus. Seuls les tests en prennent un autre, à eux, pour ne jamais tenir
  la machine.

## Essai à blanc (`--trial`)

Il prouve qu'un banc tourne ; ce n'est pas une mesure. Il ne fait ni pause ni attente,
accepte un arbre modifié et un compilateur en cours (son résultat liste les changements de
l'arbre et les compilateurs vus), écrit `"trial": true`, et refuse d'écrire sous
`bench/resultats/` ailleurs que dans `brut/` (sortie 3, `trial_in_results`) ; sans `--output`, il écrit `trial.json` dans
le dossier brut de son lancement. Un autre banc ou un programme mesuré qui tourne le fait
refuser aussi.

## Réglages

| Variable | Défaut | Rôle |
|----------|--------|------|
| `T3DD_BENCH_LOAD_LIMIT_PERCENT` | `auto` | charge des autres programmes sous laquelle la mesure part, en % d'un cœur ; `auto` : la règle des niveaux de cœurs (400 % sur la machine de mesure du moment) ; un nombre donné : au moins 1 |
| `T3DD_BENCH_WAIT_LIMIT_SECONDS` | 600 | attente maximale ; passée, la mesure part et son résultat dit pourquoi la machine n'était pas au repos |
| `T3DD_BENCH_POLL_SECONDS` | 10 | pause entre deux lectures de la charge ; au moins 1 |
| `T3DD_BENCH_COOLDOWN_SECONDS` | 60 | pause après les builds, avant l'attente |
| `T3DD_BENCH_ALLOW_COMPILERS` | 0 | 1 : un compilateur ou Cargo qui tourne n'arrête pas la mesure (DEC-103) ; toute autre valeur est refusée |
| `T3DD_BENCH_COMPILERS` | `rustc,cargo,clippy-driver` | programmes qui arrêtent une mesure, sauf si permis |
| `T3DD_BENCH_TOOLS` | `xtask` | programmes qui arrêtent toujours un lancement : un autre banc |
| `T3DD_BENCH_LISTED_PROCESSES` | 7 | programmes les plus actifs écrits dans les conditions |
| `T3DD_BENCH_SAME_LEVEL_PERCENT` | 10 | écart, en %, sous lequel la valeur lue pour un cœur (capacité, fréquence la plus haute) le range dans le niveau de la plus haute ; 0 à 100 ; sert à la règle de la limite de charge, là où le système donne une valeur par cœur plutôt que son niveau (Linux, Android) |
| `T3DD_BENCH_CLOCK_STEP_CHANGES` | 1000 | changements de l'horloge lus pour son pas (`clock_step_ns`) ; de 1 à 1 000 000 ; lu par les bancs, jamais par une série |
| `T3DD_BENCH_NOISE_IQR_PERMILLE` | 2000 | facteur de la règle du bruit (`noise_iqrs`), en millièmes du plus grand écart interquartile ; de 1 à 100 000 ; lu une fois par processus d'un banc, jamais par une série |
| `T3DD_BENCH_THERMAL_PRESSURE_LIMIT` | 0 | plus haut niveau de pression thermique (0 nominal ; sous macOS `com.apple.system.thermalpressurelevel`, 0 à 4 ; sous Linux 1 quand une zone dont un point `passive` a un appareil de refroidissement rattaché atteint le plus bas de ses points `passive`) qu'une machine au repos peut montrer avant et après le lancement ; une lecture ratée (sous macOS, ou sous Linux quand aucune température d'une telle zone ne se lit) n'est jamais au repos ; une pression que le système ne donne pas (Windows, Linux sans telle zone) est dite non lue, et ne compte pas |

Ce sont les mêmes réglages que `dev.bench.*` de l'outillage (`SETTINGS` : la variable et la
clé de chacun), avec les mêmes défauts ; la série de `xtask` les reçoit par ses options
(`--load-limit-percent`, `--wait-limit-seconds`…, `docs/help/en/tools/workspace-tools.md`), sauf
la pause, qu'elle ne fait pas : aucun build ne précède son attente. L'attente et la pause
reprennent les défauts du script de P0, retiré. Pour mesurer tout de suite sur une machine
chargée : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` ; le résultat dit
alors `"machine_at_rest": false` et pourquoi.

Codes de sortie, le seul jeu de l'outillage : 0 mesuré ; 1 le banc a échoué, ou son
résultat est rangé en échec ; 2 ligne de commande ou réglage incompris ; 3 refusé, la
raison en fin de message (`machine_locked`, `compiler_running`, `tree_changed`,
`result_exists`, `trial_in_results`, `results_dir_seen_by_git`, `load_unreadable`, et
`build_directory_in_use` pour une mesure du temps de build :
`Reason`, une énumération dont la liste `Reason::ALL` s'écrit avec elle, par construction). Une charge
illisible est un refus (3), plus un statut à part.

## Ce qu'elle reprend du banc de P0

Les principes du script du banc de temps de build de P0 (`measure.sh`, retiré par le lot
`core-LT2` : sa logique est la série de `xtask`, qui s'appuie sur cette bibliothèque),
réécrits en Rust, pas son code : les refus (compilateur, arbre modifié), la lecture de la
charge par `ps` en locale C, l'attente avec limite, le relevé des conditions avant et
après, le masquage du dossier personnel. Ce qui diffère : le verrou est un verrou du
système (le script prenait un dossier, qui restait après un arrêt forcé ; ce dossier, que
la bibliothèque tenait pour l'exclure, n'existe plus) ; le résultat va dans
`bench/resultats/`.
