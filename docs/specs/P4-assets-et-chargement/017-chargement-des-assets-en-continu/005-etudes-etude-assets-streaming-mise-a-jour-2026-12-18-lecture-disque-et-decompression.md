# Étude des assets, de la cuisson, de la compression et du streaming — partie 3 : lecture disque et décompression (état au 18 décembre 2026)
Index : [etude-assets-streaming.md](002-etudes-etude-assets-streaming.md)

Cette partie complète les parties 1 et 2 (écrites le 18 novembre 2026). Elle ne répète rien. Elle apporte :
les faits nouveaux (DirectStorage 1.4 sorti le 1er décembre 2026, décodeurs zstd en Rust, mesures sur Mac), les
chiffres publiés avec leur matériel, et les corrections de ce qui est périmé. Elle n'écrit ni design, ni spec, ni code.
La partie 4 (`006-…`) dit comment battre Unreal, les bancs, les questions.

## 11. Comment lire cette partie

- Marques : **[S70]** *source* (numéro de la liste de la partie 4) ; **[I]** *inférence* (mon calcul ou raisonnement) ; **[NV]** *non vérifié*.
- **Aucun chiffre n'est une mesure de notre moteur.** Chaque chiffre vient d'une autre machine, nommée quand la source la nomme.
- Les chiffres Apple viennent de **M1 Max, M1 Ultra et M3 Max**. La machine de mesure du moment est un **M2 Max** : aucune source lue ne la nomme **[NV]**. Un banc sur elle reste obligatoire.
- Sources « communauté » : dépôts GitHub et blogs de particuliers, sans relecture. Elles montrent une direction. Une seule source de ce type ne fonde pas un choix.
- Budget web : environ 28 recherches ou lectures. Le contexte de la session a limité l'étude avant le quota (DEC-164). Le §20 de la partie 4 dit ce qui reste non vérifié.
- Les requêtes ne contenaient que le sujet technique. Unreal n'est nommé que pour comparer.
- Termes. **QD** (queue depth) : nombre de lectures lancées en même temps. **QD1** : une seule à la fois. **Page cache** : copie des fichiers lus que garde le système en mémoire. **F_NOCACHE** : drapeau macOS qui demande de ne pas garder les octets dans ce cache. **O_DIRECT** : équivalent Linux. **IOPS** : lectures par seconde.

## 12. Corrections des parties 1 et 2

| Texte des parties 1 et 2 | Ce qui est vrai au 2026-12-18 | Source |
|---|---|---|
| §2.7 et §2.8 : « DirectStorage 1.4 préversion (mars 2026) ; le dépôt déconseille la production pour le chemin GPU zstd » | **DirectStorage 1.4 et GACL 1.2 sont sortis en version finale le 1er décembre 2026.** Zstd tourne sur CPU ou sur GPU. Le texte ne déconseille plus rien ; il dit « mesure sur ton contenu » | [S82] |
| §2.8 : « le dépôt ne publie aucun débit » (DirectStorage) | Des chiffres publiés existent (§14) : 3DMark, Intel, Tom's Hardware, tous avec matériel | [S83, S84] |
| §2.8 : « Android interdit io_uring aux applications [NV] » | **Confirmé** : filtre seccomp sur les applications, et règle SELinux « jamais d'inode anonyme pour une application non fiable » | [S74] |
| §2.8 : « `VK_EXT_memory_decompression` : la page ne dit pas quels fournisseurs l'implémentent » | Un auteur de novembre 2026 dit que **seul le pilote NVIDIA** l'implémente, d'après ses recherches (communauté). Extension ratifiée, révision 1 du 2025-01-23 | [S85] |
| §2.8 : « io_uring : 1,7 million d'IOPS, document de 2019, machine non nommée » | Des mesures de 2023 à 2026 existent avec matériel (§13.3) | [S70, S71, S72] |
| §2.7 : « zstd 1,55 Go/s par cœur ; l'écart de taille avec Oodle n'est pas mesuré [NV] » | Une mesure d'Epic (avril 2026, même machine pour les deux) donne l'écart : §14.4 | [S86] |
| §2.7 : décodeur Rust pur `ruzstd` « 3,5 fois plus lent » | Toujours vrai pour `ruzstd`. **Deux autres pistes** : `libzstd-rs-sys` (quelques % de plus que C) et `rusty_zstd` (1,2 à 2,4 fois plus lent). Voir §14.5 | [S89] |
| §4.2 : « Neuronal … » et §2.6 | Rien de nouveau lu sur ce point. Reste bloqué (DEC-167) | — |
| Partie 2, §8 : bancs | Deux bancs s'ajoutent, un se complète (partie 4, §19) | — |

