# Étude de recherche — l'export web, état de l'art 2025-2026

> Étude de recherche (DEC-140, DEC-313) de la spec `export-web` (DEC-360). Date : 2026-12-19.
> Elle complète, sans la répéter, l'étude du 2026-11-18 rangée dans la spec 023
> (`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-…` à `004-…`) et l'étude de Trillion3D
> (`015-…` à `021-…` du même dossier). Elle dit ce qui a changé depuis, et ce que chaque technique
> apporte à notre export. Marques : **source** (page nommée en fin), **inférence** (raisonnement pour
> notre moteur), **non vérifié** (source secondaire, ou sources en désaccord).

## 0. Ce qui change depuis l'étude du 2026-11-18

| Sujet | Étude de novembre | Ce que cette recherche ajoute |
|---|---|---|
| Isolation de la page pour les fils | COOP et COEP obligatoires | **Document-Isolation-Policy** : Chrome 137 (bureau) isole un document par un seul en-tête [R3] ; ni Firefox ni Safari ; Safari ne prend pas non plus COEP `credentialless` : sous Safari, seul COEP `require-corp` isole [R24] |
| Appels asynchrones depuis WebAssembly | non traité | **JSPI** (intégration des promesses) : Chrome 137, Firefox 153, Safari 27 [R4, R24] |
| SIMD relâché | contradictoire | Chrome 114, Firefox 146, Safari 27.3 [R8, R24] |
| Mémoire 64 bits | contradictoire | Chrome 133, Firefox 134, Safari 27.3 [R2, R24] |
| Mode de compatibilité de WebGPU | Chrome 146 annoncé | confirmé sur OpenGL ES 3.1 (Chrome 146) ; Direct3D 11 reste un but, pas un fait vu [R11] |
| Sous-groupes | contradictoire | Chrome et Edge seulement ; Firefox et Safari non, sans position [R10] |
| Transport par dictionnaire | Chrome 130 | norme RFC 9842 (septembre 2025) ; Chrome 130, Firefox 161 ; Safari non [R12, R24] |
| WebTransport | Safari 26.4 | confirmé : « Baseline » en mars 2026 [R14] |
| WebCodecs | non traité | Safari 26 ajoute le décodage et le codage audio ; la vidéo existait depuis 16.4 [R13] |
| Compression de textures sur le GPU au chargement | non traité | Ludicon Spark et `spark.js` : BC7 et ASTC encodés sur le GPU par WebGPU [R16] |

## 1. Le navigateur en décembre 2026

### 1.1 WebGPU

- **Livré par défaut** : Chrome et Edge (Windows, macOS, ChromeOS ; Android 12+ sur Qualcomm et ARM),
  Firefox 141 (Windows) et 145 (macOS ARM), Safari 26 (macOS, iOS, iPadOS, visionOS). **source** [R1].
- **Pas encore par défaut** : Firefox sous Linux et Android ; Chrome sous Linux hors quelques GPU.
  **source** [R1], et la page d'état du groupe citée par l'étude de novembre.
- **Mode de compatibilité** : l'application demande `featureLevel: "compatibility"` ; Chrome 146 le fait
  tourner sur OpenGL ES 3.1. L'option `core-features-and-limits` lève les restrictions quand l'appareil
  la porte. **source** [R11]. **Inférence** : ce mode ouvre de vieux Android, mais retire les tampons
  de stockage à l'étage des sommets ; un rendu piloté par le GPU n'y tient pas. Il devient un palier
  d'export à mesurer, jamais un défaut (DEC-214).
- **Sous-groupes** : Chrome 134 (avec `shader-f16`), Chrome et Edge seulement ; Firefox et Safari ne les
  ont pas. **source** [R10]. **Inférence** : une variante de pipeline avec, une sans ; le choix se fait à
  l'ouverture de l'appareil.

### 1.2 WebAssembly

- **WebAssembly 3.0** est une recommandation du W3C depuis septembre 2025 : ramasse-miettes, mémoire
  64 bits, exceptions (`exnref`), appels terminaux, SIMD relâché, mémoires multiples. **source** [R2].
