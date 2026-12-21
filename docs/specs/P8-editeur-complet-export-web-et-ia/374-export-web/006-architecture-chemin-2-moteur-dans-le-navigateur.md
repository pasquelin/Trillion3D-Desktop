# Export web — 3.21 à 3.41 : chemin 2, notre moteur dans le navigateur

Index : [003-export-web-sommaire-et-validation.md](003-export-web-sommaire-et-validation.md)

Le chemin 2 vient après le chemin 1 (DEC-215). Il bride selon les capacités du navigateur (DEC-142). Ce
qui suit vaut aussi pour le module de jeu du chemin 1 quand une section le dit.

## 3.21 Outillage et crates

- **Chaîne** : `cargo build --target wasm32-unknown-unknown --profile web-release`, puis `wasm-bindgen
  --target web`, puis `wasm-opt` (DEC-214) ; aucun `wasm-pack`.
- **Compilateur de nuit isolé** (DEC-212) : la seule variante à fils emploie une date de nuit épinglée,
  dans `crates/t3dd_export_web/toolchain/rust-toolchain.toml`, appelée par l'outil d'export seul, avec
  `-Z build-std=panic_abort,std` et `+atomics,+bulk-memory,+mutable-globals`. Le reste du dépôt reste en
  stable. Retour au stable dès que le stable produit cette variante (`002` §1.2 : pas encore).
- **Code livré illisible** (DEC-067) : symboles et noms retirés du `.wasm` livré ; la section des noms part
  dans un fichier à part, gardé par l'auteur, jamais servi.
- **Taille mesurée** à chaque lot, avant et après `wasm-opt`, compressée (`bench/web-taille`).
- **Crates** :
  - `t3dd_export_webgpu` : construction des binaires, unités d'assets du web, réalisation WebGPU de la
    couche d'accès à la carte, `WebStorage`, `BrowserFetch` ;
  - `t3dd_web_host` : le **programme hôte de la page**, en Rust compilé en WebAssembly (`web-sys`) ;
    démarrage, choix du binaire, boucle, entrées, son, stockage. Il sert aux deux chemins pour la part
    commune (graines, horloges, stockage du module).
- **Non Rust** : seulement le code de liaison **généré** par `wasm-bindgen`, et trois petits fichiers
  **générés** par l'export d'un gabarit fixe : la page `index.html`, le module de l'`AudioWorklet`, le
  chargeur du service de mise en cache hors ligne. Aucune logique n'y est écrite à la main (question C,
  §13.6).
