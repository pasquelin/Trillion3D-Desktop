# Shaders et pipelines — 3.11 La chaîne de compilation (EX-4, EX-5, EX-16, D10, D14) … 3.17 Hors du jeu : configurateurs, film, production virtuelle
Index : [Sommaire et validation](001-shaders-et-pipelines-sommaire-et-validation.md)

### 3.11 La chaîne de compilation (EX-4, EX-5, EX-16, D10, D14)

**Des processus lancés par l'outil commun du moteur, jamais attendus par un worker.** Lancer un
programme, arrêter tout ce qu'il a lancé, attendre sa fin sans sonder : le moteur l'a déjà écrit une
fois, dans `t3dd_process_transport` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `072-le-transport-d-un-fournisseur-de-commandes-par-processus` (archive), fusionné ; `kind = "tool"`, comme
`t3dd_shader_build`). Ce design **le reprend** (DEC-072) et n'écrit ni lancement, ni attente, ni arrêt :

- **l'arbre entier** : chaque compilateur (`slangc`, `cargo gpu`, `spirv-cross`, `spirv-val`, `metal`,
  `metal-tt`, l'outil SODB) part dans un groupe à lui sous Unix (`process_group(0)`), dans un objet de
  tâche sous Windows (`process-wrap`) ; à sa fin, à son échéance ou à une annulation, **tout l'arbre**
  reçoit le dernier signal (`kill_process_group`, `JobObjectHandle::terminate`) ; sans groupe ni tâche,
  rien n'est lancé (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `072-le-transport-d-un-fournisseur-de-commandes-par-processus` (archive), point 7) ;
- **la fin attendue sans sondage** : par l'attente sans récolte de la crate (`waitid` avec `EXITED` et
  `NOWAIT` sous Unix, l'attente de la poignée du chef sous Windows ; point 5), sur un fil d'attente
  dédié de la crate, jamais sur un worker de l'ordonnanceur ; la fin est remise au service par un
  réveil (`ServiceWaker`), et `BuildJob::advance` la lit au point de service suivant ;
