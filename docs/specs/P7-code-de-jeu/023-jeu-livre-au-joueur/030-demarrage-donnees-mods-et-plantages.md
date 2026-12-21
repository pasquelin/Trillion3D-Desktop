# jeu livré — 3.37 à 3.56 : démarrage, données du joueur, options, réglages, commandes, mods, langues ; plantages et rapports
Index : [jeu livré](025-jeu-livre-sommaire-et-validation.md)

### 3.37 Du lancement à la première image (EX-9)

L'ordre de démarrage du moteur appartient à `core.md` §3.7 ; ce design n'y ajoute aucune étape. Il fixe
ce que le jeu livré fait **avant** et **autour** de cet ordre, et ce qu'il ne fait jamais.

| Temps | Ce qui se passe | Qui | Coût visé |
|-------|-----------------|-----|-----------|
| 0 | le système charge un exécutable lié statiquement : aucune bibliothèque dynamique du moteur (022 §3.1 [S10] : chaque bibliothèque allonge le lancement) | système | celui du système |
| 1 | `main` généré : si `T3DD_CPU_LEVEL` est absent et que le niveau v3 est livré et porté, relance (partie 027, §3.9) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` seul (fonction de relance et `main` généré, précision D-16, lot `jeu-livre-precision-main` ; le comportement est fixé partie 027, §3.9) | un démarrage de processus, x86-64 seulement |
| 2 | `main` : si l'argument `--t3dd-crash-monitor` est présent, entrée du veilleur et fin (partie 030) | `t3dd_crash::enter_monitor_if_asked`, appelée par le `main` généré de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (D-1 c) | aucun pour le jeu |
| 3 | le module `crash` lance le veilleur **en parallèle** de la suite ; le jeu ne l'attend pas | `t3dd_crash` | aucun sur le chemin |
| 4 | étapes 1 à 8 de `core.md` §3.7 : faits de la machine, dossiers de la personne, déclarations, réglages (table cuite et fichier du joueur, aucun texte TOML : `reglages.md` §3.11), ordonnanceur, préparation des modules | façade | aucun fichier de configuration analysé en texte |
| 5 | le module `streaming` monte le manifeste et le conteneur de démarrage seulement (partie 028, §3.14) | 017 | deux lectures de table |
| 6 | la fenêtre s'ouvre et le premier écran se dessine **avant** le reste du chargement (022 §3.2 [S10] : « seulement le travail utile au premier affichage ») | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, jeu | — |
| 7 | les pipelines du premier écran sont prêts : liste cuite dans le paquet de démarrage (018 §3.37), préparés avant leur premier usage, jamais compilés à l'affichage (C-3) | `013-shaders-et-pipelines` | 0 compilation à l'affichage |
| 8 | première présentation ; l'événement `engine.boot.finished` part (D-1 a) | façade | — |

**Interdits au démarrage** (essai `nothing_heavy_before_main` et revue) : aucune E/S ni appel réseau dans
un initialiseur statique (022 §3.2 [S10]) ; aucune lecture du réseau avant la première image (la mise à jour
lit en fond, partie 028, §3.21) ; aucun parcours d'un dossier entier (le contenu est nommé par le manifeste).

### 3.38 Les repères publiés (EX-9, précision D-1 a)

| Repère | Instant | Lu par |
|--------|---------|--------|
| `process_start` | instant du système de la création du processus, lu au plus tôt dans `main` par la bibliothèque standard (horloge monotone) | façade |
| `facts_read` … `conductor_started` | fin de chacune des huit étapes de `core.md` §3.7 | façade |
| `boot_container_mounted` | fin du montage du conteneur de démarrage | 017 |
| `first_present` | première image présentée (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) | façade |

- **Dans toute sortie** (`test` et `production`) : un tableau fixe de nombres, aucune chaîne, aucun coût
  au repos.
- **Publiés** par `engine.info` (champ `boot_phases_ns`) et par l'événement `engine.boot.finished`.
- **Écrits** par le module `crash` dans `<data>/<data_folder>/diagnostics/boot.json` (les 16 derniers
  lancements, anneau) : l'auteur lit, sur la machine d'un joueur qui accepte de l'envoyer avec un rapport,
  le temps réel jusqu'à la première image. L'app de référence n'en publie aucun en livraison (spec §4.2
  point 8).
- **Mesurés** par `bench/demarrage-premier-lancement` sur une application **téléchargée** (mise en
  quarantaine par le navigateur), machine neuve ou instantané de machine virtuelle (023 §2.2 [S3]) : le coût
  de la première vérification de Gatekeeper n'apparaît que là (022 §3.2).

### 3.39 Ce que coûte la vérification du système au premier lancement

Gatekeeper lit les fichiers du paquet pour vérifier la signature ; une application de 1 Go avec 113
bibliothèques a mis 10,4 secondes avant la demande d'accord (022 §3.1 [S9], machine virtuelle sur M4 Pro,
macOS 26). Trois leviers, tenus par ce design :

1. **une seule bibliothèque** : l'exécutable lié statiquement ;
2. **un petit paquet signé** : profil `direct`, contenu hors de l'application (DEC-343) ;
3. **un ticket agrafé** : le système ne demande rien au réseau à la première ouverture (023 §2.1 [S4]).

`bench/demarrage-premier-lancement` mesure le temps de la première ouverture pour des paquets de 0,1, 1 et
20 Go, contenu dans le paquet et hors du paquet, agrafé ou non ; le résultat fixe la valeur publiée du gain
(à mesurer : aucun chiffre de notre moteur n'existe à ce jour).

### 3.40 Le dossier des données du joueur (EX-7, `LVR-F7`)

**Base** : le dossier de données de la personne lu par `t3dd_user_folders` (`os.user_data_dir`, jamais
deviné) ; **nom** : `project.bundle.identity.data_folder`, choisi par l'auteur, aucun nom de société figé.

| Plateforme | Dossier | Source |
|------------|---------|--------|
| macOS (profils `direct`, `direct_steam`) | `~/Library/Application Support/<data_folder>/` | `t3dd_user_folders` |
| macOS (profil `store`) | le même chemin, que le système redirige dans le conteneur de l'application (spec §7) | système |
| Windows | `%LOCALAPPDATA%\<data_folder>\` | `t3dd_user_folders` |
| Linux | `$XDG_DATA_HOME/<data_folder>/` (défaut `~/.local/share`) | `t3dd_user_folders` (spécification XDG 0.8) |
| Android, iOS | stockage interne de l'application | système (lu par l'hôte de la plateforme) |
| consoles | stockage du kit | dépôt privé |

**Disposition** sous ce dossier, une seule pour toutes les plateformes :

```
<data_folder>/
  settings.json           fichier du joueur (reglages.md §3.11)
  saves/                  sauvegardes (mecaniques-de-jeu.md)
  mods/                   mods du joueur (§3.43)
  crash/                  rapports locaux (partie 030)
  diagnostics/boot.json   repères des derniers lancements (§3.38)
  content/                contenu installé par la mise à jour, si le canal le place ici (partie 027, §3.10)
  update/state.json       état du module update (partie 028, §3.21)
