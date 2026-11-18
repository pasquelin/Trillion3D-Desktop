# Étude des assets, de la cuisson, de la compression et du streaming (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-140, DEC-150, vague 3), écrite avant les designs de P4.
Elle relit `docs/specs/assets-registre-et-cook.md`, `docs/specs/assets-chargement-et-streaming.md`,
`docs/specs/texturing-virtuel.md` et `docs/plan/P4-assets.md` à la lumière de ce qui se fait de
mieux, et dit ce que `assets.md` et `io-et-streaming.md` doivent prévoir dès maintenant. Elle
n'écrit ni design, ni spec, ni code. Elle ne refait pas `etude-rendu.md` (cuisson et
simplificateur, DEC-146) ni `etude-equipe.md` (identité des assets, DEC-145) : elle s'y appuie.

## Comment lire ce document

Chaque affirmation porte une marque : **[S12]** *source* (le numéro renvoie à la liste de la fin) ;
**[I]** *inférence* (mon raisonnement pour notre moteur, à confirmer par un banc) ; **[NV]** *non
vérifié* (de mémoire, résumé, page inaccessible). **Aucun chiffre n'a été mesuré sur notre moteur** :
les chiffres viennent d'autres machines, nommées quand la source les donne.

**Limite.** Le budget de recherches web de la session a été épuisé après une douzaine de
requêtes (brevets, compression neuronale, kit NVIDIA, Intel, extensions Vulkan). Tout le reste
vient de pages lues directement ; les exposés de conférences (GDC, SIGGRAPH) n'ont pas pu être
cherchés par mots-clés et sont [NV] quand je les cite de mémoire. Beaucoup de pages m'ont été
rendues par un outil qui les résume : quand le détail compte et que je n'ai pas pu le relire, je
l'écris. Les requêtes ne portaient que le sujet technique ; Unreal n'est nommé que pour comparer.

Mots expliqués : **cuisson (cook)** : transformer un fichier d'artiste en la forme que le jeu lit
vite. **Adressé par le contenu** : le nom d'un fichier produit est une empreinte calculée sur ses
octets et sur tout ce qui l'a fait naître ; même entrée, même nom, rien à refaire. **BC, ASTC,
ETC** : formats de texture que la carte lit **sans les décompresser en mémoire** (BC : bureau et
consoles ; ASTC : téléphones et puces Apple ; ETC : vieux téléphones). **Supercompression** :
compression générale (zstd, LZ4) **par-dessus** une texture déjà en BC ou ASTC ; elle réduit le
disque, pas la mémoire graphique. **RDO** : l'encodeur choisit, parmi des encodages presque aussi
bons, celui que la compression générale réduira le mieux. **Compression neuronale** : un petit
réseau, propre à chaque matière, refait les pixels depuis de très petites données. **Texture
virtuelle / éparse** : texture géante dont seuls les morceaux (tuiles, pages) vus à l'écran sont en
mémoire ; la **rétroaction** est le signal « voici les pages dont j'ai besoin ». **Budget d'image à
120 Hz** : 8,33 ms [I, 1000/120].

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

- **DEC-148** : la machine du mainteneur n'est pas une référence ; Windows, Xbox, Linux, Android,
  macOS, iOS, PlayStation et le web sont à égalité ; rien n'est supposé (mémoire unifiée, cœurs,
  un seul GPU). **DEC-142** : aucune fonction absente ; un chemin sans matériel est écrit et
  bloqué, avec la table « capacité, chemin, repli ». **DEC-141, DEC-130** : le moteur monte avec la
  machine ; tout gain compte.
- **DEC-145** : identité d'asset indépendante du chemin ; cache de cuisson partagé hors de git.
  **DEC-146** : simplificateur à nous, compression de la géométrie après banc. **DEC-154** : format
  cuit choisi en P4 sur mesures. **DEC-150** : chaque étude dit comment tenir **120 images par
  seconde sans à-coup** avec une image réaliste.
- P4 : cuisson incrémentale adressée par contenu, formats lisibles sans désérialisation, E/S
  natives asynchrones, streaming par priorité, rechargement à chaud. Metal IO se mesure ici ;
  io_uring et DirectStorage sont « conçus sans être mesurés » (DEC-048).

**La question** : quelle est la meilleure combinaison connue (identité, cuisson, formats, codecs,
E/S, streaming, texture virtuelle) pour qu'un monde de textures très détaillées se charge vite et
se diffuse sans à-coup à 120 Hz, sur tous les matériels, avec des composants sous licence admise ?

Liste blanche de `deny.toml` : MIT, Apache-2.0 (et avec exception LLVM), BSD-2, BSD-3, ISC, Zlib,
BSL-1.0, CC0-1.0, Unicode-3.0. **Hors liste** : MPL, GPL, LGPL, licences fermées. Une double
licence « BSD ou GPL » s'admet en prenant la branche BSD [I].

---

## 2. L'état de l'art, technique par technique

### 2.1 Identité et registre des assets

- **Godot** : un fichier d'accompagnement `.import` par source, à versionner ; les fichiers
  produits vont dans un dossier caché hors du dépôt, avec une somme MD5 de la source ; si elle
  change, réimport ; si un produit manque, il est refait [S52].
- **Bevy** (Rust) : fichiers « meta » ; identifiants de runtime (`AssetId`, `AssetIndex`
  générationnel) valables une exécution ; poignées comptées, libération à zéro ; la page ne dit pas
  si son cache de traitement est adressé par contenu [S51].
- **Unity** : identifiant dans un `.meta` ; page non lue (redirection) : [NV].
- **Unreal** (comparaison) : l'identité est le chemin ; renommer casse les liens sans redirecteur ;
  l'identifiant runtime est un hachage du nom (specs du dépôt, §9, §11, §12) [S0].

Trois moteurs convergent : *un identifiant dans un fichier d'accompagnement versionné* + *un cache
dérivé hors du dépôt, adressé par un hachage de la source* [S51, S52]. C'est ce que DEC-145 demande.

