# Étude du registre et de la préparation des assets — partie 3/5 : textures, encodeurs et import
Index : [002-etudes-etude-assets-registre.md](002-etudes-etude-assets-registre.md)

Date de l'état de l'art : 2026-12-18. Marques : **[Tn]** source (liste en fin de partie) ; **[I]** inférence ; **[NV]** non vérifié. Aucun chiffre ne vient d'une mesure de notre moteur. Les chiffres de vitesse viennent de machines différentes : **ne les compare pas entre eux**.

Cette partie ne refait pas `../017-chargement-des-assets-en-continu/003-etudes-etude-assets-streaming-comment-lire-ce-document.md` §2.4 à §2.6 : formats BC et ASTC par matériel, tableau des encodeurs (ISPC, `intel_tex_2`, astc-encoder, bc7enc_rdo, Basis 2.5, Oodle Texture), gain du RDO, compression neuronale. Elle ajoute ce qui est **nouveau** depuis le 2026-11-18, ou ce qui touche la **cuisson** et non le chargement : les encodeurs analytiques et GPU, l'invariance, les trois niveaux de qualité, l'isolation des bibliothèques C/C++ et l'import des modèles.

---

## 1. La texture dans la cuisson d'Unreal

Epic documente deux **vitesses d'encodage** (documentation 5.9) [T1] :
- **Fast** : encodage sans RDO, rapide. Il sert aux textures **nouvellement importées** dans l'éditeur.
- **Final** : encodage avec RDO (Oodle Texture), plus lent. Il sert à la **cuisson**.
- Dans l'éditeur, un asset déjà « Final » (venu d'un cache partagé ou d'une cuisson) se charge tel quel. S'il est modifié, il repasse en « Fast » et **son aspect peut changer**, car on ne voit plus l'encodage RDO.
- Réglages : « Editor Defer Compression » (reporte la compression à la sauvegarde), « Editor Show Final Encode », « Cook Uses Speed » (Final, Final si disponible, Fast) et « Editor Uses Speed ». [T1]
- Oodle Texture n'encode **pas** l'ASTC. [T1]
- Un chiffre publié par l'auteur d'Oodle : une texture 4096 × 4096 en BC7 avec RDO (lambda 40) s'encode en **4,95 s** avec Oodle 2.8.9 (8,9 s avant correctif), 32 fils de travail ; matériel non nommé dans l'extrait. Date : 2020-07-26 (ancien). [T2]

**Ce que cela veut dire [I].** Le principe « deux niveaux, rapide pour l'éditeur et final pour la livraison » **existe déjà** dans Unreal. Ce n'est donc pas un gain. Les gains possibles sont : (1) un niveau **encore plus rapide** sur GPU, en millisecondes ; (2) des encodeurs **ouverts** et **déterministes** ; (3) un **échange** automatique : quand le niveau final est prêt en arrière-plan, il remplace l'aperçu sans que la personne ne demande rien.

---

## 2. Ce qui est nouveau depuis 017

### 2.1 bc7e, bc7f : l'encodeur BC7 analytique

