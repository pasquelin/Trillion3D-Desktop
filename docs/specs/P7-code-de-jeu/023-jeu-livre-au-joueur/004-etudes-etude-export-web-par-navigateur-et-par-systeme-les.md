# Étude — l'export d'un moteur natif vers le web — partie 2/2
Index : [etude-export-web.md](002-etudes-etude-export-web.md)

## 4. Par navigateur et par système (les deux chemins : Trillion3D tourne dans les mêmes navigateurs)

| Système | Navigateur | WebGPU | Textures | Points d'attention |
|---------|------------|--------|----------|--------------------|
| **Windows** x86-64 | Chrome, Edge | oui (113) | BC | la mieux couverte |
| | Firefox | oui (141) | BC | moteur wgpu : écarts possibles avec Chrome sur les shaders |
| **Windows ARM64** | Chrome | drapeau | — | **bloqué** par défaut, visible |
| **macOS** Apple Silicon | Safari 26 ; Chrome | oui | BC, ASTC | `credentialless` non fiable pour les fils |
| | Firefox | oui (145 sur macOS 26+, 147 partout) | — | — |
| **Linux** | Chrome | Intel Gen12+ (144), NVIDIA/Wayland (147), le reste en drapeau | BC ; ASTC sur ARM | beaucoup de GPU **bloqués** |
| | Firefox | version de nuit | — | prévu en 2026, **non vérifié** |
| **Android** | Chrome | oui, Android 12+ (121) ; Imagination Android 16+ (139) ; Xclipse à décider | ASTC, ETC2 ; BC faible sur Adreno 6xx | compatibilité (146) utile ; mémoire variable |
| | Firefox | drapeau | — | **bloqué** |
| **iOS, iPadOS, visionOS** | Safari et tous les navigateurs (WebKit) | oui (26) | ASTC, ETC2 | quelques centaines de Mo fiables ; mémoire partagée fragile ; stockage plafonné à 7 jours hors installation |
| **Xbox, PlayStation** | navigateur de console | **non vérifié** | — | aucune source ; **bloqué et visible** (DEC-142) |

WebTransport : Chrome 97+, Firefox 114+, Safari 26.4 (étude multijoueur et caniuse).

Les cases « — » signifient « non lu » ; elles ne signifient pas « non pris en charge ».
Chiffres : section 3 et leurs sources.

---

## 5. Ce qui fera de l'export le meilleur

**Combinaison recommandée** (tout **inférence** sur des sources déjà citées ; chemin entre parenthèses) :

1. *(chemin 2)* **WebGPU-only, par variantes de capacités.** Pas de WebGL, pas de moteur parallèle : une famille de
   pipelines par capacité demandée (sous-groupes, demi-flottants, extensions de texture), choisie à
   l'ouverture de l'appareil ; un seul chemin de compatibilité (Chrome 146) exposé comme palier
   d'export, activé seulement si un banc le justifie.
2. *(chemin 2)* **Rendu piloté par le GPU, peu de commandes.** Le coût de 24 à 71 µs par lancement d'API
   (arXiv 2604.02344) rend la fusion de passes et le dessin indirect **plus** utiles sur le web que
   sur le natif. C'est le meilleur levier pour tenir 120 images par seconde. Cela rejoint T-GPU-9,
   T-GPU-10 et T-GPU-11.
3. *(les deux)* **Deux binaires, un choix au chargement.** Variante « fils + SIMD » quand `crossOriginIsolated`
   est vrai ; variante « un fil » sinon. Le jeu fonctionne dans les deux, plus lentement dans la
   seconde. Aucun site ne doit imposer l'hébergement.
4. *(les deux)* **Rien ne bloque le fil principal du navigateur.** Récupération réseau, décodage, transcodage de
   textures, compilation de pipelines, OPFS, audio : sur des fils dédiés ou des Workers ; le fil
   principal ne fait que relayer événements, entrées et présentation.
5. *(les deux)* **Textures universelles + choix par appareil.** Basis (T-IO-7) comme défaut ; si le banc montre
   que deux jeux natifs (BC et ASTC) rendent un temps de chargement ou une qualité supérieurs, ils
   passent en option d'export pour les appareils connus.
6. *(chemin 2)* **Cache d'assets reconstruisible, adressé par contenu**, dans OPFS, avec une table dans IndexedDB,
   demande de persistance, et un chemin de repli sans stockage (Safari non installé).
7. *(les deux)* **Transport en interface** avec WebTransport d'abord, WebSocket en repli ; un navigateur n'héberge
   jamais.