- **Mémoire 64 bits** : Chrome 133, Firefox 134, Safari 27.3 (table MDN de décembre 2026). Le blog de
  SpiderMonkey dit qu'elle coûte de 10 % à 100 % de vitesse, faute de bornes gratuites. **source** [R2,
  R24]. **Inférence** : tous les navigateurs l'ont ; seul son coût la refuse. Notre export reste en
  32 bits, 4 Gio au plus, tant que `bench/web-memoire` ne montre pas un coût faible.
- **SIMD relâché** : Chrome 114, Firefox 146, Safari 27.3 [R24]. Résultats **définis par la machine** (un `fma` fusionné ou non, par exemple).
  **Inférence** : interdit dans tout calcul qui doit rester identique d'une machine à l'autre
  (`math.deterministic`) ; permis ailleurs, en variante choisie au chargement. **source** [R8].
- **JSPI** : un module WebAssembly attend une promesse du navigateur sans se découper. Chrome 137,
  Firefox 153, Safari 27. **source** [R4, R24]. **Inférence** : utile pour lire un fichier OPFS en mode
  asynchrone depuis le code de chargement ; **jamais** sur le chemin d'une image ; repli par messages
  pour un navigateur plus ancien.
- **Fils en Rust** : toujours un compilateur de nuit et `-Z build-std` pour `+atomics` sur
  `wasm32-unknown-unknown` ; `wasm-bindgen-rayon` 1.3 et `wasm-bindgen-spawn` le disent ; aucune
  annonce de stabilisation vue. **source** [R5]. DEC-212 reste donc juste.
- **Démarrage** : V8 garde en cache le code optimisé d'un module chargé en flux
  (`compileStreaming`), à la même adresse, au-delà d'une taille seuil ; un grand module peut demander
  de 30 s à une minute d'optimisation complète. **source** [R6]. Safari 26.2 ajoute des options de
  compilation en flux (notes de WebKit 26.6, **non vérifié** dans le détail).

### 1.3 Isolation de la page

- COOP `same-origin` et COEP `require-corp` ou `credentialless` donnent `crossOriginIsolated`, donc la
  mémoire partagée. **source** (étude de novembre, guide de Chrome).
- **Safari ne prend pas `credentialless`** (COEP depuis 15.2, `require-corp` seul). Firefox le prend
  depuis 119, Chrome depuis 96. **source** [R24]. **Inférence** : l'export envoie COEP `require-corp`
  par défaut, avec `Cross-Origin-Resource-Policy` sur chaque fichier servi ; `credentialless` reste une
  option pour un site qui charge des ressources tierces sans cet en-tête.
- **Document-Isolation-Policy** (Chrome 137 au bureau, Chrome Android 146 ; ni Firefox ni Safari) : un seul en-tête, deux modes
  (`isolate-and-require-corp`, `isolate-and-credentialless`) ; il vaut par cadre, sans exiger quoi que ce
  soit des cadres enfants. Un rapport de WordPress l'a vu marcher sans COOP ni COEP (Chrome 145).
  **source** [R3, R24]. **Inférence** : un jeu posé dans un cadre d'un site de jeux peut avoir ses fils
  sous Chrome et Edge sans que le site hôte change ses en-têtes ; sous Safari et Firefox, ce jeu reste
  sans fils, et le rapport le dit. L'export envoie les deux formes ; la page lit
  `crossOriginIsolated` et choisit le binaire (DEC-211).

### 1.4 Stockage, transport, son, vidéo

- **OPFS** : `createSyncAccessHandle` est « largement disponible » depuis mars 2023, dans un Worker.
  Une mesure informelle donne 90 ms pour 100 Mo, contre 850 ms en IndexedDB. Safari ne prend pas
  l'option `mode` (accès à plusieurs). **source** [R9].
- **Compression du transport** : `zstd` (Safari depuis 26.3) et Brotli ; le transport par dictionnaire
  (RFC 9842) dans Chrome 130, Edge et Firefox 161 ; Safari non. **source** [R12, R24]. **Inférence** :
  un correctif de jeu se compresse contre la version précédente (dictionnaire) sous Chrome, Edge et
  Firefox ; sous Safari, repli sur la compression simple.
