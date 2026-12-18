# Étude de la couche GPU, des shaders et du render graph (état de l'art au 18 novembre 2026) — partie 3/4
Index : [etude-gpu-shaders.md](../etude-gpu-shaders.md)

### 2.8 Plusieurs GPU dans une machine

Le mainteneur le dit : « un PC avec deux cartes graphiques de dernière génération » (DEC-148). Il y a quatre cas, qui n'ont pas la
même réponse.

**Cas 1 : plusieurs GPU, un seul utilisé (le cas général).** Choisir le bon et le dire. Metal : `MTLCopyAllDevices` et un observateur
d'ajouts/retraits (source : Apple, « Multi-GPU systems ») ; D3D12 : énumération des adaptateurs (source : docs Microsoft) ; Vulkan : les
périphériques physiques. **Piège** : sur portable à GPU hybride, Windows envoie l'image du GPU séparé vers l'écran branché au GPU intégré. Deux
copies avant Windows 11 ; **une seule** avec le « Cross Adapter Scan-Out » (CASO), activé d'office sur les machines qui le
portent (AMD Ryzen 6000 et après, Intel Iris Xe 11e génération et après ; NVIDIA à partir du pilote R515), avec **jusqu'à 16 % d'images par seconde en plus
et 27 % de latence en moins** d'après Microsoft (source : documentation Microsoft « Supporting CASO » ; chiffres par pc.watch.impress.co.jp ;
**chiffres du constructeur**). Avec un commutateur matériel (NVIDIA Advanced Optimus, AMD Smart Access Graphics), l'écran se branche
directement sur le GPU séparé (source : même résumé). **Inférence** : le moteur ne choisit pas seul ; il lit quel GPU possède l'écran, demande
au système le GPU « haute performance », et mesure le coût de la copie de présentation (marqueur de latence).

**Cas 2 : GPU intégré + GPU séparé, travail réparti (« adaptateurs multiples hétérogènes »).** D3D12 : un jeu d'adaptateurs liés se voit comme un seul ;
des adaptateurs quelconques (n'importe quel constructeur, intégré ou séparé) peuvent participer ; le partage passe par des tas
marqués « partagés entre adaptateurs » et des barrières et fences entre adaptateurs ; **ces tas sont dans un pool mémoire peu efficace
pour les GPU séparés ou NUMA**, et la disposition déterministe des textures réduit la bande passante (source : docs Microsoft, « Multi-engine » et
« Shared heaps »). Le seul retour d'expérience trouvé : l'exemple d'Intel (GDC 2020) qui exécute la **simulation de particules sur le GPU
intégré**, avec une file de copie sur le GPU séparé ; le gain dépend de la part du travail déchargée ; une démonstration (Intel HD 530 avec
AMD RX 480) est rapportée par Tom's Hardware (source : Intel, « Multi-Adapter with Integrated and Discrete GPUs » ; aucune
mesure comparable sur matériel récent trouvée, **non vérifié**). Vulkan : mémoire et sémaphores externes (descripteurs de fichiers sous Linux, DMA-BUF) ;
(source : docs Vulkan, « External Memory and Synchronization » ; registre). **Sur Linux, le GPU « secondaire » a longtemps été mal servi** : un billet KDE de
juillet 2026 décrit le travail pour faire les copies multi-GPU aussi vite que possible côté compositeur, et le protocole actuel n'annonce qu'un GPU
utilisable (source : blog KDE, planet.kde.org, 31 juillet 2026).