8. *(les deux)* **Rapport d'export honnête** (T3D-8) : pour chaque système (rayons, mesh, mémoire, fils), ce
   qui est gardé, réduit ou perdu, **et pour quel navigateur**.

**Pourquoi ça bat ce qui existe.** Les moteurs de §3.11 livrent WebGPU en option ou pas du tout ; aucun, d'après
les sources lues, ne présente un rapport d'export par capacité et par navigateur. **Restent des paris** : la
qualité du WGSL produit par Slang, le coût de transcodage des textures, le gain réel des fils.

---

## 6. Ce que les designs de P1 doivent prévoir dès maintenant

Valent pour les deux chemins (§0). Lus en lecture seule : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`,
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`.

Ce que ces designs disent aujourd'hui :
- `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : « `wasm32` est conçu sans être prouvé en P1 » ; le calcul identique d'une architecture
  à l'autre est joué sur arm64, x86-64 et **`wasm32-wasip1`** sous `wasmtime`, et « wasm32 entre à
  P8 » pour les valeurs figées.
- `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (B5, `prep-ecs-xarch`) et `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17 : étape de CI `xarch-identity` sur
  `wasm32-wasip1`, `wasmtime` en exécuteur, outil de CI jamais lié.
- `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : table « Export web » (§ « Export web ») : pas fixe gardé à la cadence que l'export
  choisit ; pistes appariées et rembobinage perdus ; exigence pour `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (§13).

| # | Ce que le design doit prévoir | Design et section | Pourquoi |
|---|-------------------------------|-------------------|----------|
| P1-1 (les deux) | **La cible navigateur est `wasm32-unknown-unknown`, pas `wasm32-wasip1`.** Ajouter à `xarch-identity` (ou à une étape voisine) un contrôle des crates de l'ensemble d'export pour `wasm32-unknown-unknown` : compilation, **et analyse statique** (`disallowed_methods` de clippy, configuration propre à l'étape) qui refuse fils, système de fichiers et horloge système. Un profil Cargo web à part, avec `panic = "abort"`. | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17 ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (tableau de l'identité d'architecture) | Un test réussi sous `wasip1` ne prouve pas que le navigateur compile. Ces appels se compilent sur cette cible et échouent à l'exécution (§0) : seule l'analyse statique évite de découvrir à P8 que `std::fs`, `std::time::Instant` ou `std::thread` ont été utilisés dans un crate central. |
| P1-2 (les deux ; réserve de Workers : chemin 2) | **Le fil d'exécution est un fournisseur.** `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` doit pouvoir tourner avec **zéro fil de travail** (tout sur le fil appelant, en tranches) et avec une **réserve de Workers** sans attente bloquante. Aucune attente de tâche ne bloque le fil principal. | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (modèle de tâches, §« Export web »), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (tâches et fils) | Sans en-têtes COOP/COEP, pas de mémoire partagée (§3.6). `Atomics.wait` est interdit sur le fil principal. |
| P1-3 (les deux) | **La boucle de frame est appelée par l'hôte.** Sur le web, c'est `requestAnimationFrame` qui appelle le moteur ; le moteur ne possède pas une boucle `loop {}`. `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` doit exposer un point d'entrée « avance d'une image avec cette heure externe » (les « horloges externes » de la seconde passe existent déjà) et un mode où l'entrée est lue avant la simulation. | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §« Export web » et §13 ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (vocabulaire du temps) | Le navigateur cadence ; l'heure d'affichage n'est pas demandable (`etude-affichage-latence.md`). |
| P1-5 (les deux) | **Aucun accès direct au système de fichiers dans le cœur.** Tout passe par une interface « stockage » (lecture asynchrone, écriture, liste) avec réalisations : fichiers natifs, OPFS, mémoire. `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (fichiers TOML) et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (fichiers de scène) lisent par cette interface. | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (lecture/écriture des fichiers), `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (écrivain/lecteur), `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | `wasm32-unknown-unknown` n'a pas de système de fichiers ; OPFS est asynchrone et en Worker. |
| P1-6 (les deux) | **Mémoire : un budget et un allocateur interchangeable.** Le design du socle mémoire (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) doit dire que la mémoire WebAssembly **ne diminue pas** (connu de la spécification, non relu ici) : arènes réutilisées plutôt que rendues, budgets déclarés par classe d'appareil, aucune hypothèse de 4 Gio. | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (mémoire, arènes), `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (stockage de composants) | iOS : quelques centaines de Mo fiables (§3.6). |
| P1-7 (les deux) | **Pas de panique rattrapée sur le web.** Le profil web est à part, en `panic = "abort"` (Cargo règle la panique pour tout l'exécutable, `game-release` garde l'attrape par système, DEC-204) ; aucune API de P1 ne dépend d'une reprise après panique. Les erreurs sont des valeurs. | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (erreurs) | Les exceptions WebAssembly sont incertaines (§3.6). |
| P1-8 (les deux) | **Le fil principal du navigateur n'est pas un fil de travail.** `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : une commande lancée depuis la page (console, MCP, UTCP) passe par un canal asynchrone, jamais par un verrou. | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (exécution des commandes), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | Règle d'AGENTS : « rien ne bloque une frame ». |