```

Le cache (`os.user_cache_dir`) porte le cache d'installation de 017 et le cache des mods compilés (D-9).
**Le jeu n'écrit jamais dans son propre dossier** : l'essai `shipped_game_never_writes_beside_itself`
lance le jeu d'essai dans un dossier en lecture seule et passe.

`project.bundle.identity.data_folder` se lit aussi par la commande `crash.info` et `update.status` (champ
`data_folder`) : l'emplacement des données se lit par une commande, pas par du code (spec §16, trou).

### 3.41 Les options de lancement et les commandes du joueur (EX-5, EX-17, DEC-300 point 3, DEC-144)

**Options de lancement.** La façade refuse déjà tout argument inconnu et le nomme
(`crates/t3dd_engine/src/boot/arguments.rs`). Dans un jeu livré :

| Argument | Sortie `test` | Sortie `production` |
|----------|---------------|---------------------|
| `--project` | refusé (le contenu est trouvé par §3.10 de la partie 027) | refusé |
| `--set <nom>=<valeur>` | réglages `writer = player` seulement (`reglages.md` §3.8) | idem |
| `--settings-file <chemin>.json` | JSON seulement (`reglages.md` §3.11) | idem |
| `--fact` | admis (essais sur une machine forcée) | **refusé** (D-1 b) |
| `--grant`, `--link` | admis (`link` présent, éteint) | **refusés** ; `--link` le dit au journal (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.3) |
| `--t3dd-crash-monitor` | réservé au veilleur ; refusé s'il ne vient pas du jeu lui-même (jeton du canal, partie 030) | idem |

**Aucun fichier d'options** n'est écrit dans le paquet (EX-17, contre `LVR-F16`) : les seules options sont
celles du lanceur (le système, la boutique, le joueur). Essai `bundle_writes_no_unread_launch_file`.

**Commandes ouvertes au joueur.** Dans un jeu livré, le joueur n'a ni `link` (sortie `production`), ni
console (module `console` marqué `test` par défaut, DEC-144). Le code du jeu et son interface appellent les
commandes que l'auteur a écrites. **Une liste explicite** (`project.bundle.player_commands`, liste de noms
de commandes, défaut vide) dit lesquelles un joueur peut lancer **par du texte** : la console si l'auteur
l'active chez ses joueurs (alors sous le droit de DEC-144), un fichier de commandes, un mod.

- Le gel du registre vérifie que chaque nom de la liste existe (`project.bundle.player_command_unknown`
  au plan, avec les noms proches).
- Toute autre commande appelée par du texte dans un jeu livré répond `command.not_open_to_player`
  (code neuf du domaine `command`, demande à `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` par le lot `jeu-livre-socle-commande` : une
  ligne de son registre de codes, ligne partagée).
- Mieux que l'app de référence : chez elle l'exécution de commandes par du code reste ouverte en livraison
  et la liste d'arguments approuvés est inactive (`LVR-F3`) ; chez nous la liste est fermée par défaut et
  se lit (`project.bundle.player_commands` dans le rapport de production).

### 3.42 Les réglages du joueur (Q-12, DEC-343)

**Rien de neuf à concevoir : la liste blanche existe.** `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` déclare pour chaque réglage
`writer = player` ou `author`, sans défaut (§3.3) ; dans un jeu livré, seules les sources « utilisateur » et
« session » écrivent, et seulement pour les réglages `writer = player` (§3.8, point 3,
`setting.not_writable_by_player`) ; le fichier du joueur est en JSON, lu par notre petit lecteur, toute
entrée fautive gardée non appliquée et signalée avec sa ligne (§3.11). DEC-343 retient cette liste
blanche ; elle s'applique telle quelle.

Ce que ce design ajoute :

- la commande de production éteint l'option `author-files` aux deux sorties (`reglages.md` §3.11 le
  demande à ce design) : aucun lecteur TOML dans le jeu livré ; l'étape `verify` le prouve par l'essai
  existant `shipped_build_links_no_toml` rejoué sur le jeu ;
- le rapport de production liste les réglages `writer = player` du jeu livré (ce que le joueur peut
  changer) ;
- **écart à l'étude, voulu** : 023 §5.1 proposait de ramener une valeur hors borne à la borne ;
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (design validé) la refuse et la garde non appliquée. Le design validé l'emporte ; aucune
  seconde règle n'est écrite.

| L'app de référence fait | Nous faisons | Gain attendu | Essai |
|-------------------------|--------------|--------------|-------|
| tout réglage non marqué « triche » se règle par un fichier posé chez le joueur (`LVR-F14`) | seuls les réglages déclarés `writer = player` | un joueur ne règle que ce que l'auteur lui laisse | `player_file_cannot_raise_author_setting` ; bancs existants `prep-reglages-formats` et `prep-reglages-lecture` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (réemployés, aucun banc neuf) |

### 3.43 Les mods (Q-9, Q-16, DEC-203, DEC-343)

- **Où** : `<data>/<data_folder>/mods/<nom du mod>/` ; un mod est un module WebAssembly et ses données ;
  rien d'autre n'est lu (aucun fichier libre ne remplace un asset : DEC-300 point 6).
- **Qui les charge** : l'hôte de `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (`t3dd_wasm_host`) ; ce design ne fixe que le dossier,
  le droit d'Apple et l'interdit de code natif (T-NON-43).
