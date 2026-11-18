# Étude — l'export d'un moteur natif vers le web

> Étude de recherche et développement (DEC-140), vague 5. Date de la recherche : 2026-11-18.
> Elle ne contient ni design, ni spec, ni code. Elle dit ce qui existe, ce qui manque, et ce que
> chaque chantier doit prévoir.

## Comment lire ce document

- Chaque affirmation porte une marque : **source** (page ou publication nommée, voir la liste
  finale), **inférence** (mon raisonnement pour notre moteur), **non vérifié** (vu dans un
  résumé, dans un billet secondaire, de mémoire, ou contredit par une autre source).
- Aucun chiffre n'est une mesure de notre moteur. Tout chiffre vient d'une source, avec son
  matériel quand la source le donne.
- « Trillion3D » seul désigne le moteur web du mainteneur, cible de l'export (DEC-060). Ses noms
  n'engagent pas le moteur natif ; la correspondance se fait à l'export.
- Les mots techniques sont expliqués à leur première apparition.

**Limite de la recherche.** J'ai fait 35 recherches web et 4 lectures de pages ; aucune n'a été
refusée pour cause de limite. Mais l'outil de recherche n'est pas une base de brevets : la partie
« brevets » est donc faible, et je dis « non tranché » partout où je n'ai pas lu de
revendications. Plusieurs chiffres de navigateurs viennent de billets secondaires ; je les marque.
Babylon.js et three.js n'ont pas donné de résultat exploitable : voir « Ce qui n'est pas vérifié ».

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

Décisions qui encadrent le sujet (lues dans `AGENTS.md`, `docs/regles/11-trillion3d.md` et
`docs/plan/P8b-export-web.md`) :

- Un jeu s'exporte d'abord **en application native** ; le web est une **cible d'export**, par
  Trillion3D (DEC-020, DEC-060). Le moteur natif **ne se bride jamais** ; **on bride à l'export**
  (DEC-025, DEC-057, T3D-3).
- La logique de jeu en Rust est **compilée en WebAssembly** et non traduite (DEC-041). Les mods
  sont en WebAssembly des deux côtés (DEC-203).
- La machine du mainteneur n'est jamais une référence (DEC-148). Aucune fonction n'est absente :
  un chemin sans matériel est **bloqué et visible** (DEC-142). Le web est donc une plateforme à
  égalité avec les autres, avec ses blocages écrits.
- Textures : format universel pour le web seulement (T-IO-7). Heure d'affichage non demandable au
  navigateur (étude affichage-latence). Cadence du web choisie par l'export, ni 120 ni 60 imposés
  (DEC-116, `docs/design/frame.md` §13).
- Éditeur dans un navigateur : non prévu (DEC-210). L'export web est donc un **jeu**, pas un
  éditeur.

**La question que l'étude tranche.** Que sait faire un navigateur aujourd'hui (novembre 2026),
qu'est-ce qui lui manque par rapport à Vulkan, D3D12 et Metal, et que doivent prévoir les designs
de P1 et les chantiers suivants pour que l'export soit le meilleur possible, sans jamais brider
le natif ?

---

## 2. Les brevets d'abord

Méthode : quatre recherches ciblées sur le streaming d'assets 3D, la traduction de shaders et la
compression de textures. Résultat honnête : **je n'ai lu aucune revendication d'un brevet
accordé**. Tout ci-dessous est « non tranché » tant qu'un conseil en brevets n'a pas lu les
textes (DEC-149 a déjà fixé cette pratique pour la lumière).

| Sujet | Ce que j'ai trouvé | Statut |
|-------|--------------------|--------|
| Streaming d'assets de jeu | Une **demande** publiée le 2024-10-10 (numéro 20240335746), « Systems and Methods for Incremental Dynamic Loading of Game Assets », déposante Six Impossible Things Before Breakfast Limited (Dublin). La page lue résume la revendication 1 : le client reçoit un état de jeu du serveur, télécharge les données d'un asset 3D en fonction de cet état, puis l'affiche. Des revendications dépendantes visent un flux progressif (maillage et textures entrelacés, textures recompressées dans un format GPU). **source** (page d'agrégation de brevets, résumé, pas le texte officiel) | **non tranché** : je n'ai pas vu de numéro de brevet accordé, ni la date de dépôt, ni les revendications indépendantes complètes. À lire sur la base officielle. |
| Streaming de textures et maillages depuis un serveur | Un brevet **accordé**, US 10,987,579 « 2.5D Graphics Rendering System » (Electronic Arts, accordé le 2021-04-27) : revendications sur le streaming de textures 2D et de maillages depuis un serveur pour un environnement 3D. **source** (résumé de recherche, pas le texte) | **non tranché** : sujet voisin, revendications non lues. |
| Streaming progressif 3D dans un navigateur | Des publications **académiques** (Lavoué et coll., Web3D 2013 ; Limper et coll., ; Lemoine et Wijnants sur glTF) et une offre de transfert de technologie de l'université de Hasselt sur le « progressive network streaming ». **source** | **non tranché** : un art antérieur académique existe (il aide contre un brevet, il n'en tient pas lieu) ; je n'ai pas vérifié si la proposition de Hasselt est brevetée. |
| Traduction de shaders (SPIR-V, WGSL, Slang) | Deux recherches : **aucun brevet** n'est ressorti ; seulement de la documentation de projets ouverts (Tint, Naga). **source** | **non tranché** : l'absence de résultat d'un moteur de recherche généraliste ne prouve rien. |
| Format de texture Basis Universal / KTX 2.0 | Le code est sous Apache-2.0 ; « Basis Universal » est une marque de Binomial LLC ; un article de presse spécialisée dit que Binomial a contribué la technologie à Khronos **sans redevance** pour KTX 2.0. **source** (README du dépôt via un miroir ; article gfxspeak) | **non tranché** pour les brevets de tiers ; la contribution sans redevance est déclarée par la source secondaire, **non vérifiée** dans l'acte de Khronos. |
| ASTC, BC7, ETC2 | Non recherché ici. | **non vérifié** (voir `etude-assets-streaming.md`, brevets « non tranchés » à finir). |
| WebTransport / QUIC, zstd, Brotli | Non recherché. | **non vérifié**. |

**Inférence.** Le risque le plus concret pour l'export est un brevet sur le chargement **piloté
par l'état de jeu** (la demande ci-dessus). Notre streaming (T-IO, `etude-assets-streaming.md`)
est piloté par la caméra et la zone, ce qui est un autre critère ; mais seule une lecture des
revendications peut le dire. **Recommandation 10** ci-dessous la confie au conseil en brevets
avant le design de P4 et de P8b.

---

## 3. L'état de l'art, technique par technique

### 3.1 WebGPU : où il tourne aujourd'hui

**Qu'est-ce que c'est.** WebGPU est l'interface graphique et de calcul des navigateurs. Elle
remplace WebGL. Le navigateur en est l'intermédiaire : il vérifie chaque commande, puis la
traduit vers Vulkan, D3D12 ou Metal. Le jeu ne parle jamais directement au pilote.

**Norme.** La spécification du W3C est un « Candidate Recommendation Draft » daté du
**2026-11-16** (la précédente : 2026-09-15). **source** : W3C, `https://www.w3.org/TR/webgpu/`.
Un « candidat à la recommandation » n'est pas encore une norme finale. Le groupe de travail
travaille encore : une source dit que Mozilla a demandé de repousser sa position formelle jusqu'à
l'étape CR ; **source** : fil Chromium « Intent to Ship : WebGPU : Texture and Sampler Lets ».

**Livraison par navigateur** (page d'état du groupe GPU for the Web, modifiée le 2026-10-02 par
un éditeur de la norme) **source** : `https://github.com/gpuweb/gpuweb/wiki/implementation-status` :