**Ce qui n'est pas à changer en P1** : aucune limite du web ne doit entrer dans le natif
(T3D-3) ; ces points demandent des **interfaces**, pas des plafonds.

---

## 7. Où le reste se range dans le plan

- **P2** (chemin 2 ; `rhi.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`) : une réalisation WebGPU de la couche d'accès, même non
  mesurée avant P8 (DEC-142) ; limites demandées à l'ouverture ; liaison bornée (§3.2) ; une seule file ; extensions
  lues comme capacités, une famille de pipelines par capacité ; Slang vers WGSL en CI avec le rapport des capacités
  interdites (§3.5) ; coût d'un lancement d'API dans le profileur.
- **P3** (chemin 2) : le dessin indirect de niveau 1 suffit à tout le rendu virtualisé (T-GPU-11) ; passes fusionnées.
- **P4** (les deux ; le cache et le streaming sont du chemin 2) : cuisson d'un jeu de textures universel en plus du natif ; unités de téléchargement adressées par contenu ;
  manifeste lisible sans système de fichiers ; compression de transport sur ce qui n'est pas déjà compressé ; lecture des
  brevets (§2).
- **P5** (chemin 1 surtout) : Jolt existe côté web dans un worker ; l'export vérifie les réglages et limite les corps.
- **P6** (chemin 2 les réalise ; chemin 1 : demandes à Trillion3D) : audio sur worklet de 128 images, tampon circulaire ; arbre d'interface en éléments de page ; manette par
  interrogation avant la simulation, vibration détectée.
- **P6** (les deux) : plafond de PNJ lié aux budgets d'export.
- **P7** (les deux) : frontière d'API jeu-moteur en descripteurs (T-JEU-3) ; le jeu est un `.wasm` séparé, chargeable à la demande ;
  mêmes interfaces de mods (DEC-203).