- **Forme** (DEC-353, renvoi à `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`) : composants WebAssembly décrits en WIT, liaisons générées,
  un appel par mod et par pas ; temps compté en instructions (carburant de Wasmtime), identique sur serveur et
  clients ; aucun état propre en mémoire WebAssembly : l'état vit dans des composants du monde.
- **Exécution** : interprétée sous Apple, iOS et consoles, par Pulley d'ici que le banc de `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`
  tranche entre Pulley et Wasmi (DEC-353) : ni `allow-jit` ni `allow-unsigned-executable-memory`
  (docs.wasmtime.dev, lu le 2026-12-18) ; environ 10 fois plus lente que la compilation native (même source).
  La compilation à la volée (`mods.execution = native`) est un **réglage de l'auteur, éteint par défaut**
  (DEC-350) ; ailleurs le choix appartient à `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (demande D-9).
- **Le droit** : le choix `native` sous macOS fait assembler `com.apple.security.cs.allow-jit` à l'étape
  `sign` (§3.27 de la partie 029) et le rapport le dit (Gatekeeper plus strict envers un programme qui
  porte ce droit, 023 §2.3 [S4]).
- **Absent** : si le projet ne prend pas l'hôte des mods, le dossier n'est pas lu et aucun droit n'est
  posé.

### 3.44 La sauvegarde (EX-16, DEC-300 point 4)

Renvoi : le module de sauvegarde de `mecaniques-de-jeu.md` (T-JEU-26, pris par défaut) écrit dans
`<data_folder>/saves/` par l'écriture durable de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13 (fichier à côté, synchronisation,
renommage, synchronisation du dossier ; `F_FULLFSYNC` sur Apple), avec la version du jeu dans le fichier.
Ce design ne fournit que le dossier ; l'essai `save_folder_is_under_data_folder` le vérifie.

### 3.45 Les langues (EX-10, `presentation.md` 17.14 D4)

- **Source unique** : la table des langues du projet (fichier du projet, à côté des traductions : codes,
  identifiants Apple, Windows et gettext, noms, langue de repli) ; aucun réglage ne la double.
- **Langues livrées** : celles de `cook.release.cultures` (018) ; la commande refuse au plan une culture
  cuite absente de la table (`project.bundle.culture_not_in_table`) et avertit d'une langue de la table non
  cuite.
- **Déclarées au système** : `CFBundleLocalizations` et `CFBundleDevelopmentRegion` (Apple, §3.30 de la
  partie 029) ; `localeConfig` (Android) ; les ressources de langue de l'exécutable (Windows, bloc
  `VarFileInfo` du `.res`).
- **Au lancement** : l'hôte lit la table et la donne par `HostLaunch.host_offers` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`).

