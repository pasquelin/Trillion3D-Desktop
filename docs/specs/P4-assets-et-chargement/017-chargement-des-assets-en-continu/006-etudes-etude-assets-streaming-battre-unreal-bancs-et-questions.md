# Étude des assets, de la cuisson, de la compression et du streaming — partie 4 : battre Unreal, bancs, questions (état au 18 décembre 2026)
Index : [etude-assets-streaming.md](002-etudes-etude-assets-streaming.md)

Suite de `005-…` (lecture disque, décompression). Les marques sont celles de la partie 3 : **[S…]** source, **[I]** inférence, **[NV]** non vérifié.
**Aucun chiffre n'est une mesure de notre moteur.** Aucune ligne de cette partie n'est un design.
Ce que l'étude **ne répète pas** : le contrat d'E/S et les défauts STR-F1 à STR-F21 (`001-etude-reference.md`), les codecs, l'éparse et la rétroaction (parties 1 et 2, §2.7 à §2.9), le flux de géométrie dense depuis le disque (`P3-…/014-rendu-de-la-scene/014-…`, §4.8), les textures virtuelles (`P10-…/031-textures-virtuelles/`), les familles de tâches (`P1-…/005-ordonnanceur-de-taches/`), le registre et la cuisson (`018-…/001-etude-reference.md`).

## 16. Le streaming dans les jeux récents

### 16.1 *Gears of War: E-Day* : le SSD comme étage de mémoire