**Identifiant.** UUID version 7 : 48 bits de date + 74 bits aléatoires ; version 4 : 122 bits
aléatoires ; la norme laisse l'application juger le risque de collision [S65]. **[I]** Pour les
assets : 128 bits aléatoires, sans date (rien à révéler, pas d'ordre entre clones) ; collision
testée à la création (EX-17) et par la CI à la fusion ; le **hachage de contenu** est autre chose
(« cet octet-là », pas « cet asset-là »). Le registre est un **index reconstruit** depuis les
fichiers d'accompagnement (`chemin → identifiant`, `identifiant → empreinte, dépendances`) ; les
liens de scène portent l'identifiant, le chemin n'est qu'un indice lisible.

### 2.2 Cuisson incrémentale, déterminisme, cache partagé

- **Bazel** : le cache distant a une carte `empreinte de l'action → résultat` et un magasin adressé
  par contenu. Il ne vaut que si la construction est *hermétique* : variables d'environnement qui
  fuient, outils hors du dossier, fichiers modifiés en cours de construction donnent des résultats
  faux partagés. Des serveurs ouverts parlent le même protocole [S53].
- **NativeLink** : licence FSL-1.1-Apache-2.0 (Apache-2.0 deux ans après chaque version) : **hors
  liste blanche** ; au mieux un *service* que le studio installe, jamais une dépendance [S54].
- **Unreal** (comparaison) : un serveur de stockage sert de cache de données dérivées et de
  magasin de sorties cuites ; la page le réserve aux builds de développement sur réseau de
  confiance [S55]. Les specs relèvent deux moteurs d'incrémental, des clés à versions écrites à la
  main, un démarrage fondé sur la date des fichiers [S0].
- **BLAKE3** (CC0-1.0 ou Apache-2.0, 1.8.7 du 20 août 2026) : « bien plus rapide » que MD5, SHA-1,
  SHA-2, SHA-3, mesuré par ses auteurs sur 16 Ko, serveur Cascade Lake-SP de 2019 [S56].

Le modèle « action = (entrées, outil, réglages) → sorties adressées » est éprouvé à grande échelle ;
son seul vrai piège est l'**hermétisme** : une entrée oubliée donne un faux « déjà cuit » partagé.

**Recommandation.** **[I]**

1. Empreinte BLAKE3 d'une action : sources, réglages d'import *canonisés*, format de plateforme,
   empreinte du **code du cuiseur** (chaque fonction déclare ses entrées ; aucune version écrite à
   la main, EX-8).
2. Cuiseur **sans état global** : une lecture de fichier non déclaré est une **erreur** en mode
   « vérifié » ; ni horloge, ni chemin absolu, ni hasard sans graine.
3. Deux caches : **local** (dossier hors git) et **partagé** (HTTP simple `GET/PUT` sur
   `/cas/<empreinte>` et `/action/<empreinte>`), rempli par la CI ; protocole choisi pour qu'un
   serveur du commerce puisse le servir plus tard (licences de bazel-remote et Buildbarn : [NV]).
4. Banc de **déterminisme** : cuire sur deux machines (ARM et x86-64), comparer octet par octet
   (EX-13, Q-8) ; mémoire bornée par tâche, sans ramasse-miettes (D1, D4, `NAN-F11`).

### 2.3 Format cuit : lisible sans désérialisation

- **rkyv** (MIT, 0.8.18, 5 août 2026) : accès sans copie ; l'accès sûr passe par une **validation**
  (`bytecheck`, par défaut) ; l'accès non validé est `unsafe` [S57].
- **zerocopy** (BSD-2, Apache-2.0 ou MIT, 0.8.63, octobre 2026) : conversions mémoire sans copie
  « sûres » ; le crate porte l'`unsafe`, pas notre code [S58].
- **memmap2** (MIT ou Apache-2.0, 0.9.12, 21 octobre 2026) : projection de fichier ; la page lue ne
  dit rien du risque si le fichier est tronqué : [NV] [S59].
- **KTX 2.0** (Khronos) : conteneur de textures BC/ASTC/ETC ou Basis, supercompression zstd/zlib ;
  licence de l'outillage non lue sur la page ; la crate `ktx2` est Apache-2.0 (0.5.0, 19 avril 2026)
  [S49, S50].
- **Unités naturelles** : DirectStorage conseille des lectures ≥ 32 Kio [S16] ; Metal IO compresse
  par blocs de 64 Kio dans son exemple [S9] ; GDeflate compresse par tuiles de 64 Kio [S17] ; les
  blocs éparses standard de Vulkan font 64 Kio [S29] ; ceux de Metal 16, 64 ou 256 Kio [S9].
  **[I]** Le **bloc de 64 Kio** est l'unité commune.

**Recommandation.** **[I]** Un **conteneur à nous** : en-tête, répertoire de blocs **alignés sur
64 Kio**, **un codec par bloc** (aucun, LZ4, zstd, GDeflate) inscrit au répertoire, une empreinte
par bloc. Structures chaudes à disposition fixe lues par `zerocopy` (aucun `unsafe` chez nous) ;
structures riches et rares en `rkyv` validé (coût payé à l'arrivée du paquet) ; banc à trancher
(DEC-154). **Même bloc** pour tuile de texture, page de géométrie (`etude-rendu.md` §2.2.8) et
échantillon sonore : un chemin de lecture, un budget (Q-8 du chargement).

### 2.4 Compression des textures : BC, ASTC, ETC, HDR

**Par matériel.**

- **Apple** (feuille Metal du 23 octobre 2026) : ASTC dès Apple2 (tout appareil Apple) ; ETC/EAC
  aussi ; **BC dès Apple9** (« certains Apple7 et Apple8 en iPadOS » : tester à l'exécution) ;
  textures éparses dès **Apple6** ; éparses à placement (Metal 4) dès **Apple8** ; **tenseurs** et
  « encodage d'apprentissage automatique » (Metal 4) dès **Apple7** ; chargement rapide dès Apple2
  [S8]. BC sur les Mac à puce Apple : [NV] (la feuille cite la famille, pas les Mac).
- **Vulkan, toutes plateformes** (rapports d'appareils, « récent 1 an », date non lue) : ASTC LDR
  70,22 % des rapports, BC 59,89 %, ETC2 73,15 % [S64]. Ce **n'est pas une part de marché** (téléphones
  et PC mêlés) ; cela dit seulement qu'**aucun format ne couvre tout** [I].
- **Xbox** : BC, décompression matérielle « BCPack » et LZ [S25] ; PlayStation [NV]. **HDR** : BC6H
  (non signé), ASTC HDR [S41].

**Encodeurs.**

| Encodeur | Formats | Licence | État | Source |
|---|---|---|---|---|
| ISPC Texture Compressor (Intel) | BC1-5, BC6H, BC7, ASTC (≤ 8x8), ETC1 | MIT | **archivé le 23 septembre 2024** | [S44] |
| `intel_tex_2` (Rust) | BC1, 3-5, 6H, 7, ETC1 ; ASTC « en cours » | MIT ou Apache-2.0 | 0.5.0, 2 juillet 2025 ; bibliothèques précompilées | [S45] |
| astc-encoder (Arm) | tout ASTC, 0,89 à 8 bits/pixel, LDR et HDR | Apache-2.0 | série 6.x ; pas de liaison Rust vue | [S42] |
| bc7enc_rdo | BC1-7 avec RDO | **non lue** | actif | [S43] |
| Basis Universal 2.5 | ETC1S, UASTC LDR/HDR, ASTC 4x4-12x12, XUASTC, XUBC7 ; sorties BC, ASTC, ETC, PVRTC, BC6H | Apache-2.0 | v2.5 ; crate Rust 0.3.1 (nov. 2023) | [S41, S46] |
| Compressonator, Betsy (GPU) | BC, ETC, ASTC | **non lues** | en refonte / en cours | [S47, S48] |
| Oodle Texture (RAD) | BC1-7 avec RDO | **commercial** | — | [S37] |

**Gain du RDO.** RAD : 10 % de moins (quasi sans perte) à 20-50 % avec de petites différences ;
exemple BC7 sous Kraken : 3,5 % à lambda 0, 45 % à lambda 40 ; transformation sans perte : 5 à 15 %
[S37]. Auteur de bc7enc_rdo : 10 à 50 %, et 5 à 10 % en mode entropie réduite [S43]. Ce sont des
chiffres **de vendeurs**, sur leurs images, matériel non donné : ils disent la direction. **[I]**

**Pièges.** L'encodeur ISPC est mort mais sous MIT (forkable). Le RDO est lié au compresseur
derrière : **un lambda par codec**, dans l'empreinte de cuisson [I]. XUASTC est récent : aucune
mesure indépendante lue [NV].

### 2.5 Transcodage et supercompression

Basis produit un fichier unique transcodé très vite vers BC, ASTC, ETC ou PVRTC ; la page ne donne
**aucun débit** [S41]. KTX 2.0 le porte [S49]. Un seul fichier pour des cibles inconnues, mais une
qualité inférieure à un encodage natif [I]. **Recommandation [I]** : cuire **natif par plateforme**
(BC7/BC5/BC6H : bureau, Xbox, PlayStation, Mac ; ASTC : mobiles, puces Apple) ; ajouter un **format
universel Basis** pour l'export web et le repli d'une plateforme sans BC ni ASTC (EX-15, DEC-142).

### 2.6 Compression neuronale des textures

**Ce qui existe.**

- **NVIDIA (SIGGRAPH 2023)** : textures d'une matière et leurs mips compressées **ensemble**, un
  petit réseau par matière, accès aléatoire ; **4 fois la résolution (16 fois les texels) avec 30 %
  de mémoire en moins** face à « BC haut » ; entraînement un ordre de grandeur plus rapide que
  PyTorch ; aucun temps de décodage ni matériel donné [S2]. Le filtrage matériel habituel ne marche
  plus (presse, [NV]).
- **Kit NVIDIA RTXNTC 0.10.1 bêta** : licence « NVIDIA RTX SDKs », **fermée, hors liste**. Trois
  modes : *à la charge* (décompresse et **transcode en BC**), *à l'échantillon* (réseau dans le
  shader), *par rétroaction* (sampler feedback, « avancé », cassé sur AMD à la page lue). Lot de
  matière 2K×2K : disque 2,5 Mo contre 12 Mo en BCn, 32 Mo brut ; mémoire graphique 2,5 Mo en mode
  échantillon, 12 Mo en mode charge ; ≈ 5 bits par texel pour un PSNR de 40 à 50 dB comparable à BCn ;
  les instructions coopératives donnent 2 à 4 fois le débit d'inférence sur Ada et Blackwell ; sans
  elles (chemin DP4a/entiers) tout GPU Shader Model 6 marche, « très lent » en mode échantillon ;
  validé sur GTX 1000, RX 6000, Arc A ; le chemin D3D12 d'algèbre linéaire est « pour tests,
  ne pas livrer » [S1]. NVIDIA annonce « jusqu'à 8 fois moins de mémoire » (6 février 2025), sans
  coût de décodage [S3] ; une démo GTC 2026 passe de 6,5 Go à 970 Mo (scène « villa toscane », GPU
  non nommé, coût non donné ; 5 avril 2026) [S4].
- **Intel TSNC (GDC 2026)** : quatre images latentes en BC1. Variante A : 9,5 fois plus petit que le
  brut en 4K contre 4,8 fois pour BC (le double), perte ≈ 5 % en FLIP. Variante B : ≈ 18 fois, perte
  6-7 %, « assez pour être remarquée ». Coût sur le GPU intégré Panther Lake B390, charge à 1080p :
  **0,661 ns par pixel** en multiplication-addition, **0,194 ns** avec les unités de matrices ;
  matériel sans matrices : repli en multiplication-addition, y compris sur processeur et GPU
  d'autres marques ; kit en alpha « plus tard en 2026 » [S5]. **[I]** (calcul sur [S5]) : 1080p ≈
  2,07 millions de pixels, donc ≈ **0,40 ms** et ≈ **1,37 ms** par image sur ce seul GPU, soit 4,8 %
  et 16,4 % de 8,33 ms ; aucun chiffre pour un autre GPU.
- **Recherche ouverte** : « Neural Texture Block Compression » (arXiv 2506.06040) range le
  neuronal **dans des formats BC**, donc le filtrage matériel marche ; 4K à 9 canaux avec
  anisotropie à 1080p : **0,55 ms** et 28 Mo par jeu, Intel B580 [S6]. Un papier de 2026 (page datée
  du 24 août 2026) remplace l'optimisation par matière (≈ 14 min) par un **hyper-réseau** : ≈ 2,4 s
  par jeu, 100 matières 1024² en 8 min 32 s sur RTX A6000 Ada ; PSNR plus faible, MS-SSIM plus fort ;
  modèle ≈ 294 Mo [S7].

**Brevets.** Aucun brevet sur la compression neuronale de textures n'est sorti de mes requêtes ;
une demande, 18/661 448 (déposée le 10 mai 2024, « transcodage d'ensembles de textures compressées
vers un format matériel », rejet non définitif pour évidence), est apparue ; ni son titulaire ni sa
revendication ne sont lus [NV]. **Ce n'est pas une preuve d'absence** : aucune base de brevets n'a
pu être lue (Google Patents renvoyait une erreur) [NV]. **Comme pour ReSTIR (DEC-146, DEC-149) :
rien de ce domaine ne s'écrit avant la lecture des brevets de NVIDIA, Intel, AMD, Qualcomm et
Microsoft.** Ce n'est pas un avis juridique.

**Ce que cela prouve.** **[I]**

1. Le gain **disque et mémoire est réel** : 4,8 fois sur BCn d'après deux fournisseurs, y compris sur
   des GPU sans matrices (en lent) [S1, S5].
2. Le **coût en cadence** est la contrainte : « à l'échantillon » se paie à chaque pixel et à chaque
   image. « **À la charge** » se paie une fois et livre du BC/ASTC : c'est le seul mode qui ne retire
   rien à 120 Hz.
3. La **licence et le brevet** décident : kit NVIDIA fermé, kit Intel sans date, papiers publics
   assez clairs pour refaire l'idée, **sous réserve des brevets**.
4. **Apple** : tenseurs et encodeur d'apprentissage dès Apple7 [S8] ; la page de l'encodeur décrit un
   réseau envoyé dans la file de commandes (`dispatchNetwork`) et ne dit rien de matrices **dans un
   shader** [S13]. « À l'échantillon » sur Metal n'est donc **pas démontré** [NV] ; « à la charge »
   (réseau dans la file, résultat en ASTC/BC) est plausible [I].

**Recommandation.** **[I]** P4 **réserve** dans le conteneur un codec « latent neuronal » (latents et
poids du décodeur en blocs de 64 Kio) et un champ « format de transcodage visé ». Rien d'autre
avant la lecture des brevets. Ensuite, **« à la charge » d'abord** (calcul GPU asynchrone, hors du
chemin de l'image) ; « à l'échantillon » en option **bloquée** tant qu'un banc ne prouve pas un coût
sous un budget réglé. Table DEC-142 : §4.2.

### 2.7 Compression générale

| Codec | Licence | Chiffre publié | Source |
|---|---|---|---|
| **LZ4** | BSD-2 (l'outil en ligne de commande est GPL : ne pas l'embarquer) | v1.11.0, Silesia, Core i7-9700K, un fil : ratio 2,112 ; 770 Mo/s ; décompression 4 950 Mo/s. HC -9 : ratio 2,717 ; décompression 4 800 Mo/s | [S35] |
| **zstd** | BSD ou GPLv2 (BSD) | 1.5.7, même banc : -1 : ratio 2,896 ; 510 Mo/s ; décompression 1 550 Mo/s | [S34, S35] |
| zlib niveau 6 | Zlib | ratio 3,106 ; décompression 430 Mo/s | [S35] |
| **Oodle** | **propriétaire** | Kraken « 3 à 5 fois plus rapide que zlib » ; Leviathan « comparable à LZMA », décode 10 fois plus vite ; « plus vite que le décompresseur matériel des PS4 et Xbox One » ; aucun matériel nommé | [S36] |
| **GDeflate** | dépôt DirectStorage MIT [S14] ; sous-dossier : licence non citée [S18] | tuiles de 64 Kio ; NVIDIA : lecture non compressée plafonnée à ≈ 3 Go/s (PCIe Gen3), SSD jusqu'à 7 Go/s ; aucun débit de décompression donné | [S17] |
| zstd dans DirectStorage | — | 1.4.0-préversion 2603.504 : « compression et décompression zstd » ; le dépôt déconseille la production pour le chemin GPU | [S14, S15] |
| **Metal IO** | système | zlib, LZFSE, LZ4, LZMA, LZBitmap ; **pas de zstd** ; compression hors ligne par blocs ; **codec propre branchable** (on traduit alors les décalages et on décompresse soi-même) | [S9, S10] |

**Rust.** `zstd` (liaison, BSD-3, 0.14.4, 12 novembre 2026) [S40] ; `ruzstd` (Rust pur, MIT, 0.9.1) :
décodeur environ 3,5 fois plus lent que le C sur texte très compressible, 1,4 fois sur peu
compressible, dit son auteur, matériel non donné [S39] ; `lz4_flex` (MIT, 0.14.2) : sûr 4 540 Mo/s,
non sûr 5 973 Mo/s sur 66 Ko de JSON ; 2 338 contre 3 168 Mo/s sur 10 Mo de texte ; Ryzen 7 5900HX,
rustc 1.69 [S38] ; le chemin sûr coûte donc 26 à 35 % (calcul sur deux lignes) [I].

**Ce que cela prouve.** **[I]** (1) Il n'y a **pas d'Oodle ouvert** ; zstd (plus petit) et LZ4 (plus
rapide) sont le meilleur ouvert admis ; l'écart de taille avec Oodle n'est **pas mesuré** dans mes
sources [NV]. (2) **Le codec dépend du chemin de lecture** (Metal IO sans zstd ; DirectStorage avec
GDeflate GPU) : « un codec pour tous » est mauvais ; **un codec par bloc, choisi par plateforme au
cook**, est bon. (3) Ordre de grandeur de CPU : à 1,55 Go/s par cœur de bureau [S34], 1 Go de pages
zstd coûte ≈ 0,65 s de cœur ; on le répartit sur les cœurs d'efficacité et sur le GPU là où il y en a.

### 2.8 Entrées-sorties rapides

**Windows et Xbox.** **DirectStorage** : lecture seule ; GDeflate **sur GPU** depuis la 1.1 ; 1.3 :
`EnqueueRequests` et plages de sous-ressources ; **1.4 préversion (mars 2026)** : zstd, bibliothèque
de « conditionnement d'assets » avec transformation de mélange d'octets, identifiants de créateur
pour répartir les files GPU [S15]. Repli sur le processeur si le GPU ou le pilote ne peut pas [S17].
Conseils officiels anti-à-coup : files rarement pleines (une file pleine « peut bloquer l'appelant
plusieurs ms »), lectures groupées avec une barrière finale, **pas de chaînes de dépendances**, files
créées au démarrage, lectures ≥ 32 Kio, zone de transit de 32 Mo par défaut (NVIDIA propose 128 Mo)
[S16, S17] ; le dépôt ne publie **aucun débit** [S14]. **Xbox Series X** : SSD de 2,4 Go/s bruts,
4,8 Go/s « effectifs » à 2:1 ; bloc matériel LZ + BCPack, qui demanderait « plus de 4 cœurs Zen 2 »
en logiciel ; Sampler Feedback Streaming annoncé à « environ 2,5 fois » de débit et mémoire effectifs
parce que le GPU lit souvent moins d'un tiers des données chargées (annonces de 2020, estimations)
[S25]. **Windows 11** : anneau d'E/S (build 22000 minimum) : files de soumission et complétion,
buffers et fichiers enregistrés, annulation [S21].

**Linux.** **io_uring** : 1,7 million d'IOPS de 4 Ko avec interrogation, 608 000 pour l'ancien aio,
≈ 1,2 million sans interrogation ; « ma machine de test », non nommée dans les extraits ; document
de 2019 (date de mémoire, [NV]) [S22]. La crate `io-uring` (0.7, MIT ou Apache-2.0) exige `unsafe` à
chaque soumission [S23] ; `compio` (MIT, 0.19.1 du 14 juin 2026, bêta 0.20 du 29 septembre, 62
contributeurs) donne un exécuteur un-fil-par-cœur avec io_uring sous Linux **et IOCP sous Windows**,
repli par interrogation ailleurs [S24]. **Vulkan** : `VK_EXT_memory_decompression` (promue depuis
l'extension NVIDIA) expose la décompression **GDeflate** sur GPU, avec une variante indirecte ; la
page ne dit pas quels fournisseurs l'implémentent [S19, S20] (AMD, Intel, Mesa : [NV]).
**Android** : je crois, de mémoire, que le système interdit io_uring aux applications [NV] : un
**repli en fil + `pread` est obligatoire** de toute façon (DEC-142).

**Apple.** **Metal IO** : file d'E/S **séparée** de la file graphique, synchronisée par événements
partagés ; plusieurs tampons de commandes ; priorité haute/normale/basse **fixée à la création** ;
annulation par tampon ; `loadTexture`, `loadBuffer`, `loadBytes` ; décompression « en ligne » par
blocs ; **la page ne dit pas si elle tourne sur GPU ou sur un bloc matériel** ; démonstration sur
M1 Pro, aucune mesure chiffrée [S9, S11]. Apple dit : avec les tuiles éparses, on charge des tuiles
plutôt que des mips entiers, « beaucoup de petites lectures que le stockage moderne absorbe bien », et
la démo lit les **compteurs d'accès aux tuiles éparses** du GPU pour décider quoi charger et évincer
[S9]. La crate `objc2-metal` (Zlib, Apache-2.0 ou MIT, 0.3.2) marque beaucoup d'appels `unsafe`
(octets, tailles, synchronisation) ; la page lue ne dit pas si les files d'E/S y figurent [NV] [S68].

**Ce que cela prouve.** Les trois familles font **la même chose** : files profondes, lectures par
blocs ≥ 32-64 Kio, priorités, annulation, décompression à côté de la lecture, chemin direct vers la
mémoire graphique ; **aucune ne publie de débit mesuré** dans les pages lues. Nos bancs sont la seule
preuve possible [I].

**Recommandation.** **[I]** Une **interface de lecture à nous** (`lire(bloc, priorité, destination,
annulation)`), remplie par DirectStorage (Windows, Xbox), anneau d'E/S ou lecture à recouvrement
(Windows sans DirectStorage), io_uring (Linux), Metal IO (Apple), **fil + `pread`** (repli partout)
et la lecture du navigateur (web). `unsafe` : chaque interface native en impose (COM, Objective-C,
soumission). **Avant d'en écrire** (DEC-083), chercher une **dépendance** qui le porte (`compio`,
`io-uring`, liaisons système) ; le dossier de la crate-frontière dira ce qui reste. Pas de mappage de
fichiers sur le chemin chaud sans banc. **Règles** : lectures ≥ 32 Kio, jamais plus d'une lecture
bloquante par image, files créées au démarrage, aucune chaîne de dépendances (la clôture est connue
au cook, EX-5).

### 2.9 Streaming des textures et texturing virtuel

**Ce qui se fait.**

- **Texture virtuelle logicielle (id Software, van Waveren, 25 février 2012)** : pages de **128 ×
  128** avec **bordure de 4 texels** ; table de pages en texture ; passe de **rétroaction** à basse
  résolution analysée « avec une image de retard » ; priorité = écart entre mip voulu et résident +
  nombre d'échantillons ; **8 à 16 pages transcodées par image** ; à 60 Hz et 16 pages de 128² :
  **≈ 15 mégatexels par seconde**, depuis une compression de type JPEG vers DXT [S30]. Ancêtre de tous
  les systèmes actuels. Même idée chez Barrett (GDC 2008) [S31].
- **Unreal** (comparaison) : un échantillon virtuel coûte **au moins deux lectures** plus du calcul ;
  le streaming est **réactif** (« apparitions visibles possibles quand la caméra bouge ») ; trilinéaire
  **stochastique** lissé par l'anticrénelage temporel ; anisotropie **plafonnée par la bordure** (4 par
  défaut) [S32]. Les défauts VTX-F1 à F14 de la spec vont dans le même sens [S0]. **Unity** : streaming
  virtuel « expérimental » (Unity 6.6) [S33].
- **Direct3D 12, retour d'échantillonnage** : **MinMip** (mip le plus fin demandé par région,
  minimum atomique) et **MipRegionUsed** (booléen par région et mip, utile au texture-space shading) ;
  niveaux 0,9 et 1,0 ; se combine avec des ressources tuilées de niveau 2 ; une petite texture MinMip
  lue dans le shader donne la contrainte de mip ; lecture par « résolution » vers texture ou
  tampon [S26]. Exemple de Microsoft : 524 288 Ko avec une approximation « mauvaise » contre 51 584 Ko
  avec le retour exact, ≈ dix fois moins (démo jugée « un peu absurde » par ses auteurs) [S27].
