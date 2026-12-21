# Étude de recherche : l'état de l'art des outils de débogage (2026-12-19)

Étude de recherche et développement (DEC-140, DEC-313, DEC-323), écrite le 2026-12-19 pour la spec
`365-outils-de-debogage`. Elle complète l'étude du 2026-11-18 (`001-…` à `003-…`) et l'étude d'Unreal
(`004-etude-reference.md`). Elle ne contient ni spec ni code. Elle reste dans le dossier jusqu'à la
validation ; le conducteur la supprime ensuite (AGENTS.md).

**Marques.** **source** : lu sur la page citée (§9), consultée le 2026-12-19. **inférence** : mon
raisonnement pour notre moteur. **non vérifié** : vu dans un résumé ou un extrait, à contrôler au lot.

**Aucun chiffre de cette étude n'est une mesure de notre moteur.** Aucune requête web ne contenait le
nom du mainteneur, du projet ni un détail du dépôt.

## 1. Ce que l'étude devait trancher

Les décisions du mainteneur sont prises (DEC-144, DEC-355, DEC-364). L'étude cherche, pour chacune, la
meilleure technique connue à la date :

| Décision | Question technique |
|----------|-------------------|
| reprendre le jeu depuis le passé, avec un changement (DEC-364) | comment revenir vite à un pas passé, et brancher un autre futur |
| axe de temps commun = numéro de pas (DEC-364) | comment ranger et requêter des données datées par pas |
| points d'arrêt sur une valeur du monde (DEC-364) | comment arrêter sur un changement de valeur sans coût quand rien ne change |
| capture après coup, active en développement, mémoire bornée (DEC-364) | que garder en mémoire pour revoir les derniers instants |
| outils à la manette, au toucher et au web (DEC-364) | comment piloter et profiler un jeu exporté au navigateur |
| appareils du créateur en P8, serveurs en P9 (DEC-364) | comment joindre un appareil avec jeton et portées |
| journal visuel par entité (demande de la consigne) | quel modèle de données pour des formes et messages relus sur une frise |
| dessin de débogage commun (DEC-144) | comment dessiner des milliers de formes sans reconstruire à chaque image |

## 2. Le retour dans le temps

### 2.1 Les débogueurs à enregistrement

- **rr** enregistre un processus pour le rejouer, puis le parcourt en arrière. Depuis 5.6, il tourne sur
  certains processeurs AArch64, dont la série M d'Apple, **sous Linux nu seulement** ; pas sous macOS,
  ni Windows, ni consoles. **source** (notes de version 5.8.0, README).
- **Undo** (LiveRecorder) prend des photos périodiques de l'état, garde les résultats des événements non
  déterministes, restaure une photo puis réexécute. Le brevet US 9 268 666 couvre cette méthode pour des
  programmes quelconques. **source** (extrait du brevet).
- **TARDIS** (Microsoft Research) : photos à intervalle régulier plus relevé des entrées-sorties non
  déterministes ; environ 7 % de surcoût en marche avant ; retour en moins d'une seconde. **source**
  (article).
- **Antithesis**, « Debugging in the Multiverse » (10 septembre 2024) : la simulation est
  déterministe ; on remonte à un instant, on ouvre un terminal dans cet univers, on change un paramètre
  et on repart. L'article montre aussi l'**information prise dans le passé** : « je décide après coup
  que je capturais le trafic depuis le début ». **source**.

**Ce que cela donne pour nous.** Notre rejeu est exact par contrat (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11, `FRM-F5`). Un
débogueur de processus est donc inutile pour l'état du jeu. La méthode « photo + rejeu » d'Antithesis
et de TARDIS s'applique telle quelle, avec un avantage : notre photo est celle du monde (ECS), pas
celle d'un processus. Elle est plus petite et typée. **inférence**

L'idée la plus forte est la **relecture rétroactive** d'Antithesis : on n'a pas besoin d'avoir allumé
une catégorie de dessin avant le bogue. On revient au pas, on allume la catégorie, on resimule, on voit.
Unreal exige au contraire d'inscrire à l'avance les objets à tracer (`DBG-F2`). **inférence**

### 2.2 Le rejeu dans les jeux