- **Service hors ligne en Rust** : la logique du cache (liste des fichiers, version, réponse à une
  requête, effacement de l'ancienne version) vit dans `t3dd_web_host`, compilée en un petit `.wasm` à
  part. Le chargeur généré inscrit seulement les écouteurs `install`, `activate` et `fetch`, puis passe
  chaque événement au module Rust. **Inférence** : la norme expose WebAssembly à tout Worker, service
  compris (`002` R24) ; l'essai `offline_service_runs_rust` le vérifie dans les trois navigateurs. Si un
  navigateur le refuse, le jeu marche sans mode hors ligne et le rapport porte `reduced.offline`.

## 3.22 Où tourne quoi dans la page

| Fil du navigateur | Travail | Jamais |
|---|---|---|
| fil principal | événements d'entrée, manette interrogée, visibilité de l'onglet, relais vers le Worker du moteur, éléments d'accessibilité | attendre, simuler, rendre, décoder |
| Worker du moteur | boucle d'image, simulation, préparation du rendu, WebGPU sur un `OffscreenCanvas` | — |
| Workers de travail (variante à fils) | tâches de l'ordonnanceur | attendre sur le fil principal |
| Worker du stockage | OPFS en accès synchrone, table IndexedDB | — |
| fil de l'`AudioWorklet` | mélange, bloc de 128 images | allouer, attendre |

WebGPU dans un Worker existe dans tous les navigateurs garantis : Chrome et Edge, Firefox 141 et plus là
où il a WebGPU, Safari 26 sous macOS et iOS (`WorkerNavigator.gpu`, `002` R24). **Repli rare** : un
navigateur qui a WebGPU sans l'offrir dans un Worker rend au fil principal, en tranches bornées ; la
simulation reste dans son Worker ; le rapport porte `reduced.render_main_thread`. Aucun navigateur garanti
n'en a besoin en décembre 2026 ; l'essai `render_falls_back_to_main_thread` force ce repli.

## 3.23 Démarrage de la page

1. `index.html` charge le petit module de l'hôte (quelques centaines de Ko visés).
2. L'hôte vérifie WebGPU (refus nommé sinon), lit `crossOriginIsolated`, lit les faits de l'appareil
   (`device.class = browser`, limites de l'adaptateur, cœurs annoncés, classe de mémoire tirée au §3.25).
3. Il donne l'entropie et la source de date (§3.16), puis lance le Worker du moteur avec le bon binaire
   (§3.26), compilé en flux (§3.29).
4. Il affiche la progression en éléments de page tant que la première image n'est pas là.
5. Le moteur crée tous ses pipelines en asynchrone (§3.31) avant la première image **jouable** ; la
   première image de chargement peut venir avant.

## 3.24 Ce que le moteur fait pareil qu'en natif

ECS, boucle d'image, ordonnanceur, réglages et niveaux de rendu, rendu piloté par le GPU, chargement en
continu, son, physique (bibliothèque partagée compilée en WebAssembly), animation, réseau, sauvegarde,
mods. Les différences sont toutes dans les sections qui suivent et dans les déclarations (§3.3).

## 3.25 Faits de plateforme

Les faits que lisent 163 et 369 viennent de l'hôte : `device.class = browser`, `gpu.*` lus de l'adaptateur
WebGPU (fournisseur et architecture au plus large, limites), `cpu.logical_cores` de
`navigator.hardwareConcurrency`. Un fait caché reste « inconnu », jamais deviné (369 : départ au plus
`moyen`).

**Classe de mémoire sans `navigator.deviceMemory`.** Safari et Firefox n'ont pas cet attribut ; Chrome
et Edge l'ont, arrondi (`002` R24). L'hôte tire donc la classe de mémoire de ce que tous les navigateurs
donnent :

1. Lis les limites de l'adaptateur WebGPU : `maxBufferSize`, `maxStorageBufferBindingSize`,
   `maxTextureDimension2D`.
2. Lis le fournisseur et l'architecture de l'adaptateur, quand le navigateur les donne.
3. Compare ces faits aux règles `project.web.memory_class.rules` (défauts tirés de `bench/web-memoire`).
4. Prends `navigator.deviceMemory` en plus quand il existe : la classe retenue est la plus basse des deux.
5. Sans règle qui s'applique, la classe vaut « inconnue ».

La classe « inconnue » prend le budget **le plus prudent** de la table (`project.web.budget.memory_mib`),
jamais un budget moyen. Essai `memory_class_without_device_memory` : un hôte sans cet attribut tire une
classe des limites, et un hôte sans règle qui s'applique prend le plus petit budget.

## 3.26 Deux binaires, isolation, fils

- **Deux binaires** (DEC-211) : `engine-threads.wasm` (atomiques, mémoire partagée, SIMD) et
  `engine-single.wasm` (SIMD, sans mémoire partagée). L'hôte choisit par `crossOriginIsolated`.
- **Isolation par défaut : COOP `same-origin` et COEP `require-corp`**, avec
  `Cross-Origin-Resource-Policy: same-origin` sur chaque fichier servi. Safari ne prend ni COEP
  `credentialless` ni Document-Isolation-Policy (`002` §1.3, R24) : seule cette forme lui donne les fils.
  `credentialless` reste une option (`project.web.isolation.coep`), pour un site qui charge des
  ressources tierces sans `Cross-Origin-Resource-Policy` ; le rapport dit alors « sans fils sous Safari ».
- **Document-Isolation-Policy en plus** (`isolate-and-require-corp`) : Chrome 137 et plus au bureau,
  Chrome Android 146. Il isole un jeu dans un cadre d'un site, sous Chrome et Edge. Sous Safari et
  Firefox, un jeu dans un cadre reste sans fils ; le rapport porte `reduced.threads_in_frame` pour ces
  deux navigateurs.
- **Essais** : `isolation_by_either_header` charge la page par chacune des deux voies ;
  `safari_is_isolated` charge la page servie par l'export sous Safari et attend `crossOriginIsolated`
  vrai. `project.web.host.check` porte la même vérification (« Safari est isolé », §3.19).
- **Réserve de Workers** : créée au démarrage, taille `min(cœurs annoncés − 1,
  project.web.workers_max)` ; l'ordonnanceur s'en sert comme d'une réserve de fils (ordonnanceur §3.24) ;
  sans isolation, zéro fil de travail, tranches sur le Worker du moteur.
- **Rien n'attend sur le fil principal** : `Atomics.wait` seulement dans les Workers ; le fil principal
  écrit dans des files et repart (T-WEB-7). Essai `no_wait_on_main_thread`.
- **Horloges entre fils** : chaque Worker ajoute `performance.timeOrigin` à `performance.now()` avant
  de comparer deux instants (socle §3.3 point 8).

## 3.27 SIMD

- SIMD de base (`simd128`) dans les deux binaires : tous les navigateurs garantis l'ont.
- **SIMD relâché** (Chrome 114, Firefox 146, Safari 27.3, `002` R24) : résultats définis par la machine ; **interdit** dans le calcul identique
  (`math.deterministic`, essai `deterministic_math_has_no_relaxed_simd`). Une variante avec SIMD relâché
  hors de ce calcul se construit seulement si `bench/web-fils` montre un gain hors du bruit
  (`project.web.relaxed_simd`, défaut `false`).

## 3.28 Mémoire

- `wasm32` seulement : 4 Gio au plus. La mémoire 64 bits existe dans Chrome 133, Firefox 134 et
  Safari 27.3 (`002` R24) ; elle est refusée **pour son coût seul** (de 10 à 100 % de vitesse, `002`
  §1.2). `bench/web-memoire` mesure ce coût : même scène en `wasm32` et en `wasm64`, durée d'une image et
  mémoire, par navigateur. Un coût sous le bruit du banc rouvre le choix, sur décision écrite.
- **Budget par classe d'appareil** (T-WEB-6) : `project.web.budget.memory_mib.<classe>` ; défauts tirés
  de `bench/web-memoire` sur les appareils mesurés ; la classe « inconnue » prend le budget le plus
  prudent (§3.25) ; l'iPhone sous Safari est la
  classe la plus serrée (quelques centaines de Mo fiables, `023` étude §3.6).
- La mémoire WebAssembly ne rend rien : arènes et réserves réutilisées, jamais rendues ; la mémoire
  initiale est réservée au démarrage selon le budget, pour éviter des agrandissements en jeu.
- Mémoire de la carte : enveloppe de 369 sur les limites lues de WebGPU.
- Le plan (§3.4) refuse un projet dont le budget minimal dépasse la classe visée, avec les chiffres.

## 3.29 Démarrage rapide et cache du code

- Noms de fichiers **adressés par contenu** (`engine-<empreinte>.wasm`) : même adresse tant que le code
  ne change pas, donc le code optimisé gardé en cache par le navigateur sert au second lancement
  (`002` R6).
- Compilation **en flux** (`compileStreaming`) pendant le téléchargement.
- Fichiers servis **précompressés** (`.br`, `.zst`) par l'export.
- Séparés du moteur : les mods, le transcodeur de textures (§3.32), les données. Le moteur ne contient que
  les modules pris (DEC-101).
- Mesure : `bench/web-premier-ecran`, froid et chaud : octets avant la première image, temps jusqu'à la
  première image de chargement, jusqu'à la première image jouable.

## 3.30 WebGPU par capacités

- La réalisation WebGPU de la couche d'accès suit le contrat de `010` §3.24, sur `web-sys` directement
  (pas de couche de plus).
- À l'ouverture : demande des limites et des extensions utiles (`timestamp-query`,
  `indirect-first-instance`, `shader-f16`, `subgroups`, familles de textures compressées, `float32-filterable`) ;
  chaque extension obtenue choisit une **famille de variantes** de pipelines (T-WEB-12).
- Une seule file : le graphe de rendu l'accepte (`010` §3.24) ; pas de calcul asynchrone.
- Liaison bornée : atlas, tableaux de textures, groupes de taille bornée par les limites lues.
- Rendu piloté par le GPU au niveau 1 (dessin indirect) ; peu de commandes d'API par image (T-WEB-14,
  `014` : quatre dessins par phase et par vue). `bench/web-commandes` publie les commandes par image.