- **P8** : deux designs. `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (chemin 1) : conversion, liste des demandes à Trillion3D, rapport.
  `export-web-webgpu.md` (chemin 2) : tout le reste de ce chapitre, serveur de développement avec en-têtes,
  deux binaires, bancs `prep-web-*`.
- **P9** (les deux) : transports WebTransport et WebSocket ; client web seulement (DEC-168) ; certificat par empreinte.

---

## 8. Bancs de préparation

Tous à lancer **avant** de choisir (chemins : §0). La machine de mesure du moment est un MacBook Pro M2 Max
(macOS, Metal) ; ce qu'elle ne mesure pas (Chrome sur Windows avec D3D12, Android, Linux) est
**bloqué** et nommé (DEC-142). Chaque banc publie machine, navigateur, version, commande, commit.

| Banc | Question | Mesure | Dépendance |
|------|----------|--------|------------|
| `prep-web-wasm-compile` | Les crates de P1 se compilent-ils pour `wasm32-unknown-unknown` sans fils ? Taille du `.wasm` avant/après `wasm-opt`, par crate | taille, durée de `compileStreaming` en navigateur, temps jusqu'à la première image | P1 |
| `prep-web-threads` | Gain des fils sur les systèmes du moteur ; coût du chemin sans fils ; comportement avec et sans isolation | durée de la simulation d'une scène fixe, avec 1, 2, 4, 8 Workers ; résultat par navigateur | P1 |
| `prep-web-shaders` | Qualité du WGSL produit par Slang ; conformité à Naga et à Tint ; temps de création de pipeline | instructions, temps de compilation de pipeline asynchrone, résultat de validation sur deux validateurs | P2 |
| `prep-web-dispatch` | Combien de commandes par image tiennent à 60 et à 120 images par seconde | commandes par image, par navigateur, avec et sans dessin indirect | P2, P3 |
| `prep-web-textures` | Basis (ETC1S, UASTC) contre deux jeux natifs (BC, ASTC) | taille disque, temps de transcodage en Mo/s, erreur FLIP et PSNR, mémoire de pic | P4 |
| `prep-web-streaming` | Débit utile de chargement par HTTP/2 et HTTP/3, avec zstd, Brotli, plages | octets utiles par seconde, temps jusqu'à la première image jouable, requêtes simultanées utiles | P4 |
| `prep-web-storage` | OPFS contre IndexedDB contre Cache ; effet du plafond de Safari | débit de lecture et d'écriture d'un bloc de 64 Mo ; reprise après redémarrage | P4 |
| `prep-web-audio` | Latence et craquements d'un AudioWorklet avec et sans mémoire partagée | rapport d'underruns sur 10 minutes, latence de sortie annoncée | P6 |
| `prep-web-transport` | WebTransport contre WebSocket : latence, pertes, taille de datagramme, avec un serveur natif | médiane, 99e centile, taux de perte sous réseau simulé | P9 |
| `prep-web-memory` | Mémoire utile d'un téléphone Safari et d'un téléphone Chrome | plus grande allocation réussie, plafond après rechargements | P8 |

Aucun de ces bancs n'a été lancé ici.

---

## 9. Ce qui n'est pas vérifié

- **Brevets** : aucune revendication lue ; traduction de shaders : aucun résultat, ce qui ne prouve rien ;
  ASTC, BC7, ETC2, zstd, Brotli, QUIC : non recherchés.
- **Safari et Firefox** pour sous-groupes, immédiats, mémoire 64 bits, SIMD relâchés, exceptions :
  tableaux contradictoires ou absents. Couverture mondiale de WebGPU (82–85 %) : chiffres secondaires.
- Godot, Unity, Bevy : sources secondaires ; Babylon.js, three.js, Flax, consoles : pas de source.
- Limites de taille de tampon, de mémoire de groupe, d'invocations ; `trunk`, `jco`, licences de
  `wasm-bindgen`, `wasm-opt`, Dawn ; transcodeur Basis en Rust ; requêtes par plage, HTTP/3, service
  workers : non lus ou non vérifiés.
- **Aucune source solide** pour : débit de transcodage en WebAssembly ; WebAssembly contre natif sur un jeu
  3D ; 60 ou 120 images par seconde mesurées dans un navigateur.
- Connaissances générales non relues dans les normes : précision de l'horloge, attente interdite sur le fil
  principal, mémoire WebAssembly qui ne diminue pas, absence de socket d'écoute dans un navigateur.
  Plafond de sept jours de Safari : guide de date incertaine.
- Les deux faits sur `wasm32-unknown-unknown` (§0) sont vérifiés sur la bibliothèque standard de Rust 1.100.0.
- **Rien n'a été mesuré** ; aucun chiffre n'est celui de notre moteur.

---

## 10. Dix recommandations

1. *(chemin 2)* **WebGPU seul, par variantes de capacités** : une famille de pipelines par capacité demandée à
   l'ouverture (sous-groupes, demi-flottants, extensions de texture), un rapport d'export par
   navigateur ; le mode de compatibilité de Chrome comme palier à décider après banc (P2, P8,
   `prep-web-shaders`).
2. *(les deux)* **Compiler tôt pour `wasm32-unknown-unknown`** : un contrôle de compilation en CI pour les crates
   de l'ensemble d'export dès `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17 (étape voisine de `xarch-identity`), avec une analyse
   statique (compiler ne prouve rien, §0) ; aucun `std::fs`, `std::thread` ni horloge système dans les
   crates centrales ; un profil web à part en `panic = "abort"`
   (P1, `prep-web-wasm-compile`).
3. *(les deux)* **Le fil d'exécution est un fournisseur** : l'ordonnanceur tourne avec zéro fil de travail ou
   avec une réserve de Workers, sans jamais bloquer le fil principal (P1 `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
   `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
4. *(les deux)* **La boucle de frame est appelée par l'hôte** (`requestAnimationFrame`) : un point d'entrée
   « une image, heure externe » dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1, P8).
5. *(les deux)* **Deux binaires** : « fils + SIMD » quand la page est isolée, « un fil » sinon ; budget de mémoire
   par classe d'appareil (iOS : quelques centaines de Mo) ; ne jamais fonder le design sur Memory64
   (P1, P8, `prep-web-threads`, `prep-web-memory`).