## 13. Lecture disque, plateforme par plateforme

Le contrat de `001-etude-reference.md` (EX-3, EX-13, EX-15, EX-16, STR-F5, STR-F6, STR-F20) reste la barre à dépasser.
Les parties 1 et 2 (§2.8, §4) donnent déjà l'interface unique et le repli. Cette section ajoute les chiffres et les pièges.

### 13.1 macOS : un pool de fils `pread` sans cache, ou Metal IO ?

**Faits publiés.**

- **Pas d'io_uring sur macOS.** `kqueue` annonce un fichier ordinaire toujours prêt (la lecture bloque quand même). L'AIO POSIX est plafonné à 90 opérations en vol et 4 fils du noyau dans tout le système. Le chemin asynchrone le plus rapide mesuré est un **pool de fils faisant `pread` avec `F_NOCACHE`**. `dispatch_io` n'apporte rien de plus d'après son auteur. [S76, communauté, M1 Max 8 To, macOS 26.5.2 d'après la page associée ; date de l'extrait : mai 2026]
- **Débit mesuré, même source** : lecture séquentielle sans cache sur un fil : 2,93 Go/s (blocs de 1 Mo), 4,93 (4 Mo), 6,14 (16 Mo). Lectures aléatoires de 1 à 8 Mo : l'appareil sature à environ **6,6 Go/s avec 4 à 8 fils**. Latence à QD1 : 0,38 ms pour 1 Mo, 0,78 ms pour 4 Mo. Le hasard égale le séquentiel dès QD4 : la disposition des octets sur le disque compte peu à cette taille. [S76]
- **Mappage mémoire à froid** : 0,66 Go/s avec un fil, 2,02 Go/s avec huit ; `madvise` sans effet utile. `F_RDADVISE` (conseil de lecture anticipée) lance les lectures à l'avance et donne 4,96 Go/s, mais **remplit le cache du système** (copie en double, pression mémoire). [S76, S78, communauté, deux auteurs concordants, machines différentes]
- **Metal IO contre `pread`** sur un Mac Studio M1 Ultra, SSD interne, lectures aléatoires de 17,8 Mo, cache vidé entre les essais : quatre fils `pread` + `F_NOCACHE` 7 298 Mo/s ; Metal IO 7 418 Mo/s (**+1,6 %**), avec **plus de temps processeur par Go**. Sur SSD USB : 815 contre 814 Mo/s. [S77, blog d'un particulier, 2026-12-09, fichiers sans compression d'après le texte]
- **Alignement.** Une lecture `F_NOCACHE` qui ne commence pas sur une page de **16 Kio** laisse environ **un quart de ses pages dans le cache** du système (APFS, SSD interne). ExFAT n'en laisse aucune. [S79, communauté, machine Apple non nommée dans l'extrait]
- **Fragmentation** : un `pread` de 3,9 Mo est coupé par le noyau en environ 5,7 commandes NVMe, surtout de 512 Kio, quand les pages du cache sont dispersées. [S78, communauté, mesure par `fs_usage`, date non lue] **[NV]** : un seul auteur.
- **Latence 4 Kio à QD1** : 67 µs (SSD interne) et 84 µs (SSD externe PCIe 4). [S79]
- **Metal IO, ce que dit Apple** : file d'E/S séparée, priorité haute, normale ou basse à la création, annulation, événements partagés, `Fast resource loading` dès la famille Apple2 ; codecs `zlib`, `lzfse`, `lz4`, `lzma`, `lzBitmap`. [S80, doc d'Apple, feuille du 2026-10-23] Un allocateur de mémoire de travail (`scratchBufferAllocator`) existe, d'après une doc non officielle. [S80]
- **Toujours non lu** : si Metal IO décompresse sur le processeur, sur le GPU ou sur un bloc matériel **[NV]**. Le surcoût en processeur par Go du point précédent suggère que ce n'est pas gratuit, sans le prouver [I].