- **les sorties dans des fichiers** créés par `File::create_new` (aucun tube : aucun programme n'attend
  qu'on le lise, et aucun tenant hérité ne retient une fin, la course de macOS du point 1 (c)) ;
- **une échéance par travail** (`shader_build.job.deadline_ms`) : un compilateur qui pend est arrêté
  avec tout son arbre à son échéance, le travail échoue en le disant (`shader_build.job_timed_out`,
  avec le réglage qui l'a fixée), les autres travaux continuent. Essai
  `hung_compiler_tree_stopped_at_deadline` : un faux compilateur qui lance un enfant puis dort ; à
  l'échéance, que l'essai fait passer lui-même quand les compilateurs dorment (issue 121), ni lui ni son enfant ne vivent, l'issue est `TimedOut`, aucun worker n'a été tenu.

**Ce que la surface publique de la crate n'offre pas encore, et qui se demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.**
L'ancien texte `072-le-transport-d-un-fournisseur-de-commandes-par-processus` (archive) n'ouvre que deux choses : le transport d'un **fournisseur de commandes**
(`ChildTransport`, qui implémente `ProviderTransport` : il lance `<programme> call <nom> --args …` et lit
une enveloppe) et l'attente sans récolte (`wait_for_end_unreaped`) ; l'arbre, les fils et l'échéance
sont privés. Un compilateur n'est pas un fournisseur de commandes : il a ses propres arguments, et
plusieurs tournent ensemble. **Demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (§13.6) : ouvrir dans `t3dd_process_transport`,
sous une option `runs`, une surface de **lancements ponctuels** (`ToolRuns`, esquissée au §4), qui
reprend **les mêmes** modules privés de l'arbre et de l'attente (aucune seconde écriture) : lancer un
programme quelconque avec ses arguments, dans un dossier, ses deux sorties dans deux fichiers ; au plus
`max_in_flight` à la fois (au-delà, refus `Busy`, aussitôt, sans attente) ; un fil d'attente par
lancement en vol, né à la demande et gardé endormi ensuite ; échéance, annulation, arrêt de l'arbre et
récolte comme pour un appel ; la fin remise par `ServiceWaker`, lue par `take_ended`. Un réveil peut
lâcher la dernière référence de `ToolRuns` : la destruction, jouée alors sur le fil des fins, ne
l'attend pas, et ce fil finit seul après le réveil. Sous Unix, la destruction arrête et récolte d'abord elle-même
les lancements en vol ; sous Windows, elle demande leur arrêt et ce fil attend leur fin (issue 122, essai
`a_wake_may_let_go_of_the_last_handle`). Rien n'est
retiré de `001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`. Le nombre de lancements vivants est borné par `shader_build.max_processes`
(défaut au §9). C'est aussi la réponse de DEC-083 : aucune bibliothèque C++ liée, aucun `unsafe` chez
nous (la crate n'en a pas : `rustix` et `process-wrap` offrent des fonctions sûres), et un compilateur
qui plante fait échouer un travail, pas l'éditeur.

**Clé d'un travail (EX-4)** : un `t3dd_collections::ContentHash`, fait en morceaux par
`ContentHasher` sans allocation, de la fermeture des sources (chaque module importé, ses octets),
de l'entrée, de l'étage, de la cible et du profil, des options, des valeurs d'axes développées, de
l'identité du compilateur (empreinte de l'exécutable, version) et de la version de notre format.
Aucune date, aucun chemin absolu. **Cache des travaux (EX-5)** : dossier adressé par contenu
(`shader_build.job_cache.dir`, plus un dossier partagé en lecture en option). **Indépendance de
l'ordre** : le paquet est assemblé dans l'ordre des clés (`same_sources_same_package_bytes`, travaux
lancés dans deux ordres).

**Mêmes octets par les vrais compilateurs (EX-4, demande 324).** `slangc -target metallib` tire au sort
le nom de ses fichiers de travail. La bibliothèque Metal garde ces noms dans trois cas : les informations
de débogage (le profil de développement les demande), Metal 4.0, une constante de spécialisation. Aucune
option de `slangc` ne les fixe. La chaîne par défaut écrit donc le texte Metal avec `slangc`, puis le
compile avec `metal`, sous des noms fixes (chaîne 2 de §3.3). Avec les informations de débogage, `metal` reçoit
`-fdebug-prefix-map` et `-fdebug-compilation-dir` : la bibliothèque ne garde ni le dossier de travail, ni
celui du module du moteur. `slangc -g` garde dans le module SPIR-V le chemin des sources, celui de
`slangc` et ses arguments, sans option pour les changer : la construction y écrit chaque dossier par un
nom fixe (`work`, `engine`, `shaders`, `tools`). Essais : `a_module_names_no_folder_of_the_machine`, et avec les compilateurs de la machine :
`same_sources_same_bytes_by_the_compilers_of_the_machine`. Les shaders d'essai scellés
(`dev.test_shaders.generate`) passent par la même chaîne, écrite une seule fois (`metal_chain`).

**Validation** : `spirv-val` ; validateur interne de DXC, désormais toujours employé
([NuGet, à partir de 1.9.2602 ; dernière lue : 1.10.2611](https://www.nuget.org/packages/microsoft.direct3d.dxc)) ;
bibliothèque Metal compilée par l'outil d'Apple.

**Signature, clé, recherche de `slangc` : une seule écriture, partagée avec l'outillage (G1, G2, M2).**
L'outillage du dépôt scelle déjà les shaders d'essai (`dev.test_shaders.generate`, `008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md` et `008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md`, dans `xtask/src/test_shaders.rs`) : il tire la clé de développement de la
machine, écrit la table, signe, lit `// t3dd-needs:` et cherche `slangc`. Ce design ne réécrit rien de
cela : **`shader-build-L1` déplace ces écritures dans `t3dd_shader_build`, sous son option `signing`, et
l'outillage les appelle** ; la forme de la table va, elle, dans `t3dd_shader_package`, sous son option
`write` (§3.10).

| Ce qui est partagé | Où il vit après `shader-build-L1` | D'où il vient | Ce qu'il fait |
|--------------------|-----------------------------------|---------------|---------------|
| la clé de développement de la machine | `t3dd_shader_build::signing::machine_key`, `development_public_key` | `machine_key`, `development_public_key`, `seed_path`, `read_seed`, `publish_seed` et leurs aides de `xtask/src/test_shaders.rs` | lit, ou tire une fois, la graine `t3dd/dev-shader-key/seed` sous le dossier de données de la personne (`os.user_data_dir`, `t3dd_user_folders`) ; `create_new` puis lien dur, droits `0700` et `0600`, refus d'une clé aux droits larges : **le même comportement** que `008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md` point 3 et `008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md` points 2 et 13 ; seul le type d'erreur change (`SigningError`, au lieu de l'erreur de l'outillage) |
| la signature | `t3dd_shader_build::signing::sign` | `sign` de l'outillage | Ed25519 de `ed25519-compact`, sans bruit (RFC 8032) |
| la forme de la table | `t3dd_gpu_words::write_seal_table` (option `write`), version de la forme : constante privée du module `seal` | l'outillage (`xtask`) l'appelle | §3.10 ; refus par `Err` avec le compte |
| la lecture de `// t3dd-needs:` | `t3dd_shader_build::signing::needs_of` | `needs_of` de l'outillage | §3.4 |
| la recherche de `slangc` | `t3dd_shader_build::signing::find_slangc`, `SLANGC_VARIABLE` | `find_slangc`, `SLANGC_VARIABLE` de l'outillage | **un seul ordre** : le réglage de l'appelant (`dev.test_shaders.slangc` pour l'outillage, `shader_build.tools.slangc` pour l'outil : la fonction reçoit sa valeur et son nom), puis la variable `T3DD_SLANGC`, puis le chemin du système ; un chemin relatif se lit depuis la racine du dépôt ; un chemin nommé qui n'est pas un fichier est une erreur, seul un `slangc` que rien ne nomme et que le chemin n'a pas est une raison de ne rien compiler |
| la lecture de la version de `slangc` | `t3dd_shader_build::signing::slangc_version_of(output)`, `version_numbers`, `VERSION_NUMBERS` : **la lecture seule**, une fonction pure sur la sortie de `slangc -v` (sa première ligne non vide, sur l'une ou l'autre sortie) | la part « lecture » de `slangc_version` et `version_numbers` de l'outillage | **le lancement de `slangc -v` n'est pas partagé** : dans l'outil, il passe par `ToolRuns` comme tout compilateur (échéance, arbre arrêté, fin sans sondage) ; dans l'outillage, il reste à son lancement à lui (`xtask/src/process.rs`, celui qui lance déjà `slangc` pour compiler), hors de toute image, dans un processus d'outillage. Ainsi l'option `signing` ne lance aucun processus et ne tire pas `ToolRuns` dans l'outillage |
| la recherche d'un programme dans le chemin du système | `t3dd_process_transport::programs_on_path` (demande à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13.6, lot `core-lancements-ponctuels`) | `programs_on_path` de `xtask/src/commands/check.rs`, qui y cherche aussi `bash` (`script_shell`) | une seule écriture, que l'outillage et l'outil appellent ; **c'est `core-lancements-ponctuels` qui la déplace**, qui touche `check.rs`, et qui fait de `t3dd_process_transport` une dépendance de l'outillage **pour toutes les cibles** (elle ne l'est aujourd'hui que sous `cfg(unix)`, alors que `script_shell` cherche `bash` aussi sous Windows) |

**Ce que l'outillage garde** : ses réglages, la liste des sources, le lancement de `slangc` (vers
`metallib`, et `-v`), l'empreinte `made-from`, le verrou, la mise en place, `shell_exports` et sa
citation pour un shell (`bench_runner::quote`, la seule citation du dépôt, dans
`bench/shared/src/lib.rs`, que rien ne déplace), et **la forme en dossier du paquet d'essai**
(`<nom>.metallib` par source, `table`, `signature`, `made-from`, `008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md` point 5), **inchangée** :
les essais scellés de `metal-pont-dessin` (et de `metal-dessin`) la lisent par `T3DD_TEST_SHADERS`, et
rien ne les oblige à lire le format `rkyv`. **Les fichiers de l'outillage que touche `shader-build-L1`** :
`xtask/src/test_shaders.rs` (les fonctions déplacées remplacées par des appels), `xtask/Cargo.toml`
(`t3dd_shader_build` avec `default-features = false, features = ["signing"]`, `t3dd_shader_package`
avec `features = ["write"]` ; la ligne `ed25519-compact` de l'outillage retirée, la dépendance passant
par `t3dd_shader_build`) et `Cargo.lock` ; **pas** `xtask/src/commands/check.rs`, qui est à
`core-lancements-ponctuels`. `xtask/Cargo.toml` et `Cargo.lock` sont touchés par les deux lots, l'un
après l'autre (`core-lancements-ponctuels` d'abord), chacun par exception dite à son départ.
`xtask/src/test_shaders.rs` garde, sous les mêmes noms et les mêmes signatures, **de fines enveloppes
qui traduisent `SigningError` en erreur de l'outillage** (`machine_key`, `development_public_key`,
`SLANGC_VARIABLE`, `version_numbers`, `VERSION_NUMBERS`, et `hex`, qui reste une fonction de l'outillage
sur `t3dd_base::write_hex`) : `xtask/src/shipped_build.rs` et `xtask/src/commands/test_shaders.rs` ne
changent pas. Les essais de l'outillage (`seal_*`, `shipped_build_refuses_the_development_key`) y
restent et doivent passer sans changement : c'est la preuve que le comportement n'a pas bougé. Les deux
crates ajoutent les essais propres à ce qu'elles reçoivent (`machine_key_is_the_one_of_the_tooling`
dans `t3dd_shader_build`, `signed_table_form_is_unchanged` dans `t3dd_shader_package`, §12).