- **bc7e** (Binomial, licence **Apache-2.0**, source ISPC) : BC7 complet, avec des profils de vitesse. Il est annoncé 2 à 3 fois plus rapide que l'encodeur d'Intel à qualité égale, et jusqu'à environ 8 fois plus rapide que son profil « lent ». Il **n'emploie pas** les instructions approchées `rcp` et `rsqrt` (non déterministes) ; une correction de déterminisme est dans le dépôt `bc7enc_rdo`. [T3]
- En 2020, une comparaison indépendante (A. Pranckevičius) classait bc7e « clair vainqueur » sur le BC7 face à l'encodeur d'Intel. [T3]
- **bc7f** (Binomial, janvier 2026) : un encodeur « **analytique** ». Il calcule, par formules, l'erreur attendue de chaque mode BC7 à partir de statistiques du bloc, et n'encode **qu'une configuration prédite** par bloc. Il est publié dans le dépôt de Basis Universal (Apache-2.0). Même sans SIMD, il est « plusieurs fois plus rapide » que bc7e au niveau 1, avec un PSNR un peu plus bas. [T4]
- Débit **déclaré par l'auteur** (2026-12-12) : environ **1 gigatexel par seconde** sur 6 à 8 fils d'un Ryzen 9 9950X, sans SIMD. [T4]
- Test **indépendant** (shader.jp, 2026-12-12), version GPU en calcul (HLSL, Direct3D 12) sur **GeForce RTX 4070** : 1024 × 1024 en **0,147 ms** (7,12 gigatexels/s, PSNR RVB 45,57 dB) contre **16,1 ms** pour DirectXTex « Full » (46,22 dB) et **0,539 ms** pour DirectXTex « Quick » (44,03 dB). Le gain de 109 fois est celui de **deux implémentations HLSL**, pas celui de la seule formule (les auteurs le disent). Une photo de 4096² : **1,14 ms**. [T4]
- La **qualité** baisse : environ **0,65 dB** de PSNR face au mode complet sur cette photo. Sur d'autres matières l'écart peut dépasser 10 dB (l'article le dit, sans valeur dans l'extrait lu : **[NV]**). [T4]

**Lecture [I].** bc7f convient au niveau « aperçu » (milliseconds, qualité correcte), pas au niveau final. Pour la livraison, bc7e (ou un encodeur plus lent) reste préférable.

### 2.2 astc-encoder : série 5, invariance

- Licence **Apache-2.0**. Série 5.x ; **5.7.1 publiée en novembre 2026** (journal des versions). [T5]
- **Invariance.** « Tous les builds normaux sont conçus pour être invariants : un build quelconque d'une même révision git produit des **résultats identiques à l'octet** pour tous les compilateurs et toutes les architectures de processeur. » On sacrifie un peu de vitesse ; l'option `ASTCENC_INVARIANCE=OFF` active des optimisations (dont FMA) et lève la garantie. Les tests unitaires comparent les flottants avec égalité exacte pour cette raison. [T5]
- Vitesse (version 3.1, 2021, i5-9600K à 4,2 GHz, AVX2, **un seul fil**) : **12 millions de texels/s** en recherche rapide, **3 M/s** en moyenne, **0,8 M/s** en approfondie. [T6] Depuis, Arm annonce des versions « 20 à 50 fois plus rapides que la 1.7 » (2023) alors que la 3.1 l'était déjà « jusqu'à 17 fois » : la vitesse actuelle est **supérieure** à ces chiffres, mesure non relue. [T6]
- Calcul [I] : 4096² = 16,8 millions de texels. À 3 M/s, un niveau moyen coûte **environ 5,6 s** par texture (hors mips) sur ce vieux matériel. C'est un **plafond**, pas une prévision.

### 2.3 Basis Universal 2.5 et XUASTC

- Version 2.5 fusionnée dans le dépôt public le 2026-07-01 ; v2.6 en préparation. Licence Apache-2.0. Nouveaux : XUBC7 (BC7 supercompressé), encodeur ASTC « astcf » plus rapide, dégroupage en boucle (« deblocking ») pour les grands blocs. [T7]
- **Format KTX2 : pas stable.** L'identifiant de supercompression XUASTC (5) est « en cours d'attribution chez Khronos » ; le format « n'est pas encore standardisé » (fin février 2026) ; KTX-Software ne le gère pas encore (état au 2026-02-19). [T7]
- **Déterminisme** : les auteurs ont investi pour que l'encodeur reste déterministe en multifil. Mais « l'encodeur emploie beaucoup de flottants, que les compilateurs optimisent différemment ». Si l'identité **entre compilateurs et plateformes** est « vraiment importante », ils recommandent le build **WebAssembly à un seul fil**, `bin/basisu_st.wasm`, avec Wasmtime. [T7]
- **Décision DEC-214** : textures en format universel (Basis) par défaut pour l'export web (chemin 2). XUASTC n'est donc pas à prendre **avant** la standardisation du conteneur : on reste sur ETC1S, UASTC et le natif. [I]