- **Vulkan** : pas d'équivalent croisé dans les pages lues ; `VK_NV_shader_image_footprint` (NVIDIA
  seul, non ratifiée, 2018) [S28]. Les images éparses (`sparseResidencyImage2D`, blocs standard de 64
  Kio, queue de mips opaque, liaison par `vkQueueBindSparse` non ordonnée avec les commandes) sont
  portables [S29].
- **Metal** : éparses dès Apple6 ; tuiles de **16, 64 ou 256 Kio** (64 et 256 ajoutées avec Metal 3) ;
  mise à jour des correspondances par un encodeur d'état de ressources, avec variante **indirecte** ;
  **compteurs d'accès aux tuiles** pour la rétroaction [S8, S9, S12].

**Brevets proches** (titres lus dans des résultats de recherche, **textes non lus**, pas d'avis
juridique) : US 10 388 058 (Microsoft, « carte de résidence de texture », priorité février 2017) ;
US 12 106 418 (AMD, « échantillonnage de textures partiellement résidentes », délivré le 1er octobre
2024) ; US 12 412 332 (Intel, « retour d'échantillonnage natif », délivré le 9 septembre 2025)
[S69]. Ils parlent de **matériel**. Une rétroaction écrite **par shader** (minimum atomique par page)
n'est pas ce que leurs titres décrivent, mais **à relire avant la validation du design** (DEC-146) [NV].

**Ce que cela prouve.** **[I]**

1. Les **trois API** donnent de l'éparse matérielle : **plus de table de pages ni de bordure pour le
   filtrage** là où elle existe. La bordure de 4 sur 128 coûte ≈ 12,9 % de texels en plus
   ((136² − 128²)/128²) ; l'éparse matérielle la supprime.
2. L'éparse matérielle **n'est pas partout** (le web, certains appareils [NV] ; tailles de tuile
   variables). **Deux chemins sous une interface** (éparse matérielle ; table de pages logicielle)
   répondent à Q-3.
3. La rétroaction a trois sources : retour matériel (D3D12, compteurs Metal), **écriture par shader**
   (portable, une passe à basse résolution), **prédiction** (visibilité, mouvement de caméra). La
   bonne approche est **mixte** (Q-1).

**Recommandation.** **[I]**

*A. Un seul gestionnaire de résidence* (Q-8) pour textures à mips entiers, pages de texture
virtuelle, pages de géométrie et sons : budget par type de mémoire lu au démarrage (GPU privé,
partagé, CPU) ; une priorité (taille projetée × visibilité × âge) ; ordonnancement **par temps** :
une tranche réglable en ms, pas un nombre de pages (VTX-F7).

*B. Deux chemins.* **Éparse matérielle** quand elle est déclarée : pas de bordure ; tuile = bloc de
64 Kio du conteneur ; mises à jour de correspondances **groupées par image**, hors de la file
graphique là où elle existe (Metal : encodeur d'état de ressources). À 1 octet par texel (BC7, ASTC
4×4), 64 Kio font 256 × 256 texels ; pour d'autres formats la forme change : **la tuile se définit en
octets, pas en texels** [I, à confirmer pour chaque API]. **Table de pages logicielle** (repli, web) :
pages de 128 × 128 avec bordure de 4, qui a fait ses preuves [S30] ; la forme exacte dans le bloc
se tranche par le banc `prep-eparse-contre-table`.

*C. Rétroaction à zéro coût au repos* (D16, EX-3) :
- **Détecteur de stabilité** : si la caméra, la version de visibilité et les matériaux ne changent
  pas, la passe **n'est pas lancée** ; un événement de réveil (déplacement > seuil réglable,
  changement de visibilité) la relance.