- **WebTransport** : « Baseline » depuis Safari 26.4 (mars 2026). **source** [R14].
- **WebCodecs** : vidéo depuis Safari 16.4 ; audio en Safari 26. Un écart de décodage Opus est signalé
  sur macOS 26. **source** [R13]. **Inférence** : les vidéos du jeu (cinématiques, textures vidéo)
  se décodent par WebCodecs, sans élément `<video>` ni copie inutile.
- **Son** : `AudioWorklet` appelle un bloc de 128 images ; un tampon circulaire sans attente dans une
  mémoire partagée évite les messages, qui allouent. **source** [R15]. Repli sans mémoire partagée : des
  messages de blocs, avec une file plus longue.

### 1.5 Textures

- **Basis Universal 2.x** : ETC1S, UASTC LDR et **UASTC HDR 4×4** (ASTC HDR standard, transcodé vite en
  BC6H). Conteneur KTX 2.0. Code Apache-2.0, en C++ ; le transcodeur se compile en WebAssembly.
  **source** [R17]. Un transcodeur WebAssembly optimisé existe à part (Khronos, [R18]).
- **Encodage sur le GPU au chargement** : Ludicon Spark encode BC7 et ASTC par des programmes de calcul
  WebGPU, depuis une image compressée ordinaire. Licence : JavaScript MIT, mais programmes sous contrat
  d'utilisation, payant en usage commercial. **source** [R16]. **Inférence** : la technique est
  intéressante (petits fichiers JPEG ou AVIF sur le réseau, format GPU en mémoire) ; le produit n'entre
  pas (licence hors liste blanche). Une voie à nous se mesure contre Basis au banc des textures.

## 2. Ce que font les autres moteurs (niveau à battre)

| Moteur | Rendu web | Fils | Ce qui est sûr | Source |
|---|---|---|---|---|
| Unity 6 | WebGL 2 par défaut ; WebGPU « expérimental » dans le manuel 6.1 à 6.7 ; un billet de septembre 2026 le dit prêt en 6.6 | oui pour le code C++ du moteur et les tâches Burst (6.4 et suivants, option « Enable Native C/C++ Multithreading », page isolée) ; le code C# du jeu reste sur le fil principal | repli WebGL 2 automatique | [R19], [R25] (**non vérifié** pour 6.6) |
| Godot 4.3 à 4.6 | WebGL 2 seul (rendu « compatibilité ») ; Forward+ absent du web | un fil par défaut depuis 4.3, fils en option | WebGPU seulement dans une copie de la communauté (mai 2026) | [R20] |
| PlayCanvas 2.x | WebGPU et WebGL 2 ; 2.19 ajoute un rendu par calcul en WebGPU | — | annonce « environ 85 % des joueurs » en WebGPU | [R21] |
| Bevy | WebGPU depuis 0.11 ; WebGL 2 reste le défaut | pas de fils internes au web | — | [R22] |
| Babylon.js | WebGPU et WebGL | — | aucune source lue ici | **non vérifié** |
| Unreal | **aucune cible web** ; diffusion de l'image seulement | — | étude `001-…` | [S1 à S7 de `001`] |

**Inférence.** Personne ne livre par défaut un export WebGPU avec fils, rendu piloté par le GPU et
rapport de ce qui est perdu. Le niveau à battre, mesure par mesure :

| Mesure | Meilleur constaté | Notre but |
|---|---|---|
| Rendu | WebGPU en option ou par défaut avec repli WebGL 2 | WebGPU seul, variantes par capacité, refus nommé sinon (DEC-142) |
| Fils | fils pour le code natif du moteur et Burst (Unity 6.4), jamais pour le code du jeu ; un fil par défaut (Godot) ; aucun (Bevy) | fils et SIMD pour le moteur **et** le code du jeu quand la page est isolée, par COOP-COEP ou par Document-Isolation-Policy ; un fil sinon |
| Démarrage | non publié de façon comparable | temps jusqu'à la première image publié par banc (froid, chaud) |
| Ce qui est perdu | non dit | rapport par fonction et par navigateur, avant l'export (T3D-8) |

## 3. Brevets

- **Demande US 2024/0335746** (« chargement incrémental des assets d'un jeu » selon l'état du jeu
  envoyé par un serveur) : publiée le 2024-10-10 ; **aucun brevet accordé trouvé**. **source** [R23].
  **Inférence** : notre chargement suit la caméra et la zone (017), sans état de jeu venu d'un serveur ;
  le conseil en brevets lit les revendications avant le lot du chargement en flux (DEC-214).