**Ce que cela prouve.** [I]

1. L'ordre de grandeur « 6 à 7 Go/s sur un gros Mac » s'atteint avec un pool de fils simple. Metal IO n'ajoute pas de débit brut ; il ajoute la file séparée, les priorités natives, l'annulation et le signal partagé avec le GPU.
2. Le lecteur d'Unreal sur Mac (une lecture de 256 Kio à la fois sur un fil, STR-F5) tourne à QD1. Avec une latence de 67 µs et un transfert de 256 Kio à 6,6 Go/s (40 µs), une lecture dure environ 0,1 ms : **environ 2,5 Go/s au plus, contre 6,6 Go/s** à QD4 à QD8 : un facteur d'environ 2,6 (calcul sur deux chiffres de machines différentes, hypothèse linéaire). **À mesurer.**
3. Le budget par image se calcule : 6,6 Go/s à 120 Hz font **55 Mo par image**. Un jeu qui lit 1,3 Go/s en moyenne (§16) en prend 11.
4. Les SSD de base des Mac sont plus lents que les gros modèles : un guide communautaire donne 1,5 à 3 Go/s pour 256 et 512 Go **[NV]**. DEC-148 : le moteur **mesure au démarrage** et ne suppose rien.

**Comment battre Unreal sur Mac.** Un pool de fils d'E/S, lectures de 256 Kio à 1 Mio **alignées sur 16 Kio**, `F_NOCACHE`, profondeur réglable (point de départ 4), aucune lecture sur le chemin de l'image. Metal IO derrière la même interface, choisi par banc (parité attendue sur le débit, avantage attendu sur les priorités et le signal GPU).
Gain attendu sur le débit brut : jusqu'à ×2,6 **[I]**. Banc : `prep-es-lecture`, avec la grille du §19.

### 13.2 Windows : DirectStorage 1.4 et BypassIO

- **DirectStorage 1.4 + GACL 1.2 : version finale le 2026-12-01.** Nouveautés : zstd en format intégré (CPU ou GPU), shuffle des textures BCn défait par DirectStorage au chargement (BC1, BC3, BC4, BC5, et BC7 « split mode » dès la version finale). [S82, blog Microsoft]
- Option `DSTORAGE_CONFIGURATION2` : `DisableBypassIO`, `DisableGpuDecompression`, `ForceFileBuffering` (réservé aux disques durs : désactive BypassIO), nombre de fils de soumission et de fils de décompression CPU réglables. [S92, Microsoft Learn, 2026-11-24]
- **BypassIO** : chemin de lecture raccourci pour DirectStorage. Il saute les filtres du système de fichiers et du volume (antivirus, chiffrement, sauvegarde). **Windows 11 client seulement, disque NVMe seulement, NTFS seulement, lectures sans cache seulement.** Le système refuse BypassIO pour les fichiers compressés NTFS, chiffrés, creux (sparse) ; un pilote de filtre qui ne le gère pas le bloque (`wof.sys`, BitLocker `fvevol.sys` cités). `fsutil bypassio state /v` dit pourquoi. [S92, doc Microsoft ; PCGH 2026-11-25]
- **Piège pour nous.** Un fichier de livraison ne doit pas être compressé par NTFS, ni creux ; le dossier du jeu doit rester hors de ce que les filtres tiers bloquent. **Le moteur lit l'état BypassIO au démarrage, le journalise, et le montre** (DEC-148 : on lit, on ne suppose pas).
- Un test en conditions réelles n'est pas possible sur la machine de mesure (Windows absent). État : **conçu sans être mesuré** (DEC-142).
- Windows Server 2025 expose un chemin NVMe « natif ». Sur un banc de serveur, il atteint **10,06 Gio/s en lecture aléatoire 4 Kio, contre 9,50 pour io_uring sous Linux, avec 74 % de processeur contre 99,8 %**. Matériel non lu ; c'est un serveur, et BypassIO est dit « client seulement » : ne pas en tirer de règle pour le poste. [S73, StorageReview, 2026-04-03] **[NV]** pour le client.