- **GGRS** (`SyncTestSession`, Rust) : à chaque pas, la bibliothèque simule un retour en arrière, refait
  les `n` derniers pas et compare les empreintes ; un écart est signalé. **source**. C'est le test de
  déterminisme le plus simple ; P1 l'a déjà sous une autre forme (`replay_is_exact_across_rates`).
- **GDC 2013**, « Implementing a Rewindable Instant Replay System for Temporal Debugging » (titre seul,
  contenu payant). **non vérifié** pour le contenu ; il sert d'antériorité publique.
- **Tomorrow Corporation** a montré en 2024 un éditeur à retour dans le temps. Un résumé dit qu'il
  garde l'état au fil du temps, et non le geste d'aller en arrière. **source tierce**, détail **non
  vérifié**. Un fil du forum de Defold doute du coût en mémoire. **source**. D'où notre borne de
  mémoire déclarée.

### 2.3 Les photos par écart

- P1 a déjà vérifié l'état de l'art (DEC-313, lot 75.19 de `004-monde-entites-et-composants`) : une
  photo complète ou une photo par écart, au choix. **source** (dépôt).
- Compression en mémoire : `lz4_flex` (MIT, 0.14.2, chemin sûr) est déjà admise par le design du rendu
  (`014`, géométrie dense). Fichier : la couche `zstd` choisie par 017 (lot `io-zstd-c`). **source**
  (dépôt). `zstd` est sous double licence BSD **ou** GPLv2 ; on prend BSD. **source** (README de zstd).

## 3. L'axe de temps et le stockage daté

- **Rerun** range ses données dans un magasin en mémoire, indexé par chemin d'entité, composant, frise
  et instant. Il accepte l'insertion dans le désordre. Sa requête de base est « la dernière valeur à
  l'instant t » (`latest-at`), en temps logarithmique. Le ramasse-miettes ne garantit cette requête
  qu'à la fin. **source** (`re_chunk_store` 0.24.1, `re_chunk`). Le magasin découpe les données en
  blocs par colonne. **source**.
- **Perfetto** : une trace est une suite linéaire de paquets ; `TrackEvent` est son format natif en
  protobuf, que l'on peut écrire soi-même sans le SDK. **source**. Son interface ouvre ces fichiers
  dans un navigateur. **inférence** : un export Perfetto donne aux créateurs un lecteur libre de plus,
  sans dépendance de notre côté (on écrit le protobuf à la main).

**Ce que cela donne pour nous.** Un enregistrement est une suite de blocs par pas. Chaque bloc porte
des colonnes (formes, messages, mesures). Un index par (entité, catégorie) donne « la dernière valeur au
pas k » en temps logarithmique. L'axe est le numéro de pas ; l'heure murale est une colonne. **inférence**

## 4. Les points d'arrêt sur une valeur

- Aucun moteur lu n'offre un vrai point d'arrêt sur une valeur de composant. Unity propose des rappels
  à l'ajout et au retrait, en build de débogage seulement. Bevy marque un composant « changé » à tout
  accès en écriture, même sans changement de valeur. Son option `track_change_detection` dit quel
  système a écrit. **source** (documentation Unity Entities, `bevy_ecs`).
- Le débogueur natif sait poser un point d'arrêt matériel sur une adresse, mais une colonne d'ECS bouge
  en mémoire. **inférence**

**Ce que cela donne pour nous.** Le point d'arrêt se teste à la frontière du pas, sur les seules
colonnes que la détection de changement de P1 (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6) marque. Le coût suit donc le nombre de
changements. Pour dire **quel système** a écrit, on resimule le pas dans un monde d'examen, système par
système, sans rien payer en jeu. Le rejeu exact rend cela possible ; ni Unity ni Bevy ne le font.
**inférence**

## 5. La mesure et le profil

- **Tracy** 0.12 (2025) ajoute la topologie des cœurs par puce et la raison du réveil des fils.
  **source** (notes de version). Les versions suivantes existent (la liaison Haskell cible 0.15).
  **source**. Surcoût par zone : environ 15 ns d'après un dépôt dérivé, 8 ns par événement ; la page
  officielle dit que c'est une approximation. **source** (secondaire). La crate `tracy-client` est en
  0.18 ; son option `verify` ajoute environ 50 % de surcoût. **source**.