| Navigateur | Où c'est livré par défaut | Où ça ne l'est pas encore |
|------------|---------------------------|---------------------------|
| Chrome, Edge (moteur Dawn) | Mac, Windows x86/x64, ChromeOS : Chrome 113. Android (ARM, Qualcomm, Intel, Android 12+) : 121 ; Imagination, Android 16+ : 139. Linux : Intel Gen12+ en 144 ; NVIDIA (pilote 535.183.01+) sous Wayland en 147. | Linux autres GPU : derrière un drapeau. Windows ARM64 : derrière un drapeau. Android Samsung Xclipse et autres : « à décider ». |
| Firefox (moteur wgpu) | Windows : 141 (juillet 2025). macOS Apple Silicon : 145 sur macOS 26+, puis 147 sur toutes les versions. | Linux : version de nuit seulement ; Mozilla prévoit de livrer en 2026. Android : derrière un drapeau. |
| Safari (WebKit) | macOS, iOS, iPadOS, visionOS : version 26, activé par défaut. | Versions antérieures à 26. |
| Servo | — | travail en cours, derrière une préférence. |

Tous les navigateurs d'iOS utilisent WebKit (**source** : guide secondaire ; **inférence** de
la règle d'Apple) : sur iOS, la couverture WebGPU est donc celle de Safari 26.

**Couverture mondiale.** Des billets secondaires parlent de 82,7 % à 84 % des utilisateurs
(Can I Use, relayé) ; PlayCanvas cite environ 85 % (**source** : billet PlayCanvas, chiffre de
l'éditeur). **non vérifié** : aucun de ces chiffres n'a été relu à la source.

### 3.2 Limites par défaut de WebGPU

Une « limite » est un plafond que le navigateur impose à l'application (nombre de tampons liés à
un shader, taille de texture…). Le jeu peut en demander plus à l'adaptateur (le GPU choisi), et le
navigateur répond selon le matériel.

Valeurs par défaut du tableau de la spécification lue le 2026-11-18 (entre parenthèses : valeur du
mode de compatibilité). **source** : W3C WebGPU, CRD du 2026-11-16, extrait des 100 000
premiers caractères.

| Limite | Défaut |
|--------|--------|
| taille maximale d'une texture 1D / 2D | 8192 (4096) |
| taille d'une texture 3D | 2048 |
| couches de tableau de textures | 256 |
| groupes de liaison | 4 |
| liaisons par groupe | 1000 |
| textures échantillonnées par étage de shader | 16 |
| échantillonneurs par étage | 16 |
| tampons de stockage par étage | 8 |
| tampons de stockage dans l'étage de sommets | 8 (0 en compatibilité) |
| tampons de stockage dans l'étage de fragments | 8 (4 en compatibilité) |
| données immédiates (`maxImmediateSize`) | 64 octets |

Les valeurs de taille de tampon, de mémoire de groupe de travail, d'invocations par groupe et de
cibles de couleur n'étaient pas dans l'extrait : **non vérifié**.

**Inférence.** Le modèle « tout bindless » de T-GPU-1 (un seul tas de descripteurs, des indices)
ne rentre pas dans 16 textures par étage. Le navigateur propose un chantier « bindless » encore
en cours dans le groupe (des changements #10960, #11059 et #11048 ont été discutés en 2026 ;
**source** : page d'activité 2026 du groupe GPU for the Web). L'export doit donc traiter la liaison
de ressources comme un **point où le natif et le web divergent** : la couche d'accès de P2 doit
pouvoir dire « tableau de textures, atlas, ou groupes à nombre borné ».

### 3.3 Extensions (« features »), sous-groupes, textures compressées

Une « extension » est une capacité facultative qu'on demande à l'ouverture de l'appareil. La spécification du 2026-11-16
en liste vingt-cinq, dont `texture-compression-bc`, `-etc2`, `-astc`, `timestamp-query`, `indirect-first-instance`,
`shader-f16`, `float32-filterable`, `dual-source-blending`, `subgroups`, `subgroup-size-control`, `primitive-index`,
`texture-formats-tier1` et `-tier2`, `atomic-vec2u-min-max`. **source** : W3C.

**Sous-groupes** (un « sous-groupe » est un petit paquet de fils GPU qui exécutent ensemble et
peuvent échanger des valeurs sans mémoire partagée : somme, diffusion, vote). Chrome 134 (billet
daté du 2025-02-26) annonce l'extension `subgroups` et ses fonctions (somme, scrutin, diffusion,
mélange) ; il faut demander l'extension, et `shader-f16` en plus pour les demi-flottants.
**source** : billet « New in WebGPU 134 ». Le tableau Can I Use dit le contraire (Chrome pris en
charge à partir de 144 ; Safari et Firefox non) : **contradiction non résolue** entre deux
sources ; je retiens la page de Chrome pour Chrome et « non pris en charge » pour Safari et
Firefox jusqu'à vérification. Le contrôle fin de la taille de sous-groupe (`subgroup-size-control`)
est annoncé pour Chrome 151–152 (billet du 2026-08-12). **source** : billet « New in WebGPU
151–152 » (titre de section seulement).