- **Mode de compatibilité** (`featureLevel: "compatibility"`) : un palier d'export seulement si
  `bench/web-capacites` le justifie ; sinon l'appareil est bloqué et le dit (DEC-214).
- Temps de la carte par `timestamp-query` quand elle existe, sinon « non mesuré » (369 l'accepte).
- Appareil perdu : le moteur recrée l'appareil et ses ressources depuis ses données, comme en natif
  (`010` §3.21).

## 3.31 Shaders

- Slang vers WGSL **hors ligne**, par la cible WGSL de `shader_build` (013), jamais dans le jeu livré.
- Validation de CI par deux validateurs : Naga (lié à l'outil, MIT OR Apache-2.0) et Tint (outil externe,
  jamais lié). Puis conformité en navigateur réel (`bench/web-capacites`).
- Un shader qui emploie rayons, mesh ou tessellation est **refusé** avec le nom de la capacité
  (`lost.capability`, §4.1).
- Tous les pipelines se créent en asynchrone au chargement ; aucune création en jeu (D6, essai
  `web_play_compiles_no_pipeline`).
- **Nombre borné** : `project.web.pipelines.load_max` borne les pipelines créés au chargement (défaut
  tiré de `bench/web-capacites`). Le plan (§3.4) refuse un projet qui dépasse, avec le compte par
  passe. Essai `pipeline_count_bounded_at_load`.
- **Premier lancement sous Safari** : `bench/web-capacites` mesure la durée de création de tous les
  pipelines, cache vide, sous Safari macOS et iOS, à côté de Chrome et Firefox. Le défaut de la borne
  vient de ce chiffre.

## 3.32 Textures

- Format universel Basis en conteneur KTX 2.0 (DEC-214), produit par le cuiseur du profil `web` (018) :
  **UASTC** LDR par défaut, **UASTC HDR** pour les images HDR (ciel, émission) ; ETC1S en option par
  texture (fichiers plus petits, qualité plus basse).
- Transcodage chez le joueur vers BC7 ou BC6H, ASTC, ETC2 selon les extensions obtenues ; dans un Worker,
  jamais sur le fil principal.
- Le transcodeur : **question B** (§13.6). Recommandation : un transcodeur à nous en Rust, pour UASTC
  seulement (le format est fait pour un transcodage simple vers ASTC et BC7) ; le transcodeur C++ de
  Basis compilé en WebAssembly reste le repli mesuré.
- **Encodage sur le GPU au chargement** (technique de Ludicon Spark, `002` R16) : une voie à nous, en
  programmes de calcul Slang, mesurée contre Basis par `bench/web-textures` ; retenue seulement si elle
  gagne en octets transférés à erreur FLIP égale. `spark.js` lui-même n'entre pas (licence).
- Formats natifs par appareil (deux jeux BC et ASTC) : seulement si le banc le justifie (T-IO-7).

## 3.33 Stockage

- `WebStorage` réalise `StorageBackend` (commandes §3.17) : fichiers dans OPFS, ouverts en accès
  synchrone dans le **Worker du stockage** ; table des entrées dans IndexedDB ; les appels du moteur
  restent asynchrones et ne bloquent aucune image.
- `persist` tient sa promesse : la persistance est demandée ; refusée, la commande le dit (commandes).
- **JSPI** (Chrome 137, Firefox 153, Safari 27, `002` R24) : employé par le seul code de chargement, pour attendre une promesse
  sans se découper ; messages pour un navigateur plus ancien. Jamais sur le chemin d'une image (essai `jspi_absent_falls_back`).
- Cache d'assets reconstruisible, adressé par contenu (T-WEB-16) ; repli sans stockage : tout se relit du
  réseau.

## 3.34 Chargement par HTTP

- `BrowserFetch` (017) : `fetch` avec plages ; requêtes en parallèle bornées
  (`project.web.fetch.parallel_max`) ; priorité selon la caméra et la zone (017), jamais selon un état de
  jeu venu d'un serveur (§2.9).
- Unités adressées par contenu et **manifeste lisible sans système de fichiers** (T-WEB-16).
- Compression de transport sur ce qui n'est pas déjà compressé (`.wasm`, tables) : `zstd` ou Brotli selon
  l'en-tête ; les textures supercompressées n'y gagnent presque rien.
- **Correctif par dictionnaire** (RFC 9842) : un réexport peut produire les unités changées compressées
  contre la version précédente ; Chrome, Edge et Firefox 161 en profitent ; Safari reçoit la forme simple
  (`project.web.patch_dictionary`, défaut `true`).
- Hors ligne après la première visite : le service de mise en cache (logique en Rust, §3.21) garde la
  page, l'hôte et les binaires ; les données vivent dans le cache OPFS.

## 3.35 Son et vidéo

- Le mélangeur de 020 tourne dans l'`AudioWorklet`, compilé en un petit `.wasm` à part, instancié dans le
  fil du son.
- Page isolée : état et commandes par **tampon circulaire sans attente** en mémoire partagée
  (`002` R15). Sans isolation : blocs par messages, file plus longue (`project.web.audio.queue_blocks`).
- Rien n'alloue dans le fil du son (D4).
- Décodage : nos décodeurs, comme en natif, dans un Worker ; `AudioDecoder` de WebCodecs en option
  mesurée.
- Vidéo du jeu : `VideoDecoder` de WebCodecs, image copiée vers une texture WebGPU par
  `importExternalTexture`, sans élément `<video>`.
- `bench/web-son` : ruptures de son sur 10 minutes, latence de sortie annoncée, avec et sans isolation.

## 3.36 Entrées et réseau

- **Entrées** : clavier, souris (verrouillage du pointeur), toucher, manette ; la manette est
  **interrogée** sur le fil principal juste avant chaque image, puis poussée au moteur ; la vibration
  est essayée et son absence est dite.
- **Réseau** : `t3dd_net_browser` (028), WebTransport d'abord, WebSocket en repli (DEC-355) ; un navigateur
  est toujours client ; aucune découverte locale.
- **Prédiction, rejeu par îlot** (027, 028) : **gardés** aux deux chemins, la simulation étant à nous.
  Sans fils, la profondeur de prédiction est bornée par `project.web.prediction_max_steps_single`
  (défaut tiré de `bench/web-fils`) ; un dépassement se dit au joueur et au journal.

## 3.37 Boucle d'image

- L'hôte appelle le point d'entrée « avance d'une image avec cette heure externe » de `frame` ; le moteur
  ne possède pas de boucle (T-WEB-4).
- La boucle vit dans le Worker du moteur, sur son `requestAnimationFrame` (Chrome 69, Firefox 99,
  Safari 16.4, `002` R24). Repli rare : sans lui, le fil principal envoie le battement.
- Entrées lues avant la simulation ; heure d'affichage non demandée (le navigateur cadence).
- **D16** : quand le moteur dort (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), l'hôte ne réarme plus la boucle ; une entrée, un message ou
  un minuteur du moteur la réarme. Onglet caché : boucle arrêtée, son suspendu, partie en pause selon
  `project.web.pause_when_hidden` (défaut `true`).
- MCP et UTCP en développement : un pont de l'hôte sur le fil `t3dd.link.v1` (commandes §3.18.8), par le
  serveur de développement ; jamais dans un jeu publié.

## 3.38 Panique et erreurs

- Profil `web-release` : `panic = "abort"`, à part de `game-release` (T-WEB-2, DEC-204).
- Une panique arrête le moteur ; l'hôte montre un écran d'erreur avec le message et le numéro de
  version, et l'écrit à la console ; rien n'est envoyé.
- Les erreurs restent des valeurs ; aucune API ne dépend d'une reprise après panique.

## 3.39 Interface, accessibilité, mods

- **Interface** : le moteur dessine son interface sur WebGPU (016) ; la saisie de texte passe par un champ
  caché de la page (méthodes de saisie du système) ; presse-papiers par l'API du navigateur.
- **Accessibilité** (tranché, 016) : un **arbre d'accessibilité caché** en éléments de page, avec rôles et
  noms ARIA, tenu à jour depuis l'arbre de l'interface ; le focus suit. Essai
  `accessibility_tree_mirrors_ui`.
- **Mods** (029, DEC-353, DEC-361), aux deux chemins : le moteur WebAssembly du navigateur instancie le
  module de base du mod, extrait du composant ; l'hôte appelle l'ABI réduite (`step`, `on-stop`, `log`,
  `draw`). **Carburant** : le module est **réécrit** à l'export (ou au chargement d'un mod du joueur) par
  un réécrivain à nous en Rust, qui décompte un compteur aux entrées de fonctions et aux têtes de boucles ;
  à zéro, le mod s'arrête seul. Plafond de mémoire par la mémoire maximale du module ; plafond d'objets par
  l'hôte (DEC-352). Essai `fuel_rewrite_stops_a_runaway_mod`.