- **Chrome DevTools** : `console.timeStamp` étendu crée des entrées dans des pistes à nous, « avec un
  coût minimal, surtout quand DevTools n'enregistre pas ». Les pistes apparaissent avec « Show custom
  tracks ». **source** (documentation de Chrome, MDN). **inférence** : c'est le profil d'un jeu exporté
  au web, sans outil à nous dans la page.

## 6. La capture de la carte graphique

- **Metal** : `MTLCaptureManager` capture par programme vers un document `.gputrace`. Il faut
  `METAL_CAPTURE_ENABLED=1` (ou la clé `MetalCaptureEnabled` dans `Info.plist`) **au lancement du
  processus**. Le fichier s'ouvre dans Xcode complet. Un fil du forum d'Apple signale des fichiers vides.
  **source**. **inférence** : le lanceur de l'éditeur pose la variable pour un jeu de développement ; une
  capture vide est un échec dit.
- **RenderDoc** : API dans l'application, `StartFrameCapture` et `EndFrameCapture`, chargée seulement si
  le module est déjà dans le processus. **source**. Licence : **non vérifié** ici (MIT d'après le dépôt du
  projet, de mémoire) ; aucune crate n'est liée, on charge la bibliothèque si elle est là.
- **PIX** (Windows) : capture par programme **non vérifiée**.

## 7. Le dessin de débogage

- Le tutoriel Vulkan remplit un tampon de segments sur le processeur, deux sommets par segment.
  **source**. C'est le modèle « tout reconstruire » d'Unreal (`DBG-F4`).
- Le rendu piloté par la carte écrit ses commandes de dessin dans un tampon par un nœud de calcul, avec
  compactage atomique, et la carte lit le compte elle-même. **source** (tutoriel Vulkan « indirect
  count »). **inférence** : les nœuds de calcul du moteur (culling, particules) peuvent écrire leurs
  formes de débogage sans aller-retour par le processeur.
- Aucune source lue ne donne le coût d'un dessin de débogage en Rust. **non vérifié**. Le banc tranche.

**Ce que cela donne pour nous.** (1) Formes en données dans des tampons par worker. (2) Formes
persistantes dans un magasin gardé sur la carte : seul ce qui change monte. (3) Sphère, capsule, cône,
cylindre dessinés en **une seule primitive** calculée au pixel (imposteur), au lieu de dizaines de
segments. (4) Un tampon d'ajout sur la carte pour les formes écrites par les shaders. **inférence**

## 8. Le pilotage à distance et le web

- **Bevy Remote Protocol** : JSON-RPC 2.0, sans transport imposé ; méthodes `get+watch` et
  `list+watch` pour suivre un composant. En 0.18, les noms deviennent `world.query`,
  `world.list_components+watch`. **source**. Rien n'y est dit d'une authentification. **source**.