- **Sources combinées** : écriture par shader à basse résolution avec minimum atomique par page,
  **compactée sur le GPU** ; retour matériel quand il existe ; **préchargement prédictif** par
  distance et vitesse de caméra pour couvrir les images de retard. Lecture à **une image de retard**
  par barrière, jamais d'attente (EX-2).
- **Racines toujours résidentes** : le plus petit niveau de chaque texture dans un **paquet de
  démarrage**, jamais évincé ni budgété (EX-7, Q-11).
- **Aucun silence** : toute perte de requête incrémente un compteur et **réduit la résolution
  demandée** (EX-5, VTX-F8).

*D. Tenir 120 Hz.*
- Nos pages sont **déjà en format GPU** : pas de transcodage par page sur le chemin normal (en 2012 :
  JPEG vers DXT [S30]), seulement une décompression générale par bloc (§2.7) et un envoi direct.
  À 120 Hz, 16 pages de 128² par image font 31 mégatexels par seconde (16 × 16 384 × 120), ordre de
  grandeur pour dimensionner le banc.
- Envois de tuiles par une **file de copie dédiée** (ou la file d'E/S de Metal) avec un **anneau de
  transit de taille fixe** ; la table de pages ne pointe sur une tuile qu'une fois la copie finie
  (EX-8).
- **Dégradation douce** (EX-10) : si la tranche de temps est dépassée, baisse du biais de mip global
  avant de manquer l'échéance. **Éviction** : un parent ne part pas avant ses enfants (EX-9).

### 2.10 Géométrie et sons

- **Géométrie** : `etude-rendu.md` donne les codecs de meshoptimizer (MIT). La crate `meshopt` (MIT ou
  Apache-2.0, 0.7.0, 17 octobre 2026) est une **liaison sur du code C** [S61]. **AMD DGF** : format
  de géométrie par blocs « directement supporté par de futures architectures GPU », SDK ouvert (licence
  non lue), versions 1.0 (février 2025) à 1.2 (mai 2026), aucune taille par triangle publiée [S62].
  **[I]** Réserver dans le conteneur un codec « bloc de géométrie matériel » (DEC-142).
- **Sons** : le décodeur Rust le plus répandu, `symphonia` (0.6.1, août 2026), est sous **MPL-2.0**,
  **hors liste** [S66] ; `lewton` (Vorbis, MIT ou Apache-2.0) n'a pas eu de version depuis janvier
  2021 [S67]. L'étude audio doit trancher ; le bloc de 64 Kio et la file d'E/S à haute priorité
  s'appliquent [S9].

### 2.11 Pipelines et rechargement à chaud

- **Pipelines** : **Fossilize** (Valve, MIT) enregistre et rejoue les objets Vulkan persistants dans
  une base, sur plusieurs appareils, pour construire des caches sans lancer le jeu [S63] ; Metal 4 a
  une **sérialisation de jeu de pipelines** dès Apple7 [S8]. **[I]** D6 se tient au cook ; le paquet
  de démarrage contient la **liste des pipelines** que le niveau demande.
- **Rechargement** : `notify` (CC0-1.0, 9.0.0-rc.9 du 15 novembre 2026) : inotify, FSEvents,
  ReadDirectoryChangesW, kqueue, repli par interrogation [S60]. Bevy met à jour toutes les entités qui
  utilisent l'asset grâce aux poignées [S51]. **[I]** (Q-5, Q-11) : poignées générationnelles ; nouvel
  exemplaire **construit à côté** puis **permuté à une frontière d'image** ; ancien libéré par un
  **compte d'images GPU** ; **empreinte comparée** avant de recharger ; toute référence de la
  simulation, du rendu ou du script est une poignée (D10).

---

## 3. Ce qui fera de nous les meilleurs

Combinaison **[I]** : (1) identité 128 bits en fichier d'accompagnement, index reconstruit ; (2)
cuisson hermétique **vérifiée**, empreinte du code du cuiseur, cache à deux niveaux ; (3) conteneur
à blocs de 64 Kio, un codec par bloc, aucune désérialisation sur le chemin chaud ; (4) textures
cuites en natif par plateforme avec RDO réglé par codec, format universel pour le web, latents
neuronaux réservés et activés « à la charge » après les brevets ; (5) un seul gestionnaire de
résidence, éparse matérielle ou table logicielle, rétroaction à zéro coût au repos ; (6) E/S par une
interface unique remplie par l'interface native de chaque plateforme, avec le repli obligatoire.

**Pourquoi cela bat l'existant.** Unreal charge et sauve sur un seul fil avec des collectes
périodiques, rejoue sa rétroaction même immobile, perd des requêtes sans le dire, paie une bordure de
13 % et un échantillon virtuel à deux lectures [S0, S32]. Nous : zéro coût au repos, zéro perte
silencieuse, pas de bordure là où le matériel suit, un seul budget, un cache qui ne ment pas. Ce sont
des qualités de conception ; **leur effet sur la cadence se prouve par les bancs de §8**.

**Paris à mesurer** : gain réel du RDO par codec sur nos textures ; coût du décodage neuronal sur
Metal et sur GPU sans matrices ; taille de tuile (64 Kio éparse contre 128 avec bordure) ; débit réel
de Metal IO et de DirectStorage ; surcoût de `rkyv` validé contre `zerocopy`.

---

## 4. Par plateforme, et table « capacité, chemin, repli » (DEC-142, DEC-148)

### 4.1 Par plateforme

| Plateforme | E/S rapide | Décompression | Textures | Éparse / retour | Neuronal | Notes |
|---|---|---|---|---|---|---|
| **Windows** | DirectStorage ; anneau d'E/S ; recouvrement [S15, S21] | GDeflate GPU ; zstd préversion ; CPU [S14, S15] | BC ; ASTC rare [S64] | tuilé niveau 2 + sampler feedback ; éparse Vulkan [S26, S29] | coopératif D3D12/Vulkan ; repli DP4a [S1] | kit NVIDIA fermé |
| **Xbox** | DirectStorage console [S25] | bloc matériel LZ + BCPack [S25] | BC | retour d'échantillonnage [S25] | [NV] | sous accord : dépôt à part |
| **Linux** | io_uring ; repli `pread` [S22, S23] | `VK_EXT_memory_decompression` si exposé [S19] ; CPU | BC (bureau), ASTC (ARM) [S64] | éparse Vulkan [S29] | coopératif Vulkan [S1] | io_uring parfois filtré [NV] |
| **Android** | fil + `pread` ; io_uring [NV] | CPU | ASTC 70 %, ETC2 73 % des rapports [S64] | éparse Vulkan variable [NV] | [NV] | repli obligatoire |
| **macOS** | Metal IO ; `pread` [S9] | zlib, LZFSE, LZ4, LZMA, LZBitmap, ou codec à nous [S9, S10] | ASTC ; BC [NV pour les Mac] [S8] | éparse dès Apple6 ; placement dès Apple8 ; compteurs [S8, S9] | tenseurs dès Apple7 ; en shader [NV] [S8, S13] | machine de mesure du moment |
| **iOS / iPadOS** | Metal IO | idem | ASTC ; BC « certains » iPad [S8] | idem | idem | budgets mémoire lus au démarrage |
| **PlayStation** | interface constructeur [NV] | bloc matériel [NV] | BC [NV] | [NV] | [NV] | sous accord : dépôt à part |
| **Web** | `fetch` du navigateur | décodeur du navigateur ou WebAssembly [NV] | BC/ASTC/ETC2 selon l'appareil ; universel Basis [S41] | pas d'éparse [NV] → table logicielle | [NV] | voir `trillion3d-export-web.md` |

### 4.2 Capacité, chemin, repli par technique

| Technique | Capacité demandée | Chemin principal | Repli | État |
|---|---|---|---|---|
| Lecture de blocs | file d'E/S native | DirectStorage / Metal IO / io_uring | fil + `pread` | Metal IO mesurable ; autres : conçu sans être mesuré |
| Décompression GPU | GDeflate GPU | GPU | zstd ou LZ4 sur cœurs d'efficacité | conçu sans être mesuré |
| Éparse matérielle | `sparse` déclarée | tuiles de 64 Kio | table de pages logicielle | Metal mesurable |
| Retour d'échantillonnage | D3D12 0.9/1.0 ; compteurs Metal | retour matériel | écriture par shader + prédiction | D3D12 : conçu ; Metal : à vérifier |
| Texture native | BC ou ASTC | format natif cuit | Basis universel transcodé | mesurable |
| Neuronal « à la charge » | calcul GPU (+ matrices) | transcodage en BC/ASTC | texture BC/ASTC cuite à côté | bloqué jusqu'aux brevets |
| Neuronal « à l'échantillon » | matrices en shader | inférence par pixel | transcodage à la charge | bloqué, banc d'abord |
| Géométrie à bloc matériel | GPU qui le lit | bloc matériel | codec meshopt sur CPU | conçu sans être mesuré |
| Rechargement à chaud | surveillance de fichiers | `notify` | interrogation de l'empreinte | mesurable |

---

## 5. Ce que les specs et designs doivent prévoir

**`assets-registre-et-cook.md`**

| Point | État de l'art | Recommandation |
|---|---|---|
| Identité (Q-1, Q-2, EX-1) | accompagnement + cache hors dépôt [S51, S52] | 128 bits aléatoires à côté de l'asset ; index reconstruit ; aucun redirecteur |
| Fraîcheur (EX-4, EX-20) | MD5 de la source (Godot) [S52] | BLAKE3 de la source dans l'accompagnement |
| Cache (EX-10, Q-5) | CAS + carte d'actions [S53] | HTTP simple, compatible plus tard |
| Hermétisme (EX-9, EX-12, Q-4) | lecture non déclarée = erreur | mode « vérifié » |
| Déterminisme (EX-13, Q-8) | idem | banc ARM/x86 |
| Unité de cuisson (Q-3) | — | l'**action** (un asset ou un lot), sorties multiples déclarées |
| Format dev / livré (Q-6, Q-7) | Godot : cache à part | **un seul format**, avec des vues ; pas de copie « optimisée » |
| Service de cache (Q-12) | serveur à part (Zen) [S55] | **intégré** en P4, serveur séparé possible par la même interface |

**`assets-chargement-et-streaming.md`**

| Point | Recommandation |
|---|---|
| Unité (Q-1) | bloc de 64 Kio ; un paquet = un répertoire de blocs |
| Clôture (Q-2, EX-5) | calculée au cook, dans l'en-tête ; une référence souple découverte à l'exécution est une **nouvelle requête**, jamais bloquante |
| Budget de temps (Q-3) | tranche en ms, bornée par un réglage et par une part de l'image mesurée |
| macOS (Q-4) | Metal IO pour les blocs ; LZ4 ou zlib en natif Apple, zstd si notre décodeur CPU gagne (banc 1) |
| Rechargement (Q-5) | construire à côté, permuter à la frontière d'image |
| Visibilité (Q-6) | mixte (§2.9) |
| Éparse ou niveaux (Q-7) | éparse si déclarée, sinon mips entiers ; **même gestionnaire** |
| Budget unifié (Q-8) | un seul gestionnaire |
| Cause d'un blocage (Q-9) | chaque lecture porte son demandeur ; un chargement bloquant hors vidage est une **erreur journalisée** |
| Format de propriétés (Q-10) | cuit = schéma fixé ; l'évolutif reste dans la source texte |

**`texturing-virtuel.md`**

| Défaut ou question | Recommandation |
|---|---|
| F1, F2 (coût au repos) | détecteur de stabilité ; aucune passe ni balayage au repos |
| F3 (mise à jour aléatoire) | suivi **par version** des zones sales (Q-12) |
| F4, F5 | listes persistantes préallouées ; aucune attente sur l'image, lecture à une image de retard |
| F6 (flou) | prédiction + racines résidentes + biais de mip dégradé progressivement |
| F7, F8 | budget **en ms** (Q-6) ; compteurs, réduction de résolution au lieu de perte |
| F9 (verrou global) | analyse parallèle par fil, fusion à l'image suivante (Q-7) |
| F11 (variantes de shader) | un seul échantillonneur ; l'éparse matérielle supprime la table de pages là où elle existe |
| F12 (reconstruction au changement de réglage) | réglages de pool changeables sans recréer ; tuile cuite indépendante |
| F13 (bruit) | trilinéaire **explicite** par défaut ; bruit + lissage en option (Q-9) |
| F14 (bordure 13 %) | aucune bordure avec l'éparse ; 4 texels pour le repli, anisotropie limitée et **dite** |
| Q-3, Q-4, Q-5 | deux chemins sous une interface ; aucun plafond en dur, adressage de pages 64 bits ; **tuile = 64 Kio** |
| Q-10, Q-11 | production par rendu = variante du même producteur (EX-14) ; racines dans le paquet de démarrage |

**`P4-assets.md`, `assets.md`, `io-et-streaming.md`** : ajouter la table DEC-142 (§4.2), la section
« Par plateforme » (§4.1), l'empreinte du cuiseur, le mode hermétique, le conteneur à blocs, le codec
neuronal réservé ; faire dépendre P4 des capacités de P2 (éparse, retour d'échantillonnage, file de
copie, matrices coopératives, décompression mémoire). Licences : aucune nouvelle ligne pour
`deny.toml` ; à vérifier : `intel_tex_2` (bibliothèques jointes), liaison Rust d'astc-encoder.

---

## 6. Où le reste se range dans le plan

| Chantier | Ce qui s'y range |
|---|---|
| **P1** | lien « document → asset » par identifiant 128 bits (à décider avec P4, DEC-145) ; poignée générationnelle d'asset dans l'ECS ; `project.create` met le cache hors de git |
| **P2** | capacités dans `gpu.md` (éparse, retour d'échantillonnage, file de copie, matrices coopératives, décompression mémoire) ; interface de lecture de fichiers de la plateforme |
| **P3** | échantillonneur virtuel unique ; biais de mip ; trilinéaire explicite |
| **P4** | registre, cuisson hermétique, conteneur, E/S, gestionnaire de résidence, texture virtuelle disque, rechargement à chaud, paquet de démarrage, listes de pipelines |
| **P6, P6c** | texture virtuelle de terrain (production par rendu), HLOD : même producteur |
| **P8, P8b** | navigateur d'assets, état du cache, commandes `cook.*` et `asset.*` ; export web (format universel) |
| **P10** | pages de géométrie de 64 Kio ; neuronal « à l'échantillon » si le banc le permet ; `T-RND-14` de NICE à SHOULD si les bancs 2 et 3 le justifient |

---

## 7. Les dix recommandations

1. **Identité** : 128 bits aléatoires en fichier d'accompagnement, index reconstruit, liens par
   identifiant, collision testée à la création (P1 puis P4).
2. **Cuisson hermétique vérifiée** : empreinte BLAKE3 sur sources, réglages canonisés, plateforme et
   code du cuiseur ; lecture non déclarée = erreur ; déterminisme ARM/x86 (P4).
3. **Cache à deux niveaux** : local + HTTP simple (CAS + carte d'actions) rempli par la CI,
   compatible plus tard avec les serveurs du commerce (P4).
4. **Conteneur à blocs de 64 Kio, un codec par bloc** (aucun, LZ4, zstd, GDeflate) ; `zerocopy` pour
   le chaud, `rkyv` validé pour le riche ; même bloc pour textures, géométrie, sons (P4).
5. **Textures natives par plateforme avec RDO réglé par codec** ; universel Basis pour le web ;
   encodeurs sous licence admise (astc-encoder, ISPC forké ou `intel_tex_2`, Basis) (P4).
6. **Neuronal** : réserver le codec, lire les brevets, écrire « à la charge » d'abord ; « à
   l'échantillon » bloqué par banc (P4, puis après P10).
7. **Interface de lecture unique** (file profonde, priorités, annulation) remplie par chaque
   interface native avec le repli en fil ; `unsafe` en crate-frontière, après recherche d'une
   dépendance qui le porte (DEC-083) (P4).
8. **Un gestionnaire de résidence** (textures, pages, géométrie, sons) à budget **en ms** ; éparse
   matérielle sinon table logicielle (P4 ; capacités en P2).
9. **Rétroaction à zéro coût au repos**, mixte, racines résidentes, aucune perte silencieuse (P4).
10. **Rechargement à chaud** par poignées et permutation à la frontière d'image, contrôle par
    empreinte, libération par compte d'images GPU ; liste de pipelines écrite au cook (P4).

---

## 8. Bancs de préparation (machine de mesure du moment : M2 Max)

Un banc ne vaut que pour sa machine (DEC-148) ; DirectStorage, io_uring, Vulkan et D3D12 sont
« conçus sans être mesurés ».

| Banc | Mesure | Décide |
|---|---|---|
| `prep-codecs-blocs` | débit et taille de zstd, LZ4, zlib, LZFSE (Metal IO) sur blocs de 64 Kio de BC7, ASTC, géométrie, son ; par type de cœur | codec par bloc et plateforme (R4) |
| `prep-textures-qualite` | taille disque et erreur (FLIP, PSNR) à qualité égale : BC7/ASTC sans et avec RDO (lambdas, par codec), XUASTC ; 20 jeux de matières | RDO, universel (R5) |
| `prep-neuronal-charge` | temps de transcodage « à la charge » et coût par image « à l'échantillon » ; taille contre BC7+RDO+zstd ; tenseurs Metal 4, calcul sans matrices | R6 ; après lecture des brevets |
| `prep-es-lecture` | Metal IO, `pread`, mappage ; profondeur 1 à 64 ; blocs 16, 64, 256 Kio ; cache vidé ; lectures pendant le rendu à 120 Hz | interface d'E/S, taille de bloc (R7) |
| `prep-eparse-contre-table` | coût de mise à jour (éparse Metal) et d'échantillonnage (table logicielle) à 120 Hz ; tuiles 16/64/256 Kio | deux chemins (R8) |
| `prep-retroaction` | coût GPU/CPU, retard en images, **zéro coût au repos**, reprise ; compteurs Metal contre shader | R9 |
| `prep-streaming-coupure` | trajet de caméra scripté, textures 8K ; **99,9e centile du temps d'image**, streaming allumé contre éteint, 120 Hz | critère « sans à-coup », budget en ms |
| `prep-cuisson-cache` | débit BLAKE3 ; recuisson après un réglage ; taux de succès du cache ; déterminisme ARM/x86 | R2, R3 |
| `prep-conteneur-structures` | lecture d'une structure chaude : `zerocopy`, `rkyv` validé, non validé | format des structures (R4) |
| `prep-rechargement` | délai « fichier enregistré → écran » ; absence de blocage d'image | R10 |

---

## 9. Questions pour le mainteneur (recommandation en premier)

1. **Compression neuronale des textures.** *Recommandation : réserver le codec dans le conteneur,
   lire les brevets (méthode DEC-146), puis écrire « à la charge » ; « à l'échantillon » bloqué par
   banc.* Autres : tout écarter ; attendre les kits (NVIDIA fermé).
2. **Compression générale : zstd + LZ4 + GDeflate, sans Oodle.** *Recommandation : oui.* Autre :
   acheter Oodle (hors liste blanche) si un banc montre un gain net.
3. **Textures natives par plateforme avec RDO, universel seulement pour le web.** *Recommandation :
   oui.* Autre : un seul fichier universel partout (plus simple, qualité moindre).
4. **Cache partagé : notre petit protocole HTTP, compatible plus tard avec les serveurs du
   commerce.** *Recommandation : oui.* Autre : exiger dès P4 un serveur Bazel-compatible (plus de
   travail ; NativeLink sous licence FSL, hors liste).
5. **Texture virtuelle à deux chemins dès P4.** *Recommandation : oui (DEC-142).* Autre : table
   logicielle seule d'abord (plus simple, mais refuse le gain matériel et garde la bordure de 13 %).
6. **Brevets du texturage éparse et du retour d'échantillonnage** : *les lire avant de valider la
   rétroaction, comme ReSTIR.* Autre : ne rien changer.
7. **Licence de l'audio** (`symphonia` en MPL-2.0) : *l'étude audio cherche un décodeur sous licence
   admise ou on en écrit un ; pas d'exception.* Autre : ajouter MPL-2.0 à la liste blanche (au
   mainteneur seul).

---

## 10. Ce qui n'est pas vérifié

- **Recherche par mots-clés** impossible après une douzaine de requêtes (budget partagé épuisé) ;
  aucun exposé de GDC ou SIGGRAPH sur le streaming de jeux récents n'a été lu.
- **Brevets** : aucun brevet sur la compression neuronale trouvé, mais **aucune base de brevets lue** ;
  les trois brevets du texturage éparse sont cités par leur **titre** ; titulaire et revendication de
  la demande 18/661 448 inconnus.
- **Aucun débit publié** pour DirectStorage ni Metal IO ; les chiffres d'E/S viennent de NVIDIA
  (≈ 3 et 7 Go/s), de Microsoft (Xbox, 2020) et de l'auteur d'io_uring (matériel non nommé).
- **Licences non lues** : bc7enc_rdo, Compressonator, Betsy, KTX-Software, GDeflate (sous-dossier),
  DGF, bibliothèques jointes à `intel_tex_2`, bazel-remote, Buildbarn.
- **Apple** : tenseurs dans un shader ; liaison Rust des files d'E/S ; décompression de Metal IO sur
  GPU ou bloc matériel ; BC sur tous les Mac.
- **Android** : filtrage d'io_uring, éparse Vulkan, ASTC/ETC2 par appareil. **PlayStation** : tout.
  **Web** : éparse, décompression, formats. **Unity** : identité par `.meta`.
- **Filtrage matériel et neuronal « à l'échantillon »** : affirmation de presse non relue.
- **Surcoût de 26 à 35 %** du chemin sûr de `lz4_flex` : mon calcul, ancien compilateur.
- **Tous les chiffres sont publiés par d'autres, sur d'autres machines ; aucun n'est une mesure de
  notre moteur.**

---

## Sources

Pages vivantes lues le 18 novembre 2026, sauf mention. [S0] : specs et études du dépôt.

- [S1] Dépôt GitHub NVIDIA-RTX/RTXNTC (v0.10.1 bêta).
- [S2] NVIDIA Research, « Random-Access Neural Compression of Material Textures », SIGGRAPH 2023,
  research.nvidia.com/labs/rtr/neural_texture_compression/
- [S3] NVIDIA Developer Blog, présentation du SDK, 6 février 2025, developer.nvidia.com/blog/?p=95850
- [S4] TweakTown, « NVIDIA's Neural Texture Compression cuts VRAM usage from 6.5GB down to 970MB »,
  5 avril 2026.
- [S5] Wccftech, « Intel Presents Its Own Texture Set Neural Compression SDK » (GDC 2026).
- [S6] arXiv 2506.06040, « Hardware Accelerated Neural Block Texture Compression with Cooperative Vectors ».
- [S7] « Neural Texture Compression using Hypernetworks », Hugging Face papers/2606.26913 (page du 24 août 2026).
- [S8] Apple, « Metal Feature Set Tables » (PDF), 23 octobre 2026.
- [S9] Apple, WWDC22 session 10104, « Load resources faster with Metal 3 ».
- [S10] Apple, documentation `MTLIOCompressionMethod`.
- [S11] Apple, documentation « Resource loading ».
- [S12] Apple, documentation `MTLResourceStateCommandEncoder`.
- [S13] Apple, documentation `MTL4MachineLearningCommandEncoder`.
- [S14] Dépôt microsoft/DirectStorage (MIT).
- [S15] Microsoft DirectX Developer Blog, « DirectStorage API downloads » (1.4.0-preview1-2603.504).
- [S16] Microsoft, guide du développeur DirectStorage (dépôt).
- [S17] NVIDIA Developer Blog, « Accelerating Load Times for DirectX Games and Apps with GDeflate for DirectStorage ».
- [S18] Dépôt microsoft/DirectStorage, dossier GDeflate.
- [S19] Vulkan Docs, `VK_EXT_memory_decompression`.
- [S20] Vulkan reference pages, `VK_NV_memory_decompression`.
- [S21] Microsoft Learn, API `ioringapi` (Windows build 22000).
- [S22] Jens Axboe, « Efficient IO with io_uring » (PDF), kernel.dk/io_uring.pdf
- [S23] Dépôt tokio-rs/io-uring (Apache-2.0 ou MIT).
- [S24] lib.rs, `compio` (MIT).
- [S25] Xbox Wire, « A Closer Look at Xbox Velocity Architecture », 14 juillet 2020.
- [S26] Microsoft DirectX-Specs, « Sampler Feedback ».
- [S27] Microsoft DirectX Developer Blog, « Coming to DirectX 12 — Sampler Feedback ».
- [S28] Vulkan reference pages, `VK_NV_shader_image_footprint` (2018).
- [S29] Vulkan specification, « Sparse Resources ».
- [S30] J.M.P. van Waveren, « Software Virtual Textures », id Software, 25 février 2012.
- [S31] Sean Barrett, « Sparse Virtual Textures », GDC 2008, silverspaceship.com/src/svt/
- [S32] Epic Games, documentation « Streaming Virtual Texturing ».
- [S33] Unity, documentation « Streaming Virtual Texturing » (Unity 6.6).
- [S34] Dépôt facebook/zstd.
- [S35] Dépôt lz4/lz4 (lzbench v2.4.1).
- [S36] RAD Game Tools, « Oodle compressors ».
- [S37] RAD Game Tools, « Oodle Texture ».
- [S38] lib.rs, `lz4_flex`.
- [S39] lib.rs, `ruzstd`.
- [S40] lib.rs, `zstd`.
- [S41] Dépôt BinomialLLC/basis_universal (v2.5).
- [S42] Dépôt ARM-software/astc-encoder.
- [S43] Dépôt richgel999/bc7enc_rdo.
- [S44] Dépôt GameTechDev/ISPCTextureCompressor (archivé).
- [S45] lib.rs, `intel_tex_2`.
- [S46] lib.rs, `basis-universal`.
- [S47] Dépôt darksylinc/betsy.
- [S48] Dépôt GPUOpen-Tools/compressonator.
- [S49] Dépôt KhronosGroup/KTX-Software.
- [S50] lib.rs, `ktx2`.
- [S51] docs.rs, `bevy_asset` 0.20.1.
- [S52] Godot, « Import process ».
- [S53] Bazel, « Remote caching ».
- [S54] Dépôt NativeLink/nativelink.
- [S55] Epic Games, « Zen Storage Server » (UE 5.9).
- [S56] lib.rs, `blake3`.
- [S57] lib.rs, `rkyv`.
- [S58] lib.rs, `zerocopy`.
- [S59] lib.rs, `memmap2`.
- [S60] lib.rs, `notify`.
- [S61] lib.rs, `meshopt`.
- [S62] GPUOpen, « Dense Geometry Format (DGF) ».
- [S63] Dépôt ValveSoftware/Fossilize (MIT).
- [S64] Vulkan Hardware Database (Sascha Willems), fonctions de base, filtre « récent 1 an ».
- [S65] IETF, RFC 9562, mai 2024.
- [S66] lib.rs, `symphonia`.
- [S67] lib.rs, `lewton`.
- [S68] lib.rs, `objc2-metal`.
- [S69] Résultats de recherche (titres seulement) : US 10 388 058, US 12 106 418, US 12 412 332, demande
  18/661 448 ; **textes non lus**.
