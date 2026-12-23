# jeu livré — 3.1 à 3.12 : crates, commande de production, sorties, niveaux, profils, disposition
Index : [jeu livré](025-jeu-livre-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```
 Outil (programme t3dd, éditeur)                         Jeu livré (chez le joueur)
 ───────────────────────────────                         ──────────────────────────
 project.bundle.run {target, output, level}              <exécutable>  ──relance──▶  <exécutable> --t3dd-crash-monitor
   │  t3dd_bundle : plan → étapes (travail job.*)          │ façade (core.md §3.7)          (veilleur : minidump,
   ├─ compile   : cargo, profil game-release               │  ├ module crash  ──canal──▶     rapport, accord, envoi)
   ├─ cook      : cook.release → .control → .seal (018)    │  ├ module update (si pris)
   ├─ stage     : liste des fichiers livrés                │  └ streaming : manifeste, montage paresseux (017)
   ├─ symbols   : séparer, magasin par version             │
   ├─ assemble  : .app / dossier / APK / IPA               contenu : <jeu>/content/*.t3c, game.t3dm (018)
   ├─ sign      : niveau test | check | production          données : <dossier des données>/<data_folder>/ (§3.40)
   ├─ verify    : règles du livré, contrôles locaux
   ├─ notarize, staple (Apple, niveau production)
   └─ archive   : image disque, zip, tar.zst, dossier de boutique
 project.patch.generate : parties de correctif, fusion (partie 028)
 project.crash.read     : rapport + magasin de symboles → texte lisible (partie 030)
```

Deux règles tiennent l'ensemble :

1. **L'outil ne vit jamais dans le jeu.** `t3dd_bundle` est lié par l'outil `t3dd` et par l'éditeur, jamais
   par un jeu (`dev.crate_graph.check` le refuse, comme pour `t3dd_project`).
2. **Le jeu ne porte que ce qu'il emploie.** `crash` et `update` sont des modules au choix (DEC-101) ;
   absents, ils ne sont ni compilés ni liés.

### 3.2 Les crates

| Crate | Couche | Sorte | Rôle | Dépend de |
|-------|-------:|-------|------|-----------|
| `t3dd_bundle` (existe, vide) | 5 | outil | commande de production, assemblage par plateforme, fiche d'identité Apple, signature, notarisation, symboles, parties de correctif, lecture des rapports | `t3dd_base`, `t3dd_collections`, `t3dd_command`, `t3dd_settings`, `t3dd_project`, `t3dd_project_settings`, `t3dd_process_transport`, `t3dd_user_folders`, `t3dd_asset` (écrivain de table, D-8), `t3dd_zstd_c_bridge` (option `encode`), tierces du §10 |
| `t3dd_crash` (neuve) | 4 | module `crash` | gestionnaire de plantage (par la frontière), processus veilleur, minidump nettoyé, rapport lisible, accord, envoi ; **aucun `unsafe`** | `t3dd_base`, `t3dd_journal`, `t3dd_settings`, `t3dd_command` (dont `persist`), `t3dd_module`, `t3dd_user_folders`, `t3dd_io` (connecteur HTTPS, D-2, option `send`), `t3dd_crash_bridge`, `minidumper`, `minidump-writer` |
| `t3dd_crash_bridge` (neuve, crate-frontière, toutes plateformes) | 4 | frontière | tout ce qui demande `unsafe` dans la capture d'un plantage : pose du gestionnaire (`crash_handler::make_crash_event`, fonction `unsafe`), filtre d'exception de Windows ARM64, écriture de repli dans le contexte du signal, copie de la pile du fil fautif, lecture « débogueur attaché », `MiniDumpWriteDump` appelé par le veilleur sous Windows ARM64 | `crash-handler`, `libc`, `windows` (clé de l'espace de travail) |
| `t3dd_update` (neuve) | 4 | module `update` | client de notre canal : manifeste neuf, installation par 017, échange atomique, correctif de l'exécutable | `t3dd_base`, `t3dd_settings`, `t3dd_command`, `t3dd_module`, `t3dd_io`, `t3dd_streaming` (plan d'installation d'avance), `t3dd_asset` (lecture du manifeste), `t3dd_user_folders`, `t3dd_zstd_c_bridge` |

Modules de `t3dd_bundle` (un fichier ou un dossier chacun ; noms des fichiers au §14 de la partie 031) :

| Module | Contenu |
|--------|---------|
| `plan` | `BundleRequest`, `BundlePlan`, la résolution des réglages, la liste des étapes et leur graphe |
| `steps` | une étape par fichier : `compile`, `cook`, `stage`, `symbols`, `assemble`, `sign`, `verify`, `notarize`, `staple`, `archive` ; le trait `BundleStep` |
| `fingerprint` | l'empreinte d'entrée de chaque étape et le fichier d'état `steps.json` |
| `cargo` | l'appel de Cargo : profil, cible, options du jeu, préfixes de chemins, niveau de processeur |
| `apple` | `.app`, fiche d'identité (`facts`), droits (`entitlements`), `lipo`, `codesign`, `notarytool`, `stapler`, `syspolicy_check`, `hdiutil` |
| `windows` | dossier, ressources de l'exécutable (`.res` écrit par nous), `signtool` (deux voies) |
| `linux` | dossier, fichier `.desktop`, conteneur du SDK de Steam Runtime, archive `tar.zst`, signature détachée |
| `android` | APK et AAB écrits par nous (`zip`), alignement, `apksigner`, `bundletool` |
| `ios` | `.app` d'iOS, profil d'approvisionnement, `codesign`, IPA |
| `console` | le trait `BundlePlatform` que les dépôts privés des consoles réalisent (DEC-148) |
| `symbols` | séparation, `dump_syms`, magasin, contrôles du binaire |
| `patch` | parties de correctif, fusion, correctif de l'exécutable (partie 028) |
| `crash_read` | lecture d'un rapport avec les symboles (`project.crash.read`) |
| `commands`, `settings`, `codes` | surface de commande, réglages, codes d'erreur |

### 3.3 Module au choix ou socle (DEC-101)

| Élément | Nature | Pris par défaut dans un projet neuf ? | Absent | Pris mais éteint |
|---------|--------|---------------------------------------|--------|------------------|
| `t3dd_bundle` | outil, ni socle ni module | sans objet : il vit dans `t3dd` et l'éditeur | sans objet | sans objet |
| `crash` | module au choix, hôtes `game`, marque `all` | **oui** : un jeu sans rapport de plantage est muet chez le joueur (`LVR-F12`) ; son coût éteint est nul | ses commandes, réglages et le veilleur n'existent pas ; `--t3dd-crash-monitor` est un argument inconnu, refusé | `crash.enabled = false` : aucun gestionnaire posé, aucun veilleur lancé, aucune mémoire réservée |
| `update` | module au choix, hôte `game`, marque `all` | **non** : les boutiques mettent à jour elles-mêmes ; seul un jeu livré sur notre canal le prend | ses commandes et réglages n'existent pas | `update.enabled = false` : aucune requête, aucun fil |

### 3.4 La commande de production : un travail, un plan, des étapes

`project.bundle.run {target, output, level, steps?, dry_run?}` crée un **travail** (`job.*` de
`commandes.md` §3.4). Il :

1. **résout le plan** : cible (`macos`, `windows`, `linux`, `server`, `android`, `ios`, `web`, ou le nom d'une
   plateforme de console déclarée par son dépôt), sortie (`test` ou `production`, **sans défaut**,
   DEC-113), niveau (`test`, `check`, `production`, défaut `test`), réglages `project.bundle.*` lus une fois ;
2. **vérifie les outils** que le plan demande (Cargo, cible installée, outils d'Apple, `signtool`, conteneur
   du SDK de Steam, `apksigner`…), avant toute étape ; un outil absent fait échouer le plan avec le code
   `project.bundle.tool_missing {tool, step, hint}` ; `dry_run` rend le plan et ces refus sans rien
   exécuter ;
3. **exécute le graphe des étapes** : une étape part quand ses entrées sont prêtes ; deux étapes
   indépendantes tournent en parallèle, dans la limite de `project.bundle.parallel_steps` (défaut `auto` =
   nombre de cœurs lus ÷ 2, au moins 1) ;
4. **rend sa progression** : un événement `project.bundle.progress {job, step, state, done, total, eta_ms}`
   au plus `project.bundle.progress_hz` fois par seconde (défaut 4) ; `project.bundle.step_finished {job,
   step, ran | reused, duration_ms}` à la fin de chaque étape ; `project.bundle.finished {job, bundle,
   report}` à la fin ;
5. **s'annule** par `job.cancel` : chaque processus enfant est arrêté avec son arbre
   (`t3dd_process_transport`), les fichiers de l'étape en cours sont laissés dans un dossier temporaire
   effacé, l'état des étapes finies reste (elles ne se refont pas).

`steps` (liste) rejoue seulement les étapes nommées et celles qu'elles demandent dont l'empreinte a
changé : `steps: ["sign", "verify"]` refait la signature et le contrôle d'un binaire déjà compilé.

### 3.5 Les étapes

| Étape | Entrées | Ce qu'elle produit | Outil appelé | Cibles |
|-------|---------|--------------------|--------------|--------|
| `compile` | sources du jeu et du moteur (empreinte par `cargo metadata` et le fichier de dépendances de Cargo), profil, cible, options de la sortie, niveau de processeur, préfixes de chemins | un exécutable par architecture et par niveau ; ses informations de débogage à part | `cargo build --locked --profile game-release --target <t> --no-default-features --features <option de la sortie>` (§3.8) | toutes sauf `web` |
| `profile_guided` | sources, scènes d'entraînement, cible, niveau de processeur | profil PGO fusionné, passé à `compile` (§3.8.1) | `rustc -Cprofile-generate`, `llvm-profdata merge` | toutes sauf `web`, si `project.bundle.pgo` l'active |
| `layout_optimize` | exécutable compilé, scènes d'entraînement | exécutable réordonné, puis sans symbole (§3.8.1) | `llvm-bolt`, `merge-fdata` | Linux x86-64 et ARM64, si `project.bundle.bolt` l'active |
| `cook` | projet, plateforme, profil de cuisson | conteneurs livrés et `game.t3dm`, scellés | `cook.release`, puis `cook.release.control`, puis `cook.release.seal` (018), dans cet ordre | toutes sauf `web` |
| `stage` | exécutables, conteneurs, table cuite des réglages (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`), table des langues, licences des dépendances, icônes, fichiers que l'auteur classe | la **liste des fichiers livrés** (`stage.json` : chemin, taille, empreinte, classe, origine) | aucun | toutes |
| `symbols` | informations de débogage | magasin `symbols/<version>-<build_id>/` (partie 029, §3.34) ; exécutable sans symbole | `dump_syms` (bibliothèque), `dsymutil` sous Apple | toutes |
| `assemble` | liste des fichiers livrés | la forme de la plateforme (§3.10) | `lipo` (Apple), notre écrivain de `.res`, de zip, de `.app` | toutes |
| `sign` | forme assemblée, niveau, identité | fichiers signés | `codesign`, `signtool`, `apksigner`, rien sous Linux (signature détachée à `archive`) | selon la plateforme et le niveau |
| `verify` | forme signée | rapport de contrôle : règles du livré (D-10), traces du binaire (partie 029, §3.35), marque de construction, contrôles de la plateforme | `codesign --verify --strict`, `syspolicy_check notary-submission` (niveau `check`) ou `distribution` (niveau `production`), `signtool verify /pa`, `apksigner verify` | toutes |
| `notarize` | `.app` zippée, puis image disque | ticket de notarisation, journal du service | `xcrun notarytool submit --wait`, `xcrun notarytool log` | macOS, niveau `production` |
| `staple` | ticket | ticket agrafé | `xcrun stapler staple` | macOS, niveau `production` |
| `archive` | forme signée | les fichiers à remettre : image disque (macOS direct), zip (Windows direct), `tar.zst` et sa signature (Linux direct), dossier de boutique (Steam, Epic, Xbox PC), AAB, IPA | `hdiutil` (Apple), nos écrivains | toutes |

**La classification de `stage`** (DEC-300 point 8). Chaque fichier qu'un module ou l'auteur fournit
porte une classe : `executable`, `content`, `settings`, `languages`, `license`, `icon`, `data` (fichier
libre que l'auteur livre exprès). Un fichier de configuration que rien ne classe est **publié** avec
l'avertissement `project.bundle.file_unclassified {path, bytes, hint: "project.bundle.classify"}` ;
`project.bundle.classify {path, class}` le classe dans le projet. Le rapport de production les liste.

**Une étape `pipelines` n'existe pas.** La liste des pipelines du premier écran est dans le paquet de
démarrage (018 §3.37) et le cache de pipelines appartient à `013-shaders-et-pipelines`. La commande
**refuse** un jeu sans cette liste : `project.bundle.pipelines_missing` (C-3).

### 3.6 Rien n'est refait quand rien ne change

- **Empreinte par étape** : `ContentHash` (BLAKE3 de `t3dd_collections`) des entrées déclarées de l'étape :
  empreintes des fichiers lus, versions des outils (lues par `--version`), réglages qui la touchent,
  arguments. Elle est écrite dans `<sortie>/.t3dd-bundle/steps.json` avec l'empreinte des fichiers produits.
- **Une étape se saute** si son empreinte d'entrée est égale et si ses fichiers produits ont encore leur
  empreinte ; sinon elle repart. L'événement `project.bundle.step_finished` dit `reused`.
- **Le niveau n'entre pas dans l'empreinte de `compile`** : passer de `test` à `check` puis à `production`
  ne recompile jamais. C'est le « un binaire, trois signatures » de DEC-343.
- **La sortie entre dans l'empreinte de `compile`** : `test` et `production` sont deux binaires
  (DEC-113), compilés dans deux dossiers de Cargo (`target/bundle/<cible>/<sortie>`), si bien que l'un ne
  chasse pas l'autre.
- **Cargo fait son propre travail incrémental** ; la cuisson aussi (018). La commande ne refait que
  l'appel, qui revient vite quand rien n'a changé : `bench/build-application` publie la durée d'un
  rebuild sans changement, seuil < 5 % du build complet.

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| huit étapes en ordre fixe, une option pour en sauter une (§4.1) | un graphe d'étapes à empreintes ; les étapes indépendantes en parallèle | un rebuild sans changement ne relance rien de lourd | `bench/build-application` |
| journal en texte, interruption du processus (§16) | événements structurés, annulation qui arrête l'arbre des processus | pilotable par MCP et UTCP comme le reste | essai `bundle_cancel_stops_child_tree` |
| trois `xcodebuild`, binaire supprimé puis refait (`LVR-F5`) | zéro `xcodebuild` | durée fixe en moins, échecs lisibles | `bench/signature-mac` |

#### 3.6.1 Les fichiers d'état et la disposition de la sortie

```
<projet>/build/bundles/<version>/<cible>/<sortie>-<niveau>/
  .t3dd-bundle/steps.json     état des étapes (format t3dd.bundle_steps.v1)
  .t3dd-bundle/stage.json     liste des fichiers livrés (format t3dd.bundle_stage.v1)
  .t3dd-bundle/report.json    rapport de production (format t3dd.bundle_report.v1)
  <forme assemblée>           .app, dossier, APK…
  <fichiers à remettre>       .dmg, .zip, .tar.zst et .sig, AAB, IPA, dossier de boutique
<projet>/build/bundles/releases.json   versions produites au niveau production, par cible (compteur de build_number)
<projet>/build/symbols/…               magasin de symboles (partie 029, §3.34)
```

`steps.json` : un objet par étape : `name`, `input_fingerprint` (64 chiffres hexadécimaux), `outputs`
(chemin et empreinte de chaque fichier produit), `tool_versions`, `duration_ms`, `finished_unix_s`. Écrit par
par `t3dd_command::persist` (`crates/t3dd_command/src/persist.rs` : `StorageCalls::write` puis `StorageCalls::rename` sur `NativeFiles`, fichiers temporaires synchronisés, dossiers synchronisés, renommages) à la fin de chaque étape : une coupure perd au plus l'étape en cours.

`stage.json` : un objet par fichier livré : `path` (relatif à la racine de la forme), `bytes`, `digest`,
`class` (`FileClass`), `origin` (étape ou module qui l'a fourni), `warning` (pour un fichier non classé).

`report.json` (rendu aussi par `project.bundle.describe`) : la requête ; la version ; la marque de
construction lue ; la taille totale et par module (lue dans la liste des fichiers et, pour l'exécutable, par
`bench/build-application`) ; les réglages `writer = player` ; les commandes ouvertes au joueur ; les droits
posés et leur origine ; les avertissements ; le résultat de `verify` ; la durée de chaque étape.

#### 3.6.2 Un plan rendu par `dry_run` (exemple)

```json
{"target":"macos","output":"production","level":"check",
 "steps":[{"name":"compile","needs":[],"will_run":false},
          {"name":"cook","needs":[],"will_run":true},
          {"name":"stage","needs":["compile","cook"],"will_run":true},
          {"name":"symbols","needs":["compile"],"will_run":false},
          {"name":"assemble","needs":["stage"],"will_run":true},
          {"name":"sign","needs":["assemble","symbols"],"will_run":true},
          {"name":"verify","needs":["sign"],"will_run":true}],
 "tools":[{"tool":"codesign","found":true},{"tool":"syspolicy_check","found":true}],
 "refusals":[]}
```

#### 3.6.3 Une production Mac de bout en bout (niveau `production`, profil `direct`)

1. `compile` : une compilation aarch64 au plancher `apple-m1` (x86_64 seulement si l'auteur le demande, DEC-350), informations de
   débogage à part, préfixes de chemins remplacés ;
2. `cook` : `cook.release`, `cook.release.control`, `cook.release.seal` (018) ;
3. `symbols` : `dsymutil`, puis `dump_syms`, rangés dans le magasin, en parallèle de `cook` ;
4. `stage` : liste des fichiers ; avertissements nommés ;
5. `assemble` : `lipo`, `.app` (fiche, icône, droits du profil), dossier `<Nom>/` avec `content/` ;
6. `sign` : `codesign` Developer ID, runtime durci, horodatage ;
7. `verify` : règles du livré, traces du binaire, `codesign --verify --strict`, `syspolicy_check
   notary-submission` ;
8. `notarize` et `staple` : application zippée, envoi, attente, journal lu, agrafage ;
9. `archive` : image disque, signature, second envoi, agrafage, `syspolicy_check distribution`.

Rejouée sans changement, seules les étapes 8 et 9 refont un envoi si l'image n'existe plus ; toutes les
autres rendent `reused`.

### 3.7 Deux axes : la sortie et le niveau de preuve

**La sortie** (DEC-113) dit **ce que contient le binaire**. **Le niveau** (DEC-343) dit **comment ce
binaire est signé et contrôlé**. Les deux sont des arguments distincts, de noms distincts.

| | Sortie `test` | Sortie `production` |
|--|---------------|---------------------|
| option du jeu | `t3dd-test` | aucune |
| modules marqués `test` (`link`, `debug`, `console` par défaut) | présents ; `link` éteint au lancement | absents |
| textes des commandes | présents | absents |
| réglages | `author-files` éteinte (table cuite seule, `reglages.md` §3.11) | idem |

| Niveau de preuve | Signature | Contrôle | Envoi | Durée (ordre) | Pour quoi |
|------------------|-----------|----------|-------|---------------|-----------|
| `test` | Apple : signature « ad hoc » (`codesign -s -`), droits de l'application ; Windows et Linux : aucune ; Android : clé de débogage | règles du livré, traces du binaire | aucun | secondes | essayer **le binaire livré** sur sa machine |
| `check` (« contrôle », DEC-343) | identité réelle : Developer ID et runtime durci et horodatage (Apple) ; `signtool` par la voie du projet (Windows) ; clé du projet (Android) | `test`, plus `codesign --verify --strict`, `syspolicy_check notary-submission`, `signtool verify /pa` | aucun | dizaines de secondes (`bench/signature-mac`) | prouver qu'Apple et Windows accepteraient, sans consommer d'envoi |
| `production` | celle de `check` | `check`, plus notarisation, agrafage, image disque signée, `syspolicy_check distribution` | notarisation | 5 à 15 min (023 §2.1 [S1]) | la remise au joueur |

- **Le niveau `production` exige une version** : `project.bundle.version` (texte `MAJEUR.MINEUR.CORRECTIF`)
  plus grande que la dernière produite à ce niveau pour cette cible (lue dans `<projet>/build/bundles/releases.json`) ;
  sinon `project.bundle.version_not_increased`.
- **Un niveau plus haut réemploie** : `production` réemploie la signature de `check` si son empreinte est
  la même.
- **Le build de développement** (`cargo run`, l'éditeur, le mode « Jouer ») reste le build essayé par
  défaut (DEC-300 point 1) : la commande de production ne s'appelle que sur demande.

### 3.8 Les profils de compilation

| Profil | Où | Contenu | Usage |
|--------|----|---------|-------|
| `dev` | `Cargo.toml` racine (existe) | optimisation 1, tables de lignes | développement, éditeur, « Jouer » |
| `game-release` | `Cargo.toml` racine (existe, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) | hérite de `release` (`lto = "fat"`, `codegen-units = 1`, `opt-level = 3`, `strip = "symbols"`), `panic = "unwind"` (DEC-204) | les deux sorties du jeu livré |
| `profiling` | `Cargo.toml` racine (existe ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, partie 003, ligne « profils `release` et `profiling` ») | hérite de `release`, `debug = "line-tables-only"`, `strip = false` | Tracy et les bancs instrumentés des outils |
| `game-profiling` | **neuf**, ligne partagée du manifeste racine (lot `jeu-livre-socle-commande`) | `inherits = "profiling"` et `panic = "unwind"`, rien d'autre : sa seule raison d'exister est la stratégie de panique du jeu livré (DEC-204), que Cargo fixe pour tout l'exécutable ; symboles et tables de lignes viennent de `profiling` | Tracy et les bancs sur le binaire livré ; jamais remis au joueur (`project.bundle.run` refuse le niveau `production` avec ce profil : `project.bundle.profiling_not_shippable`) |

**Les informations de débogage du binaire livré.** Le profil `game-release` retire les symboles du binaire
(`strip = "symbols"`) ; pour que l'auteur garde des symboles, la commande compile avec
`CARGO_PROFILE_GAME_RELEASE_DEBUG=line-tables-only` (ou `full` par `project.bundle.symbols.detail`) et
`CARGO_PROFILE_GAME_RELEASE_SPLIT_DEBUGINFO=packed`, **variables d'environnement de Cargo** qui n'écrivent
rien dans le manifeste : les informations partent dans un fichier à part (`.dSYM`, `.pdb`, `.dwp`), l'étape
`symbols` les range, l'exécutable n'en garde rien (partie 029, §3.32).

**Les chemins de la machine de build** (DEC-067, DEC-095, DEC-350) : le lot `jeu-livre-socle-commande` passe `rust-toolchain.toml` à 1.101 et pose `trim-paths = "object"` au profil `game-release` (Cargo 1.101, stable le 2026-12-24). Tant que ce lot n'est pas fusionné, la commande ajouterait à `RUSTFLAGS`
`--remap-path-prefix=<racine du dépôt>=.`, `--remap-path-prefix=<CARGO_HOME>=/cargo`,
`--remap-path-prefix=<sysroot de rustup>=/rustc` ; ces options ne sont jamais écrites une fois `trim-paths` posé.

#### 3.8.1 Optimisation guidée par profil (PGO) et réordonnancement du binaire (BOLT) (T-BUILD-3)

Le compilateur optimise mieux quand il sait quel code tourne souvent. **PGO** lui donne ce profil, relevé
sur une exécution réelle. **BOLT** réordonne ensuite le binaire fini pour que le code chaud tienne dans
moins de pages et de lignes de cache.

**Deux étapes de la commande de production :**

| Étape | Ce qu'elle fait | Outil | Cibles |
|-------|-----------------|-------|--------|
| `profile_guided` | 1. compile un binaire instrumenté (`-Cprofile-generate`) ; 2. le lance sur les scènes d'entraînement, sans fenêtre visible ; 3. fusionne les profils (`llvm-profdata merge`) ; 4. passe le profil à `compile` (`-Cprofile-use`) | `rustc`, `llvm-profdata` du composant `llvm-tools` de rustup | toutes sauf `web` |
| `layout_optimize` | relève un profil d'échantillons sur les mêmes scènes, puis réordonne le binaire (`llvm-bolt`, `merge-fdata`) ; les symboles se retirent **après** BOLT | `llvm-bolt`, `merge-fdata` de LLVM (Apache-2.0 avec exception de LLVM, programmes non liés) | Linux x86-64 et ARM64 seulement : BOLT ne lit que l'ELF de ces deux architectures |

- **Scènes d'entraînement** : `project.bundle.pgo.training`, défaut les scènes du jeu d'essai et les
  bancs de rendu de P3 (règle : le profil doit couvrir la boucle d'image réelle, pas un démarrage seul).
- **Un profil par cible et par niveau de processeur** : rangé sous `<projet>/build/pgo/<cible>/<niveau>/`,
  son empreinte entre dans celle de `compile` (§3.6). Un profil inchangé ne relance rien.
- **Profil périmé** : si les sources ont changé depuis le profil, `profile_guided` le relève à nouveau au
  niveau `production`. Aux niveaux `test` et `check`, l'ancien sert, avec l'avertissement
  `project.bundle.pgo_profile_stale`.
- **Résultat identique** : PGO et BOLT ne changent que le placement et l'enchaînement du code, pas le
  calcul. L'essai `pgo_binary_same_fingerprint` le prouve : même empreinte d'état du monde avec et sans.
- **Coût** : un build instrumenté et un passage des scènes de plus, seulement quand le profil manque ou a
  vieilli. Il ne touche jamais le build de développement (DEC-300 point 1).

**La règle d'activation, tirée du banc `prep-pgo-bolt`** (partie 031, §12.2), lancé **avant P7** :
1. Le banc mesure trois binaires par plateforme : de base, avec PGO, avec PGO et BOLT (Linux).
2. Il publie, par plateforme : temps d'image médian et au 99e centile, temps jusqu'à la première image,
   taille du binaire, durée du build.
3. `project.bundle.pgo` vaut `auto` par défaut. `auto` active PGO pour la sortie `production` d'une
   plateforme où le banc publie un gain médian d'au moins `project.bundle.pgo.min_gain_percent`, **et**
   aucune perte au 99e centile.
4. `project.bundle.bolt` suit la même règle, sur Linux seulement, mesurée au-dessus de PGO.
5. Une plateforme sans chiffre publié reste sans PGO ni BOLT, et `project.bundle.describe` le dit.
6. L'auteur peut forcer `on` ou `off`.

**État de l'art** (recherche du 2026-12-19) :
- Livre de `rustc`, chapitre « Profile-guided Optimization » : `-Cprofile-generate`, `llvm-profdata merge`,
  `-Cprofile-use`, mêmes options aux deux compilations ; PGO de `rustc` repose entièrement sur LLVM
  (https://doc.rust-lang.org/rustc/profile-guided-optimization.html).
- BOLT : binaires ELF x86-64 et ARM64 (documentation de BOLT,
  https://llvm.googlesource.com/llvm-project.git/+/refs/heads/main/bolt/docs/GettingStarted.md) ; gain de
  27 % sur Clang 20 en ARM64 présenté à EuroLLVM 2025
  (https://www.llvm.org/devmtg/2025-04/slides/quick_talk/yakubova_lto_bolt.pdf).
- `cargo-pgo` 0.2.9 (MIT, 2025-01-24) enveloppe ces étapes ; son auteur dit BOLT « expérimental » et
  déconseille de retirer les symboles avant BOLT (https://github.com/Kobzol/cargo-pgo). Nous appelons les
  outils de LLVM directement, dans nos étapes à empreinte, et retirons les symboles après BOLT.
- **Brevets** : aucun brevet trouvé sur l'usage de PGO ou de BOLT par un utilisateur (recherche du
  2026-12-19) ; ce sont des outils publics de LLVM. **Licence** : outils de LLVM, programmes non liés au jeu.

**Face à l'app de référence** : la spec (`001-…`) ne relève ni PGO ni BOLT dans ses étapes de production
(§4.1) ; le banc mesure aussi son binaire livré du jeu d'essai (DEC-068). **Nous faisons** deux étapes de la commande, profils rangés et réemployés, activation par la
mesure. **Défauts touchés** : D10 (profil réemployé tant que les sources ne changent pas), D15 (code chaud
plus serré). **Gain attendu** : temps d'image plus court sur le binaire livré ; chiffre publié par
`prep-pgo-bolt`.

### 3.9 Le niveau de processeur (T-BUILD-2, DEC-096, DEC-154)

| Famille | Ce qui est livré | Sélection au lancement | Réglages |
|---------|------------------|------------------------|----------|
| Apple (macOS, iOS) | un exécutable par architecture, au plancher `apple-m1` pour aarch64 (existe, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`) ; sous macOS, aarch64 seul par défaut (DEC-350 : Apple Silicon seul, Intel sur demande de l'auteur) ; si l'auteur ajoute x86_64, les deux tranches sont réunies par `lipo` | aucune : le système choisit la tranche ; les noyaux chauds choisissent leur chemin à l'exécution (`is_aarch64_feature_detected!`) | `project.bundle.macos.architectures` (défaut `[aarch64]`, DEC-350) |
| x86-64 (Windows, Linux) | deux exécutables : `<nom>` au niveau de base (`project.bundle.cpu.x86_64_base`, défaut `x86-64`, le défaut de la cible de Rust) et `<nom>-v3` au niveau `x86-64-v3` | `<nom>` lit les capacités (`is_x86_feature_detected!` : `avx2`, `fma`, `bmi1`, `bmi2`, `lzcnt`, `movbe`, `f16c`) ; si toutes sont là et que `<nom>-v3` est à côté, il le **relance** (fonction écrite par `core.md`, précision D-16, lot `jeu-livre-precision-main`) avec les mêmes arguments et la variable `T3DD_CPU_LEVEL=v3` (qui empêche une boucle) : sous Linux par `exec` (`std::os::unix::process::CommandExt`, sûr), sous Windows par un processus enfant dont il attend la fin et rend le code de sortie | `project.bundle.cpu.x86_64_levels` (défaut `[base, v3]`), `project.bundle.cpu.select` (`relaunch` par défaut, `off`) |
| aarch64 hors Apple (Windows, Linux, Android) | un exécutable au niveau de base de la cible | aucune ; noyaux choisis à l'exécution | — |

La relance coûte un démarrage de processus ; `bench/demarrage-premier-lancement` la mesure sous Linux et
Windows (conçu sans être mesuré ici). Elle se fait **avant** la façade : aucun réglage, aucun journal,
aucun module n'est ouvert deux fois. **Mieux que l'app de référence** : elle pose un lanceur d'amorçage à
la racine qui ne sert qu'à porter des arguments (spec §4.6) ; notre exécutable de base est le jeu lui-même,
et la relance sert un gain mesuré (niveau v3).

### 3.10 La disposition livrée, par plateforme

Le nom affiché est `project.bundle.identity.name` ; le nom de fichier `<nom>` est sa forme sûre pour le
système (lettres, chiffres, `-`), réglage `project.bundle.identity.file_name` (défaut dérivé du nom).

| Plateforme et canal | Ce que le joueur reçoit | Où vit le contenu |
|---------------------|-------------------------|-------------------|
| macOS, profil `direct` (défaut) | image disque signée et agrafée qui contient un dossier `<Nom>/` : `<Nom>.app` et `content/` (conteneurs, `game.t3dm`) | **hors de l'application** (DEC-343), dans `content/` à côté ; à défaut, dans `<data>/<data_folder>/content/` (installé par la mise à jour) |
| macOS, profil `direct_steam` | dossier de dépôt : `<Nom>.app` et `content/` | à côté de l'application |
| macOS, profil `store` | `.app` seule, contenu dans `Contents/Resources/content/` (paquet pour le magasin, sans notarisation) | dans l'application (bac à sable) |
| Windows | dossier `<nom>/` : `<nom>.exe`, `<nom>-v3.exe`, `content/`, `licenses/` ; zip pour le canal direct, dossier de dépôt pour les boutiques | à côté |
| Linux | dossier `<nom>/` : `<nom>`, `<nom>-v3`, `content/`, `licenses/`, `<nom>.desktop`, icônes ; `tar.zst` et sa signature Ed25519 détachée pour le canal direct | à côté |
| Android | AAB pour le magasin, APK pour le canal direct ; conteneurs rangés **sans compression** dans l'archive, alignés sur `F_ALIGN` (16 384, 018) | dans l'archive, lus à leur décalage (accordée par 017, D-14, partie 028, §3.13) |
| iOS, iPadOS | IPA (`Payload/<Nom>.app`), contenu dans l'application | dans l'application |
| consoles | forme de la plateforme, écrite dans le dépôt privé de la console (trait `BundlePlatform`) | selon la plateforme |
| web | renvoi à l'export (P8) | — |

**La cible `server`** (demande de `028-reseau`, accordée ; DEC-136, DEC-137) : le programme de l'hôte
`Server`, extrait du même projet par la même commande, sans commande neuve.

- **Systèmes** : Linux x86-64 et aarch64 d'abord (mesurables : aarch64 natif dans un conteneur sur la machine
  de mesure) ; Windows et macOS conçus sans être mesurés.
- **Compilation** : `--features` de l'hôte `server` (`core.md` §3.12) ; l'étape `verify` rejoue le contrôle
  du graphe du programme serveur de `core.md` (§3.6 : aucun module dont `hosts` ne nomme pas `server` :
  fenêtre, carte graphique, son, interface) et refuse sinon (`project.bundle.server_graph_invalid`, avec le
  module).
- **Forme** : un dossier `<nom>-server/` (exécutable, `content/` filtré aux paquets que l'hôte `server`
  charge, licences) et son `tar.zst` signé ; aucune fiche, aucune icône, aucun `.desktop` ; aucun niveau
  x86-64-v3 par défaut (`project.bundle.server.cpu_levels`, défaut `[base]` : un serveur tourne sur une
  machine que l'exploitant connaît ; l'auteur peut ajouter `v3`).
- **Signature** : signature détachée Ed25519 du canal ; aucune signature du système.
- **Plantages** : module `crash` sans fenêtre ; envoi par `crash.send.server_auto` (partie 030, §3.53).
- **Image de conteneur** : hors de ce design ; l'orchestration de `028-reseau` part de ce dossier.

**Le contenu est cherché** dans l'ordre de `project.bundle.content_locations` (défaut : `beside`, puis
`resources`, puis `user_data`) ; le premier dossier qui porte un `game.t3dm` à la signature valide gagne.
**Piège connu** : sous macOS, une application lancée depuis l'emplacement de son téléchargement sans avoir
été déplacée est copiée par le système dans un dossier temporaire caché (« translocation »), et `content/`
n'est plus à côté. La commande en fait un risque mesuré (R-3, partie 031) ; le jeu, s'il ne trouve aucun
contenu, affiche une fenêtre qui dit de déplacer le dossier entier, au lieu de démarrer vide.

### 3.11 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS et iPadOS | PlayStation | Autres (Switch, web) | Chemin de repli | État |
|-------------------|-----------------|------------------|----------------------|-------------|----------------------|-----------------|------|
| assembler la forme livrée | dossier, `.exe` avec ressources écrites par nous ; Xbox PC : dossier de dépôt du kit (dépôt privé) | dossier et `.desktop` ; APK et AAB écrits par nous | `.app` écrite par nous, `lipo` | dépôt privé | Switch : dépôt privé ; web : export P8 | aucun : une cible sans assembleur est bloquée et le dit (`project.bundle.target_unavailable`) | macOS mesuré ici ; Windows, Linux, Android, iOS conçus sans être mesurés ; consoles conçues dans leur dépôt |
| signer | `signtool`, deux voies (partie 029, §3.28) | Linux : signature détachée Ed25519 ; Android : `apksigner` | `codesign` | outil du kit | — | niveau `test` sans signature | macOS mesuré ici ; autres conçus |
| notariser, contrôler en local | SmartScreen : aucune procédure ; `signtool verify /pa` | — | `notarytool`, `stapler`, `syspolicy_check` | — | — | `check` sans envoi | macOS mesuré ici |
| séparer les symboles | `.pdb` | `.dwp` (DWARF séparé), lien de débogage | `.dSYM` par `dsymutil` | kit | — | aucun | macOS mesuré ici |
| relancer au niveau v3 | processus enfant | `exec` | sans objet | sans objet | sans objet | `cpu.select = off` | conçu sans être mesuré |
| écrire un minidump | x86-64 : `minidump-writer` ; aarch64 : `t3dd_crash_bridge` | x86-64 : `minidump-writer` ; aarch64 : `minidump-writer` (« non testé » chez l'auteur : banc d'abord) ; Android : `minidump-writer` (« non testé ») | macOS aarch64 et x86-64 : `minidump-writer` ; iOS : non écrit chez l'auteur → rapport texte seul | kit | web : perdu | rapport texte seul (pile du fil fautif lue par le gestionnaire, partie 030, §3.51) | macOS mesuré ici ; autres conçus |
| dossier des données du joueur | `%LOCALAPPDATA%` | `$XDG_DATA_HOME` ; Android : stockage interne | `~/Library/Application Support` ; conteneur sous bac à sable | kit | navigateur : `WebStorage` | aucun : un dossier absent est un fait absent, le jeu le dit | macOS mesuré ici |

### 3.12 Très petite et très grosse machine (DEC-105, DEC-141)

| Trait lu | Très petite machine (1 à 4 cœurs, 2 à 4 Gio, disque lent) | Très grosse machine (64 cœurs, beaucoup de mémoire, SSD rapide) | Comment le système monte |
|----------|------------------------------------------------------------|------------------------------------------------------------------|--------------------------|
| cœurs (outil) | `parallel_steps` = 1 : les étapes s'enchaînent | jusqu'à cœurs ÷ 2 étapes en parallèle ; Cargo et la cuisson prennent leurs propres fils | `project.bundle.parallel_steps = auto` |
| cœurs (jeu, démarrage) | montages en série sur un ouvrier | montages des conteneurs en parallèle, un par ouvrier libre | 017 (D-3) |
| mémoire (veilleur) | quelques Mio ; le minidump s'écrit en flux | idem | aucun |
| mémoire (correctif de l'exécutable) | fenêtre de zstd bornée par `update.exe_patch.window_log_max` (défaut `auto` = log2 de la taille de l'exécutable arrondie au-dessus, plafonné à 31) | idem | règle sur la taille du fichier, pas sur la machine |
| disque | la mise à jour plafonne son débit (017) ; la fusion rare libère l'espace mort | idem | `update.dead_space_max_fraction` |