6. *(chemin 2)* **Slang vers WGSL hors ligne, validation de CI sur deux validateurs (Naga et Tint)**, refus visible
   d'un shader qui emploie rayons, mesh ou tessellation (P2, P8, `prep-web-shaders`).
7. *(chemin 2)* **Peu de commandes d'API, beaucoup de calcul** : fusion de passes et dessin indirect de niveau 1
   suffisent à tout le rendu à l'export ; le coût par lancement (24–71 µs) est publié dans le
   profileur (P2, P3, `prep-web-dispatch`).
8. *(textures : les deux ; cache : chemin 2)* **Textures : Basis par défaut (T-IO-7), choix par appareil si le banc le justifie**, cache
   d'assets adressé par contenu dans OPFS, persistance demandée, reconstruction possible
   (P4, P8, `prep-web-textures`, `prep-web-storage`, `prep-web-streaming`).
9. *(chemin 2 les réalise ; chemin 1 : demandes)* **Réseau : WebTransport d'abord, WebSocket en repli, un navigateur n'héberge jamais** (DEC-168
   inchangée) ; audio sur AudioWorklet de 128 images avec tampon circulaire ; manette par
   interrogation avant la simulation (P9, P6).
10. *(les deux)* **Brevets** : faire lire par le conseil en brevets la demande 20240335746, le brevet US
    10,987,579 et les revendications sur la traduction de shaders et les formats de texture, avant
    le design de P4 et de P8 (DEC-149 élargie).

---

## 11. Décisions du mainteneur (elles remplacent les questions de la première version)

Questionnaire du 2026-11-18 (DEC-088) ; le conseil de l'étude est suivi, sauf DEC-215.

- **DEC-211** : deux binaires, avec fils et SIMD quand la page est isolée (COOP et COEP), à un seul fil
  sinon ; la page choisit au démarrage. L'export fournit un serveur de développement avec les bons
  en-têtes. Le moteur sait tourner avec zéro fil de travail ; rien ne bloque le fil principal.
- **DEC-212** : la variante à fils peut employer un compilateur de nuit à date épinglée, isolé dans
  l'outil d'export web et pour cette variante seule ; le reste du dépôt reste en Rust stable (DEC-118) ;
  retour au stable dès qu'il sait produire cette variante.
- **DEC-213** : navigateurs garantis et testés à chaque version : Chrome, Edge, Safari 26, Firefox sur
  Windows et macOS ; ailleurs, le jeu dit que le navigateur bloque (DEC-142).
- **DEC-214** : textures universelles (Basis) par défaut, formats natifs par appareil seulement si un
  banc le justifie (T-IO-7) ; mode de compatibilité de Chrome mesuré avant d'être un palier ; `wasm-pack`
  remplacé par cargo, `wasm-bindgen` et `wasm-opt`, licences relues ; pas d'export en flux vidéo dans P8
  (question rouverte avec P9) ; le conseil en brevets lit les brevets de chargement en flux avant les
  designs de P4 et de P8.
- **DEC-215** : deux chemins d'export web ; Trillion3D reste le principal (DEC-020, DEC-041, DEC-057,
  DEC-060 inchangés) ; notre moteur dans le navigateur est le second, avec son design en P8 ; P1 le
  prépare dès maintenant ; DEC-211 à DEC-214 valent pour le second chemin et, quand ils le concernent,
  pour le module de jeu du premier.

---

## 12. Sources (lues le 2026-11-18)

W3C WebGPU (CRD du 2026-11-16) ; état et activité 2026 du groupe GPU for the Web ; billets Chrome « New in
WebGPU » et fils « Intent to Ship » ; documentation Slang, Dawn/Tint, wgpu, naga ; guide Chrome
SharedArrayBuffer et AudioWorklet ; blogs SpiderMonkey, Rust (rustwasm), V8 ; docs.rs `wasm-bindgen-rayon` ;
WebKit Bugzilla 269777, 255103, 221530 ; wasi.dev ; MDN ; Can I Use ; web.dev ; web3dsurvey.com ; README Basis
Universal v2.0 ; arXiv 2604.02344 ; documentation Godot ; billets Cinevva, PlayCanvas, Bevy ; documentation Pixel
Streaming ; agrégateur de brevets ; bibliothèque standard de Rust 1.100.0 ; documents du dépôt : les études
`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`, `etude-gpu-shaders.md`, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md`,
`docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md`, `etude-affichage-latence.md`, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md`, `etude-editeur.md` et les designs de P1.