## 3.40 Ce qui reste bloqué et visible

| Capacité | État au web | Code |
|---|---|---|
| lancer de rayons, mesh shaders | absents de WebGPU | `lost.capability` |
| calcul asynchrone, plusieurs files | une file | `reduced.single_queue` |
| textures éparses | table de pages logicielle (017) | `reduced.sparse` |
| mémoire 64 bits | présente partout, non employée pour son coût (§3.28) | `reduced.memory_32` |
| XR (WebXR) | **tranché** : hors de P8b, reportée avec l'XR (DEC-256) ; `011` le dit | `lost.xr` |
| plusieurs fenêtres | une page | `lost.windows` |
| HDR de l'écran | selon le navigateur ; repli SDR | `reduced.hdr` |
| navigateurs sans WebGPU : Chrome sous Linux hors GPU Intel de 12e génération et plus, Firefox sous Linux, sur Mac Intel et sous Android, Windows ARM64 | refus nommé | `blocked.browser` |
| fils dans un cadre, sous Safari et Firefox | sans fils (ni Document-Isolation-Policy ni COEP `credentialless` sous Safari) | `reduced.threads_in_frame` |
| plein écran de la toile sur iPhone | absent ; page à pleine hauteur (§3.41) | `reduced.fullscreen_ios` |
| verrouillage du pointeur sous iOS et iPadOS | absent | `reduced.pointer_lock` |
| maintien de l'écran allumé, iOS avant 18.4 | absent | `reduced.wake_lock` |
| vibration de la manette sous Firefox et iOS | absente | `reduced.vibration` |
| rendu dans un Worker | repli rare au fil principal (§3.22) | `reduced.render_main_thread` |
| WebAssembly dans le service hors ligne | repli : pas de mode hors ligne (§3.21) | `reduced.offline` |
| navigateurs des consoles | aucune source ; bloqué | `blocked.browser` |
| énergie et chaleur (369) | aucun signal | `lost.power_layer` |