- **Ce que fait le jeu.** Moteur Unreal 5. Sur Xbox Series S (10 Go de mémoire), l'équipe **déplace sur le SSD les données qui ne servent pas « dans une image ou sur une suite d'images »** et les remonte en mémoire juste avant leur emploi. D'après le studio : « pour quelques gigaoctets de SSD, on gagne environ un gigaoctet de mémoire utilisable ». Choix des données par des règles fondées sur les accès. Système conçu avec l'équipe plateforme de Xbox. Limite dite par le directeur technique : l'abus coûte des images, et le système met du temps à reprendre la mémoire libérée. [S90, Digital Foundry, 2026-10-01 ; VGC 2026-10-05]
- **Sur PC.** Mesure à 4K, DLSS qualité, Ryzen 7 9800X3D, RTX 5090, 64 Go ; lecture du disque relevée toutes les 20 ms. Préréglage le plus haut : **moyenne 1,3 Go/s, pointe 3,7 Go/s**. Ultra : 1,2 et 2,8. Haut : 1,05 et 2,5. Bas : 359 Mo/s en moyenne. Jeu installé sur NVMe : **environ 2 Go de mémoire système en moins** que sur SATA, quelle que soit la génération PCIe. Sur SATA : textures tardives, éclairage et ombres en retard ; sur un portable 16 Go, les 1 % bas sont meilleurs sur NVMe, les images moyennes égales. Record précédent du même testeur : **366 Mo/s** (*Forspoken*) ; beaucoup de jeux restent sous 100 Mo/s. [S90, Tom's Hardware, 2026-11-14]
- **Ce que cela prouve.** [I] (1) Le streaming continu à plus de 1 Go/s est **faisable dans un jeu livré** sur NVMe. (2) La valeur n'est pas dans la vitesse du disque, mais dans le **choix des données froides**. (3) La **latence** du disque compte plus que son débit crête : la 3e génération PCIe suffit. (4) Un SSD lent n'arrête pas le jeu : il dégrade la qualité visible. Notre moteur doit **faire pareil, mais le dire** : compteur de textures tardives, pas de surprise.
- **Limite.** Le jeu tourne sur le moteur qu'on veut battre. Je n'ai pas lu le code de cette fonction ; les sources sont un article de presse et un entretien. **[NV]** : si la fonction est dans la version publique du moteur ; brevets éventuels sur ce procédé **[NV]** (DEC-214 : le conseil en brevets lit déjà ceux du chargement d'assets en flux).

### 16.2 Unreal 5.7 : ce que la documentation de décembre 2026 dit du streaming

Complète `001-etude-reference.md` ; aucun nouveau défaut n'est tiré du code.

- **Géométrie dense** : un réglage de taille de pool (`r.Nanite.Streaming.StreamingPoolSize`). Si le pool ne contient pas ce qu'une vue demande, « **le streaming ne se stabilise jamais, même pour une vue fixe** » (thrashing). La documentation propose d'agrandir le pool, pas de dégrader seul. Un réglage de **résidence minimale de la racine** par maillage évite le surgissement visuel (« pop-in »). [S91, documentation 5.9 et notes de version 5.7]
- **Textures à mips** : une mise à jour complète toutes les N images (réglage `FramesForFullUpdate`), pool en Mo, « mémoire temporaire maximale » à régler. La documentation décrit un « scale » pour les primitives cachées. Cohérent avec STR-F11 à STR-F13. [S91]
- **Textures virtuelles** : avant la version 5.6, **aucune API publique ne permet de préchauffer** des textures virtuelles précises (réponse d'un ingénieur d'Epic, 2026-02-11). La version 5.6 ajoute un réglage « Virtual Texture Prefetch Mips » et un préchauffage pour textures virtuelles d'exécution. Le **préchargement « cinématique »**, qui **enregistre les demandes de pages** (textures virtuelles et géométrie) pour les rejouer avant une coupure de caméra, est **expérimental jusqu'à 5.7** ; passage en bêta envisagé en 5.8. [S91, forum Epic, 2026-02-11]
- **Chargement des cellules de monde** : un blog de studio indépendant (faible autorité) dit que le chargement d'une cellule passe par le chargeur de paquets, **sans passer par la file de DirectStorage**, alors que le streaming de textures et de pages de géométrie en profite. [S91, StraySpark, 2026-04-17] **[NV]** : aucune lecture de code.
- **Ce que cela prouve.** [I] Les deux fonctions qui évitent l'arrêt (rejeu de demandes enregistrées, détection de thrash) existent chez Unreal, mais **comme options expérimentales ou à régler à la main**. Chez nous, elles sont de base (§18, T7 et T6).

## 17. Mémoire : budgets et pression

- **Apple.** `recommendedMaxWorkingSetSize` : « ce que ce GPU peut allouer sans affecter ses performances ». [S81, doc Apple] Les **ensembles de résidence** (`MTLResidencySet`, macOS 15 et plus) groupent des allocations rendues résidentes avec peu de coût processeur ; **ils ne prennent pas en charge les tas ni les textures éparses** ; **ajouter une allocation issue d'un tas rend le tas entier résident** ; leurs méthodes ne sont pas sûres entre fils. [S81] Le signal de **pression mémoire** du système (`normal`, `warning`, `critical`) arrive par une source de répartition ; la consigne d'Apple est de **réduire les caches pour les opérations nouvelles et de ne pas parcourir ni vider les caches existants** dans le gestionnaire, car ce travail aggrave la pression. [S81, doc et article de blog qui la reprend]
- **Une page de guide communautaire** (juillet à décembre 2026, fiabilité faible, non recoupée, style de rédaction automatique) donne : un plantage système au-delà de `recommendedMaxWorkingSetSize` sous macOS 26 ; des arrêts de 218 à 256 ms au premier envoi après 5 s d'inactivité du GPU sur M1 Max. [S81, communauté] **[NV]** : à ne reprendre qu'après banc sur notre machine.
- **Unreal sur Mac** (`001-etude-reference.md`, §4.3, §7) : pool = 70 % de la mémoire graphique, marge de 5 Mo ; réglage statique. **Nous** : un budget **qui suit** la machine (lu à chaque démarrage, DEC-148), la pression du système et les autres consommateurs de mémoire.
- **Windows et Vulkan** : les interfaces de budget (`DXGI QueryVideoMemoryInfo`, `VK_EXT_memory_budget`) n'ont pas été relues dans cette session **[NV]**.
- **Piège à noter.** [I] Sur Metal, le chemin éparse sort des ensembles de résidence : il demande son propre suivi (encodeur d'état de ressources, partie 1, §2.9). Et un seul `MTLHeap` entré dans un ensemble rend **tout** le tas résident : les tas de streaming doivent avoir une taille pensée pour cela.

## 18. Comment battre Unreal : sept techniques

Chaque ligne dit : la technique, ce qu'Unreal fait (d'après `001-etude-reference.md`), le gain attendu avec sa source, le banc qui le prouve. **Aucun gain n'est mesuré chez nous.** DEC-142 : tous les chemins s'écrivent ; DEC-148 : le moteur lit les capacités et mesure au démarrage.

| N° | Technique | Unreal (lu dans son source) | Gain attendu, source | Banc |
|---|---|---|---|---|
| **T1** | **macOS : un pool de fils d'E/S (4 à 8), lectures de 256 Kio à 1 Mio, alignées sur 16 Kio, sans cache du système, profondeur réglable.** Metal IO derrière la même interface | Une lecture de 256 Kio bloquante à la fois, un fil, aucune API asynchrone, cache du système non évité (STR-F5) | **Débit brut jusqu'à ×2,6** [I] (≈ 2,5 Go/s à QD1 contre 6,6 Go/s à QD4-8) ; 6,6 Go/s mesuré sur M1 Max, 7,3 Go/s sur M1 Ultra [S76, S77] ; temps de chargement, débit | `prep-es-lecture` |
| **T2** | **Windows : DirectStorage 1.4, diagnostic BypassIO affiché, choix CPU ou GPU de la décompression par microbanc au démarrage et par réglage ; le GPU est éteint pendant le rendu s'il fait perdre des images** | Décompression sur le processeur dans quatre zones, un thread du répartiteur de repli (STR-F7) | Débit disque vers VRAM de 13,7 à 23,5 Go/s avec le GPU, contre 5,2 Go/s sur le processeur du banc de Tom's Hardware [S83, S84] ; **sans perdre 18 à 25 % sur les 1 % bas** des GPU qui souffrent [S83] ; temps de chargement, zéro arrêt | `prep-decompression-gpu-contre-cpu` (conçu sans être mesuré) |
| **T3** | **Zstd par trame ≤ 256 Kio (1 à 4 blocs logiques de 64 Kio), dictionnaire par type, avec conditionnement de textures : shuffle sans perte et réduction d'entropie par blocs, écrits par nous** (étalon : GACL, MIT) | Oodle (fermé), un bloc de 64 Kio, RDO d'Oodle Texture éteint par défaut dans leur configuration (001, §4.6) | Taille disque : **−10 % (shuffle) et jusqu'à −50 % (BLER, PSNR ≥ 40 dB)** contre zstd seul, **chiffres du vendeur** [S82] ; écart de vitesse de décodage avec Kraken : environ 10 % sur Silesia [S86] ; mémoire disque, débit effectif | `prep-codecs-blocs`, `prep-textures-qualite` |
| **T4** | **Décompression parallèle sur tous les cœurs lus au démarrage, sans plafond de quatre zones (EX-19)**, avec un décodeur zstd quasi aussi rapide que C | Quatre zones de décompression, 32 tampons de lecture, lecture bloquée au-delà (CL-16) | Un cœur décode environ 1,3 Gio/s en zstd niveau 6 [S86] ; quatre zones plafonnent vers 5 Gio/s, huit cœurs rapides vers 10 Gio/s [I, calcul sur S86, machine non nommée] ; **débit** | `prep-codecs-blocs` |
| **T5** | **Montée de mips sans allocation ni recréation : tas de streaming pré-alloués, file d'E/S qui écrit dans la texture, signal partagé avec le GPU, aucun `mmap` sur ce chemin** | Un tampon temporaire par mip, recréation de la texture, thread de rendu (STR-F11) ; `mmap` coupé par accident sur Mac (STR-F6) | **Zéro allocation sur le thread de rendu** par mip monté (EX-18) ; 99,9e centile du temps d'image [I] ; règle `mmap` soutenue par [S75] : 2 à 20 fois plus lent | `prep-streaming-coupure`, `prep-mmap-contre-lecture` |
| **T6** | **Budget mémoire dynamique (limite lue, pression système, hystérésis), détection de thrash par vue fixe, dégradation douce du biais de mip avant l'échec ; crochet pour un étage « froid » sur SSD** | Pool statique de 70 % ; thrash documenté, remède = agrandir le pool à la main (S91) ; aucun étage froid | **Mémoire** : Gears E-Day gagne environ 2 Go de mémoire système sur NVMe, et 1 Go utilisable pour 2 Go de SSD sur Series S [S90] ; aucune image perdue au dépassement | `prep-streaming-pression`, `prep-streaming-coupure` |
| **T7** | **Rejeu de demandes enregistrées de base** : traces de pages et de mips par niveau, par cinématique et par coupure de caméra, rangées dans le paquet de démarrage | « Préchargement cinématique » **expérimental** jusqu'en 5.7 ; aucune API de préchauffage des textures virtuelles avant 5.6 [S91] | **Zéro image bloquée aux coupures** [I] ; temps de chargement d'un niveau (premières secondes) ; 99,9e centile | `prep-streaming-coupure` |

**Ce qui n'est PAS un gain, et pourquoi.**

- Décompression GPU « par défaut » : mesures de §14.2 : elle fait **perdre** des images sur une partie des GPU, et le chemin zstd GPU n'est pas encore optimisé par les pilotes (promis pour le second semestre 2026) [S82].
- Interrogation et passthrough d'io_uring (§13.3) : pour des bases de données, pas pour un jeu.
- Compression neuronale : inchangé, bloqué (DEC-167).
- Copier le « pool 70 % » : c'est une valeur d'Unreal ; elle n'entre pas.

## 19. Bancs de préparation : compléments

Complète le §8 de `004-…`. Un banc ne vaut que pour sa machine (DEC-148). Sur la machine de mesure du moment (M2 Max), seuls les bancs macOS tournent ; les autres sont « conçus sans être mesurés ».

| Banc | Ce qui change | Décide |
|---|---|---|
| `prep-es-lecture` (complété) | Grille : profondeur 1, 2, 4, 8, 16 ; bloc 256 Kio, 1 et 4 Mio ; **départ aligné et non aligné sur 16 Kio** ; sans cache du système et avec ; cache froid ; Metal IO contre pool de fils ; temps processeur par Go ; en parallèle du rendu à 120 Hz ; sur **chaque niveau de SSD présent** | T1 ; défaut de profondeur ; Metal IO ou fils par défaut |
| `prep-codecs-blocs` (complété) | Dimension **blocs de 64 Kio par trame zstd (1, 2, 4)** ; décodeurs : `zstd` (C), `libzstd-rs-sys`, `ruzstd`, `rusty_zstd`, `lz4_flex`, LZ4 (C) ; avec et sans dictionnaire ; avec et sans shuffle ; BC7, ASTC, géométrie, son ; par type de cœur | T3, T4 ; décodeur zstd ; Q2, Q4 |
| `prep-textures-qualite` (complété) | Ajouter le shuffle sans perte et un BLER écrit par nous, avec **GACL en étalon de banc** ; taille finale après zstd ; FLIP et PSNR | T3 |
| `prep-mmap-contre-lecture` (**nouveau**) | Lecture à froid d'un fichier de 8 Go : `mmap` (1 et 8 fils, `madvise`) contre pool de fils sans cache ; temps de blocage par page ; 99,9e centile | règle §13.5 |
| `prep-decompression-gpu-contre-cpu` (**nouveau**, conçu sans être mesuré hors Metal) | Même contenu, décompression sur CPU ou GPU **pendant** un rendu à 120 Hz ; 99,9e centile ; GPU intégré et séparé ; microbanc de démarrage qui choisit | T2 ; Q1 |
| `prep-bypassio-etat` (**nouveau**, Windows, conçu) | Lit l'état BypassIO, l'affiche, mesure l'écart avec et sans | diagnostic T2 |
| `prep-streaming-pression` (**nouveau**) | Pression mémoire simulée (`warning`, `critical`) pendant un trajet de caméra ; temps d'image ; qualité visible (compteur de textures tardives) | T6 |

## 20. Ce qui n'est pas vérifié

- **Machine de mesure** : aucun chiffre lu pour le **M2 Max** ni son SSD. Les chiffres Apple viennent de M1 Max, M1 Ultra, M3 Max.
- **Metal IO** : où il décompresse (processeur, GPU, bloc matériel) ; son débit sur fichiers compressés. La mesure lue (§13.1) porte sur des fichiers non compressés.
- **Sources communautaires** : les chiffres macOS (S76 à S79, une partie de S81) viennent de dépôts et de blogs non relus. Deux auteurs concordent sur le mappage lent et le débit de 6 à 7 Go/s ; les autres points reposent sur un seul auteur.
- **Android** : état d'io_uring dans les versions récentes ; aucune source de 2026.
- **Windows client** : l'effet réel de BypassIO sur un jeu ; le chemin NVMe natif est publié seulement pour Windows Server 2025.
- **DirectStorage 1.4** : liste des GPU qui retombent sur le processeur pour zstd ; débits de zstd sur GPU (Microsoft n'en publie pas dans les pages lues, il dit « bien au-delà de ce que les jeux demandent »).
- **GACL** : brevets éventuels ; format exact du shuffle et portabilité vers Metal ; la licence MIT est établie par le blog de Microsoft.
- **`libzstd-rs-sys`** : licence (non lue).
- **Interfaces de budget** de Windows et de Vulkan.
- **Réseau** (Q-13 de `001-…`) : aucune recherche dans cette étude.
- **Brevets** du chargement d'assets en flux : DEC-214 les confie au conseil en brevets ; non relus ici.
- **Unreal** : aucune lecture de code dans cette étude ; les points de §16.2 viennent de la documentation et du forum d'Epic.
- **Budget web** : environ 28 recherches ou lectures sur environ 90 permises ; la taille du contexte de la session a arrêté la recherche, pas le quota.

## 21. Questions pour le mainteneur

Aucune de ces questions n'est tranchée par une décision (DEC-142, 148, 167, 214, 295, 313, 323 relues).

- **Q1 — La décompression GPU doit-elle servir par défaut pendant le rendu ?** A (recommandé) : non. Décompression sur le processeur pendant le rendu, GPU pendant un écran de chargement, choix par microbanc au démarrage et réglage modifiable à chaud. Raison : perte de 18 à 25 % sur les 1 % bas mesurée sur une partie des GPU [S83]. B : GPU par défaut quand la capacité est lue.
- **Q2 — Quelle unité de compression pour zstd ?** A (recommandé) : le bloc de 64 Kio reste l'unité d'adresse et de résidence ; la trame zstd peut grouper 1 à 4 blocs (jusqu'à 256 Kio) ; le banc fixe la valeur par type de donnée. B : une trame par bloc de 64 Kio, sans groupe.
- **Q3 — Étage « froid » sur SSD, comme *Gears of War: E-Day* ?** A (recommandé) : prévoir dès le design du gestionnaire de résidence un crochet « froid » (un étage de plus entre mémoire et disque), sans l'écrire en P4 ; le conseil en brevets lit d'abord les brevets du chargement en flux (DEC-214). B : l'écrire en P4.
- **Q4 — Quel décodeur zstd, en Rust ?** A (recommandé) : le banc compare `libzstd-rs-sys`, `ruzstd`, `rusty_zstd` et le C en crate-frontière ; on prend `libzstd-rs-sys` si sa licence est dans la liste blanche et si l'écart avec C reste sous 10 %. B : `ruzstd` seul (Rust sûr, 1,4 à 3,5 fois plus lent que C d'après son auteur).

## Sources

Pages lues du 2026-12-18 ; la date de chaque source est celle qu'elle porte. Les sources S1 à S69 sont dans `004-…`.

- [S70] SPDK, « NVMe Bdev 26.01 Performance Report » (AMD), review.spdk.io, 2026-09-16.
- [S71] Jasny et al., « High-Performance DBMSs with io_uring: When and How to Use It », PVLDB 19, p. 2317, 2026-06-30.
- [S72] Haas et Leis, « What Modern NVMe Storage Can Do, And How To Exploit It », PVLDB 16, p. 2090, 2023-05-31.
- [S73] StorageReview, « NVMe Performance Compared: Windows Server 2025 vs. Ubuntu Server 24.04.4 LTS », 2026-04-03.
- [S74] Phoronix, « Google Limiting IO_uring Use Due To Security Vulnerabilities », 2023-06-16 ; AOSP `system/sepolicy`, `private/app_neverallows.te` et commit du 2022-11-14.
- [S75] Crotty, Leis, Pavlo, « Are You Sure You Want to Use MMAP in Your Database Management System? », CIDR 2022.
- [S76] gavamedia/deltafin, `research/study/appleHw.md`, 2026-05-02 (communauté) ; tableau repris par metalwatch-vi.github.io, « Darwin DirectStorage … », 2026-12-07 (communauté, fiabilité faible).
- [S77] Joshua Warren, « MFlashKV on Apple Silicon: faster expert reads on Linux », 2026-12-09 (blog).
- [S78] danveloper/flash-moe, `docs/io-and-gpu-exploration.md` (communauté, date non lue).
- [S79] Chida82/sf-ds4-1flash, `docs/ssd.md`, section APFS du 2026-10-09 (communauté).
- [S80] Apple, « Resource loading » et `MTLIOCommandQueue` (documentation) ; irurueta.com, « Resource Loading and Streaming » (non officiel) ; Apple, Metal Feature Set Tables, 2026-10-23.
- [S81] Apple, `recommendedMaxWorkingSetSize`, `MTLResidencySet`, « Simplifying GPU resource management with residency sets », `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE` ; danielcosenza.com, articles du 2026-10-13 et 2026-10-18 (blog) ; metalwatch-vi.github.io, « Apple Silicon UMA … », 2026-12-07 (communauté, fiabilité faible).
- [S82] Microsoft, DirectX Developer Blog, « DirectStorage 1.4 and the Game Asset Conditioning Library 1.2 are now available », 2026-12-01 ; blog du 2026-03-11 (préversion) ; dépôt microsoft/DirectStorage (README de `GpuDecompressionBenchmark`, `Docs/DeveloperGuidance.md`) ; Tom's Hardware, 2026-12-03 ; Joho no Todai, 2026-12-03 ; Hardware Busters, 2026-12-03.
- [S83] Tom's Hardware, « Testing DirectStorage with GPU decompression — do Blackwell GPUs have the upper hand? », 2026-03-27, et « RTX 5090 … handles DirectStorage GPU decompression better than RTX 4090 », 2025-04-10 ; Journal of Visualization, « Quantifying performance gains of DirectStorage … », 2024-12-28 ; forum Steam, 3DMark, « DirectStorage feature test discussion », messages du 2025-01-16 et 2025-01-29 (utilisateurs).
- [S84] Intel, « DirectStorage on Intel GPUs », 2022-11-04 ; Tom's Hardware, « DirectStorage Performance Compared: AMD vs Intel vs Nvidia », 2023-01-13.
- [S85] Vulkan Documentation Project, `VK_EXT_memory_decompression` (révision 1, 2025-01-23) ; krisoft20/vkdeflate (MIT) et son article, 2026-11-17.
- [S86] Epic Games, dépôt « lore », ADR-00016 « Switch default compression to Zstd level 6 », 2026-04-10.
- [S87] cbloom rants, « Performance of various compressors on Oodle Texture RDO data », 2020-07-27 (RAD, vendeur) ; ryg blog, « Oodle, Kraken etc. misconceptions », 2024-08-08.
- [S88] nclack/try-nvcomp (communauté, RTX 5080).
- [S89] Trifecta Tech Foundation, « Announcing Zstandard in Rust », 2026-06-01 ; gyscos/zstd-rs, PR #389, 2026-10-19 ; Remade-With-Rust/rusty_zstd, 2026-09-29 ; KillingSpark/zstd-rs (`ruzstd`).
- [S90] Digital Foundry, « How Gears of War: E-Day Solves the Series S Memory Issue by Tapping the SSD », 2026-10-01 ; VGC, 2026-10-05 ; Tom's Hardware, « We tested the RAM-saving storage tech in Gears of War: E-Day », 2026-11-14.
- [S91] Epic, documentation Unreal 5.7 et 5.9 (Nanite, Texture Streaming Configuration, Streaming Virtual Texturing) ; forum Epic, 2026-02-11 ; StraySpark, 2026-04-17 (blog indépendant).
- [S92] Microsoft Learn, « BypassIO for Filter Drivers », « BypassIO in Storage Drivers », `DSTORAGE_CONFIGURATION2` (2026-11-24) ; PC Games Hardware, 2026-11-25.