**Autres éléments récents de Chrome.** « Immédiats » (petites données poussées dans la commande,
l'équivalent des constantes poussées de Vulkan) : intention de livraison déposée en mai 2026, liste
de nouveautés 149–150 ; `texture_and_sampler_let` livré sur ordinateur en 146 ; mode de
compatibilité en 146. **source** : fils « Intent to Ship » de Chromium ; billet « New in WebGPU
146 ». Les immédiats ont été approuvés par le groupe avec des participants de WebKit et de
Firefox (**source**, même fil), mais je n'ai pas vu de date de livraison dans Safari ou Firefox :
**non vérifié**.

**Mode de compatibilité** (Chrome 146, 2026-02-25). Une application demande un adaptateur avec
`featureLevel: "compatibility"` ; le navigateur peut alors tourner sur OpenGL ES 3.1 (Android) ou,
d'après un billet secondaire, Direct3D 11. L'application reste dans des limites plus basses sauf
si elle demande `core-features-and-limits`. **source** : billet « New in WebGPU 146 » ; D3D11 :
billet secondaire, **non vérifié**. **Inférence** : c'est un repli matériel utile pour de vieux
GPU, mais il impose le plus petit dénominateur (voir tableau des limites, étage de sommets sans
tampons de stockage) ; un moteur piloté par le GPU n'y tient pas.

**Textures compressées.** Les trois familles sont des extensions séparées. Part des appareils
déclarant chaque extension, d'après un sondage public de 2026 **source** : web3dsurvey.com
(chiffres de pourcentage des rapports reçus, pas des appareils vendus) :

| Famille | Résultat du sondage |
|---------|---------------------|
| BC (S3TC/BPTC) | environ 87,28 % de tous les rapports ; quasi 100 % sur Windows et Mac ; faible sur les GPU Apple pris à part (environ 59 %) et sur Adreno 6xx (environ 34 %) |
| ASTC | quasi 0 % sur Windows (NVIDIA, AMD, Intel) ; 100 % sur Apple (iOS) ; 100 % sur Linux ARM, Qualcomm et Samsung |
| ETC2 | environ 99,98 % sur iOS ; 0,18 % sur Windows |

**Inférence.** Aucune famille ne couvre tout. Soit on prépare **deux jeux** de textures natives
(BC pour les ordinateurs, ASTC pour les mobiles et Apple) et on choisit à l'exécution, soit on
envoie un **format universel** transcodé sur place. T-IO-7 retient le second pour le web ; c'est
l'objet du banc `prep-web-textures` (section 8).

**Basis Universal / KTX 2.0.** Un format « supercompressé » qui se transcode vers BC, ASTC ou
ETC2 selon l'appareil. Modes : ETC1S (très compact, de 0,3 à 3 bits par pixel d'après le dépôt,
transcodage « très rapide ») et UASTC LDR 4×4 (8 bits par pixel, haute qualité, sous-ensemble
commun d'ASTC et de BC7) ; une variante HDR 4×4 à 8 bits par pixel existe aussi. **source** :
README de Basis Universal v2.0 (copie miroir). Licence Apache-2.0 (**source**, même README) : admise
par `deny.toml`, mais c'est une bibliothèque en C++, donc **hors de la règle « tout en Rust »** pour
le code livré ; pour l'**export**, le transcodeur serait de toute façon livré en WebAssembly et
produit hors de nos crates. **non vérifié** : existence d'un transcodeur en Rust pur et sa licence
(à chercher au lancement de `prep-web-textures`). Je n'ai trouvé **aucun débit publié** en Mo/s du
transcodeur WebAssembly : seulement des affirmations qualitatives (**source** : README) ; c'est un
banc à écrire.

### 3.4 Ce que WebGPU n'a pas, et les replis

| Capacité native | WebGPU aujourd'hui | Repli de l'export |
|-----------------|--------------------|-------------------|
| Lancer de rayons (matériel) | **Pas livré.** Deux propositions actives au groupe en 2026 : requêtes de rayon en WGSL (#11056) et structures d'accélération (#11054). **source** : page d'activité 2026 du groupe | Aucun rayon à l'export (déjà : « palier d'export : atlas et cascades, pas de rayons », `etude-ombres.md`). Chemin **bloqué et visible** (DEC-142) tant que la norme n'a pas livré. |
| Mesh shaders | Question mise « après la V1 » en 2022 ; **aucune proposition active trouvée** en 2026. **source** : discussion #3015 (2022) ; **non vérifié** pour 2026 | Rendu par calcul + dessin indirect (déjà la voie principale, T-GPU-11, T-RND-13). |
| Dessin indirect piloté par le GPU | Dessin indirect disponible ; `indirect-first-instance` est une extension. **source** : liste des extensions | Niveau 1 de T-GPU-11 : conservé. |
| Graphes de travail, commandes générées par le GPU (niveaux 2 et 3 de T-GPU-12) | Non vu dans la norme. **non vérifié** | Niveau 1 seulement. |
| Liaison sans limite (bindless) | En cours de normalisation. **source** : page d'activité du groupe | Atlas, tableaux de textures, groupes bornés. |
| Plusieurs files GPU (calcul asynchrone, copie) | Une file par appareil dans la norme ; **non vérifié** dans le texte lu | Pas de calcul asynchrone ; la couche d'ordonnancement des passes (T-GPU-3) doit accepter « une seule file ». |
| Géométrie virtualisée et textures éparses (« sparse ») | Pas d'extension éparse dans la liste ci-dessus. **source** : liste des extensions | Table de pages logicielle (déjà prévue pour le web, `etude-assets-streaming.md`). |
| Demi-flottants, sous-groupes, atomiques 64 bits | `shader-f16` et `subgroups` : oui, sur demande ; `atomic-vec2u-min-max` : extension nouvelle. **source** : liste des extensions | Variante de shader sans ces extensions. |

**Inférence.** Le principe est que l'export ne porte jamais « un shader unique » mais **une famille
de variantes par capacité**, choisie à l'ouverture de l'appareil. Cela rejoint T-GPU-13 (inventaire
de pipelines à nous).

### 3.5 WGSL et la traduction depuis Slang

**WGSL** est le langage de shader du web. Le navigateur reçoit du texte WGSL, le **valide** avant
toute traduction, puis le convertit vers le langage natif (HLSL, MSL, SPIR-V). **source** : spec
WebGPU, relayé par un résumé de recherche.

**Slang → WGSL.** Slang a une cible WGSL (`etude-gpu-shaders.md` : Apache-2.0 avec exception
LLVM, sous Khronos). La documentation de la cible WGSL, lue sur une copie d'une branche de
travail, dit : **lancer de rayons, lancer de rayons en ligne, mesh shaders et tessellation sont
« non pris en charge »** ; les structures en paramètre et en retour sont aplaties ; les paramètres
`out` et `inout` deviennent des pointeurs ; la chute entre cas d'un `switch` est dupliquée dans
chaque cas ; les espaces d'adressage sont ajoutés automatiquement. **source** : documentation
« WGSL-Specific Functionalities » de Slang, copie ReadTheDocs d'une branche de travail ;
**non vérifié** contre la documentation officielle à jour.

**Chaîne recommandée.** Le shader reste en Slang. L'export le compile **hors ligne** vers WGSL
(jamais dans le jeu livré), puis une étape de CI le valide avec Naga (voir plus bas). Un shader qui
utilise une capacité interdite est refusé à l'export avec le nom de la capacité (« rapport de ce
qui est perdu », T3D-8). **inférence**.

**Rust-GPU** : cible WGSL annoncée en alpha (`etude-gpu-shaders.md`, avril 2026) ; **non
vérifié** pour la qualité ; aucune promesse avant banc (T-GPU-14).

**Naga** (traducteur de wgpu) : entrées WGSL, SPIR-V, GLSL ; sorties SPIR-V, MSL, HLSL, GLSL, WGSL ; licence **MIT OR
Apache-2.0** (dans la liste blanche) ; version 29 ou 30 selon l'agrégateur, wgpu 30.0.1 sur docs.rs (**version exacte
non vérifiée**). **Tint** (compilateur de Chrome, dans Dawn) : une représentation intermédiaire ajoutée avec Chrome 141
(titre de section) ; licence **non vérifiée**.

**Danger : la chaîne de bout en bout.** Ce que Naga ou Tint accepte n'est pas ce que **les trois
navigateurs** acceptent (ils utilisent Tint pour Chrome, Naga pour Firefox, un autre pour Safari :
**source** pour Chrome et Firefox ; Safari **non vérifié**). **Inférence** : la validation en CI doit
passer par au moins deux validateurs, et un banc de conformité en navigateur réel est nécessaire
(`prep-web-shaders`).

### 3.6 WebAssembly

**Qu'est-ce que c'est.** Un format binaire que le navigateur compile et exécute, à vitesse proche
du natif, dans un bac à sable. Le moteur natif devient un module `.wasm` plus un peu de JavaScript
de liaison.

**Version de la norme.** WebAssembly **3.0** est une norme terminée ; la plupart des sources la
datent de septembre 2025 (une source la date de juin 2026 : **contradiction**, je retiens
septembre 2025, **non vérifié**). Elle comprend l'espace d'adresses 64 bits, la mémoire multiple,
le ramasse-miettes, les appels terminaux, les exceptions, les SIMD relâchés. **source** :
plusieurs billets secondaires (x-cmd, cloudnativenow, heise).

**Fils d'exécution et mémoire partagée.** Les fils WebAssembly reposent sur `SharedArrayBuffer`,
que le navigateur n'offre qu'aux pages « isolées de l'origine croisée » : la page doit envoyer
deux en-têtes, `Cross-Origin-Opener-Policy: same-origin` et `Cross-Origin-Embedder-Policy:
require-corp`. Toute ressource externe (image, police, script) doit alors porter une autorisation
(CORP ou CORS). **source** : guide Chrome « Enabling SharedArrayBuffer ».
La variante `credentialless` du second en-tête assouplit la règle pour les ressources externes ;
elle n'était pas prise en charge uniformément (Safari en particulier ; Firefox sur Android).
**source** : documents de fournisseurs (Lightning, Shen.AI), billet StackBlitz de 2021–2022 ; **non
vérifié** pour novembre 2026. **Godot** exige ces en-têtes pour son export avec fils et fournit un
export **à un seul fil par défaut** (4.5) qui s'en passe (**source** : documentation Godot 4.5
pour la nécessité des en-têtes ; billet secondaire pour le défaut). Un hébergeur qui n'autorise pas
les en-têtes (certains sites de jeux) force donc le mode sans fil : le jeu exporté doit **toujours
avoir un chemin sans fil** (**inférence**, appuyée par la pratique de Godot).