### 13.3 Linux : io_uring, mesures avec matériel

| Fait | Source |
|---|---|
| À QD1, 4 Kio aléatoire, latence moyenne de **58 à 60 µs** sur trois piles d'E/S (une colonne est le noyau avec io_uring en interrogation ; titres de colonnes illisibles dans l'extrait ; SSD non lu) | [S70, rapport SPDK 26.01, 2026-09-16] |
| Un seul fil atteint 630 000 IOPS (libaio ou io_uring) à 820 000 (io_uring en interrogation) ; **des fils d'E/S dédiés ont de gros défauts** à haut débit ; les auteurs préfèrent que chaque fil gère ses propres lectures | [S72, VLDB 2023, SSD NVMe de serveur] |
| io_uring bat libaio en lecture et écriture aléatoires, passe presque linéairement avec le nombre de fils ; **tampons enregistrés** : moins de processeur ; **NVMe passthrough** et **IOPoll** : débit ×3,4 à ×3,5, SSD saturés avec 18 puis 6 cœurs | [S71, VLDB 2026, Jasny et al., 2026-06-30] |
| Dans une mesure `fio` à profondeur donnée, `sqthread_poll` et `hipri` donnent +26 % à +47 % d'IOPS ; les tampons fixes seuls peu | [communauté, steelcake.com, 2025-08-16, matériel non lu] **[NV]** |

**Ce que cela prouve.** [I] io_uring suffit largement au débit des assets d'un jeu (quelques Go/s). Ses options coûteuses (interrogation, passthrough) servent des bases de données à plusieurs millions d'IOPS et **ne conviennent pas à un jeu** : elles brûlent des cœurs que le rendu veut. Pour un moteur : tampons et fichiers **enregistrés**, interrogation **éteinte** par défaut, profondeur réglable.
`unsafe` : chaque soumission en demande. La règle DEC-083 s'applique : chercher la dépendance qui le porte (parties 1 et 2, §2.8 : `compio`, `io-uring`).

### 13.4 Android : le repli n'est pas une option

Google restreint io_uring depuis 2023 : filtre seccomp sur les applications, puis règle SELinux interdisant les inodes anonymes aux applications non fiables ; 60 % des soumissions de son programme de primes visaient io_uring. [S74, Phoronix 2023-06-16 ; AOSP `app_neverallows.te`, source de 2022 à jour] Les mobiles lisent donc par **pool de fils `pread`**.
Une étude du moteur ne doit **jamais** supposer io_uring sur Android. **Il reste à lire** si une version récente d'Android a rouvert ce point **[NV]** (aucune source de 2026 trouvée).

### 13.5 Mappage mémoire : la règle

Le papier de Crotty, Leis et Pavlo (CIDR 2022) mesure ce que fait `mmap` dès que le cache de pages est plein : **2 à 20 fois plus lent que des lectures explicites**, par contention sur la table de pages, éviction à un seul fil et invalidations de TLB ; les erreurs disque arrivent en signal `SIGBUS`. Machine : AMD EPYC 7713, 10 SSD PM1733, Linux 5.11. [S75, CIDR 2022] Les mesures Mac du §13.1 vont dans le même sens (0,12 à 2 Go/s à froid contre 5 à 7 Go/s) [S76, S78].
Son contexte est une base de données en écriture. **Un fichier d'assets lu seulement** évite l'écriture et la cohérence, mais pas les blocages de page ni `SIGBUS`.
**Règle recommandée.** [I] Pas de `mmap` sur le chemin du streaming, sur aucun système. Le mappage seul sert aux petites tables chaudes, longues à vivre (le catalogue du conteneur). Les lectures de blocs se font par la file d'E/S.
Unreal coupe le mappage sur Mac par une propriété de plateforme non surchargée (STR-F6) : nous le coupons **par règle**, pour toutes les plateformes, avec cette raison écrite.