### 2.4 Microsoft GACL

La bibliothèque « Game Asset Conditioning Library » de Microsoft (réduction d'entropie par bloc + mélange d'octets + Zstd) est comparée à XUBC7 et bc7enc_rdo dans un banc de Geldreich du 2026-12-09. Résultats non lus en détail. Licence de GACL **non lue** : **[NV]**. [T7]

---

## 3. Encodage sur GPU : l'aperçu en quelques millisecondes

Chiffres publiés (matériel nommé) :

| Source | Matériel | Image | BC7 GPU | BC7 CPU rapide / défaut | PSNR GPU / CPU |
|---|---|---|---:|---:|---|
| Tellusim (2024-11-11) [T8] | Apple M1 Max | 1024 × 512 | **1,0 ms** | 105 ms / 186 ms | 44,85 dB / 48,27 – 48,53 dB |
| Tellusim [T8] | Apple M1 Max | 1024 × 512 | ASTC 4×4 : **2,2 ms** | 100 à 386 ms | 44,97 dB / 48,13 – 48,50 dB |
| shader.jp (2026-12-12) [T4] | GeForce RTX 4070 | 1024 × 1024 | **0,147 ms** (analytique) | — | 45,57 dB |

- La bibliothèque Tellusim est commerciale (licence non lue) : **[NV]** pour toute reprise ; elle sert ici de **mesure de l'ordre de grandeur sur Apple Silicon**.
- La crate **`block_compression`** (MIT, version 0.11.0 du 2026-10-24) encode BC1 à BC7 et BC6H avec un shader de calcul `wgpu`. Ses shaders sont un **portage** des noyaux d'ISPC Texture Compressor. Testée sur DX12, Metal et Vulkan. Un défaut connu : sous DX12, la création du pipeline de BC7 et BC6H est **très longue** (compilateur DXC). [T8]
- Piège relevé par Aras Pranckevičius : un compresseur « haute qualité » en HLSL a pris **117 ms** sur Apple M1 Max (contre 3,1 ms sur une GeForce 3080 Ti) pour une image 1280 × 720 en BC3, par la voie de compilation FXC. Les codecs ne portent pas partout aussi bien : il faut mesurer sur la machine de mesure. [T8]
- Ludicon (Spark, commercial) publie en 2026-09-25 un encodage dans un **« tile shader »** de Metal : 1,2 à 1,7 fois plus rapide qu'une passe de calcul séparée, jusqu'à aussi rapide que d'écrire la texture non compressée sur plusieurs iPhone. Licence de Spark non lue : **[NV]**. [T8]