### 3.46 La fenêtre native (EX-14)

La fiche d'identité déclare la haute résolution (`NSHighResolutionCapable`) ; le manifeste de l'exécutable
Windows déclare la conscience de la densité par écran (`PerMonitorV2`, §3.28 de la partie 029) ; sous
Linux, la fenêtre suit `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`. Aucun interrupteur de plus : la fenêtre du jeu dessine à la
résolution native par défaut. Contre `LVR-F8` (deux interrupteurs éteints chez l'app de référence). Essais
`info_plist_declares_high_resolution`, `windows_manifest_declares_per_monitor_dpi`.

## Plantages et rapports (module `crash`)

DEC-300 point 7 et DEC-343 : un rapport local lisible est **toujours** écrit ; l'envoi n'a lieu **qu'après
l'accord du joueur**, par plantage ou « toujours », révocable ; **aucune adresse** par défaut ; Windows et
Linux sur ARM64 couverts maintenant.

### 3.47 Vue d'ensemble

```
 processus du jeu                                    processus veilleur (le même binaire)
 ────────────────                                    ────────────────────────────────────
 démarrage : module crash                            main → t3dd_crash::enter_monitor_if_asked()
   ├ réserve tampon et piles de secours                ├ ouvre le canal (jeton reçu en argument)
   ├ lance le veilleur (--t3dd-crash-monitor <jeton>)  ├ attend sur le canal, sans réveil
   ├ ouvre le canal (minidumper : client)              │
   └ pose le gestionnaire (crash-handler,              │
     ou t3dd_crash_bridge sur Windows ARM64)   │
 plantage : signal ou exception                        │
   ├ remplit le contexte (fil fautif, registres)  ───▶ ├ écrit le minidump du processus EXTERNE
   ├ ajoute les dernières lignes du journal,           │   (minidump-writer, ou MiniDumpWriteDump)
   │ le message de panique s'il y en a                  ├ nettoie la pile, réduit les chemins
   └ attend la fin du veilleur (borne), sort           ├ écrit report.txt, report.json, boot.json
                                                        └ sort ; au lancement suivant : demande d'accord
```

Le veilleur n'est pas un second programme : c'est l'exécutable du jeu relancé avec un argument réservé,
comme le fait le SDK de Sentry (023 §4.1 [S21]). Il n'y a donc rien de plus à signer, à notariser ni à
livrer.

### 3.48 Le module `crash`

| Fait | Valeur |
|------|--------|
| crate | `t3dd_crash`, couche 4 |
| identifiant de module | `crash`, hôte `game`, marque `all`, **pris par défaut** dans un projet neuf |
| domaine | `crash` (commandes, réglages, sujets, codes) |
| démarrage | `prepare` : réserve le tampon de contexte et lance le veilleur ; `install` : pose le gestionnaire |
| éteint (`crash.enabled = false`) | aucun gestionnaire, aucun veilleur, aucune mémoire réservée |
| absent | ni compilé ni lié ; `--t3dd-crash-monitor` refusé comme argument inconnu |
| sous le débogueur | le gestionnaire n'est pas posé si `crash.skip_under_debugger` (défaut vrai) et qu'un débogueur est attaché (lu par `t3dd_crash_bridge::debugger_attached` : `sysctl` `P_TRACED` sous Apple, `/proc/self/status` `TracerPid` sous Linux, `IsDebuggerPresent` sous Windows) |

### 3.49 Le canal et le veilleur

- **Canal** : `minidumper` (client et serveur, MIT OU Apache-2.0, 0.11.0) : prise de domaine Unix sous
  macOS et Linux, prise de domaine Unix de Windows (déjà employée par `link`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) ; nom de la
  prise dans le dossier d'exécution de la personne (`os.user_runtime_dir`, sinon le dossier temporaire
  privé).