### 13.6 Ce que l'état de l'art dit des unités de lecture

- Microsoft : zstd décompresse **une requête entière** comme une unité (`GDeflate` : des tuiles de 64 Kio indépendantes). Pour le GPU, **garder 256 Kio décompressés au plus par requête zstd**. Plus gros : peu de requêtes tiennent dans la zone de transit. Plus petit : le compresseur perd ses références. [S82, blog et guide du développeur, 2026-12-01 ; page Joho no Todai pour le tableau]
- Test officiel : blocs de 256 Kio par défaut. [S82, README de `GpuDecompressionBenchmark`]
- **Conséquence pour T-IO-6 (bloc de 64 Kio, DEC-167).** Le bloc logique de 64 Kio reste l'unité de **résidence et d'adresse**. L'unité de **compression zstd** peut valoir 1 à 4 blocs. Les parties 1 et 2 ne l'ont pas écrit ainsi **[I]**. Le banc `prep-codecs-blocs` ajoute la dimension « blocs par trame zstd » (§19). Voir la question Q2 (partie 4).

## 14. Décompression

### 14.1 Les chiffres publiés de DirectStorage

| Matériel | Mesure | Source |
|---|---|---|
| Intel Arc A770 16 Go ; i9-12900K, DDR5 6000, Samsung 980 Pro ; novembre 2022 | GDeflate GPU : **21,67 Go/s** ; **×2,7** contre zlib sur 16 cœurs | [S84, Intel, 2022-11-04] |
| RX 7900 XT, Arc A770, RTX 4080, i9-12900K ; SSD PCIe 4 (7,9 Go/s) | **14,6 / 16,8 / 15,3 Go/s** par GPU ; le processeur : 5,2 Go/s | [S84, Tom's Hardware, 2023-01-13] |
| 3DMark, RTX 4070 portable, i9-13900HX, SK Hynix | disque vers VRAM : **13,66 Go/s** (GDeflate), 6,19 (sans compression), 4,62 (DirectStorage éteint) ; mémoire vers VRAM : 29,78 Go/s | [S83, forum Steam, 2025-01-16, utilisateur] |
| 3DMark, Radeon RX 7900 XTX, Ryzen 9 7950X3D, Crucial T705 PCIe 5 | disque vers VRAM : **23,48 Go/s** (GDeflate), 11,22 (sans compression) ; mémoire vers VRAM : 65,1 Go/s | [S83, forum Steam, 2025-01-29, utilisateur] |
| 3DMark, **Intel UHD** (graphique intégré), i9-13900HX | disque vers VRAM avec GDeflate : **0,66 Go/s**, contre 6,21 sans compression : le GPU intégré **perd** | [S83, forum Steam, 2025-01-16, utilisateur] |
| Chargement de particules, article de revue | GDeflate GPU : **57 %** du temps de `ReadFile` en moyenne (48 % au mieux, 111 % au pire) | [S83, Journal of Visualization, 2024-12-28] |

**Ce que cela prouve.** [I]
(1) Sur GPU séparé, la décompression GPU fait passer le débit effectif **au-delà du SSD** : 13,7 à 23,5 Go/s depuis un SSD qui lit 6 à 11 Go/s.
(2) Sur GPU intégré, le chemin peut être **plus lent que ne rien décompresser** : le choix doit se faire par **mesure au démarrage**, jamais par « le GPU le déclare ».
(3) Ces mesures sont des bancs de lecture seule. Elles ne disent rien du coût sur la fluidité du rendu (§14.2).

### 14.2 La décompression GPU peut coûter des images

- Dans *Marvel's Spider-Man 2* (PC, début 2025), éteindre DirectStorage et décompresser sur le processeur donne **+18 % à +25 % sur les 1 % les plus bas** sur une RTX 4090 ; sur un processeur plus faible, la perte persiste même à 720p. [S83, Tom's Hardware, 2026-03-27]
- Sur les **GPU Blackwell** (RTX 5060 à 5090), **aucune perte** ; sur la génération précédente, la perte demeure. [S83, même article]
- RTX 5090, 1440p : le GPU gagne **+5,26 % sur les 1 % bas** et +1,19 % en moyenne (mesure de 2025). [S83, Tom's Hardware, 2025-04-10]
- DirectStorage 1.4 : sur **certains GPU**, zstd retombe sur le processeur, sans que le jeu change ; la liste n'est pas publiée. [S82]
- Microsoft dit que zstd et GDeflate « décompressent bien au-delà de ce que les jeux réels demandent » et que les pilotes d'AMD et de NVIDIA ont des optimisations promises pour le second semestre 2026. [S82]

**Ce que cela prouve.** [I] Le gain GPU est **réel au chargement** (gros volumes) et **incertain pendant le jeu** (concurrence avec le rendu). Le réglage doit séparer : « décompresser sur le GPU pendant un écran de chargement » et « pendant le rendu ». Notre budget en millisecondes (T-IO-9) doit compter la décompression GPU comme du temps GPU de l'image.

### 14.3 GDeflate hors DirectX

- `VK_EXT_memory_decompression` est **ratifiée** ; la seule méthode est GDeflate 1.0 ; on décompresse par blocs de 64 Kio. [S85, Vulkan Docs]
- Un auteur seul (`vkdeflate`, licence **MIT**, un fichier d'en-tête, novembre 2026) a écrit un décodeur GDeflate en **shader de calcul Vulkan 1.2**, sans extension. Mesures sur les 12 fichiers du corpus Silesia, temps du noyau seulement : **RX 6650 XT 14,7 Go/s**, **RX 9070 XT 15,9 Go/s** ; la couche d'émulation de Khronos sur les mêmes cartes : 5,9 et 8,4 Go/s ; **aucune mesure NVIDIA ou Intel**. [S85, communauté, 2026-11-17]
- Les parties 1 et 2 retiennent l'idée : lire l'extension, sinon un noyau de calcul. Le noyau publié par Microsoft (Apache-2.0) est déjà prévu dans `014-geometrie-dense-parcours-residence-et-disque.md`. `vkdeflate` est un **second étalon** pour le banc, à lire pour ses mesures. Rien ne l'ajoute comme dépendance.
- **Zstd sur GPU.** Le noyau de Microsoft est ouvert (dépôt DirectStorage), optimisé pour des requêtes de 256 Kio au plus. [S82] Un essai d'un auteur sur GPU (premier essai, novembre 2026) dit que les correspondances de zstd forment une chaîne de dépendances et que l'étape de Huffman seule atteint 6 à 12 Go/s. [S85, communauté] Une mesure NVIDIA (nvCOMP 4.2, RTX 5080, Ryzen 5 7600X) donne zstd 51 Go/s et LZ4 93 Go/s sur **données synthétiques**, **CUDA seulement**, donc inutilisable ici ; elle montre un plafond de principe. [S88, communauté]

### 14.4 Oodle contre zstd : l'écart mesuré

| Mesure | Zstd | Kraken (Oodle) | Source |
|---|---|---|---|
| Silesia (202 Mio), mesure d'Epic de avril 2026 ; machine non nommée dans l'extrait | niveau 6 : taille 28,9 %, **décode 1 285 Mio/s** ; niveau 1 : 34,5 %, 1 363 Mio/s | niveau 3 : taille 28,2 %, **décode 1 413 Mio/s** ; niveau 5 : 24,8 %, 1 272 Mio/s | [S86] |
| Données de textures BCn après RDO (λ = 40), machine AMD de l'auteur, compilation MSVC | zstd niveau 22 : 2,88:1 ; décode 734 Mo/s (l'auteur note que zstd et LZ4 compilés avec MSVC vont **environ 1,5 fois plus vite avec clang**) | Kraken : 3,13:1 ; décode 1 903 Mo/s ; Mermaid : 3,01:1, 3 051 Mo/s | [S87, RAD, 2020-07-27] |
| Même source, textures **sans** RDO | zstd 22 : 1,70:1 | Kraken : 1,76:1 | [S87] |

**Ce que cela prouve.** [I]
1. Sur des données générales, l'écart Oodle contre zstd est **faible** : environ 10 % de vitesse de décodage, 2 % de taille. **Epic a choisi zstd niveau 6** pour un de ses outils (ADR du 2026-04-10) pour la portabilité, sans bibliothèque propriétaire. Ce n'est pas le moteur de jeu : ne pas le prendre pour une décision du moteur.
2. Sur des textures BCn après RDO, l'avantage d'Oodle est **plus grand** (Kraken plus petit de 8 % et deux à trois fois plus rapide dans la mesure de 2020, mais avec des compilations inégales). La mesure vient du **vendeur**.
3. Une partie de l'écart se comble **avant** le codec : le shuffle de GACL (jusqu'à −10 % contre zstd seul) et la réduction d'entropie par blocs, BLER (jusqu'à −50 % à PSNR ≥ 40 dB). Ce sont des chiffres de Microsoft, « varient beaucoup selon la texture ». [S82] **GACL est sous licence MIT** (liste blanche).
4. Les chiffres de Microsoft sont sans matériel nommé. Un shuffle écrit par nous et une réduction d'entropie à nous entrent dans `prep-textures-qualite` à côté du RDO du §2.4.