- Notre fil `link` a déjà jeton et portées (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`). Le réseau (028) a QUIC en natif,
  WebTransport au web, WebSocket en repli (DEC-355). **source** (dépôt). **inférence** : le débogage à
  distance prend ces transports ; aucun second protocole.

## 8 bis. Trois compléments du 2026-12-19

### Suivi des allocations avec piles d'appels

- **Unreal** (Memory Insights) capte une pile d'appels complète pour chaque allocation, avec ses
  étiquettes ; un onglet de requêtes trouve les blocs nés autour d'un instant et confirme une fuite.
  **source** (documentation d'Epic). Des fils du forum signalent des piles vides et des écarts entre
  versions (5.5 et 5.6). **source** (forum). La mémoire par asset de la 5.6 n'a pas été lue en détail.
  **non vérifié**.
- **Tracy** : allocations et libérations nommées par « réserve mémoire », avec une pile d'une profondeur
  choisie (`___tracy_emit_memory_alloc_callstack_named`, `…_free_callstack_named`) ; un message
  « effacer la réserve » oublie d'un coup toutes les allocations d'une réserve nommée, ce qui convient à
  une arène remise à zéro. **source** (en-tête C de Tracy, message de commit « Add memory discard
  message »). Profondeur de pile plafonnée à 62. **source** (`tracy_full`). La pile ajoute un coût
  « non négligeable » à chaque allocation. **source** (`tracy-client`).
- **Ce que cela donne pour nous.** Un suivi par allocation, avec pile **échantillonnée** et profondeur
  réglable, seulement en développement. Une arène de tâche remise à zéro s'efface d'un message, jamais
  allocation par allocation. Les compteurs par étiquette restent ceux de P1. **inférence**

### Texte et valeurs écrits par un shader

- **Vulkan, `debugPrintf`** (couche de validation de Khronos et LunarG) : l'instruction du shader devient
  une copie des valeurs dans un tampon fourni par la couche ; le tampon est petit par défaut (1 024
  octets) et déborde vite ; un préréglage n'allume que cette fonction ; RenderDoc en a une autre mise en
  œuvre. **source**. Il dépend d'une couche de validation et de Vulkan : pas de Metal, pas de D3D12,
  pas de jeu livré. **inférence**
- **Blender** : un `printf` dans ses shaders est cité par la consigne ; aucune page lue. **non vérifié**.
- **Ce que cela donne pour nous.** Notre propre tampon d'écriture, lié par le moteur sur toutes les
  cartes, borné, filtré par le pixel sous le curseur, lu une image plus tard. Aucune couche de
  validation requise. **inférence**

### Lecture continue dans le passé

Aucune source neuve : le rejeu exact de P1 et la photo suffisent. La vitesse de lecture arrière dépend de
l'intervalle des photos ; le banc le mesure. **inférence**

## 9. Brevets (DEC-332)

| Brevet | Ce qu'il couvre | Ce que nous faisons | Avis |
|--------|-----------------|---------------------|------|
| US 9 268 666 (Undo) | photos d'un programme, restauration, réexécution, relevé des événements non déterministes | photos du **monde** du jeu, rejeu d'une simulation déterministe par contrat | à lire par le conseil des brevets avant le lot `outils-de-debogage-retour` ; antériorité publique des jeux (Braid 2008, GGPO 2006, GDC 2013) **non vérifié** pour les dates exactes |
| US 7 506 318 (Replay Solutions) | enregistrer et rejouer un programme, rapports de bogue avec rejeu | relevé d'actions datées et photos | même avis ; statut et échéance **non vérifiés** |
| US 9 875 173 | retour dans le temps d'un environnement géré par photos d'objets vivants | idem | même avis |
| US 9 959 194, US 9 983 978 (index de traces) | index d'une trace d'exécution | notre index porte sur des pas de simulation, pas sur des instructions | même avis |

Aucune revendication n'a été lue en entier. **non vérifié**. La recherche de brevets propres aux
moteurs (Nintendo, Sony, Unity) reste à faire par le conseil.

## 10. Recommandations

1. Bâtir le retour dans le temps sur la photo du monde et le rejeu exact de P1, jamais sur un
   enregistrement de processus.
2. Faire de la **relecture rétroactive** la règle : on choisit quoi voir après coup.
3. Ranger tout ce qui est daté en blocs par pas, en colonnes, avec une requête « dernière valeur au
   pas k ».
4. Tester les points d'arrêt sur les seules colonnes changées ; trouver le système fautif par
   resimulation.
5. Dessiner les volumes en une primitive au pixel ; garder les formes persistantes sur la carte.
6. Exporter le profil en Perfetto et, au web, vers les pistes de Chrome DevTools.
7. Capturer la carte par l'outil de la plateforme (Metal, RenderDoc, PIX), jamais par un outil à nous.
8. Faire passer le débogage à distance par `link` et les transports de 028.

## 11. Sources (consultées le 2026-12-19)

- rr, versions : https://github.com/rr-debugger/rr/releases ; état sur AArch64 : https://github.com/rr-debugger/rr/issues/3234 ; Asahi : https://asahilinux.org/docs/sw/broken-software/
- Undo, papier technique : https://undo.io/technology/
- TARDIS, Microsoft Research : https://microsoft.com/en-us/research/wp-content/uploads/2016/04/TimeTravelDbg.pdf
- Antithesis, « Debugging in the Multiverse », 2024-09-10 : https://antithesis.com/blog/multiverse_debugging/
- GGRS, `SyncTestSession` : https://docs.rs/ggrs/0.10.1/ggrs/struct.SyncTestSession.html
- GDC 2013, rejeu rembobinable : https://gdcvault.com/play/1017769/contactUs
- Tomorrow Corporation, résumé tiers : https://linen.futureofcoding.org/t/18768900/the-tooling-here-is-next-level-bret-victor-would-be-proud-ht ; forum Defold : https://forum.defold.com/t/tomorrow-corporation-tech-demo/76765
- Rerun, magasin et requêtes : https://docs.rs/crate/re_chunk_store/0.24.1/source/src/lib.rs ; https://docs.rs/crate/re_chunk/0.33.0/source/src/latest_at.rs ; https://docs.rs/crate/re_chunk_store/0.24.1/source/src/gc.rs
- Perfetto, format : https://perfetto.dev/docs/reference/trace-packet-proto ; écriture directe : https://flutter.googlesource.com/third_party/perfetto/+/554b6cddc6c365d849ba17da7274eb47e94f71d8/docs/reference/synthetic-track-event.md
- zstd, licence : https://chromium.googlesource.com/external/github.com/facebook/zstd/+/HEAD/LICENSE
- Unity Entities, débogage : https://docs.unity3d.com/Packages/com.unity.entities@0.9/manual/ecs_debugging.html ; Bevy, détection de changement : https://docs.rs/bevy/0.17.3/src/change_detection/change_detection.rs.html
- Tracy 0.12 : https://newreleases.io/project/github/wolfpld/tracy/release/v0.12.0 ; `tracy-client` : https://docs.rs/tracy-client/latest/tracy_client/
- Chrome DevTools, pistes à nous : https://developer.chrome.com/docs/devtools/performance/extension ; MDN `console.timeStamp` : https://developer.mozilla.org/en-US/docs/Web/API/console/timeStamp
- Metal, capture : https://developer.apple.com/documentation/metal/mtlcapturemanager.md ; fichiers vides : https://developer.apple.com/forums/thread/796965 ; variable au lancement : https://docs.vllm.ai/projects/vllm-metal/en/latest/profiling/
- RenderDoc, API dans l'application : https://renderdoc.org/docs/in_application_api.html
- Dessin de débogage, tutoriel Vulkan : https://docs.vulkan.org/tutorial/latest/Advanced_glTF/Debugging_Visual_Auditing/02_debug_drawers.html ; rendu indirect compacté : https://daslang.io/doc/reference/tutorials/vulkan/12_gpu_driven.html
- Bevy Remote Protocol : https://docs.rs/crate/bevy_remote/0.15.2 ; 0.18 : https://docs.rs/crate/bevy_remote_wasm/0.1.0/source/README.md
- Unreal, pour comparer : https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-visual-debugger-in-unreal-engine ; https://dev.epicgames.com/documentation/en-us/unreal-engine/visual-logger-in-unreal-engine ; défaut de position des capsules : https://forums.unrealengine.com/t/debug-draw-in-rewind-debugger/2511076
- Unreal, Memory Insights : https://dev.epicgames.com/documentation/en-us/unreal-engine/memory-insights-in-unreal-engine ; piles vides (forum) : https://forums.unrealengine.com/t/memory-insight-not-detailing-alloc-callstacks-asis/2657830
- Tracy, mémoire nommée et piles : https://gitea.hak8or.com/mirrors/tracy/src/commit/fde62b4e6e66bf0c2e31d257531f85a49a428fd4 (en-tête C) ; effacement d'une réserve : https://gitea.hak8or.com/mirrors/tracy/src/commit/f4df9013bb1275ba6389953a66cda28ebd8b7210 ; `tracy_full` : https://docs.rs/crate/tracy_full/1.0.2/source/src/alloc.rs
- Vulkan `debugPrintf` : https://sources.debian.org/src/vulkan-validationlayers/1.4.341.0-1/docs/debug_printf.md ; exemple : https://docs.vulkan.org/samples/latest/samples/extensions/shader_debugprintf/README.html
- Brevets : https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/9268666 ; https://patentimages.storage.googleapis.com/dd/15/25/c4adc809491404/US7506318.pdf ; https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/9875173 ; https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/9959194 ; https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/9983978