- **Jeton** : 128 bits tirés au lancement, passés en argument au veilleur et présentés par le jeu à la
  connexion ; un autre processus ne peut pas demander un dump (`crash.monitor_token_refused` au journal du
  veilleur).
- **Fin** : le veilleur sort quand le jeu ferme le canal proprement ; il sort aussi après
  `crash.monitor.orphan_timeout_ms` (défaut 10 000) si le jeu disparaît sans plantage signalé (fin forcée
  par le système) : il écrit alors un rapport court « fin sans plantage signalé » (`kind = vanished`), sans
  dump.
- **Coût** : un processus endormi ; mémoire publiée par `bench/plantage-minidump` ; aucun réveil au repos
  (D16).
- **Démarrage** : le veilleur est lancé en parallèle ; un plantage avant qu'il soit prêt est écrit par le
  repli en processus (§3.51).

### 3.50 Ce qui est capté

| Sorte (`kind`) | Comment | Plateformes |
|----------------|---------|-------------|
| `signal` | `SIGSEGV`, `SIGBUS`, `SIGILL`, `SIGFPE`, `SIGABRT`, `SIGTRAP` par `crash-handler` posé par `t3dd_crash_bridge::install` (pile de secours par fil) | macOS, Linux, Android |
| `mach_exception` | ports d'exception de Mach par `crash-handler` | macOS, iOS (hors iOS : non écrit chez l'auteur de la crate, rapport texte seul) |
| `exception` | filtre d'exception non gérée ; `crash-handler` sur x86-64, `t3dd_crash_bridge` sur aarch64 | Windows |
| `panic_abort` | une panique hors d'un système (le fil principal, un fil dédié) : le crochet de panique de la bibliothèque standard note le message et l'emplacement, puis le processus s'arrête et le gestionnaire écrit le rapport | toutes |
| `panic_caught` | une panique attrapée dans un système (DEC-204) : le jeu continue ; le module ajoute une entrée au fichier `crash/caught.json` (système, message, nombre) ; **aucun dump** ; elle part avec le rapport suivant si le joueur l'accepte | toutes |
| `vanished` | fin du jeu sans plantage signalé (§3.49) | toutes |
| `hang` | un système ne rend plus la main : la sentinelle de `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (DEC-352, étage 3) appelle `t3dd_crash::report_hang` ; le jeu **n'est pas arrêté** par le rapport (§3.50.1) | toutes |
| `unattended` | tout ce qui précède dans un jeu lancé sans fenêtre ni personne (serveur, essai automatique) : le rapport est **écrit pareil** ; seule la demande d'accord n'a pas lieu (personne pour répondre) | toutes |

Contre `LVR-F12` : chez l'app de référence, un plantage sans surveillance n'écrit rien dans une version de
titulaire de licence ; chez nous, toujours un rapport.

#### 3.50.1 Le rapport de blocage (demande D-3 de `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`, accordée)

`t3dd_crash::report_hang(&HangContext) -> Result<ReportId, EngineError>` :

- **appelée** par la sentinelle de `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (fil de fond, jamais dans le contexte d'un signal) ;
- **contexte** : nom stable du système, rang du nœud, pas, durée sans rendre la main, les dernières
  commandes reçues (au plus `crash.hang.recent_commands`, défaut 32, pari fixé par
  `bench/plantage-minidump`) ;
- **le veilleur** écrit le minidump de **tous** les fils du jeu, processus externe, par le même chemin que
  §3.51 (`minidump-writer`, ou `t3dd_crash_bridge::write_dump` sous Windows ARM64) ; les fils du jeu sont
  **suspendus pendant l'écriture seulement** (la lecture d'un autre processus l'exige), puis reprennent :
  le jeu n'est ni tué ni redémarré par le rapport ; la durée de la pause se publie par
  `bench/plantage-minidump` (scénario `hang`) ;
- **rend** quand le fichier est écrit (attente bornée par `crash.hang.write_timeout_ms`, défaut 5 000, pari
  du même banc ; au-delà, `crash.hang_report_timed_out` et le rapport texte seul) ;
- **suite** : la sentinelle décide de suspendre le système ou d'arrêter le processus (DEC-352) ; si elle
  arrête, le rapport est déjà écrit ;
- **accord** : le rapport suit §3.53 comme tout autre ; essai `hang_report_keeps_game_running`.

### 3.51 Le minidump et le repli

- **Écrit par le veilleur**, pour un processus externe : `minidump-writer` 0.15.0 (MIT) sous macOS (aarch64,
  x86-64), Linux x86-64, Windows x86-64 (✅ chez l'auteur) ; Linux aarch64 et Android (⚠️ « non testé »
  chez l'auteur) : employé, avec `bench/plantage-minidump` comme preuve avant la première livraison sur ces
  cibles ; Windows aarch64 (⭕ « non écrit ») : `t3dd_crash_bridge` (§3.55).
- **Contenu** : liste des modules chargés (nom, adresse, identifiant de construction), fils, registres,
  piles **nettoyées** (option de `minidump-writer` qui remplace les valeurs qui ne sont pas des pointeurs,
  023 §4.1 [S21]), mémoire autour du pointeur d'instruction fautif (`crash.dump.ip_context_bytes`, défaut
  256) ; **jamais** le tas entier.
- **Taille** : publiée par `bench/plantage-minidump` ; seuil visé ≤ 2 Mio pour le jeu d'essai (pari).
- **Repli en processus** (veilleur absent ou pas encore prêt) : par `t3dd_crash_bridge`, le gestionnaire
  copie dans le tampon réservé les registres du contexte et au plus `crash.fallback.stack_bytes` octets de la
  pile du fil fautif à partir du pointeur de pile (`copy_stack`), plus la liste des modules relevée au
  démarrage, puis écrit ce tampon dans `crash/<horodatage>/fallback.bin` par des appels du système qui
  n'allouent pas (`write_fallback` : `open` et `write`, ou `CreateFileW` et `WriteFile`). Aucune lecture des
  pointeurs de cadre : `project.crash.read` retrouve les trames par balayage de la pile copiée contre les
  plages des modules (méthode de repli de Breakpad, que `minidump-unwind` porte), marquées « balayage ».

### 3.52 Le rapport local, lisible sur place

Dossier `<data>/<data_folder>/crash/<AAAAMMJJ-hhmmss>-<4 chiffres>/` :

| Fichier | Contenu |
|---------|---------|
| `report.txt` | texte lisible par l'auteur et par le joueur : version, sortie, plateforme, architecture, niveau de processeur, sorte, message de panique, trames en « module + décalage » (lisibles telles quelles avec les symboles, §3.56), les `crash.report.log_lines` dernières lignes du journal (défaut 200), les repères du dernier démarrage |
| `report.json` | les mêmes champs en JSON (format `t3dd.crash_report.v1`) pour les outils |
| `minidump.dmp` | §3.51 |
| `caught.json` | les paniques attrapées depuis le dernier envoi |

- **Écriture** par `t3dd_command::persist` (`crates/t3dd_command/src/persist.rs` : `StorageCalls::write` puis `StorageCalls::rename` sur `NativeFiles`, fichiers temporaires synchronisés, dossiers synchronisés, renommages), depuis le veilleur (jamais dans le contexte du signal) : un rapport n'est jamais à moitié écrit.
- **Réduction des chemins** : le dossier personnel de la personne est remplacé par `~` dans le texte et
  le JSON avant l'écriture (023 §4 recommandation 1, inférence de l'étude) ; le nom de compte ne part pas.