- **US 10,987,579** (EA, rendu 2,5D) : non relu ici ; reste au conseil (DEC-214).
- Transport par dictionnaire, zstd, WebTransport : normes de l'IETF et du W3C, sous leurs politiques de
  brevets ; aucun brevet de tiers vu. **non vérifié** par un conseil.

## 4. Ce que la spec retient (renvois)

| Technique | Retenue ? | Où dans la spec |
|---|:---:|---|
| WebGPU par variantes de capacités ; compatibilité comme palier mesuré | oui | partie `006`, §3.30 |
| Deux binaires, choix par `crossOriginIsolated` ; Document-Isolation-Policy en plus de COOP-COEP | oui | partie `006`, §3.26 |
| SIMD de base partout ; SIMD relâché hors du calcul identique | oui | partie `006`, §3.27 |
| Mémoire 64 bits | non (coût seul, mesuré par `bench/web-memoire`) | partie `006`, §3.28 |
| JSPI pour le seul chargement, repli par messages | oui, en option | partie `006`, §3.33 |
| Code compilé gardé en cache : adresse par empreinte, petit module de démarrage | oui | partie `006`, §3.29 |
| OPFS en Worker, IndexedDB pour la table, persistance demandée | oui | partie `006`, §3.33 |
| Transport par dictionnaire pour les correctifs | oui, en option (Chrome, Edge, Firefox) | partie `006`, §3.34 |
| WebCodecs pour les vidéos du jeu | oui | partie `006`, §3.35 |
| `AudioWorklet` et tampon circulaire | oui | partie `006`, §3.35 |
| Basis UASTC (LDR et HDR) ; transcodeur à nous en Rust | oui, à trancher par banc et question | partie `006`, §3.32 ; question B |
| Encodage BC7 et ASTC sur le GPU au chargement | à mesurer (voie à nous) ; Spark refusé (licence) | partie `006`, §3.32 |

## Sources (lues le 2026-12-19)