## 3.41 Premier geste du joueur

Le navigateur exige un geste du joueur avant trois actions : reprendre le son (`AudioContext`), verrouiller
le pointeur, passer en plein écran (`002` R24). Le Worker du moteur ne peut pas les faire : l'hôte les fait
sur le fil principal.

1. Le jeu démarre sans attendre ce geste : image, simulation et chargement avancent.
2. Avant le geste, le mélangeur tourne mais l'`AudioContext` reste suspendu ; les blocs de son en trop
   sont jetés, jamais mis en file (D4).
3. L'hôte écoute le premier `pointerdown`, `keydown` ou `touchend` de la page.
4. Dans ce même gestionnaire, il appelle dans l'ordre : `AudioContext.resume()`, puis
   `requestPointerLock()` si le jeu le demande (`project.web.input.pointer_lock_on_start`, défaut
   `false`), puis `requestFullscreen()` si le projet le demande (`project.web.fullscreen_on_start`,
   défaut `false`).
5. Plus tard, une demande du moteur (verrouiller, plein écran) attend le geste suivant ; l'hôte la fait
   alors dans son gestionnaire.
6. Un refus du navigateur se dit au journal et au rapport ; le jeu continue.

**Écran allumé.** Pendant une partie, l'hôte demande `navigator.wakeLock.request("screen")` après le
premier geste (`project.web.wake_lock`, défaut `true`). Il le rend quand l'onglet se cache ou que la
partie s'arrête ; il le redemande au retour. Chrome 84, Firefox 126, Safari 16.4, iOS 18.4 l'ont
(`002` R24) ; ailleurs, le rapport porte `reduced.wake_lock`.

**iPhone.** Safari sur iPhone n'offre le plein écran qu'à la vidéo ; l'iPad l'offre, avec un bouton du
système et un glissement qui le quitte (`002` R24). Sur iPhone, l'hôte ne le demande pas : la toile prend
toute la page visible (hauteur dynamique, marges de sécurité de l'écran), et la page propose l'ajout à
l'écran d'accueil (manifeste en mode `standalone`). Le rapport porte `reduced.fullscreen_ios`. iOS et
iPadOS n'ont pas de verrouillage du pointeur : `reduced.pointer_lock`.

**Rapport par navigateur.** La section « Premier geste » du rapport (§3.5) dit, par navigateur garanti,
ce qui est réduit : `reduced.fullscreen_ios`, `reduced.pointer_lock`, `reduced.wake_lock`,
`reduced.vibration`.

**Essais.** `first_gesture_unlocks_sound_pointer_fullscreen` : en navigateur réel piloté, un clic
synthétisé par le pilote du navigateur reprend le son, verrouille le pointeur et passe en plein écran ;
sans clic, rien de cela n'est tenté. `report_lists_first_gesture_reductions` : le rapport d'un export
porte les quatre codes pour les navigateurs concernés.