- **Garde** : `crash.report.keep` (défaut 10 rapports) ; les plus vieux partent (DEC-131).
- **Aucune adresse, aucun envoi** à ce stade.

### 3.53 L'accord du joueur (Q-10, DEC-343)

- **Quand** : au lancement qui suit un rapport non traité, **et seulement si** une adresse d'envoi est
  réglée (`crash.send.url`, réglage de projet, **vide par défaut**). Sans adresse, aucune fenêtre.
- **Ce que la fenêtre montre** : la liste des fichiers, leur taille, le résumé du rapport (sorte, version,
  première trame), un lien « ouvrir le dossier ».
- **Trois choix** : `Envoyer cette fois`, `Toujours envoyer`, `Ne pas envoyer` (**défaut** : le bouton actif
  au clavier ; fermer la fenêtre vaut `Ne pas envoyer`).
- **« Toujours »** pose le réglage `crash.send.always` (`writer = player`, portée `user`, défaut faux) ; le
  retirer se fait au même endroit que le poser (le menu de réglages du jeu, et `setting.set`), aussi simple
  que le donner (RGPD, article 7, 023 §4.3 [S22]).
- **Commandes** : `crash.report.approve {report, always?}`, `crash.report.reject {report}` ; la fenêtre
  n'appelle que ces commandes (règle n°3).