**Lecture [I].** Un niveau « aperçu » GPU est faisable **sur Metal** (c'est la machine de mesure du moment) et ailleurs. Il tient en une à quelques millisecondes pour une texture de 1024², donc quelques dizaines de millisecondes pour un matériau complet avec ses mips. Il **n'a pas besoin** d'attendre la cuisson. La qualité est 3 à 4 dB sous l'encodeur CPU : **suffisant pour juger** une matière, pas pour livrer.

---

## 4. Trois niveaux de qualité pour une texture

Proposition [I], à confirmer par le banc `prep-encodeurs-textures` :

| Niveau | Qui l'encode | Quand | Durée visée (ordre de grandeur, à mesurer) | Sert à |
|---|---|---|---|---|
| N0, aperçu | GPU, encodeur analytique (type bc7f) | tout de suite, à l'import ou à la modification | millisecondes à dizaines de ms | voir la texture dans l'éditeur |
| N1, rapide | CPU, encodeur rapide (bc7e « rapide », astcenc « fast ») | en arrière-plan, après N0 | secondes | essais en jeu, tests |
| N2, final | CPU, encodeur final + RDO (bc7e + bc7enc_rdo, astcenc « thorough ») | cuisson de livraison, ou en arrière-plan sur une machine d'intégration | secondes à minutes par texture | livraison |

- La **clé de cache inclut le niveau**. N2 est celui qu'on partage dans le cache d'équipe. N0 est local et jetable. [I]
- Quand N2 existe (cache d'équipe), l'éditeur le charge directement : pas de calcul. Quand la personne modifie la source, N0 remplace N2 aussitôt, puis N1 et N2 reviennent en fond. [I]
- Cette mécanique est **plus visible** qu'Unreal : l'éditeur annonce le niveau affiché (« aperçu / rapide / final »), au lieu de changer l'aspect en silence. [I, T1]

**Contrainte de licence (DEC-167).** Pas d'Oodle. Le RDO vient de bc7enc_rdo (licence MIT ou domaine public, d'après le tableau d'Aras Pranckevičius de 2022 ; **[NV]** pour la version actuelle) pour le BC ; pour l'ASTC, le RDO « par recherche de séquences » existe dans la 6.0 d'astcenc selon un portage Rust tiers (voir §5) : **[NV]**. [T3, T9]

---

## 5. Isoler les bibliothèques C et C++ : trois voies

Les meilleurs encodeurs ouverts sont en C ou C++ (astcenc, bc7e en ISPC, Basis). Le moteur écrit tout en Rust ; `unsafe` n'est permis qu'en crate-frontière, après recherche (DEC-083, DEC-086). Trois voies existent.

| Voie | Ce que c'est | Avantage | Coût / risque |
|---|---|---|---|
| A. Liaison native | crate-frontière vers le C/C++ (ou précompilé) | vitesse maximale ; une version de la bibliothèque | `unsafe` à justifier ; une plantée de l'encodeur emporte le processus ; l'identité entre plateformes dépend du compilateur (sauf astcenc invariant) |
| B. WebAssembly | l'encodeur est compilé en `.wasm` ; un runtime Rust (Wasmtime) l'exécute | octets **identiques** sur toute plateforme (voir partie 007) ; isolation : le module n'a accès qu'à ce qu'on lui donne ; **aucun `unsafe` chez nous** | vitesse **non mesurée** ; ajoute une grosse dépendance ; relaxed-SIMD à interdire pour garder l'identité [T10] |
| C. Rust pur | encodeur réécrit ou portage | simple à lier ; identité plus facile | jeune ; plus lent ; licences non toutes lues |

Faits relevés sur C :
- La crate `texture-compressor` (BC1 à BC7, déterministe pour une entrée donnée) publie dans sa propre doc : BC7 « Fast » **150 ms** contre **7,5 ms** pour le préréglage rapide d'Intel ; « Quality » 322 ms contre « slow » 91 ms ; images et matériel non nommés dans l'extrait. Environ **4 à 20 fois plus lent** : **[NV]** pour la comparaison. [T9]
- Un projet de portage Rust de l'encodeur ASTC (`rusty_dds`) publie un débit d'environ **0,3 à 0,4 fois** celui d'astcenc 5.7.1 AVX2 sur un Core i7-14650HX (WSL2, un seul fil), avec un hachage figé des sorties et une identité testée entre x86-64, aarch64 et wasm32. Licence non lue : **[NV]**. [T9]
- La crate `imgio` annonce des portages en Rust de bc7e/bc7f (Basis), d'astcenc 6.0 et de Basis 2.50. Licence et qualité non relues : **[NV]**. [T9]
- `intel_tex_2` : l'encodage ASTC y est « en cours » ; il fournit BC1, BC3 à BC7, ETC1 par des objets ISPC précompilés (le dépôt est MIT ou Apache-2.0). [T9]

Faits relevés sur B (WebAssembly) [T10] :
- Wasmtime (Apache-2.0 **avec exception LLVM**) fournit une option de **canonisation des NaN** pour une exécution entièrement déterministe, au prix d'un surcoût sur les instructions flottantes (surcoût non chiffré dans la documentation). Elle n'est pas active par défaut.
- Le calcul SIMD « relaxed » **n'est pas identique** entre architectures ; il faut l'écarter.
- Le modèle de fichiers de WASI est **à capacités** : le module ne voit que les dossiers qu'on lui prête (voir partie 007, §4). Il **n'est pas** déterministe de lui-même (clauses du standard) : on doit donner au module des entrées en mémoire, pas des dossiers ouverts.
- Basis Universal livre déjà des binaires `.wasm` dans son dépôt. [T7]

**Lecture [I].** La voie B répond à trois besoins en un : identité entre plateformes, isolation d'un encodeur qui plante, et zéro `unsafe`. Elle coûte de la vitesse **inconnue** et une dépendance lourde. Elle est un **pari** : le banc `prep-encodeurs-textures` mesure (a) le rapport de vitesse WASM/natif pour astcenc, bc7e et Basis, avec NaN canonisés, et (b) l'identité entre M2 Max et un x86-64. Si le rapport est mauvais, on garde A pour la vitesse et B pour la **vérification**.

---

## 6. Import des modèles 3D

### 6.1 Ce que mesurent les bancs publiés

Banc d'Aras Pranckevičius (importeur FBX de Blender 4.5), neuf fichiers FBX, 2 Go au total, version de ufbx 0.18.2 (avril 2025) : [T11]

| Matériel | ufbx séquentiel | ufbx en parallèle (fichiers indépendants) | SDK officiel FBX | Assimp |
|---|---:|---:|---:|---:|
| Apple M4 Max (macOS 15.4) | 6,8 s | 2,0 s | 159,2 s ; **plante** en parallèle | 18,2 s |
| Ryzen 5950X (Windows 10) | 9,8 s | 2,7 s | 869,9 s ; plante en parallèle | 33,9 s |

- Cause relevée : le SDK officiel ne sait pas lire plusieurs fichiers en parallèle (état global partagé), et passe une grande part du temps à **nettoyer** après l'import (complexité probablement quadratique pour les fichiers très instanciés). [T11]
- **ufbx** : un seul fichier C, licence **MIT ou domaine public**, « extrêmement testé et fuzzé », gère les erreurs sans planter. La crate `ufbx` (0.11.8) est MIT ou Unlicense et fournit les liaisons. [T11]
- `fbx-rs` (pur Rust, octobre 2026) est « bit à bit identique à ufbx » sur 340 fichiers de test pour les scènes, déformeurs et animations ; une charge complète exécute environ **2,2 fois** les instructions d'ufbx. Licence non lue : **[NV]**. [T11]
- glTF : la crate `gltf` (licence Apache-2.0 d'après le dépôt ; un fichier MIT existe aussi) lit glTF 2.0. Aucune mesure de vitesse lue : **[NV]**. [T11]

L'étude `001-etude-reference.md` (flux 7) ne nomme pas la bibliothèque FBX d'Unreal. On ne dit donc pas qu'Unreal emploie le SDK : **[NV]**. Ce qui est établi, c'est qu'une bibliothèque FBX tierce non sûre en multi-fil tourne **dans le processus de l'éditeur** par défaut et que sa panne fatale l'emporte (AST-F22).

### 6.2 Importeurs hors processus

Unity lance des **travailleurs d'import** sans fenêtre, 25 % des cœurs par défaut, et exige des post-processeurs autonomes (partie 004, §2). [M4]

**Pour nous [I].**
- Un importeur est **un processus** lancé par l'outil commun du moteur (`t3dd_process_transport`, déjà prévu pour les compilateurs de shaders). Un fichier corrompu emporte l'importeur, jamais l'éditeur. (EX-41.)
- Un importeur **reçoit** les octets de la source et **rend** un graphe de nœuds (EX-39). Il ne lit **aucun autre fichier**. S'il découvre une dépendance (texture citée), il la **demande** à l'hôte ; l'hôte l'ajoute aux dépendances de l'asset (dépendance dynamique, partie 003 §2).
- Le graphe d'import est une **donnée dérivée du cache**, clé = (empreinte de la source, version de l'importeur, réglages). Il n'est pas un état de l'asset (DEC-295 (1)).
- Le **nombre d'importeurs** simultanés se règle ; défaut proposé à mesurer. Unity prend 25 % des cœurs. Unreal prend la moitié des travailleurs (001, flux 7). Les deux laissent des cœurs à l'éditeur.

---

## 7. Ce qui est à la mode et ne convient pas

- **Compression neuronale des textures** : déjà traitée en 017 §2.6 (réservée, brevets à lire). Rien de nouveau ne change la décision.
- **XUASTC en livraison** : format de conteneur non standardisé. À attendre. [T7]
- **Encodeur analytique en niveau final** : −0,65 dB sur une photo, davantage ailleurs. Bon pour l'aperçu seulement. [T4]
- **Encodeur GPU commercial (Spark, Tellusim)** : mesures utiles, mais licence fermée ou non lue. [T8]
- **GACL** : licence non lue, banc seulement chez un tiers. [T7]

---

## 8. Comment battre Unreal (cette partie)

| Technique | Ce qu'Unreal fait [source] | Gain visé | Pari ? |
|---|---|---|---|
| Aperçu de texture sur GPU en ms | « Fast » = CPU Oodle sans RDO, sur travailleur [T1] | l'éditeur affiche la texture à l'import sans attendre un encodage CPU | oui : à mesurer sur Metal |
| Remplacement automatique par le niveau final | un asset modifié repasse en « Fast » et change d'aspect [T1] | N2 revient en fond, l'éditeur le dit | non, de l'ingénierie |
| Encodeurs ouverts, invariants entre plateformes | Oodle Texture, propriétaire, BC seulement (pas d'ASTC) [T1] | un cache partagé valable entre machines ARM et x86 | oui pour BC7 et Basis (voir 007) |
| Importeurs hors processus par défaut | bibliothèque FBX tierce dans l'éditeur par défaut [001, AST-F22] | une panne d'importeur n'arrête pas l'éditeur | non, éprouvé (Unity) |
| ufbx à la place du SDK propriétaire | non relevé | à titre indicatif, 159 s contre 6,8 s sur 2 Go (M4 Max, banc tiers) | non, mesuré par un tiers |

Le dernier chiffre est un **banc tiers sur 9 fichiers** : il ne dit rien du temps d'import d'un projet complet. Le banc `prep-import-isole` le mesure.

---

## 9. Sources

Lues le 2026-12-18, sauf mention.

- [T1] Epic, « Texture Asset Editor in Unreal Engine » (documentation 5.9), https://dev.epicgames.com/documentation/en-us/unreal-engine/texture-asset-editor-in-unreal-engine ; « Texture Encoding Settings » (5.9), https://dev.epicgames.com/documentation/en-us/unreal-engine/texture-encoding-settings-in-the-unreal-engine-project-settings ; « Oodle Texture in Unreal Engine » (5.9), https://dev.epicgames.com/documentation/unreal-engine/oodle-texture-in-unreal-engine
- [T2] C. Blom (cbloom), « Oodle 2.8.9 with Oodle Texture speed fix and UE4 integration », 2020-07-26. https://cbloomrants.blogspot.com/2020/07/oodle-289-with-oodle-texture-speed-fix.html
- [T3] Dépôts `BinomialLLC/bc7e` (Apache-2.0) et `richgel999/bc7enc_rdo` ; A. Pranckevičius, « Texture Compression in 2020 », 2020-12-08 ; « Comparing BCn texture decoders », 2022-06-23 (licences). https://github.com/BinomialLLC/bc7e ; https://github.com/richgel999/bc7enc_rdo ; https://aras-p.info/blog/2020/12/08/Texture-Compression-in-2020 ; https://aras-p.info/blog/2022/06/23/Comparing-BCn-texture-decoders
- [T4] Basis Universal, wiki « Transcoder Internals — Analytical Real-Time Encoders », https://github.com/BinomialLLC/basis_universal/wiki/Transcoder-Internals-Analytical-Real-Time-Encoders-and-Transcoders ; R. Geldreich, blog, billet du 2026-12-12, https://richg42.blogspot.com/ ; shader.jp, « Pourquoi la compression BC7 était lente… », 2026-12-12, https://www.shader.jp/blog/bc7-analytical-encoding-direct3d12/
- [T5] astc-encoder (Arm) : dépôt https://github.com/ARM-software/astc-encoder ; journal 5.x https://github.com/ARM-software/astc-encoder/blob/main/Docs/ChangeLog-5x.md ; copie de `Docs/Building.md` (invariance) https://github.com/KhronosGroup/KTX-Software/blob/main/external/astc-encoder/Docs/Building.md
- [T6] Arm, « astcenc 3.1 », 2021-08-10, https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/astcenc-31-high-performance-astc-texture-compressor ; « Yet more ASTC compression », 2023-04-24, https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/yet-more-astc-compression
- [T7] Basis Universal, wiki : « Release Notes » (2.5), https://github.com/BinomialLLC/basis_universal/wiki/Release-Notes ; « KTX2 File Format Support Technical Details », https://github.com/BinomialLLC/basis_universal/wiki/KTX2-File-Format-Support-Technical-Details ; « ASTC and XUASTC LDR Usage Guide », https://github.com/BinomialLLC/basis_universal/wiki/ASTC-and-XUASTC-LDR-Usage-Guide ; R. Geldreich, « GPU texture supercompression R-D benchmark », 2026-12-09, https://richg42.blogspot.com/2026/12/gpu-texture-supercompression-r-d.html
- [T8] Tellusim, « GPU texture encoder », 2024-11-11, https://tellusim.com/gpu-encoder ; crate `block_compression` 0.11.0 (MIT), https://crates.io/crates/block_compression ; A. Pranckevičius, `UnityGPUTexCompression`, https://github.com/aras-p/UnityGPUTexCompression ; I. Castaño, « Encoding Render Targets for Free with Tile Shaders », 2026-09-25, http://www.ludicon.com/castano/blog/2026/09/encoding-render-targets-for-free-with-tile-shaders
- [T9] Crate `texture-compressor`, https://docs.rs/texture-compressor/latest/texture_compressor ; `rusty_dds`, https://github.com/Remade-With-Rust/rusty_dds/blob/master/docs/artifacts/astc-encode-speed.md ; `imgio`, https://github.com/qbart/imgio ; `intel-tex-rs-2`, https://github.com/Traverse-Research/intel-tex-rs-2
- [T10] Wasmtime : licence https://github.com/bytecodealliance/wasmtime/blob/main/LICENSE ; « Deterministic Execution », https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html ; WASI « Capabilities », https://github.com/WebAssembly/WASI/blob/main/docs/Capabilities.md ; WASI filesystem (non-objectif : déterminisme), https://github.com/WebAssembly/wasi-filesystem
- [T11] A. Pranckevičius, `test-fbx-parsers`, https://github.com/aras-p/test-fbx-parsers ; « Blender FBX importer via ufbx », 2025-05-08, https://aras-p.info/blog/2025/05/08/Blender-FBX-importer-via-ufbx ; ufbx (licence), https://github.com/ufbx/ufbx ; crate `ufbx` 0.11.8, https://crates.io/crates/ufbx ; `fbx-rs`, https://github.com/Tavrin/fbx-rs ; `gltf-rs/gltf`, https://github.com/gltf-rs/gltf
- [M4] Voir la partie 004.