**Pièges des fils sur le fil principal du navigateur.** Un appel qui attend (comme `Atomics.wait`)
est interdit sur le fil principal ; un rapport d'un développeur de 2021 le signale en toutes
lettres. **source** : billet de développeur cité par les résultats ; **non vérifié** sur la règle
actuelle. **Inférence** : le moteur ne doit **jamais bloquer le fil principal** du navigateur, ni
sur un verrou, ni sur une attente de tâche (règle d'AGENTS : « rien ne bloque une frame »).

**Compiler les fils en Rust.** La cible `wasm32-unknown-unknown` n'a pas de fils dans la
bibliothèque standard fournie. La pratique documentée (`wasm-bindgen-rayon`) demande un compilateur
de nuit, `-Z build-std`, les options `+atomics,+bulk-memory,+mutable-globals` et une version de
nuit **épinglée** (le README 1.2.2 épingle `nightly-2024-08-02`). **source** : docs.rs de
`wasm-bindgen-rayon` ; **non vérifié** que `build-std` soit encore nécessaire sur la chaîne stable
de novembre 2026. **Conséquence** : une compilation avec fils exige un compilateur de nuit : cela
**contredit** la règle de « Rust propre et stable » si elle existe pour le dépôt (**inférence**) ;
à trancher (question 1).

**SIMD.** Le SIMD de base est livré depuis Chrome 91 et Firefox 89 (**source** : v8.dev). Safari en
manquait en 2022 (**source** : forum Apple, ancien) ; l'état actuel de Safari et des SIMD
« relâchés » est contradictoire entre deux tableaux Can I Use (Safari iOS : non, sur toute la
plage 26.x ; Chrome Android 150–156, Firefox Android 152–158 selon la page) : **non vérifié**.
**Inférence** : plan de repli = deux binaires (SIMD / sans SIMD), ou SIMD de base seulement
(`wasm32` avec `+simd128`), choisi au chargement.

**Memory64** (espace d'adresses 64 bits : permet plus de 4 Gio). SpiderMonkey annonce la sortie
dans Firefox 134 et Chrome 133 (**source** : blog SpiderMonkey, 2025-01-15) ; un billet de 2026
dit pourtant que Chrome le garde derrière un drapeau, et que Safari ne l'a pas (**source
secondaire, contradictoire**). Le titre du billet SpiderMonkey indique que son **utilité est
discutée** (« Is Memory64 actually worth using? ») ; le contenu n'a pas été lu : **non vérifié**.
Unity 6.6 annonce WebAssembly64 jusqu'à 16 Gio (Chrome et Edge 128+, Firefox 129+) d'après un
billet secondaire ; **non vérifié**, **contredit** par les dates de SpiderMonkey. **Inférence** :
ne **jamais** fonder le design sur Memory64 ; viser un budget wasm32 (4 Gio au plus).

**Mémoire sur mobile.** Safari sur iOS tue un onglet selon la pression du système, sans plafond
publié. Un rapport WebKit (« Only ~300 MB of RAM is reliably available to WebAssembly pages »,
Safari 17, iOS 17) mesure environ un dixième de ce qu'autorise Chrome sur Android ; des échecs
après quelques rechargements ont été corrigés « en partie » dans iOS 17.6 et 18 en bêta. Un rapport
de 2023 montre un échec de mémoire **partagée** sous iOS 16.4 là où la mémoire non partagée passait.
**source** : bugs.webkit.org (269777, 255103, 221530). **Inférence** : l'export doit publier un
**budget de mémoire par classe d'appareil** (dont « téléphone Safari : quelques centaines de Mo »)
et pouvoir tourner **sans mémoire partagée** (donc sans fils) sur iOS.

**Exceptions.** WebAssembly 3.0 intègre les exceptions ; je n'ai pas trouvé de table fiable pour
les navigateurs (ancienne forme et forme `exnref`) : **non vérifié**. **Inférence** : le moteur
Rust compile avec `panic = abort` pour le web (aucune exception traversant l'API) ; une panique
tue le module, ce qui est le comportement voulu pour un jeu (erreur visible, pas de reprise).

**Taille et démarrage.** Les navigateurs compilent un module **pendant** son téléchargement
(`compileStreaming`) : si le réseau est plus lent que la compilation, la compilation finit juste
après le dernier octet. Chrome garde le code compilé en cache **seulement** pour les modules
d'au moins 128 ko chargés en flux, indexé par l'adresse, et ne garde que la sortie du compilateur
optimisant : les fonctions qui ne l'atteignent pas se recompilent à chaque chargement. Un grand
module peut demander de 30 secondes à une minute de compilation optimisante complète. **source** :
blogs V8 « Code caching for WebAssembly developers » et « Dynamic tiering ». **Inférence** :
(1) l'adresse du module doit contenir son empreinte (nom adressé par contenu) pour que le cache
serve ; (2) la taille du `.wasm` se mesure à chaque lot (budget d'export), avec `wasm-opt` ;
(3) découper le moteur en un petit module de démarrage et des modules chargés à la demande
(physique, mods) est le seul moyen d'afficher une image tôt. Le compilateur de Trillion3D dans
le navigateur fait 17,6 Mo et demande jusqu'à 3584 Mo de tampon (**source** : `trillion3d-export-web.md`,
lecture du 2026-11-16), ce qui montre l'ordre de grandeur que le mainteneur a déjà rencontré.

**WASI** (interface système hors navigateur) : la version 0.3 est « stable » depuis le 2026-06-11, avec l'asynchrone natif
du modèle de composants (**source** : wasi.dev) ; le Rust vise `wasm32-wasip3` en niveau 2 (**source** : objectifs de
projet Rust 2026). **Utilité** : mods sur Wasmtime en natif avec la même interface WIT (DEC-203, DEC-209) ; test de CI
`wasm32-wasip1` sous Wasmtime (`ecs.md`, `workspace.md`). **WASI n'est pas la cible du navigateur** : le jeu vise
`wasm32-unknown-unknown`, et un test réussi sous `wasip1` ne prouve pas que cette cible compile (**inférence**).

**Outils Rust.** Le groupe de travail Rust et WebAssembly est archivé (2024) ; l'organisation
`rustwasm` a été fermée en 2025-07/09 ; **`wasm-pack` est archivé**, **`wasm-bindgen` est
transféré** à de nouveaux mainteneurs et continue. **source** : blog Rust, 2025-07-21. Un billet
décrit comment vivre sans `wasm-pack` (appel direct de cargo, de `wasm-bindgen` et de `wasm-opt`) ;
je ne l'ai pas lu. `trunk` : **non vérifié** (aucune source trouvée). `wasm-bindgen-rayon`
passe 1.3.0 avec un drapeau `nightly` (**source** : docs.rs). **Recommandation** : appeler
`cargo build --target wasm32-unknown-unknown`, puis `wasm-bindgen --target web`, puis `wasm-opt`,
sans `wasm-pack`. Les licences de `wasm-bindgen` (MIT OR Apache-2.0) et de `wasm-opt`
(Binaryen, Apache-2.0) : **mémoire, non vérifié** ; à lire avant d'entrer dans `deny.toml`.

### 3.7 Audio, entrées, stockage

**Audio (AudioWorklet).** Le navigateur appelle un fil audio dédié toutes les **128 images** (à
44,1 kHz : environ 3 ms de budget). Un retard, même court, fait un craquement. Le guide Chrome
recommande : instancier le module WebAssembly sur le fil principal et le **transférer** à
l'`AudioWorkletNode`, ou charger la glue dans le worklet (compilation synchrone) ; une mémoire
partagée avec un **tampon circulaire** sans attente (un producteur, un consommateur) évite les
messages asynchrones ; compiler un gros module pendant le rendu provoque des glitchs. **source** :
guide Chrome « Audio worklet design pattern » ; bibliothèque `ringbuf.js` (usage, licence non lue).
`etude-audio.md` a déjà retenu le bloc de 128 (T-AUD-3). **Inférence** : le moteur audio de
l'export ne tourne **jamais** sur le fil principal ; son état arrive par un tampon circulaire dans
une mémoire partagée (si isolée) ou par messages (si non isolée).

**Manettes (Gamepad API).** L'API de base est « Baseline, largement disponible » depuis mars 2017. Elle fonctionne par
**interrogation** : lue à chaque image, sinon des entrées se perdent ; la latence moyenne gagne une demi-période
d'interrogation. Des tests informels anciens rapportent jusqu'à 24 ms de plus sur Chrome et 58 ms sur Firefox quand les
appels sont mis en tampon (**source faible**, non reproductible). Microsoft propose une API pilotée par événements ;
Firefox et Safari n'ont pas pris position. Vibration : `vibrationActuator.playEffect` (`dual-rumble`,
`trigger-rumble`) ; pas de table par navigateur, **non vérifié**. **Inférence** : l'entrée est lue juste avant la
simulation de chaque image ; l'absence de vibration est un chemin visible.

**Stockage.** Trois options. (1) **OPFS** (système de fichiers privé de l'origine) : rapide dans un
Worker avec `createSyncAccessHandle` ; un développeur a mesuré 90 ms pour 100 Mo contre 850 ms en
IndexedDB (mesure informelle, matériel non donné). (2) **IndexedDB** : adapté aux petits
enregistrements. (3) **Cache API** : indexée par requête. Les trois partagent **le même quota** de
l'origine, et les données sont du type « au mieux », sauf demande de persistance
(`navigator.storage.persist()`). **source** : MDN OPFS ; billet secondaire pour le chiffre. Safari
applique un **plafond de sept jours** sur tout le stockage inscriptible par script quand le site
n'est pas installé (PWA ajoutée à l'écran d'accueil) ; **source** : guide web.dev (date incertaine,
politique possiblement changée : **non vérifié** pour 2026). **Inférence** : le cache d'assets
doit pouvoir être **entièrement reconstruit** (aucune donnée du joueur, comme une sauvegarde, n'y
vit sans export explicite) ; les sauvegardes demandent la persistance et un export visible.

### 3.8 Streaming d'assets par HTTP et cache

Le principe de `etude-assets-streaming.md` (pages adressées par contenu, requêtes groupées, priorité
selon la caméra) vaut en HTTP, avec des différences :

- **Compression de transport.** `Content-Encoding: zstd` est pris en charge par Chrome 123 (mars
  2024) et Firefox 126 (mai 2024) ; Safari à partir de 26.3 (2026-02-11) d'après une source qui
  cite les notes d'Apple (**source** : billets secondaires ; notes d'Apple **non relues**). Le
  navigateur n'annonce `zstd` qu'en HTTPS. Les serveurs et réseaux de diffusion ne le gèrent pas tous
  (**source** : billet secondaire) : garder Brotli ou gzip en repli. Le transport par dictionnaire
  (RFC 9842) n'existe que dans Chrome 130+ (**source** : billet secondaire).
  **Inférence** : les assets déjà compressés par le moteur (textures supercompressées, géométrie)
  n'y gagnent presque rien ; le gain porte sur le `.wasm`, les tables et le JSON.