- [R1] web.dev, « WebGPU is now supported in major browsers » (2025-11-25) : https://web.dev/blog/webgpu-supported-major-browsers ; état du groupe : https://github.com/gpuweb/gpuweb/wiki/implementation-status
- [R2] WebAssembly 3.0 : https://webassembly.org/news/2025-09-17-wasm-3.0/ ; caniuse mémoire 64 bits : https://caniuse.com/wf-wasm-memory64 ; SpiderMonkey, « Is Memory64 actually worth using? » : https://spidermonkey.dev/blog/2025/01/15/is-memory64-actually-worth-using.html ; WebKit bug 300538 : https://bugs.webkit.org/show_bug.cgi?id=300538
- [R3] Chrome, « Document Isolation Policy » : https://developer.chrome.com/blog/document-isolation-policy ; intention de livrer : https://groups.google.com/a/chromium.org/g/blink-dev/c/cFuPRXcpc84 ; WordPress, ticket 64766 : https://core.trac.wordpress.org/ticket/64766
- [R4] V8, « Introducing JSPI » : https://v8.dev/blog/jspi ; intention de livrer de Chrome : https://groups.google.com/a/chromium.org/g/blink-dev/c/w_jCD4gf7Bc ; Mozilla : https://groups.google.com/a/mozilla.org/g/dev-platform/c/8cOxM-dWaNs
- [R5] `wasm-bindgen-rayon` : https://docs.rs/wasm-bindgen-rayon ; `wasm-bindgen-spawn` : https://docs.rs/crate/wasm-bindgen-spawn/latest ; cible `wasm32-wasip1-threads` : https://doc.rust-lang.org/rustc/platform-support/wasm32-wasip1-threads.html
- [R6] V8, « Code caching for WebAssembly developers » : https://v8.dev/blog/wasm-code-caching ; « WebAssembly compilation pipeline » : https://v8.dev/docs/wasm-compilation-pipeline
- [R8] caniuse SIMD relâché : https://caniuse.com/wf-wasm-simd-relaxed ; WebKit bug 309934 : https://bugs.webkit.org/show_bug.cgi?id=309934 ; Safari Technology Preview 250 : https://webkit.org/blog/18191/release-notes-for-safari-technology-preview-250/
- [R9] MDN `createSyncAccessHandle` : https://developer.mozilla.org/en-US/docs/Web/API/FileSystemFileHandle/createSyncAccessHandle ; caniuse option `mode` : https://caniuse.com/mdn-api_filesystemfilehandle_createsyncaccesshandle_mode
- [R10] caniuse sous-groupes : https://caniuse.com/wf-webgpu-subgroups ; Chrome, « New in WebGPU 134 » : https://developer.chrome.com/blog/new-in-webgpu-134
- [R11] Chrome, « New in WebGPU 139 » : https://developer.chrome.com/blog/new-in-webgpu-139 ; « New in WebGPU 146 » : https://developer.chrome.com/blog/new-in-webgpu-146
- [R12] MDN, transport par dictionnaire : https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/Compression_Dictionary_Transport ; RFC 9842 : https://datatracker.ietf.org/doc/rfc9842/ ; caniuse zstd : https://caniuse.com/zstd
- [R13] Notes de Safari 26 : https://developer.apple.com/documentation/safari-release-notes/safari-26-release-notes ; caniuse WebCodecs : https://caniuse.com/webcodecs ; WebKit bug 327697 : https://bugs.webkit.org/show_bug.cgi?id=327697
- [R14] WebRTC.ventures, « WebTransport is now Baseline » (avril 2026) : https://webrtc.ventures/2026/04/webtransport-is-now-baseline-what-it-means-for-real-time-media/ ; notes de Safari 26.4 : https://developer.apple.com/documentation/safari-release-notes/safari-26_4-release-notes
- [R15] Chrome, « Audio worklet design pattern » : https://developer.chrome.com/blog/audio-worklet-design-pattern ; `ringbuf.js` : https://github.com/padenot/ringbuf.js
- [R16] Ludicon, `spark.js` : https://github.com/Ludicon/spark.js ; « Choosing Texture Formats for WebGPU applications » : https://www.ludicon.com/castano/blog/?p=1595
- [R17] Basis Universal, README v2.x : https://skia.googlesource.com/external/github.com/BinomialLLC/basis_universal/+show/HEAD/README.md
- [R18] Transcodeurs WebAssembly de Basis : https://github.com/lexaknyazev/Basis-Universal-Transcoders
- [R19] Unity, manuel « WebGPU » (6.4) : https://docs.unity3d.com/Manual/WebGPU.html ; manuel 6.7 alpha : https://docs.unity3d.com/6000.7/Documentation/Manual/web-graphics-apis-intro.html ; billet tiers sur 6.6 : https://alternativeto.net/news/2026/9/unity-6-6-adds-webgpu-build-analysis-and-coreclr-prep/
- [R20] Godot, « Exporting for the Web » (4.6) : https://docs.godotengine.org/en/4.6/tutorials/export/exporting_for_web.html ; copie WebGPU de la communauté : https://github.com/dwalter/godotwebgpu
- [R21] PlayCanvas, moteur : https://playcanvas.com/products/engine ; billet SuperSplat et WebGPU : https://blog.playcanvas.com/new-in-supersplat-webgpu-and-streaming-bring-huge-performance-wins
- [R22] Bevy, « Bevy + WebGPU » : https://bevy.org/news/bevy-webgpu/ ; PR 12205 : https://github.com/bevyengine/bevy/pull/12205
- [R23] Demande 20240335746 : https://ipiq.io/patents/5208051
- [R24] MDN, données de compatibilité des navigateurs (`@mdn/browser-compat-data` 8.1.14, 2026-12-17) : https://github.com/mdn/browser-compat-data ; en-tête COEP : https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cross-Origin-Embedder-Policy ; Document-Isolation-Policy, `webassembly.memory64`, `webassembly.relaxed-SIMD`, `webassembly.jspi`, `Use-As-Dictionary`, `Navigator.deviceMemory`, `WakeLock`, `Element.requestFullscreen`, `Element.requestPointerLock`, `WorkerNavigator.gpu`
- [R25] Unity, « Multithreading with Burst in Unity Web » (6.4) : https://docs.unity3d.com/Manual/web-multithreading-burst.html ; « Introduction to Web multithreading » : https://docs.unity3d.com/Manual/web-multithreading-intro.html