- **Dessin** : la fenêtre est une vue de l'interface du jeu (`t3dd_ui`), dessinée par le jeu au lancement ;
  si le jeu n'a pas d'interface prête avant sa première image, elle s'affiche à la première image. Ses
  textes passent par les traductions du projet ; une langue absente prend la langue de repli de la table.
- **Hôte `server`** (serveur dédié, sans fenêtre ni joueur) : aucune fenêtre ; l'exploitant est l'auteur ; un
  rapport part seulement si le réglage de projet `crash.send.server_auto` vaut vrai (défaut **faux**) ;
  sinon il reste dans le dossier des rapports, lu par `crash.report.list` et `project.crash.read`.
- **Aucune télémétrie** : ni « ping » sans accord, ni compteur envoyé (023 §4.3 : notre moteur n'a aucune
  télémétrie par défaut).

### 3.54 L'envoi

- **Par qui** : un **processus à part** (le binaire relancé avec `--t3dd-crash-send <jeton>`) ; le jeu qui a
  planté n'ouvre aucune connexion, et le jeu en cours n'attend pas l'envoi.
- **Comment** : HTTPS par le connecteur de 017 (`rustls`, fournisseur sans C, racines du système ; D-2),
  requête `POST` en `multipart/form-data` : `report.json`, `minidump.dmp`, `caught.json` ; en-tête
  `crash.send.headers` (table, défaut vide : un jeton d'API de l'auteur s'y pose) ; format compatible avec
  les serveurs qui lisent un minidump de Breakpad (nom du champ du dump : `crash.send.dump_field`, défaut
  `upload_file_minidump`).
- **Aucun serveur imposé** : l'adresse et les en-têtes sont tout ce que le moteur connaît ; Sentry et son
  serveur sous licence « source disponible » ne sont pas employés (023 §4.1).
- **Reprise** : trois essais au plus (`crash.send.retries`), attente exponentielle ; un rapport envoyé est
  marqué `sent` dans `report.json` puis effacé si `crash.report.delete_after_send` (défaut vrai).
- **Option de compilation** : `send` (allumée par défaut) ; éteinte, aucune dépendance HTTP n'entre dans le
  jeu ; la commande de production l'éteint si `crash.send.url` est vide au moment de la préparation (le jeu
  est plus léger, mesure publiée par `bench/build-application`).