**Cas 3 : plusieurs GPU liés (même constructeur, même modèle), répartition des images.** Vulkan : groupes de périphériques (noyau depuis 1.1), y compris
un mode où chaque image est présentée par un sous-périphérique différent (source : guide Vulkan, « Device Groups »). Limites : ne couvre
que les GPU que le pilote expose en groupe, pas des GPU mixtes (source : PC Perspective 2017, **ancien**) ; la prise en charge varie : NVIDIA oui, AMD (RADV)
rapporte surtout des groupes de taille un (source : résumé d'une documentation tierce, **non vérifié**). D3D12 : nœuds liés
(source : docs Microsoft). **Aucun retour récent de moteur** n'a été trouvé sur la répartition alternée des images (AFR) : je n'ai
trouvé aucune preuve que des moteurs 2025–2026 la maintiennent (**non vérifié** ; **inférence** : AFR a la mauvaise réputation de la latence supplémentaire
et des effets temporels, qui sont justement ceux dont on a besoin pour la reconstruction temporelle).

**Cas 4 : Apple.** Sur Mac Intel, Metal a des groupes de pairs (`peerGroupID`, `peerCount`, `peerIndex`) pour des GPU reliés par un lien
rapide, et gère l'ajout et le retrait de GPU externes (source : Apple, « Multi-GPU systems » ; pages sur `peerGroupID`). La documentation parle de Macs
Intel pour les cas multiples (source : même page : « Intel-based Mac »). **Inférence** : sur Apple Silicon, un SoC expose un GPU ; la page ne le
dit pas (**non vérifié**).

**Ce que nos documents prévoient.** DEC-148 (plusieurs GPU, identiques ou non, GPU intégré + séparé, des cas prévus), brief P2 (« il
prévoit plusieurs GPU et la mémoire séparée d'une carte graphique »), T-GPU-4 (« un seul device partagé par la scène et l'UI »).

**Écart.** T-GPU-4 dit « un seul device » : il faut dire « un device **par GPU**, un seul par défaut ». Aucun document ne dit
**quel travail** on envoie à un second GPU, ni comment la mémoire s'y partage.

**Ce qui se déchargerait bien (inférence, à mesurer).** Le travail **peu couplé** à l'image : génération d'images intermédiaires ou
agrandissement (si l'un des GPU est moins chargé), simulation de particules ou physique en calcul, cuisson de sondes, débruitage hors ligne, encodage vidéo, rendu
d'aperçus de l'éditeur. Ce qui se décharge mal : tout ce qui retourne dans la même image (coût de copie par le bus ; sur un portable, la copie
traverse la mémoire principale).

**Table.**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Un GPU | cas général | — | mesuré (Metal) |
| Plusieurs GPU, un seul utilisé | GPU de l'écran ou « haute performance », choix forçable | premier GPU | conçu |
| Hybride sans commutateur | rendu sur le GPU séparé, présentation par copie (CASO si le système l'offre) | rendu sur l'intégré | conçu sans être mesuré |
| Intégré + séparé, travail déchargé | calcul asynchrone peu couplé sur le second GPU, résultat copié par tas partagé | tout sur un GPU | conçu sans être mesuré ; bloqué sans second GPU |
| GPU liés (Vulkan groupes, D3D12 nœuds) | **expérience** seulement (répartition par régions d'image, pas par images alternées) | un GPU | conçu, bloqué sans le matériel |
| Mac avec GPU externe | observateur d'ajout/retrait | un GPU | non vérifié |

**Recommandation (R8).** `gpu.md` : (1) le « device » est **un objet par GPU physique**, la liste est lue au démarrage et à chaud (ajout /
retrait) ; (2) le GPU principal se choisit d'après l'écran et la puissance, forçable ; (3) l'API prévoit **dès P2** la notion de ressource
partagée entre deux devices (ses trois traductions : tas partagé entre adaptateurs, mémoire et sémaphore externes, mémoire de pairs) et des compteurs
monotones entre devices, **même si le premier usage n'arrive qu'en P10** ; (4) un seul usage écrit au début : décharger une tâche de calcul peu couplée
sur le second GPU, derrière un module éteint par défaut ; (5) **pas d'AFR** pour le jeu en temps réel (la reconstruction temporelle et la latence
en dépendent) ; une répartition par régions d'image est une piste P10 pour les stations de travail. Banc B-GPU-10 (bloqué tant que la
machine n'a qu'un GPU).

### 2.9 Débogage et plantage du GPU

**État.**

- Vulkan : `VK_EXT_device_fault` donne le type de défaut et, selon le pilote, l'adresse GPU fautive et des « binaires de crash » pour des
  outils ; on peut la rapprocher des plages d'adresses de `VK_EXT_device_address_binding_report` pour retrouver la ressource (source :
  proposition Vulkan ; blog Arm sur les Mali, « Diagnosing VK_ERROR_DEVICE_LOST »).
- NVIDIA Nsight Aftermath (vidages de crash et marqueurs d'événements) ; AMD Radeon GPU Detective (D3D12 depuis août 2023, Vulkan depuis la 1.1) ;
  Microsoft DRED pour D3D12 (source : blog de S. Sherief sur la télémétrie des défauts GPU ; NVIDIA ; AMD GPUOpen). Les vidages du système ne contiennent en général pas
  l'état GPU (source : tutoriel Vulkan « Crash handling »). Aftermath a un coût non nul (même blog).
- Metal : on peut demander que la commande garde des **informations par encodeur** (état « fautif », étiquettes, signets) ; la couche de **validation
  des shaders** instrumente les shaders et peut indiquer l'appel, la fonction et parfois la ligne, car un accès hors limites ne fait
  pas toujours échouer la commande (source : WWDC20 session 10616 ; docs Apple `MTLCommandBufferErrorOption`). Rien trouvé de nouveau pour Metal 4 (**non vérifié**).

**Ce que nos documents prévoient.** EX-10, EX-11, EX-17 de `rhi.md` (état exploitable, validation sans recompiler, fil d'Ariane GPU propre), Q-7 et
Q-8 (granularité, validation en livraison), T-GPU-7 (RenderDoc, PIX, Aftermath).

**Écart.** EX-17 (notre fil d'Ariane) est la bonne idée, car les outils de vendeur ne couvrent pas tout le monde ; mais le texte ne dit pas
**comment** (tampon de marqueurs écrit par le GPU en début et fin de passe, lu après la perte du device) ni à quel coût, ni la **liaison avec les
vidages des outils de vendeur**. Aucun chiffre de coût trouvé.

**Recommandation (R9).** Trois étages, tous derrière des commandes : (1) toujours actif : un petit tampon de marqueurs par frame en vol
(identifiant de passe en début et en fin, écrit par le GPU) ; coût à publier (B-GPU-11) ; (2) en test et en développement :
validation d'API et de shaders (Vulkan, D3D12, Metal) ; (3) à l'exécution, par plateforme : `device_fault` + rapport d'adresses (Vulkan), DRED
(D3D12), informations par encodeur (Metal), et les crochets Aftermath et GPU Detective **quand l'outil est présent** (jamais une dépendance). Le
rapport de plantage écrit la dernière passe, les ressources liées, l'état des files, et les compteurs de pipeline.

### 2.10 Rayons : accès matériel et repli

**État (la partie lumière est dans `etude-rendu.md` et `etude-brevets-lumiere.md` ; ici, l'accès).**

- *D3D12 : DXR 1.2* ajoute les micro-cartes d'opacité (OMM) et le réordonnancement des exécutions de shaders (SER) ; Microsoft annonce **jusqu'à 2,3 fois**
  (OMM, scènes de chemin tracé) et **jusqu'à 2 fois** (SER dans certains cas) ; PC Gamer doute que ces gains arrivent tels quels en images par seconde (source : blog
  DirectX, GDC 2025 ; Tom's Hardware ; PC Gamer). OMM : GPU NVIDIA depuis Turing ; SER : depuis la série 40 ; Intel annonce OMM pour Xe3 (source : Tom's Hardware). Le
  SDK d'agilité 1.619 + SM 6.9 le porteraient (source : 3dtested, **non confirmé par une page Microsoft**).
- *Vulkan.* `VK_EXT_ray_tracing_invocation_reorder` est ratifiée (numéro 582), version multi-constructeurs de l'extension NVIDIA ; `VK_EXT_opacity_micromap`
  est ratifiée (397) ; une version KHR de l'opacity micromap apparaît dans Vulkan 1.4.351 d'après un site d'actualité (source : registre ; digitalcitizen ;
  **non vérifié**). Le support par AMD et Intel n'a pas été trouvé.
- *Metal.* L'API de rayons existe sur les unités ordinaires à partir d'Apple6 ; l'unité dédiée à partir d'Apple9 (M3) (source : `etude-rendu.md`). Tables de fonctions
  d'intersection (source : Apple, doc `MTLIntersectionFunctionTable`). Un article dit « le M4 double les performances de rayons du M3 » d'après l'annonce Apple :
  **non vérifié** (source secondaire).
- *Téléphones.* Mali Immortalis G715, G720, G925 ont des rayons matériels ; Mali G1-Ultra a une deuxième génération d'unité (RTUv2), « sans nouvelle extension » ; Arm a annoncé le
  Mali G2-Ultra NX le 8 septembre 2026, avec une troisième génération ; Adreno 750 et 830 sont mesurés dans le banc Basemark « Mobile Raytracing » (source :
  Arm, newsroom ; Vulkanised 2026 « Mobile Ray Tracing Demystified » ; Basemark).
- *Brevets.* Voir 2.13.

**Ce que nos documents prévoient.** `etude-rendu.md` § 2.4 (tables de chemins), DEC-141 (P10 chemin principal là où le matériel accélère les rayons),
DEC-142.

**Écart.** Côté couche GPU : l'API des **structures d'accélération** (construction, mise à jour, compactage, mise à jour partielle) n'est dans aucune
spec de `rhi.md` ; Metal interdit de mêler rayons et mesh shaders dans la même passe de dessin (étude du rendu, note 6) : le graphe doit le savoir.

**Table.**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Unité de rayons (DXR, Vulkan KHR, Metal Apple9, Mali, Adreno) | rayons matériels via structure d'accélération | rayons en calcul sur structure logicielle (P3c) | conçu sans être mesuré |
| Réordonnancement (D3D12 SER, Vulkan EXT) | tri des rayons avant l'ombrage | sans tri | conçu |
| Micro-cartes d'opacité | alpha testé dans la structure | test alpha dans le shader | conçu |
| Metal avant Apple9 | rayons en calcul sur unités ordinaires | chemin P3c | à mesurer |
| Aucun | chemin P3c (sondes, cônes) | — | — |

**Recommandation (R10).** `gpu.md` expose les structures d'accélération comme une ressource du graphe (construction, mise à jour, compactage, vues), avec des
**capacités séparées** : rayons dans les shaders de calcul (« ray query »), rayons par pipeline, réordonnancement, micro-cartes d'opacité, unité dédiée. Chacune se lit et se
force. Le graphe sait qu'une passe « rayons » et une passe « mesh » ne se mélangent pas sur Metal.

### 2.11 Code ouvert utilisable, et `unsafe` (DEC-083)

Les trois backends ont besoin d'appeler des API qui ne sont pas du Rust (DEC-042) : il faudra des crates-frontière.

| Brique | Rôle | Licence et état d'après ce tour |
|---|---|---|
| `ash` | Vulkan brut | version 0.38 vue comme dépendance de `gpu-allocator` ; **licence non confirmée dans ce tour** (non vérifié) |
| `objc2-metal` | Metal brut, y compris les types de Metal 4 (`MTL4Compiler`, `MTL4Archive`, `MTL4AccelerationStructure`…) | version 0.3 vue ; types Metal 4 présents dans le source généré (source : code source consulté via moteur de recherche) ; **licence non confirmée** |
| `windows` (windows-rs) | D3D12 brut | versions 0.53 à 0.62 vues comme dépendance ; **licence non confirmée** |
| `gpu-allocator` | allocation de mémoire GPU, Vulkan, D3D12, Metal | 0.28.0, **MIT OU Apache-2.0** (source : Cargo.toml de la bibliothèque vue dans le source de Firefox) |
| `wgpu` / `wgpu-hal` | couche GPU sûre au-dessus des trois API | dépôt à double licence MIT OU Apache-2.0 (source : version 0.19.3 de wgpu-hal, **ancienne**) |
| Slang | compilateur | Apache-2.0 avec exception LLVM (source : README) |
| Rust-GPU | compilateur Rust vers SPIR-V | licence **non lue** (non vérifié) |
| Granite | exemple de graphe de rendu et de couche Vulkan | licence **non lue** (non vérifié) |

**DEC-083.** La seule solution « sans `unsafe` dans notre code » trouvée est de s'appuyer sur `wgpu`, qui enveloppe déjà les trois API. Elle est écartée **pour
l'instant** par **inférence** : un moteur qui vise le tas de descripteurs, les graphes de travail, les files multiples à compteurs, l'alias mémoire et
les ensembles de résidence a besoin de contrôles que `wgpu` choisit à notre place ; l'étude Blade note que `wgpu` suit chaque ressource et que son coût
d'enregistrement est de 1,3 à 5,9 fois plus haut dans ses six charges, **sans pouvoir l'attribuer au suivi seul** (source : article Blade). Les
fonctions de `wgpu` n'ont **pas été relues en détail** dans ce tour : **non vérifié**. Le dossier `unsafe` de P2 doit donc refaire cette comparaison avant
l'inscription des crates-frontière.

### 2.12 Par plateforme

| Plateforme | API | Ce que la recherche dit | Écart ou risque |
|---|---|---|---|
| **Windows** | D3D12 (Vulkan aussi) | SM 6.6 (indices), barrières renforcées, graphes de travail 1.0, DXR 1.2, Advanced Shader Delivery, CASO, adaptateurs multiples | ASD : disponibilité floue ; mesh nodes : retail non confirmé |
| **Xbox** | D3D12 (GDK) | ASD déjà en production sur la console portable ROG Xbox Ally ; docs publiques sur devdocs.xbox.com | le reste du kit est sous accord : **non vérifié** |
| **Linux** | Vulkan | tas de descripteurs (RADV 26.1), commandes générées EXT, objets de shader, bibliothèque de pipelines, DMA-BUF ; pré-cache Steam (Fossilize) | multi-GPU côté compositeur encore en chantier (KDE, juillet 2026) |
| **Android** | Vulkan | jalon « Roadmap 2026 » ; Mali (rayons matériels), Adreno (mesh shaders selon Qualcomm) ; GPU à tuiles | profil de base Vulkan 1.4 d'Android et mesh shaders par appareil **non trouvés** ; la fusion de passes est un gain majeur (**inférence**) |
| **macOS** | Metal 4 (Metal 3 pour les anciens) | tables d'arguments, résidence, barrières d'étape, compilateur explicite, archives ; pas d'asynchrone connu côté de l'app de référence | bêta : un plantage du sérialiseur rapporté ; mesh indirect = Apple9 ; un seul GPU sur Apple Silicon (**non vérifié**) |
| **iOS / iPadOS** | Metal 4 (A14+) | mêmes API, GPU à tuiles ; **pas d'atomiques 64 bits complets** sur ces générations (étude du rendu) | mémoire et chauffe : à mesurer |
| **PlayStation** | interface propre au constructeur | **aucune source publique** consultée (accord de confidentialité) | l'interface de P2 est écrite sans elle (DEC-148 point 4) ; tout reste **non vérifié** |
| **Web (export)** | WebGPU | hors de cette étude (étude de l'export web, vague 5) | |

**Un point commun à trois plateformes** : tout chemin qui compte (tas de descripteurs, barrières, graphes, pipelines précompilés) a une forme voisine sur
D3D12 et Vulkan et une forme différente sur Metal. Le moteur écrit l'API de ses concepts (tas, coupure, compteur, pipeline en morceaux), jamais celle d'une API.

### 2.13 Brevets et licences de technique

Je n'ai **pas pu faire la recherche de brevets** de ce tour (budget de recherche web épuisé). Je dis donc seulement ce qui doit être vérifié avant un design, sans présumer du résultat :

- Réordonnancement des exécutions de shaders (SER) : technique d'un vendeur (NVIDIA), maintenant dans une spécification D3D (SM 6.9) et une extension Vulkan
  multi-constructeurs ratifiée ; **le régime de propriété industrielle de ces spécifications n'a pas été lu** (**non vérifié**). Le moteur ne l'utilise que par ces API, donc
  sous la licence de leur spécification ; à vérifier avant tout chemin « maison ».
- Graphes de travail (AMD, Microsoft), micro-cartes d'opacité (NVIDIA, Intel), distribution de shaders précompilés (Microsoft) : même remarque.
- L'étude `etude-brevets-lumiere.md` couvre la lumière (DEC-149) ; rien dans la couche GPU de cette étude n'en dépend.
- Les kits fermés (DLSS, Reflex, Aftermath, Streamline) ne sont jamais le seul chemin (DEC-146, DEC-142). Leur licence (non libre) les rend « en option branchée », hors de `deny.toml`.

---