**Qui tient la clé privée.** Seuls trois processus prennent l'option `signing` : **l'outil `t3dd`**
(préparation d'un jeu), **le service du rechargement** (`shader_build.service.run`, §3.12) et
**l'outillage**. **L'éditeur prend `t3dd_shader_build` sans `signing`** : il lit l'état, les variantes
et les budgets, et **toute compilation qu'il demande** (`shader_build.run`, `shader_build.check`, un
rechargement) **tourne dans le processus du service**, à part (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.14 : « le service de
compilation, un processus à part qui détient la clé de développement »). Le domaine `shader_build` de
l'éditeur est servi par ce processus comme un fournisseur de commandes, par le transport commun
(`t3dd_process_transport`, `ChildTransport`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `072-le-transport-d-un-fournisseur-de-commandes-par-processus` (archive)) ; si le service ne tourne pas, la
commande le lance d'abord (`shader_build.service.run`). La clé privée n'entre jamais dans le processus
de l'éditeur, et un compilateur qui plante n'emporte que le service.

**Quelle clé signe.** Profil de développement : **la clé de la machine**, celle de l'outillage, la même
paire (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont` (archive) ligne 16 (b)). Profil de livraison : la graine que nomme le réglage
`shader_build.key.release_seed` (un fichier de la machine de préparation, jamais dans le dépôt, mêmes
droits exigés) ; vide, une préparation de livraison est refusée (`shader_build.release_key_missing`),
jamais signée par la clé de développement. `BuildRequest` ne porte aucun chemin de clé : la clé suit le
profil. `dev.shipped_build.check` refuse déjà un jeu livré qui ferait confiance à la clé de
développement (`008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md` point 7). **`shader_build.key.create`** (§9) lit ou tire la clé de la
machine par `machine_key`, la même fonction que l'outillage : jamais une seconde graine, jamais un
remplacement.

**Qui pose `T3DD_GPU_SHADER_TRUST_KEY` pour lancer l'éditeur ou un exemple (M-3, forme (a)).**
L'outillage, par **une commande neuve, `dev.program.launch`**, qui lance elle-même
`cargo run -p <paquet> [args]` avec la clé publique de la machine **dans l'environnement de l'enfant
seul** (`std::process::Command::env`, qui « inserts or updates an explicit environment variable
mapping » pour le processus lancé, sans toucher celui de l'appelant : [Rust,
`Command::env`](https://doc.rust-lang.org/std/process/struct.Command.html#method.env)). Elle prend **la
même clé** que `tools/check.sh`, par **la même fonction** qui lit ou tire la graine (`machine_key`,
option `signing`). Elle **ne compile aucun shader d'essai**, n'a besoin ni d'`eval` ni d'`export`, et
marche à l'identique sous macOS, Linux et Windows. Esquisse de sa ligne de la table des commandes de
l'outillage : arguments `package` (texte, un paquet du dépôt qui a un exécutable), `args` (liste,
transmise telle quelle), `profile` (`dev` au défaut ; `release` refusé, `dev.program.release_refused` :
un livré ne fait jamais confiance à la clé de développement) ; résultat : le statut de fin de l'enfant,
la clé publique posée ; classe `external` (elle lance un programme) ; destructrice : non ; codes
`dev.program.key_unreadable` (la graine refusée, comme pour le sceau), `dev.program.launch_failed`.
L'enfant tourne au premier plan, ses sorties sur celles de la commande ; un arrêt de la commande
l'arrête avec son arbre, par `t3dd_process_transport`. Rien n'entre dans `.cargo/config.toml` (la clé y
serait donnée aussi au livré) ; comme la clé est celle des étapes de `tools/check.sh`, un lancement
après le contrôle ne reconstruit pas la frontière (`008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md` point 8). Sans elle, un `cargo run`
nu ne crée aucun pipeline et le dit (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont` (archive) ligne 16 (b)). Le service du rechargement
signe par la même clé : l'éditeur ainsi lancé accepte ses paquets. **État de l'art du choix** : c'est
la pratique des chaînes qui signent en développement. Android Studio, à la première exécution,
« automatically creates the debug keystore and certificate in `$HOME/.android/debug.keystore` », signe
de lui-même chaque build de débogage avec ce certificat propre à la machine, et ce certificat « is
insecure by design », refusé des magasins ([Android, *Sign your app*](https://developer.android.com/studio/publish/app-signing),
lu le 2026-12-14) : une clé par machine, tirée une fois, posée par l'outil qui lance, jamais livrée ;
Apple fait de même avec un certificat de développement par machine (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md)
point 11). Notre forme ajoute ce qu'aucune des deux ne dit : la clé n'est jamais dans un fichier de
configuration du projet ni dans l'environnement du terminal, seulement dans celui du programme lancé.
**Demandes** (§13.6) : à `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, la commande et le remplacement de la phrase de `008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`
point 8 ; à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, une note jumelle à son ancien texte `061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont` (archive) ligne 16 (b).

**Ce que Slang offre de plus, à mesurer** : la spécialisation à l'édition de liens et les modules
précompilés retirent l'analyse répétée des modules communs ; le guide de Slang les présente
([dépôt de Slang](https://github.com/shader-slang/slang/blob/master/docs/user-guide/10-link-time-specialization.md))
et sa page de maturité les classe « expérimentaux » : `bench/shader-compilation` les essaie.

**Règle de bascule vers la bibliothèque de Slang (DEC-311, DEC-130 ; la voie la plus rapide l'emporte).** `04-stack-imposee.md`
nomme la liaison `shader-slang` 0.1 ; ce design lance `slangc` (écart au §13.1). La voie la plus
rapide au-delà du bruit est prise : si `bench/shader-compilation` montre la bibliothèque en processus
plus rapide au-delà du bruit (temps de préparation, ou latence du rechargement), elle est prise, par
une crate-frontière dédiée, **dans le seul processus du service de compilation et de l'outil**, jamais
dans l'éditeur ni le jeu ; l'isolation est pesée : un plantage du compilateur n'emporte alors que ce
processus. Sinon le lancement reste.

### 3.12 Le rechargement à chaud (EX-9, EX-17, T-EDI-11, T-GPU-13, D10)

Le **service de compilation** (`shader_build.service.run`) tourne dans son propre processus, signe
par la clé de développement de la machine (lue par `machine_key`, §3.11), et **surveille** les sources
de la fermeture des shaders chargés par
**`notify` 9.0.0** (CC0-1.0, chaîne contrôlée au §10, téléchargement permis par DEC-317) : FSEvents sous
macOS (option par défaut `macos_fsevent`), inotify sous Linux, `ReadDirectoryChangesW` sous Windows.
**Pourquoi pas la relève des dates toutes les 100 ms** (le choix du premier brouillon) : la relève
coûte même quand rien ne change (D16), et elle ajoute en moyenne une demi-période, 50 ms, au délai
« enregistré → pipeline prêt » dont le banc vise une médiane de 250 ms ; la surveillance du système ne
coûte rien au repos et prévient en quelques millisecondes. **Comment il est employé**, sur les conseils
de sa documentation ([docs.rs, notify 9.0.0](https://docs.rs/notify/9.0.0/notify/)) : on surveille le
**dossier parent** de chaque source, sans descendre (`RecursiveMode::NonRecursive`), et l'on filtre par
chemin, parce qu'un éditeur qui **remplace** le fichier à l'enregistrement (écrire à côté, puis
renommer) ferait perdre la surveillance d'un fichier seul sous inotify ; un événement n'est qu'un
indice : le service relit l'empreinte du fichier (`ContentHash`) et ne recompile que si elle a changé ; les
événements d'un même fichier arrivés en moins de `shader_build.service.settle_ms` sont fondus en un.
Le gestionnaire de `notify` ne fait que déposer le chemin dans une file bornée et réveiller le service
(aucun travail sur le fil de `notify`). **Repli** : sur un disque réseau, où « les systèmes de fichiers
montés comme NFS peuvent n'émettre aucun événement » (même page), la surveillance native échoue ou se
tait ; le service le dit (`shader_build.service.watch_fallback`) et passe au `PollWatcher` de `notify`,
à la période `shader_build.service.fallback_poll_ms`, avec comparaison des contenus. **La surveillance
générale** de P4 (`docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md`, T-IO-11) est invitée à reprendre la même bibliothèque, et ce
service passera alors par elle (§13.6, une seule écriture).
À un changement : recompilation des seuls points d'entrée touchés, paquet d'un artefact signé, écrit
dans le dossier de développement, puis `shader.package.reload` envoyé au jeu ou à l'éditeur par le
lien. Côté jeu, `shader` crée le nouveau pipeline en fond et le **substitue sous le même
`PipelineId`** quand il est prêt (G-S1). **Sous Vulkan**, quand `VK_EXT_shader_object` est lu, le
rechargement passe par des **objets de shader** (`shader.reload.vulkan_shader_objects`, défaut `auto`)
: plus de pipeline à créer pour itérer ; c'est l'usage que T-GPU-13 leur réserve. Une erreur ne
remplace rien : `shader.reload.failed` porte fichier, ligne, message. Aucun service dans un jeu livré
(EX-17). Le temps d'image de l'éditeur pendant N compilations est mesuré (`bench/shader-rechargement`).

### 3.13 Compteurs, événements (EX-10)

Par appareil : pipelines demandés, prêts, en échec, par besoin (`ForLoad`, `Ahead`, `Reconfigure`,
`OnDemand`) et, sous la lecture (a) de la question 1 seulement, par cause de `gpu` (`load`, `ahead`,
`reconfigure`, `on_demand`, `reload`, G-S4) ; créés après le chargement (le compteur de `gpu`, relu) ;
cas imprévus distincts et usages en repli ; dépôts perdus ;
passes sautées ; durée de création (p50, p99, max) ; progression de la porte ; statistiques par
variante (§3.6). Lus par `shader.stats.read` en JSON.

### 3.14 Les premiers programmes demandés au moteur

Chacun vit dans la crate de son propriétaire (sources, manifeste, structures générées) :

| Programme | Propriétaire | Variantes |
|-----------|-------------|-----------|
| passe finale de la fenêtre | `t3dd_screen_pass` (`present-passe-finale`, puis `presentation-L4` pour `compose` ; PF.3 de la présentation, 2026-12-21, validée) | une par profil de sortie (`sdr`, `extended_linear`, `hdr10_pq`, `hlg`) : axe `program` |
| noyau du verrou de la caméra | `t3dd_present` | une |
| instances et courbes de l'interface, sa part de la passe finale | `t3dd_ui_draw` (`ui-dessin-carte`) | une par forme de cibles (état du pipeline, pas un axe), ou une seule avec cibles flexibles sous Metal 4 |
| noyaux communs | `t3dd_gpu_kernels` (`noyaux-L1`) | selon leur design |
| noyau de durée réglée de `cadence-under-load` | crate des mires, marque `development` | une |
| triangle de l'exemple | `examples/p2-fenetre` (`exemple-L3`) | une |
| matière neutre par famille de géométrie et par passe | `t3dd_renderer` (P3) | selon `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` |

`t3dd_gpu_kernels` porte ses sources et ses structures générées ; ses artefacts viennent du paquet du
moteur (aucun script de build) : précision demandée à `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15.