### 3.55 Windows et Linux sur ARM64 (Q-17, DEC-343)

| Cible | Capter | Écrire le dump | Preuve |
|-------|--------|----------------|--------|
| `aarch64-pc-windows-msvc` | `t3dd_crash_bridge::install_filter` : `SetUnhandledExceptionFilter` et un gestionnaire vectoriel de dernier recours ; copie de `EXCEPTION_POINTERS` (contexte et enregistrement) dans le tampon réservé ; signal au veilleur par l'événement nommé du canal | dans le **veilleur** : `MiniDumpWriteDump` (bibliothèque DbgHelp du système) sur le processus du jeu, avec `MINIDUMP_EXCEPTION_INFORMATION` (`ClientPointers = TRUE`, adresses lues dans le processus du jeu) ; appels sérialisés (DbgHelp est à un seul fil, Microsoft Learn, lu le 2026-12-18) | essai `windows_arm64_monitor_writes_dump` ; conçu sans être mesuré (aucun Windows sur ARM ici) |
| `x86_64-pc-windows-msvc` | `crash-handler` | `minidump-writer` | conçu sans être mesuré |
| `aarch64-unknown-linux-gnu` | `crash-handler` | `minidump-writer` (« non testé » chez l'auteur) | `bench/plantage-minidump` sur une machine Linux ARM64 (image de conteneur sur la machine de mesure, aarch64 natif) **avant** la première livraison ; si le banc échoue, Linux ARM64 livre le rapport texte et le repli seuls (registres, pile copiée), écart déclaré, et le défaut part chez l'auteur de la crate ; aucune lecture d'un autre processus n'est écrite chez nous |
| `x86_64-unknown-linux-gnu` | `crash-handler` | `minidump-writer` | conçu sans être mesuré |

**Pourquoi une crate-frontière, pour toutes les plateformes** : la pose du gestionnaire passe par `crash_handler::make_crash_event`, fonction `unsafe` (docs.rs, `crash-handler` 0.8.1, lu le 2026-12-18) ; l'écriture de repli et la copie de pile se font dans le contexte du signal. De plus, `crash-handler` ne couvre pas Windows ARM64 (tableau du dépôt
`EmbarkStudios/crash-handling`, lu le 2026-12-18) et `minidump-writer` ne l'a pas écrit ; l'API du système
est la seule voie (dossier `unsafe` au §10 de la partie 031).

### 3.56 Lire un rapport avec les symboles (EX-12)

`project.crash.read {report, symbols?}` (outil `t3dd`, éditeur) :

1. lit `report.json` et `minidump.dmp` (`minidump` 0.28.1, MIT) ;
2. trouve, pour chaque module, les symboles dans le magasin (§3.34 de la partie 029) par son identifiant
   de construction ; un dossier `symbols` donné en argument passe avant ;
3. déroule les piles (`minidump-processor` 0.28.1 et `breakpad-symbols` 0.28.1, MIT) avec les fichiers de
   Breakpad ;
4. rend un texte : fil fautif d'abord, chaque trame en `fonction (fichier relatif:ligne)`, les modules sans
   symboles nommés comme tels (`project.crash.symbols_missing {module, build_id}`).

**Mieux que l'app de référence** : le rapport se lit sur n'importe quelle machine qui a le magasin, sans le
système de la plateforme d'origine ; un rapport du repli (§3.51) se lit de même.

| L'app de référence fait (spec §6, `LVR-F12`) | Nous faisons | Gain attendu | Banc ou essai |
|----------------------------------------------|--------------|--------------|---------------|
| client de rapport absent par défaut pour un projet avec code ; rien écrit sans surveillance en version de licence | veilleur à nous, toujours là quand le module est pris ; rapport dans tous les cas | 100 % des plantages d'essai ont un rapport | `crash_report_written_for_every_kind` |
| adresse vide, envoi implicite réglable | adresse vide ; envoi seulement après accord explicite | aucun octet sans accord | `nothing_sent_without_consent` |
| trois formats de symboles selon la plateforme | format commun en plus du natif | lecture partout | `crash_report_reads_with_kept_symbols` |
| aucune politique pour Windows sur ARM | crate-frontière sur l'API du système | couverture égale (DEC-148) | `windows_arm64_monitor_writes_dump` |