### 14.5 Décodeurs zstd en Rust

| Crate | Licence | Ce qui est publié | Source |
|---|---|---|---|
| `libzstd-rs-sys` (Trifecta Tech, première version le 2026-06-01) | **non lue** **[NV]** | Traduction du code C, nettoyée pour la décompression et le constructeur de dictionnaire ; **« quelques % plus lent » que C**, au niveau de C avec une option qui retire quatre contrôles de bornes | [S89, 2026-06-01] |
| Même crate, mesuré par l'auteur de `zstd` (PR #389, 2026-10-19) | — | **7 à 16 % plus lent** dès 4 Kio ; 21 à 29 % sur de petits enregistrements ; bibliothèque `seekable` absente ; un assembleur C reste utile sur x86-64 Unix ; Rust 1.89 | [S89] |
| `ruzstd` | MIT | environ 3,5 fois plus lent que C sur texte très compressible, 1,4 fois sur peu compressible (dit l'auteur) ; ne décode pas les trames à dictionnaire dans un corpus de test (version 0.8) | [S39, S89] |
| `rusty_zstd` (communauté, 2026-09-29) | MIT ou Apache-2.0 | plein RFC 8878, dictionnaires, **grandes entrées décodées 1,2 à 2,4 fois plus lentement que C** | [S89] |
| `zstd` (liaison, BSD-3) | BSD-3 | référence, mais du C : crate-frontière | [S40] |

**Ce que cela prouve.** [I] `libzstd-rs-sys` change la décision de `P3-…/014-…` (« `ruzstd` ») pour les gros flux : si sa licence est dans la liste blanche, elle donne la vitesse de C **sans C**. Mais elle vient d'une traduction automatique et porte du `unsafe` interne : elle est une **dépendance**, pas notre code, comme `zerocopy`. Une décision de dépendance appartient au design. Voir Q4.

## 15. Suite

Streaming des jeux récents (§16), budget mémoire (§17), comment battre Unreal (§18), bancs (§19), non vérifié (§20), questions (§21), sources : `006-etudes-etude-assets-streaming-battre-unreal-bancs-et-questions.md`.