**La passe de copie de `present` n'a pas de shader.** S1 demande de « compiler au chargement les
variantes de la passe de copie de `present` » ; cette passe est une **commande de copie** de la couche
GPU (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `018-l-accord-a-la-forme-de-la-surface-de-gpu` (archive), la copie rangée par la réalisation, `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous` (archive)) :
aucun pipeline, rien à préparer. Ce que `present` dessine avec un shader, c'est sa passe finale
composée (première ligne du tableau), préparée à la porte comme tout pipeline.

### 3.15 Pipelines en morceaux (T-GPU-13)

Là où la capacité est lue, une recette se compile en deux morceaux (avant rastérisation, fragment).
Au chargement, des recettes qui partagent un morceau ne le compilent qu'une fois ; avec
`fast_link`, un cas imprévu se lie sans compiler de code. Vulkan : la liaison rapide doit coûter à peu
près l'enregistrement d'une commande quand `graphicsPipelineLibraryFastLinking` est vrai
([proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_graphics_pipeline_library.html)) ;
le pipeline du chargement est lié **optimisé**. Direct3D 12 : programmes partiels, seul le mélange se
lie tard, les formats de cibles sont dans le morceau fragment
([spécification](https://microsoft.github.io/DirectX-Specs/d3d/PartialGraphicsPrograms.html),
[billet du 2026-05-27](https://devblogs.microsoft.com/directx/partial-graphics-programs/)) ; AMD RX
7000 et 9000, les autres fabricants « dans un pilote à venir » ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` les dit « annoncés, non
établis » : demande de mise à jour de sa capacité (G-S7). Metal 4 : pipeline non spécialisé puis
spécialisé, correspondance des sorties des attachements
([Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)).
`shader.pieces.mode` (`auto`, `whole`, `pieces`) ; B-GPU-7 décide `auto` au-delà du bruit (DEC-130).

### 3.16 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Tout se lit au démarrage. **Deux cœurs** : sous Vulkan et Direct3D 12, la porte prépare sur le seul
worker de service (sur deux si l'amendement demandé à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` est un jour écrit) ; sous
Metal 4 et Metal 3 chaque création est un travail indivisible de la largeur de préparation, et le système répartit en plus l'intérieur de chaque compilation ; les archives et le cache du pilote y pèsent le plus ; le temps à froid à un
worker est publié. **PC de seize cœurs d'un seul niveau** : sans l'amendement, un seul worker de
service crée sous Vulkan et Direct3D 12 (publié par le banc à un worker) ; avec lui, seize pendant
l'écran de chargement. **Grosse
machine** : la préparation monte avec les workers ; chaque appareil a son jeu de pipelines,
l'inventaire est commun ; le second GPU ne prépare que ce qui tourne chez lui. **Écran à haute
cadence** : aucune création en jeu au défaut ; sous la lecture (a), les créations d'avance sont
bornées par seconde.

### 3.17 Hors du jeu : configurateurs, film, production virtuelle

| Usage | Ce qui change | Politiques par défaut de l'hôte ou du profil |
|-------|---------------|----------------------------------------------|
| **Configurateur** (voitures, meubles, architecture) | toutes les options du catalogue sont connues : **toutes leurs variantes entrent dans l'inventaire** et dans la porte de chargement ; un choix de l'utilisateur ne crée jamais de pipeline | `after_load.policy = never` ; tout le catalogue à la porte ; sous la lecture (a) de la question 1, `after_load.creations = ahead` pour un catalogue trop grand, découpé par gamme |
| **Film et rendu hors temps réel** (rendu image par image vers des fichiers) | la régularité ne compte pas, la qualité si : une image ne doit jamais sortir en repli | `after_load.policy = wait_offline` : la sortie attend la variante spécialisée avant de rendre une image ; permis seulement quand l'horloge de la sortie est hors temps réel (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, source d'horloge extérieure) ; refusé sinon (`shader.policy_needs_offline_clock`) |
| **Production virtuelle** (écrans LED, caméra suivie, en direct) | une saccade est visible à l'écran du plateau : même exigence que le jeu | `never` ; les reconfigurations préparées hors du direct par `shader.prepare.run` ; toute variante d'une scène de tournage dans l'inventaire |


#### Règles de réalisation

Chaque règle porte un identifiant stable `Rk.n`, cité par les autres parties.

**R3.14** **Les compteurs** (`ShaderCounts`, `shader.stats.read`) : paquets chargés et refusés, pipelines créés, prêts, échoués, demandes servies par un pipeline fait, demandes imprévues, créations refusées après le chargement, tables construites, dépôts perdus. Le manuel est écrit dans `docs/help/en/rendering/shaders.md` (DEC-309) ; sa ligne dans `docs/help/en/README.md` est écrite, accordée (R3.16). Les compteurs du §3.13 au complet sont au R3.28 (c).

**R4.3** **Ce que `shader.trim` rend** (décision de l'agent qui conduit, relecture complète, tour 1) : les seules variantes spécialisées sans propriétaire, leur création finie, qu'aucune entrée de l'inventaire d'un paquet chargé ne nomme ; un pipeline préparé pour une recette chargée est « demandé par un contenu » même sans propriétaire, et les replis d'une recette chargée (sa variante à branchements, sa matière neutre) restent. **Un pipeline oublié** (trim, déchargement d'un paquet) n'est rendu à la couche qu'après la publication d'une table des variantes qui ne le nomme plus (chaque construction porte un numéro ; un oubli note celui de la construction suivante) : aucune table qu'une passe lit ne nomme un pipeline rendu ; un pipeline encore en création l'est à sa fin. `shader.trim` dit donc combien il en **oublie** (`forgotten`), non combien la couche en a repris. Un pipeline oublié encore tenu comme repli attend, sans échéance, que la couche reprenne un pipeline : elle réveille alors les veilleurs des fins (§15.79 de `010-carte-graphique/001-gpu-sommaire-et-validation.md`), et le point de service suivant le rend.

**R6.6** **Le choix de la chaîne vers Metal** (§3.3) tient dans un seul fichier, `metal_chain.rs` : `MetalRoute` nomme les trois chaînes admises. Le banc `bench/shaders-chaines-metal` mesure leur vitesse sur la carte et applique la règle écrite dans son `README.md`. À vitesse égale, la chaîne par défaut gagne, car elle redonne les mêmes octets (EX-4). Après le choix, les chaînes perdantes, leurs arguments, leurs outils et `MetalRoute` quittent la crate, et le banc aussi. La chaîne par SPIR-V refuse un shader qui lit une texture : la table de Metal n'a pas de forme en SPIR-V.

**R6.7** **La clé d'un travail** porte : le texte de la source et de tout ce qu'elle inclut, les outils et leur version, les arguments sans chemin de la machine. Un fichier inclus se nomme entre guillemets, un module importé finit par `;` : une macro à leur place est refusée, avec sa ligne. Un `slangc` d'une autre version que `shader_build.slang_version` est refusé. Un programme de développement garde des chemins absolus pour le débogueur : ses octets ne se comparent pas entre deux arbres.

**R6.8** **Le scellé des essais** (`dev.test_shaders`) donne à `slangc` le dossier de `t3dd_binding.slang`. Son empreinte couvre la source et tout ce qu'elle inclut : un fichier inclus qui change refait le paquet. Il suit le mode que le `manifest.toml` posé à côté de la source demande : une seule entrée `precise` rend toute la source `precise`. Sans manifeste, le mode est `fast`. Le mode entre dans l'empreinte du paquet.

**R6.9** **Dépendances de `t3dd_shader_build`** (§10) : `toml_edit` lit les manifestes, `t3dd_gpu` juge le nom d'une capacité, `t3dd_user_folders` donne le dossier du cache et celui de la clé. Les trois sont déjà dans l'espace de travail.