- **Requêtes par plage et service worker** : pas de source trouvée ; **non vérifié** dans le détail. Un banc mesure le
  débit utile (`prep-web-streaming`).

### 3.9 Réseau : WebTransport, WebRTC, WebSocket

`etude-multijoueur.md` §7.7 a déjà retenu : **WebTransport d'abord, WebSocket en repli, WebRTC
seulement pour le pair à pair**, avec un transport en interface à quatre réalisations. Ce que la
recherche ajoute :

- WebTransport est « Baseline 2026 » : Safari 26.4 en mars 2026 (datagrammes pris en charge de
  26.4 à 26.6 d'après Can I Use) ; l'option `serverCertificateHashes` aussi en 26.4 sur iOS
  (**source** : caniuse). Un test de conformité (WPT) indique qu'une connexion avec
  `serverCertificateHashes` peut être bloquée par la politique CSP `connect-src` si un mot-clé
  spécial manque, et Safari échoue ce test (**source** : bug Mozilla 2016081). Firefox a corrigé
  un écart de spécification de cette option dans la version 125 (**source** : bug Mozilla 1873263).
  Un blog dit que Safari peut basculer en silence sur HTTP/2 (sans datagrammes) ; **non vérifié**.
- **Lien avec DEC-168 (deux ordinateurs sans serveur externe).** Une page web **ne peut pas écouter**
  une connexion entrante (aucun socket serveur en navigateur ; **source** : connaissance générale
  de la plateforme, **non relue**). **Inférence** : un navigateur est toujours **client** ; il peut
  rejoindre l'hôte natif d'un réseau local par WebTransport avec un certificat dont l'empreinte est
  déclarée (limite de durée à vérifier) ou par WebSocket ; l'hôte dans un navigateur demande WebRTC
  et un serveur de signalisation, donc **sort de DEC-168**. À écrire dans `reseau.md` (P9).
- **Taille de datagramme et serveur Rust.** `wtransport` est cité par l'étude multijoueur ; je n'ai
  pas pu lire sa limite de datagramme : **non vérifié**.

### 3.10 Performances mesurées

**Ce que la recherche a trouvé de fiable est très mince.**

- **Coût d'un appel d'API.** Un article de recherche (arXiv 2604.02344, février 2026) mesure le
  coût par lancement de calcul (« dispatch ») dans WebGPU : **24 à 36 µs** sur Vulkan, **32 à 71 µs**
  sur Metal, pour la seule API, sur quatre fabricants de GPU, trois systèmes de pilotes et trois
  navigateurs ; le choix de l'implémentation change le coût d'un facteur 2,2 sur Metal. **source** :
  arXiv 2604.02344 (lot de taille 1, charge d'inférence de modèles de langage, pas de jeu). **Ce
  que cela prouve** : chaque commande coûte des dizaines de microsecondes, donc des milliers de petits
  appels par image mangent une image à 120 par seconde (8,3 ms). **Ce que cela ne prouve pas** :
  le coût d'un dessin, ni la différence avec le natif (l'article ne compare pas au natif).
- **WebAssembly contre natif.** Aucune mesure sérieuse sur un jeu 3D ne ressort. Deux billets
  donnent « environ 10 % de moins » sur un traitement d'image et « de 10 à 50 % » sans source
  primaire : **source faible, non retenue**. Un banc Bevy publié sur reddit (« Not great: Bevy
  benchmark results on web compared… ») et un fil du forum Unity (« Unexpected High Frame Cost in
  Unity 6 WebGPU vs WebGL ») existent ; je n'ai lu que leurs titres : **non vérifié**.
- **60 ou 120 images par seconde dans un navigateur.** Aucune source primaire trouvée. La cadence
  est celle de `requestAnimationFrame` ; l'heure d'affichage n'est pas demandable
  (`etude-affichage-latence.md`). **Inférence** : ce qui permet de tenir l'image est le même qu'en
  natif, resserré : peu d'appels (dessin indirect, passes fusionnées), pas de pause sur le fil
  principal (aucune compilation de pipeline synchrone, aucune lecture GPU), pas d'allocation par
  image dans le module, et une cadence de simulation découplée (déjà la règle de `frame.md`).

**Rien de ce qui précède n'est une mesure de notre moteur.** Les chiffres de notre export
viendront des bancs `prep-web-*` (section 8) puis de P8b.

### 3.11 Ce que font les autres moteurs

- **Godot** : export web à un fil par défaut (4.5, billet secondaire) ; avec fils, il exige les deux en-têtes (docs 4.5) ;
  la documentation 4.4 dit qu'il **ne prend pas encore WebGPU en charge** ; le mode `credentialless` d'itch.io ne marche
  pas sur Safari.
- **Unity** : 6.6 (2026-09-01) livre WebGPU « pris en charge » **sans en faire le défaut** (WebGL 2 reste le défaut),
  avec un mode de compatibilité et du calcul GPU ; chargement progressif par scène. Billet secondaire (Cinevva) :
  **non vérifié**.
- **Bevy** : WebGPU depuis la 0.11 (billet Bevy ; dates **non vérifiées**) ; construction avec atomiques possible, mais
  Bevy lui-même n'est pas multi-fil sur le web (commit) ; un profil `wasm-release` ajouté en 2025 car les exemples
  étaient trop gros.
- **PlayCanvas** : WebGPU avec repli automatique vers WebGL 2 ; rendu par calcul des « Gaussian splats », jusqu'à 5,7
  fois plus vite sur ordinateur (chiffre de l'éditeur, **non vérifié**).
- **Unreal (Pixel Streaming)** : pas un export, le jeu tourne **sur un serveur** et le navigateur reçoit de la vidéo par
  WebRTC. Épic liste des temps d'encodage (AV1 NVIDIA Ada, environ 9 ms à 1080p, 16 ms à 4K ; H.264 environ 9 ms et
  24 ms) et une session d'encodage par pair, plafonnée par le GPU. Un guide tiers budgète 15 à 20 Mbit/s par session
  relayée en 1080p (**non vérifié**).
- **Babylon.js, three.js, Flax** : pas de résultat exploitable (**non vérifié**).

**Honnêtement.** Aucun grand moteur n'a un export WebGPU **par défaut** et **sans compromis**
en novembre 2026 : Unity le propose en second choix, Godot ne l'a pas, Bevy le prend avec ses
limites. Ce que le moteur de Trillion3D fait déjà (rendu à géométrie virtualisée en WebGPU
seul) est, d'après les sources lues ici, **plus avancé** que ce que les autres exposent ; mais
c'est une lecture de documentation, pas une comparaison mesurée. Le Pixel Streaming est une
alternative de fond (« le jeu natif complet, vidéo dans le navigateur ») qui contourne toutes les
limites de ce chapitre, au prix d'un serveur GPU par joueur et d'une latence réseau ; il ne
remplace pas un export, et sa place est une **question** (question 7).

### 3.12 Correspondance entre le moteur natif et Trillion3D

Lu dans `trillion3d-export-web.md` (lecture du 2026-11-16 ; Trillion3D bouge vite, T3D-11). Les
noms de Trillion3D n'engagent pas le moteur ; ce qui vient d'Unreal chez lui n'entre jamais
(DEC-071, T3D-10).

- **Runtime WebGPU seul** (appareil sans WebGPU refusé par son nom) : l'export n'a aucun chemin WebGL ; les replis de §3.4
  se font dans WebGPU ; un navigateur sans WebGPU reçoit un refus visible.
- **Document de niveau JSON versionné (version 6), acteurs en liste plate, matériaux en données** : la conversion de
  scène est une écriture de document (P8b) ; les réglages TOML de P1 n'ont pas à être lus par Trillion3D.
- **Compilateur d'assets en Rust**, lancé comme programme séparé (DEC-077), avec une version `wasm32-wasip1-threads` de
  17,6 Mo qui exige une page isolée : preuve que le mainteneur sait servir COOP/COEP ; le lecteur de jeu en dépend-il ?
  **non vérifié**.
- **Physique Jolt en WebAssembly, dans un worker** : même bibliothèque que le natif (P5) ; l'export fait correspondre les
  réglages.
- **Scripts TypeScript sur le fil principal, aucune voie pour de la logique Rust** : DEC-041 impose un module
  WebAssembly, une liste d'appels au moteur et un pont généré, soit une **demande à Trillion3D** (T3D-12) décrite par P8b.
- **Interface rendue dans la page** (éléments + ARIA, T-UI-12) : l'arbre d'interface devient des éléments de page.
- **Géométrie virtualisée recompilée à partir de sources triangulées** : la nôtre n'est pas importable.
- **Budgets du web** : réglages de l'**export**, jamais limites du moteur natif.

Tout ce qui précède dans cette sous-section est une **inférence** tirée de l'étude citée.

---

## 4. Par navigateur et par système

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

**Combinaison recommandée** (tout **inférence** sur des sources déjà citées) :

1. **WebGPU-only, par variantes de capacités.** Pas de WebGL, pas de moteur parallèle : une famille de
   pipelines par capacité demandée (sous-groupes, demi-flottants, extensions de texture), choisie à
   l'ouverture de l'appareil ; un seul chemin de compatibilité (Chrome 146) exposé comme palier
   d'export, activé seulement si un banc le justifie.
2. **Rendu piloté par le GPU, peu de commandes.** Le coût de 24 à 71 µs par lancement d'API
   (arXiv 2604.02344) rend la fusion de passes et le dessin indirect **plus** utiles sur le web que
   sur le natif. C'est le meilleur levier pour tenir 120 images par seconde. Cela rejoint T-GPU-9,
   T-GPU-10 et T-GPU-11.
3. **Deux binaires, un choix au chargement.** Variante « fils + SIMD » quand `crossOriginIsolated`
   est vrai ; variante « un fil » sinon. Le jeu fonctionne dans les deux, plus lentement dans la
   seconde. Aucun site ne doit imposer l'hébergement.
4. **Rien ne bloque le fil principal du navigateur.** Récupération réseau, décodage, transcodage de
   textures, compilation de pipelines, OPFS, audio : sur des fils dédiés ou des Workers ; le fil
   principal ne fait que relayer événements, entrées et présentation.
5. **Textures universelles + choix par appareil.** Basis (T-IO-7) comme défaut ; si le banc montre
   que deux jeux natifs (BC et ASTC) rendent un temps de chargement ou une qualité supérieurs, ils
   passent en option d'export pour les appareils connus.
6. **Cache d'assets reconstruisible, adressé par contenu**, dans OPFS, avec une table dans IndexedDB,
   demande de persistance, et un chemin de repli sans stockage (Safari non installé).
7. **Transport en interface** avec WebTransport d'abord, WebSocket en repli ; un navigateur n'héberge
   jamais.
8. **Rapport d'export honnête** (T3D-8) : pour chaque système (rayons, mesh, mémoire, fils), ce
   qui est gardé, réduit ou perdu, **et pour quel navigateur**.

**Pourquoi ça bat ce qui existe.** Les moteurs de §3.11 livrent WebGPU en option ou pas du tout, avec un chemin WebGL
derrière ; aucun, d'après les sources lues, ne présente un rapport d'export par capacité et par navigateur. Le pari :
« variantes par capacité + rendu indirect + deux binaires + rapport » donne un jeu qui démarre partout où il le peut et
dit pourquoi ailleurs. **Restent des paris** : la qualité du WGSL produit par Slang, le coût de transcodage des textures,
le gain réel des fils.

---

## 6. Ce que les designs de P1 doivent prévoir dès maintenant

Lus en lecture seule : `core.md`, `ecs.md`, `frame.md`, `ordonnanceur.md`, `scene.md`,
`workspace.md`, `commandes.md`, `reglages.md`.

Ce que ces designs disent aujourd'hui :
- `core.md` : « `wasm32` est conçu sans être prouvé en P1 » ; le calcul identique d'une architecture
  à l'autre est joué sur arm64, x86-64 et **`wasm32-wasip1`** sous `wasmtime`, et « wasm32 entre à
  P8b » pour les valeurs figées.
- `ecs.md` (B5, `prep-ecs-xarch`) et `workspace.md` §15.17 : étape de CI `xarch-identity` sur
  `wasm32-wasip1`, `wasmtime` en exécuteur, outil de CI jamais lié.
- `frame.md` : table « Export web » (§ « Export web ») : pas fixe gardé à la cadence que l'export
  choisit ; pistes appariées et rembobinage perdus ; exigence pour `export-web.md` (§13).

| # | Ce que le design doit prévoir | Design et section | Pourquoi |
|---|-------------------------------|-------------------|----------|
| P1-1 | **La cible navigateur est `wasm32-unknown-unknown`, pas `wasm32-wasip1`.** Ajouter à `xarch-identity` (ou à une étape voisine) un contrôle de **compilation** des crates de l'ensemble d'export pour `wasm32-unknown-unknown`, sans fils, sans système de fichiers, sans horloge système. | `workspace.md` §15.17 ; `core.md` (tableau de l'identité d'architecture) | Un test réussi sous `wasip1` ne prouve pas que le navigateur compile. Éviter de découvrir à P8b que `std::fs`, `std::time::Instant` (qui n'a pas de source de temps sur cette cible : **non vérifié**) ou `std::thread` ont été utilisés dans un crate central. |
| P1-2 | **Le fil d'exécution est un fournisseur.** `ordonnanceur.md` doit pouvoir tourner avec **zéro fil de travail** (tout sur le fil appelant, en tranches) et avec une **réserve de Workers** sans attente bloquante. Aucune attente de tâche ne bloque le fil principal. | `ordonnanceur.md` (modèle de tâches, §« Export web »), `core.md` (tâches et fils) | Sans en-têtes COOP/COEP, pas de mémoire partagée (§3.6). `Atomics.wait` est interdit sur le fil principal. |
| P1-3 | **La boucle de frame est appelée par l'hôte.** Sur le web, c'est `requestAnimationFrame` qui appelle le moteur ; le moteur ne possède pas une boucle `loop {}`. `frame.md` doit exposer un point d'entrée « avance d'une image avec cette heure externe » (les « horloges externes » de la seconde passe existent déjà) et un mode où l'entrée est lue avant la simulation. | `frame.md` §« Export web » et §13 ; `core.md` (vocabulaire du temps) | Le navigateur cadence ; l'heure d'affichage n'est pas demandable (`etude-affichage-latence.md`). |
| P1-5 | **Aucun accès direct au système de fichiers dans le cœur.** Tout passe par une interface « stockage » (lecture asynchrone, écriture, liste) avec réalisations : fichiers natifs, OPFS, mémoire. `reglages.md` (fichiers TOML) et `scene.md` (fichiers de scène) lisent par cette interface. | `reglages.md` (lecture/écriture des fichiers), `scene.md` (écrivain/lecteur), `workspace.md` | `wasm32-unknown-unknown` n'a pas de système de fichiers ; OPFS est asynchrone et en Worker. |
| P1-6 | **Mémoire : un budget et un allocateur interchangeable.** Le design du socle mémoire (`core.md`) doit dire que la mémoire WebAssembly **ne diminue pas** (connu de la spécification, non relu ici) : arènes réutilisées plutôt que rendues, budgets déclarés par classe d'appareil, aucune hypothèse de 4 Gio. | `core.md` (mémoire, arènes), `ecs.md` (stockage de composants) | iOS : quelques centaines de Mo fiables (§3.6). |
| P1-7 | **Pas de panique rattrapée.** Le web compile en `panic = abort` ; aucune API de P1 ne dépend d'une reprise après panique. Les erreurs sont des valeurs. | `core.md` (erreurs) | Les exceptions WebAssembly sont incertaines (§3.6). |
| P1-8 | **Le fil principal du navigateur n'est pas un fil de travail.** `commandes.md` : une commande lancée depuis la page (console, MCP, UTCP) passe par un canal asynchrone, jamais par un verrou. | `commandes.md` (exécution des commandes), `ordonnanceur.md` | Règle d'AGENTS : « rien ne bloque une frame ». |

**Ce qui n'est pas à changer en P1** : aucune limite du web ne doit entrer dans le natif
(T3D-3) ; ces points demandent des **interfaces**, pas des plafonds.

---

## 7. Où le reste se range dans le plan

- **P2** (`rhi.md`, `shaders-et-pipelines.md`, `render-graph.md`) : une réalisation WebGPU de la couche d'accès, même non
  mesurée avant P8b (DEC-142) ; limites demandées à l'ouverture ; liaison bornée (§3.2) ; une seule file ; extensions
  lues comme capacités, une famille de pipelines par capacité ; Slang vers WGSL en CI avec le rapport des capacités
  interdites (§3.5) ; coût d'un lancement d'API dans le profileur.
- **P3** : le dessin indirect de niveau 1 suffit à tout le rendu virtualisé (T-GPU-11) ; passes fusionnées.
- **P4** : cuisson d'un jeu de textures universel en plus du natif ; unités de téléchargement adressées par contenu ;
  manifeste lisible sans système de fichiers ; compression de transport sur ce qui n'est pas déjà compressé ; lecture des
  brevets (§2).
- **P5** : Jolt existe côté web dans un worker ; l'export vérifie les réglages et limite les corps.
- **P6b** : audio sur worklet de 128 images, tampon circulaire ; arbre d'interface en éléments de page ; manette par
  interrogation avant la simulation, vibration détectée.
- **P6d** : plafond de PNJ lié aux budgets d'export.
- **P7** : frontière d'API jeu-moteur en descripteurs (T-JEU-3) ; le jeu est un `.wasm` séparé, chargeable à la demande ;
  mêmes interfaces de mods (DEC-203).
- **P8b** : tout ce qui précède : conversion, rapport par navigateur, serveur de développement avec en-têtes, deux
  binaires, bancs `prep-web-*`.
- **P9** : transports WebTransport et WebSocket ; client web seulement (DEC-168) ; certificat par empreinte.

---

## 8. Bancs de préparation

Tous à lancer **avant** de choisir. La machine de mesure du moment est un MacBook Pro M2 Max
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
| `prep-web-audio` | Latence et craquements d'un AudioWorklet avec et sans mémoire partagée | rapport d'underruns sur 10 minutes, latence de sortie annoncée | P6b |
| `prep-web-transport` | WebTransport contre WebSocket : latence, pertes, taille de datagramme, avec un serveur natif | médiane, 99e centile, taux de perte sous réseau simulé | P9 |
| `prep-web-memory` | Mémoire utile d'un téléphone Safari et d'un téléphone Chrome | plus grande allocation réussie, plafond après rechargements | P8b |

Aucun de ces bancs n'a été lancé ici.

---

## 9. Ce qui n'est pas vérifié

- **Brevets** : aucune revendication lue ; la demande 20240335746 et le brevet US 10,987,579 viennent d'un agrégateur et
  d'un résumé ; traduction de shaders : aucun résultat, ce qui ne prouve rien ; ASTC, BC7, ETC2, zstd, Brotli, QUIC :
  non recherchés.
- **Safari et Firefox** pour sous-groupes, immédiats, mémoire 64 bits, SIMD relâchés, exceptions : tableaux contradictoires
  ou absents. Couverture mondiale de WebGPU (82–85 %) : chiffres secondaires.
- **Godot (un fil par défaut), Unity 6.6, Bevy** : sources secondaires. **Babylon.js, three.js, Flax, consoles** : pas de
  source.
- Valeurs de limites de taille de tampon, de mémoire de groupe et d'invocations : non lues.
- `trunk`, `jco` avec WASI 0.3, licences de `wasm-bindgen`, `wasm-opt`, Dawn ; transcodeur Basis en Rust : non vérifiés.
- Requêtes par plage, HTTP/3, service workers : mécanismes connus, non relus.
- **Aucune source solide** pour : débit de transcodage en WebAssembly ; WebAssembly contre natif sur un jeu 3D ; 60 ou
  120 images par seconde mesurées dans un navigateur.
- Connaissances générales non relues dans les normes : précision de l'horloge, interdiction de l'attente sur le fil
  principal, mémoire WebAssembly qui ne diminue pas, absence de socket d'écoute dans un navigateur.
- Plafond de sept jours de Safari : guide de date incertaine. Pixel Streaming : bande passante et coûts de tiers.
- **Rien n'a été mesuré** ; aucun chiffre n'est celui de notre moteur.

---

## 10. Dix recommandations

1. **WebGPU seul, par variantes de capacités** : une famille de pipelines par capacité demandée à
   l'ouverture (sous-groupes, demi-flottants, extensions de texture), un rapport d'export par
   navigateur ; le mode de compatibilité de Chrome comme palier à décider après banc (P2, P8b,
   `prep-web-shaders`).
2. **Compiler tôt pour `wasm32-unknown-unknown`** : un contrôle de compilation en CI pour les crates
   de l'ensemble d'export dès `workspace.md` §15.17 (étape voisine de `xarch-identity`) ; aucun
   `std::fs`, `std::thread` ni horloge système dans les crates centrales ; `panic = abort`
   (P1, `prep-web-wasm-compile`).
3. **Le fil d'exécution est un fournisseur** : l'ordonnanceur tourne avec zéro fil de travail ou
   avec une réserve de Workers, sans jamais bloquer le fil principal (P1 `ordonnanceur.md`,
   `core.md`).
4. **La boucle de frame est appelée par l'hôte** (`requestAnimationFrame`) : un point d'entrée
   « une image, heure externe » dans `frame.md` (P1, P8b).
5. **Deux binaires** : « fils + SIMD » quand la page est isolée, « un fil » sinon ; budget de mémoire
   par classe d'appareil (iOS : quelques centaines de Mo) ; ne jamais fonder le design sur Memory64
   (P1, P8b, `prep-web-threads`, `prep-web-memory`).
6. **Slang vers WGSL hors ligne, validation de CI sur deux validateurs (Naga et Tint)**, refus visible
   d'un shader qui emploie rayons, mesh ou tessellation (P2, P8b, `prep-web-shaders`).
7. **Peu de commandes d'API, beaucoup de calcul** : fusion de passes et dessin indirect de niveau 1
   suffisent à tout le rendu à l'export ; le coût par lancement (24–71 µs) est publié dans le
   profileur (P2, P3, `prep-web-dispatch`).
8. **Textures : Basis par défaut (T-IO-7), choix par appareil si le banc le justifie**, cache
   d'assets adressé par contenu dans OPFS, persistance demandée, reconstruction possible
   (P4, P8b, `prep-web-textures`, `prep-web-storage`, `prep-web-streaming`).
9. **Réseau : WebTransport d'abord, WebSocket en repli, un navigateur n'héberge jamais** (DEC-168
   inchangée) ; audio sur AudioWorklet de 128 images avec tampon circulaire ; manette par
   interrogation avant la simulation (P9, P6b).
10. **Brevets** : faire lire par le conseil en brevets la demande 20240335746, le brevet US
    10,987,579 et les revendications sur la traduction de shaders et les formats de texture, avant
    le design de P4 et de P8b (DEC-149 élargie).

---

## 11. Questions pour le mainteneur (recommandation en premier)

1. **Fils d'exécution dans le jeu web : deux binaires, ou un seul sans fils ?**
   - *Recommandé* : deux binaires (avec fils quand la page est isolée, sans fils sinon). Coût : une
     compilation de nuit épinglée pour la variante à fils.
   - Autre : un seul binaire sans fils (plus simple, plus lent).
   - Autre : un seul binaire avec fils (exige les en-têtes partout ; échoue sur beaucoup d'hébergeurs).
2. **Le mode de compatibilité de WebGPU (Chrome 146) est-il un palier d'export ?**
   - *Recommandé* : non au départ ; on mesure d'abord (`prep-web-shaders`, `prep-web-dispatch`).
   - Autre : oui, avec un jeu de shaders réduit.
3. **Textures du web : format universel seul, ou deux jeux natifs aussi ?**
   - *Recommandé* : universel par défaut (T-IO-7), deux jeux natifs en option après banc.
   - Autre : deux jeux natifs seulement.
4. **Qui sert les en-têtes COOP/COEP ?**
   - *Recommandé* : l'export fournit un petit serveur de développement avec les bons en-têtes, la
     liste des en-têtes à copier, et le binaire sans fils par défaut chez un hébergeur inconnu.
   - Autre : exiger un hébergement avec en-têtes.
5. **Quels navigateurs l'export garantit-il ?**
   - *Recommandé* : Chrome et Edge (tous systèmes pris en charge), Safari 26 (macOS, iOS), Firefox
     sur Windows et macOS ; Linux, Android Firefox et consoles « bloqués et visibles ».
   - Autre : Chrome et Safari seulement.
6. **Outillage Rust pour le web : abandonner `wasm-pack` pour cargo + `wasm-bindgen` + `wasm-opt` ?**
   - *Recommandé* : oui (`wasm-pack` est archivé), sous réserve de lire les licences.
   - Autre : garder un fork de `wasm-pack`.
7. **Un export « streaming vidéo » (le jeu natif tourne sur un serveur) en plus du WebAssembly ?**
   - *Recommandé* : non dans P8b ; question rouverte avec P9b.
   - Autre : oui, comme module facultatif.
8. **Compilateur de nuit pour la variante à fils : accepté dans un seul crate d'export ?**
   - *Recommandé* : oui, isolé dans l'outil d'export, épinglé, jamais dans le moteur natif.
   - Autre : se passer des fils.

---

## 12. Sources (lues le 2026-11-18)

W3C WebGPU (CRD du 2026-11-16) ; page d'état du groupe GPU for the Web (2026-10-02) et son activité 2026 ;
billets Chrome « New in WebGPU » 134, 146, 151–152 ; fils Chromium « Intent to Ship » ; documentation
Slang (cible WGSL, copie d'une branche) ; Dawn/Tint ; licenses.dev, meterian et docs.rs (wgpu, naga) ;
guide Chrome SharedArrayBuffer ; blog SpiderMonkey sur Memory64 (2025-01-15) ; blog Rust « Sunsetting the
rustwasm GitHub org » (2025-07-21) ; docs.rs `wasm-bindgen-rayon` ; blogs V8 (code caching, dynamic tiering,
SIMD) ; WebKit Bugzilla 269777, 255103, 221530 ; wasi.dev ; MDN (OPFS, Gamepad, WebTransport) ; Can I Use ;
web.dev (stockage) ; explainer Microsoft Edge (manette) ; guide Chrome AudioWorklet ; web3dsurvey.com ;
README Basis Universal v2.0 ; arXiv 2604.02344 ; documentation Godot 4.4/4.5 ; billets Cinevva, PlayCanvas,
Bevy ; documentation Pixel Streaming ; agrégateur ipiq.io et résumé de recherche pour les brevets ;
documents du dépôt : `trillion3d-export-web.md`, `etude-multijoueur.md`, `etude-gpu-shaders.md`,
`etude-assets-streaming.md`, `etude-audio.md`, `etude-affichage-latence.md`, `etude-code-de-jeu.md`,
`etude-editeur.md`, `core.md`, `ecs.md`, `frame.md`, `workspace.md`.
