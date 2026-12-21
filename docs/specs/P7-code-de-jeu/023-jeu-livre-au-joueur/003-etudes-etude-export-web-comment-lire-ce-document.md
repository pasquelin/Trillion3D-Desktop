# Étude — l'export d'un moteur natif vers le web — partie 1/2
Index : [etude-export-web.md](002-etudes-etude-export-web.md)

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

## 0. Deux chemins (DEC-215)

La première version de cette étude a supposé que **notre moteur entier** tournerait dans le
navigateur. C'était faux pour le chemin principal. Le mainteneur a tranché (DEC-215) :

| | Chemin 1, principal | Chemin 2, plus tard |
|---|---------------------|---------------------|
| Ce qui tourne dans le navigateur | Trillion3D, le moteur web du mainteneur ; **seule la logique de jeu Rust** est compilée en WebAssembly (DEC-041) | notre moteur lui-même, rendu par WebGPU |
| Qui fait le rendu, l'audio, les entrées, le stockage, le réseau | **Trillion3D** | **nous** |
| Ce que le projet devient | converti vers Trillion3D à l'export (DEC-060) | un jeu WebAssembly du moteur natif |
| Qui bride | Trillion3D, selon ce qu'il sait faire (DEC-057) | les capacités du navigateur (DEC-142) |
| Design (P8) | `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, crate `t3dd_export_web` | `export-web-webgpu.md`, crate `t3dd_export_webgpu`, après le premier |

**Ce qui revient à Trillion3D dans le chemin 1.** Le rendu WebGPU, l'audio, les entrées, le
stockage et le réseau du jeu exporté sont ceux de Trillion3D. Ce qui lui manque pour porter un
jeu de notre moteur est **décrit par l'export** (la liste des demandes, T3D-12) et **réalisé par
le mainteneur** (DEC-055). Ce dépôt ne modifie jamais Trillion3D. Pour ce chemin, les §3.1 à
3.5 et 3.7 sont des renseignements sur ce que le navigateur offre, utiles pour formuler ces
demandes ; ils ne sont pas du travail à faire chez nous.

**Ce que DEC-211 à DEC-214 changent à ce cadre.** Ils valent pour le chemin 2 et, pour le
module WebAssembly de la logique de jeu, dans le chemin 1, quand ils le concernent : deux
binaires, compilateur de nuit isolé, navigateurs garantis, textures universelles (DEC-215).

**Chaque recommandation de la §10 et chaque changement de la §6, par chemin.**

| Élément | Chemin | Précision |
|---------|--------|-----------|
| R1 WebGPU par variantes de capacités | 2 | chemin 1 : Trillion3D est WebGPU seul ; l'export note ce qu'il ne sait pas faire |
| R2 compiler tôt pour `wasm32-unknown-unknown` | les deux | chemin 1 : les crates que le module de jeu emploie |
| R3 le fil d'exécution est un fournisseur | les deux | chemin 1 : le module de jeu tourne sans fil de travail ; la réserve de Workers est du chemin 2 |
| R4 boucle de frame appelée par l'hôte | les deux | chemin 1 : l'hôte est Trillion3D |
| R5 deux binaires, budget mémoire, pas de Memory64 | les deux | DEC-211, DEC-215 |
| R6 Slang vers WGSL hors ligne, refus visible | 2 | chemin 1 : un shader sur mesure est signalé perdu, aucune voie vers Trillion3D |
| R7 peu de commandes d'API | 2 | chemin 1 : à demander à Trillion3D s'il y a lieu |
| R8 textures, cache, stockage | textures : les deux ; cache : 2 | chemin 1 : les formats de textures que l'outil d'assets de Trillion3D accepte (à lire en P8) |
| R9 réseau, audio, manette | 2 les réalise | chemin 1 : demandes à Trillion3D ; un navigateur n'héberge jamais (DEC-168) |
| R10 brevets | les deux | — |
| P1-1 à P1-8 (§6) | les deux | P1-2 : réserve de Workers du chemin 2 seulement ; P1-6 : budgets du chemin 2, mémoire du module dans le chemin 1 |

**Bancs `prep-web-*` (§8)** : `wasm-compile`, `threads`, `textures`, `transport` et `memory`
valent pour les deux chemins ; `shaders`, `dispatch`, `streaming`, `storage` et `audio` sont du
chemin 2.

**Deux faits techniques, vérifiés sur la bibliothèque standard de Rust 1.100.0.**

- Sur `wasm32-unknown-unknown`, `std::time::Instant::now()`, `SystemTime::now()`, `std::fs` et
  `std::thread` **se compilent**, mais paniquent ou échouent à l'exécution. Une étape de CI qui
  ne fait que compiler pour cette cible ne prouve donc rien. Le contrôle est une **analyse
  statique** : par exemple `disallowed_methods` de clippy, avec sa propre configuration pour
  cette étape.
- Cargo applique le réglage de panique à **tout l'exécutable**. Le web demande donc son propre
  profil, avec `panic = "abort"`, séparé du profil `game-release` (DEC-204).

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

Décisions qui encadrent le sujet (lues dans `AGENTS.md`, `docs/regles/11-trillion3d.md` et
`docs/specs/P8-editeur-complet-export-web-et-ia/000-presentation-du-chantier/002-chantier-export-web.md`) :

- Un jeu s'exporte d'abord **en application native** ; le web est une **cible d'export**, par
  Trillion3D (DEC-020, DEC-060). Le moteur natif **ne se bride jamais** ; **on bride à l'export**
  (DEC-025, DEC-057, T3D-3).
- La logique de jeu en Rust est **compilée en WebAssembly** et non traduite (DEC-041). Les mods
  sont en WebAssembly des deux côtés (DEC-203). Deux chemins (DEC-215, §0).
- La machine du mainteneur n'est jamais une référence (DEC-148). Aucune fonction n'est absente :
  un chemin sans matériel est **bloqué et visible** (DEC-142). Le web est donc une plateforme à
  égalité avec les autres, avec ses blocages écrits.
- Textures : format universel pour le web seulement (T-IO-7). Heure d'affichage non demandable au
  navigateur (étude affichage-latence). Cadence du web choisie par l'export, ni 120 ni 60 imposés
  (DEC-116, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §13).
- Éditeur dans un navigateur : non prévu (DEC-210). L'export web est donc un **jeu**, pas un
  éditeur.

**La question que l'étude tranche.** Que sait faire un navigateur aujourd'hui (novembre 2026),
qu'est-ce qui lui manque par rapport à Vulkan, D3D12 et Metal, et que doivent prévoir les designs
de P1 et les chantiers suivants pour que l'export soit le meilleur possible **dans chacun des deux
chemins**, sans jamais brider le natif ? Le corps de l'étude (§3 à §8) parle du chemin 2 sauf
mention ; le chemin 1 est en §0 et §3.12.

---

## 2. Les brevets d'abord

Méthode : quatre recherches ciblées sur le streaming d'assets 3D, la traduction de shaders et la
compression de textures. Résultat honnête : **je n'ai lu aucune revendication d'un brevet
accordé**. Tout ci-dessous est « non tranché » tant qu'un conseil en brevets n'a pas lu les
textes (DEC-149 a déjà fixé cette pratique pour la lumière).

| Sujet | Ce que j'ai trouvé | Statut |
|-------|--------------------|--------|
| Streaming d'assets de jeu | Une **demande** publiée le 2024-10-10 (20240335746), « Systems and Methods for Incremental Dynamic Loading of Game Assets » (Six Impossible Things Before Breakfast Limited). Revendication 1 résumée : le client reçoit un état de jeu du serveur, télécharge les données d'un asset 3D selon cet état, puis l'affiche. **source** (agrégateur, résumé) | **non tranché** : ni brevet accordé, ni revendications indépendantes complètes vus. |
| Streaming de textures et maillages depuis un serveur | Brevet **accordé** US 10,987,579 « 2.5D Graphics Rendering System » (Electronic Arts, 2021-04-27). **source** (résumé de recherche) | **non tranché** : sujet voisin, revendications non lues. |
| Streaming progressif 3D dans un navigateur | Publications **académiques** (Lavoué, Limper, Lemoine et Wijnants) et une offre de l'université de Hasselt. **source** | **non tranché** : un art antérieur académique aide, il ne tient pas lieu d'avis ; brevet de Hasselt non vérifié. |
| Traduction de shaders (SPIR-V, WGSL, Slang) | **Aucun brevet** trouvé, seulement la documentation de Tint et Naga. **source** | **non tranché** : l'absence de résultat ne prouve rien. |
| Format de texture Basis Universal / KTX 2.0 | Code Apache-2.0 ; « Basis Universal » est une marque de Binomial LLC ; contribué à Khronos **sans redevance** pour KTX 2.0 d'après la presse spécialisée. **source** (README, gfxspeak) | **non tranché** pour les brevets de tiers ; contribution **non vérifiée** dans l'acte de Khronos. |
| ASTC, BC7, ETC2, WebTransport / QUIC, zstd, Brotli | Non recherchés ici. | **non vérifié** (`docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md`). |

**Inférence.** Le risque le plus concret pour l'export est un brevet sur le chargement **piloté
par l'état de jeu** (la demande ci-dessus). Notre streaming (T-IO, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md`)
est piloté par la caméra et la zone, ce qui est un autre critère ; mais seule une lecture des
revendications peut le dire. **Recommandation 10** ci-dessous la confie au conseil en brevets
avant le design de P4 et de P8.

---

## 3. L'état de l'art, technique par technique

### 3.1 WebGPU : où il tourne aujourd'hui

**Qu'est-ce que c'est.** WebGPU est l'interface graphique et de calcul des navigateurs. Elle
remplace WebGL. Le navigateur en est l'intermédiaire : il vérifie chaque commande, puis la
traduit vers Vulkan, D3D12 ou Metal. Le jeu ne parle jamais directement au pilote.

**Norme.** Spécification du W3C : « Candidate Recommendation Draft » du **2026-11-16**, pas encore une norme
finale. **source** : W3C, `https://www.w3.org/TR/webgpu/`.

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

**Couverture mondiale.** Des billets secondaires parlent de 82,7 % à 85 % des utilisateurs : **non vérifié**.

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
**source** : page d'activité 2026 du groupe GPU for the Web). Le chemin 2 doit donc traiter la liaison
de ressources comme un **point où le natif et le web divergent** (dans le chemin 1, c'est l'affaire de Trillion3D) : la couche d'accès de P2 doit
pouvoir dire « tableau de textures, atlas, ou groupes à nombre borné ».

### 3.3 Extensions (« features »), sous-groupes, textures compressées

Une « extension » est une capacité facultative qu'on demande à l'ouverture de l'appareil. La spécification du 2026-11-16
en liste vingt-cinq, dont `texture-compression-bc`, `-etc2`, `-astc`, `timestamp-query`, `indirect-first-instance`,
`shader-f16`, `float32-filterable`, `dual-source-blending`, `subgroups`, `subgroup-size-control`, `primitive-index`,
`texture-formats-tier1` et `-tier2`, `atomic-vec2u-min-max`. **source** : W3C.

**Sous-groupes** (un petit paquet de fils GPU qui exécutent ensemble et échangent des valeurs : somme,
diffusion, vote). Chrome 134 annonce l'extension `subgroups` (avec `shader-f16` pour les demi-flottants) ;
Can I Use dit Chrome 144 et ni Safari ni Firefox : **contradiction non résolue**, je retiens « non pris
en charge » pour Safari et Firefox. `subgroup-size-control` : annoncé pour Chrome 151–152. **source** :
billets « New in WebGPU » 134 et 151–152.

**Autres éléments récents de Chrome.** « Immédiats » (petites données poussées dans la commande) :
intention de livraison en mai 2026, approuvés par le groupe avec WebKit et Firefox, sans date de livraison
vue chez eux : **non vérifié**. `texture_and_sampler_let` et mode de compatibilité : Chrome 146.
**source** : fils « Intent to Ship » ; billet « New in WebGPU 146 ».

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

**Basis Universal / KTX 2.0.** Format « supercompressé » transcodé vers BC, ASTC ou ETC2 selon l'appareil :
ETC1S (très compact) et UASTC LDR 4×4 (8 bits par pixel). **source** : README v2.0 (copie miroir).
Licence Apache-2.0, admise par `deny.toml`, mais bibliothèque en C++ : **hors de la règle « tout en Rust »**
pour le code livré ; le transcodeur serait livré en WebAssembly, produit hors de nos crates, jamais lié
dans le moteur. **non vérifié** : transcodeur en Rust pur. **Aucun débit publié** du transcodeur
WebAssembly : banc à écrire.

### 3.4 Ce que WebGPU n'a pas, et les replis

| Capacité native | WebGPU aujourd'hui | Repli de l'export (chemin 2 ; chemin 1 : ce que Trillion3D sait faire) |
|-----------------|--------------------|-------------------|
| Lancer de rayons (matériel) | **Pas livré.** Deux propositions actives au groupe en 2026 : requêtes de rayon en WGSL (#11056) et structures d'accélération (#11054). **source** : page d'activité 2026 du groupe | Aucun rayon à l'export (déjà : « palier d'export : atlas et cascades, pas de rayons », `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md`). Chemin **bloqué et visible** (DEC-142) tant que la norme n'a pas livré. |
| Mesh shaders | Question mise « après la V1 » en 2022 ; **aucune proposition active trouvée** en 2026. **source** : discussion #3015 (2022) ; **non vérifié** pour 2026 | Rendu par calcul + dessin indirect (déjà la voie principale, T-GPU-11, T-RND-13). |
| Dessin indirect piloté par le GPU | Dessin indirect disponible ; `indirect-first-instance` est une extension. **source** : liste des extensions | Niveau 1 de T-GPU-11 : conservé. |
| Graphes de travail, commandes générées par le GPU (niveaux 2 et 3 de T-GPU-12) | Non vu dans la norme. **non vérifié** | Niveau 1 seulement. |
| Liaison sans limite (bindless) | En cours de normalisation. **source** : page d'activité du groupe | Atlas, tableaux de textures, groupes bornés. |
| Plusieurs files GPU (calcul asynchrone, copie) | Une file par appareil dans la norme ; **non vérifié** dans le texte lu | Pas de calcul asynchrone ; la couche d'ordonnancement des passes (T-GPU-3) doit accepter « une seule file ». |
| Géométrie virtualisée et textures éparses (« sparse ») | Pas d'extension éparse dans la liste ci-dessus. **source** : liste des extensions | Table de pages logicielle (déjà prévue pour le web, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md`). |
| Demi-flottants, sous-groupes, atomiques 64 bits | `shader-f16` et `subgroups` : oui, sur demande ; `atomic-vec2u-min-max` : extension nouvelle. **source** : liste des extensions | Variante de shader sans ces extensions. |

**Inférence (chemin 2).** Le principe est que l'export ne porte jamais « un shader unique » mais **une famille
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

**Chaîne recommandée (chemin 2).** Dans le chemin 1, aucun shader du projet ne va vers Trillion3D : un shader sur mesure est signalé perdu. Le shader reste en Slang. L'export le compile **hors ligne** vers WGSL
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
du natif, dans un bac à sable. Dans le chemin 2, le moteur natif devient un module `.wasm` plus un
peu de JavaScript de liaison ; dans le chemin 1, seule la logique de jeu devient un module `.wasm`,
que Trillion3D charge.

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
La variante `credentialless` du second en-tête assouplit la règle ; elle n'était pas prise en charge
uniformément (Safari en particulier) : **non vérifié** pour novembre 2026. **Godot** exige ces en-têtes pour
son export avec fils et fournit un export **à un seul fil par défaut** (4.5). Un hébergeur qui n'autorise pas
les en-têtes force le mode sans fil : le jeu exporté doit **toujours avoir un chemin sans fil**
(**inférence**).

**Pièges des fils sur le fil principal du navigateur.** Un appel qui attend (comme `Atomics.wait`) est
interdit sur le fil principal (billet de développeur de 2021, **non vérifié** sur la règle actuelle).
**Inférence** : ne **jamais bloquer le fil principal**, ni sur un verrou, ni sur une attente de tâche
(AGENTS : « rien ne bloque une frame »).

**Compiler les fils en Rust.** La cible `wasm32-unknown-unknown` n'a pas de fils dans la
bibliothèque standard fournie. La pratique documentée (`wasm-bindgen-rayon`) demande un compilateur
de nuit, `-Z build-std`, les options `+atomics,+bulk-memory,+mutable-globals` et une version de
nuit **épinglée** (le README 1.2.2 épingle `nightly-2024-08-02`). **source** : docs.rs de
`wasm-bindgen-rayon` ; **non vérifié** que `build-std` soit encore nécessaire sur la chaîne stable
de novembre 2026. **Conséquence** : une compilation avec fils exige un compilateur de nuit. Le mainteneur a tranché
(DEC-212) : de nuit à date épinglée, isolé dans l'outil d'export web, pour cette variante seule.

**SIMD.** Le SIMD de base est livré depuis Chrome 91 et Firefox 89 (**source** : v8.dev). Safari en
manquait en 2022 (**source** : forum Apple, ancien) ; l'état actuel de Safari et des SIMD
« relâchés » est contradictoire entre deux tableaux Can I Use (Safari iOS : non, sur toute la
plage 26.x ; Chrome Android 150–156, Firefox Android 152–158 selon la page) : **non vérifié**.
**Inférence** : plan de repli = deux binaires (SIMD / sans SIMD), ou SIMD de base seulement
(`wasm32` avec `+simd128`), choisi au chargement.

**Memory64** (espace d'adresses 64 bits, plus de 4 Gio). Les sources se contredisent sur Chrome, Safari et
Unity (Firefox 134 et Chrome 133 d'après SpiderMonkey, 2025-01-15 ; drapeau chez Chrome d'après un billet
de 2026) et l'utilité en est discutée : **non vérifié**. **Inférence** : ne **jamais** fonder le design
sur Memory64 ; viser un budget wasm32 (4 Gio au plus).

**Mémoire sur mobile.** Safari sur iOS tue un onglet selon la pression du système, sans plafond publié. Un
rapport WebKit mesure environ 300 Mo fiables pour WebAssembly sous iOS 17, un dixième de ce qu'autorise Chrome
sur Android ; un échec de mémoire **partagée** est rapporté sous iOS 16.4. **source** : bugs.webkit.org (269777,
255103, 221530). **Inférence** : l'export publie un **budget de mémoire par classe d'appareil** (« téléphone
Safari : quelques centaines de Mo ») et sait tourner **sans mémoire partagée** (donc sans fils) sur iOS.

**Exceptions.** WebAssembly 3.0 intègre les exceptions ; je n'ai pas trouvé de table fiable pour
les navigateurs (ancienne forme et forme `exnref`) : **non vérifié**. **Inférence** : le web a son
propre profil Cargo avec `panic = "abort"` (aucune exception traversant l'API), car Cargo applique
le réglage de panique à tout l'exécutable et `game-release` (DEC-204) attrape les paniques par
système ; une panique tue le module, erreur visible, pas de reprise.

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
le navigateur fait 17,6 Mo et demande jusqu'à 3584 Mo de tampon (**source** : `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md`,
lecture du 2026-11-16), ce qui montre l'ordre de grandeur que le mainteneur a déjà rencontré.

**WASI** (interface système hors navigateur) : la version 0.3 est « stable » depuis le 2026-06-11, avec l'asynchrone natif
du modèle de composants (**source** : wasi.dev) ; le Rust vise `wasm32-wasip3` en niveau 2 (**source** : objectifs de
projet Rust 2026). **Utilité** : mods sur Wasmtime en natif avec la même interface WIT (DEC-203, DEC-209) ; test de CI
`wasm32-wasip1` sous Wasmtime (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`). **WASI n'est pas la cible du navigateur** : le jeu vise
`wasm32-unknown-unknown`, et un test réussi sous `wasip1` ne prouve pas que cette cible compile.
**Sur `wasm32-unknown-unknown`**, `Instant::now()`, `SystemTime::now()`, `std::fs` et `std::thread`
se compilent mais paniquent ou échouent à l'exécution (**source** : bibliothèque standard de
Rust 1.100.0) : compiler ne prouve rien, il faut une analyse statique (§0).

**Outils Rust.** Le groupe de travail Rust et WebAssembly est archivé (2024) ; l'organisation
`rustwasm` a été fermée en 2025-07/09 ; **`wasm-pack` est archivé**, **`wasm-bindgen` est
transféré** à de nouveaux mainteneurs et continue. **source** : blog Rust, 2025-07-21. Un billet
décrit comment vivre sans `wasm-pack` (appel direct de cargo, de `wasm-bindgen` et de `wasm-opt`) ;
je ne l'ai pas lu. `trunk` : **non vérifié** (aucune source trouvée). `wasm-bindgen-rayon`
passe 1.3.0 avec un drapeau `nightly` (**source** : docs.rs). **Recommandation** : appeler
`cargo build --target wasm32-unknown-unknown`, puis `wasm-bindgen --target web`, puis `wasm-opt`,
sans `wasm-pack` (DEC-214). Les licences de `wasm-bindgen` (MIT OR Apache-2.0) et de `wasm-opt`
(Binaryen, Apache-2.0) : **mémoire, non vérifié** ; à lire avant d'entrer dans `deny.toml`.

### 3.7 Audio, entrées, stockage

Chemin 2 : le moteur les réalise. Chemin 1 : Trillion3D les réalise ; ce qui suit nourrit les
demandes de l'export.

**Audio (AudioWorklet).** Le navigateur appelle un fil audio dédié toutes les **128 images** (à
44,1 kHz : environ 3 ms de budget). Un retard, même court, fait un craquement. Le guide Chrome
recommande : instancier le module WebAssembly sur le fil principal et le **transférer** à
l'`AudioWorkletNode`, ou charger la glue dans le worklet (compilation synchrone) ; une mémoire
partagée avec un **tampon circulaire** sans attente (un producteur, un consommateur) évite les
messages asynchrones ; compiler un gros module pendant le rendu provoque des glitchs. **source** :
guide Chrome « Audio worklet design pattern » ; bibliothèque `ringbuf.js` (usage, licence non lue).
`docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` a déjà retenu le bloc de 128 (T-AUD-3). **Inférence** : le moteur audio de
l'export ne tourne **jamais** sur le fil principal ; son état arrive par un tampon circulaire dans
une mémoire partagée (si isolée) ou par messages (si non isolée).

**Manettes (Gamepad API).** Base « Baseline » depuis 2017. Elle fonctionne par **interrogation** : lue à chaque
image, sinon des entrées se perdent. Des tests informels anciens rapportent jusqu'à 24 ms (Chrome) et 58 ms
(Firefox) de plus quand les appels sont mis en tampon (**source faible**). Vibration : `playEffect`, pas de
table par navigateur, **non vérifié**. **Inférence** : l'entrée est lue juste avant la simulation de chaque
image ; l'absence de vibration est un chemin visible.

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

Le principe de `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` (pages adressées par contenu, requêtes groupées, priorité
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

- WebTransport est « Baseline 2026 » : Safari 26.4 en mars 2026 (datagrammes de 26.4 à 26.6 d'après Can I
  Use) ; `serverCertificateHashes` aussi en 26.4 sur iOS (**source** : caniuse). Un test de conformité
  indique qu'une connexion avec cette option peut être bloquée par la politique CSP `connect-src`, et Safari
  échoue ce test (bug Mozilla 2016081) ; Firefox a corrigé un écart en 125 (bug 1873263). Safari peut
  basculer en silence sur HTTP/2 : **non vérifié**.
- **Lien avec DEC-168 (deux ordinateurs sans serveur externe).** Une page web **ne peut pas écouter**
  une connexion entrante (aucun socket serveur en navigateur ; **source** : connaissance générale
  de la plateforme, **non relue**). **Inférence** : un navigateur est toujours **client** ; il peut
  rejoindre l'hôte natif d'un réseau local par WebTransport avec un certificat dont l'empreinte est
  déclarée (limite de durée à vérifier) ou par WebSocket ; l'hôte dans un navigateur demande WebRTC
  et un serveur de signalisation, donc **sort de DEC-168**. À écrire dans `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (P9).
- **Taille de datagramme et serveur Rust.** `wtransport` est cité par l'étude multijoueur ; je n'ai
  pas pu lire sa limite de datagramme : **non vérifié**.

### 3.10 Performances mesurées

**Ce que la recherche a trouvé de fiable est très mince.**

- **Coût d'un appel d'API.** arXiv 2604.02344 (février 2026) mesure le coût par lancement de calcul dans WebGPU :
  **24 à 36 µs** sur Vulkan, **32 à 71 µs** sur Metal, pour la seule API (lot de taille 1, inférence de modèles
  de langage, pas de jeu, sans comparaison au natif). Des milliers de petits appels par image mangent donc une
  image à 120 par seconde (8,3 ms) ; le coût d'un dessin n'est pas mesuré.
- **WebAssembly contre natif.** Aucune mesure sérieuse sur un jeu 3D ; deux billets sans source primaire :
  **source faible, non retenue**. Un banc Bevy et un fil Unity existent ; titres lus seulement : **non vérifié**.
- **60 ou 120 images par seconde dans un navigateur.** Aucune source primaire trouvée. La cadence
  est celle de `requestAnimationFrame` ; l'heure d'affichage n'est pas demandable
  (`etude-affichage-latence.md`). **Inférence** : ce qui permet de tenir l'image est le même qu'en
  natif, resserré : peu d'appels (dessin indirect, passes fusionnées), pas de pause sur le fil
  principal (aucune compilation de pipeline synchrone, aucune lecture GPU), pas d'allocation par
  image dans le module, et une cadence de simulation découplée (déjà la règle de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`).

**Rien de ce qui précède n'est une mesure de notre moteur.** Les chiffres de notre export
viendront des bancs `prep-web-*` (section 8) puis de P8.

### 3.11 Ce que font les autres moteurs

- **Godot** : un fil par défaut (4.5, billet secondaire) ; avec fils, les deux en-têtes ; pas de WebGPU en 4.4.
- **Unity** 6.6 : WebGPU « pris en charge » sans être le défaut (billet secondaire, **non vérifié**).
- **Bevy** : WebGPU depuis la 0.11, pas multi-fil sur le web ; profil `wasm-release` ajouté en 2025.
- **PlayCanvas** : WebGPU avec repli WebGL 2 (chiffres de l'éditeur, **non vérifiés**).
- **L'app de référence (Pixel Streaming)** : le jeu tourne sur un serveur, le navigateur reçoit de la vidéo par
  WebRTC ; une session d'encodage par pair (temps et débits de tiers, **non vérifiés**).
- **Babylon.js, three.js, Flax** : pas de résultat exploitable.

**Honnêtement.** Aucun grand moteur n'a un export WebGPU **par défaut** et **sans compromis**
en novembre 2026 : Unity le propose en second choix, Godot ne l'a pas, Bevy le prend avec ses
limites. Ce que le moteur de Trillion3D fait déjà (rendu à géométrie virtualisée en WebGPU
seul) est, d'après les sources lues ici, **plus avancé** que ce que les autres exposent ; mais
c'est une lecture de documentation, pas une comparaison mesurée. Le Pixel Streaming contourne toutes les
limites de ce chapitre, au prix d'un serveur GPU par joueur et d'une latence réseau ; il ne
remplace pas un export (DEC-214 : pas dans P8, question rouverte avec P9).

### 3.12 Chemin 1 : correspondance entre le moteur natif et Trillion3D

Lu dans `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md` (lecture du 2026-11-16 ; Trillion3D bouge vite, T3D-11). Les
noms de Trillion3D n'engagent pas le moteur ; ce qui vient de l'app de référence chez lui n'entre jamais
(DEC-071, T3D-10).

- **Runtime WebGPU seul** (appareil sans WebGPU refusé par son nom) : l'export n'a aucun chemin WebGL ; les replis de §3.4
  se font dans WebGPU ; un navigateur sans WebGPU reçoit un refus visible.
- **Document de niveau JSON versionné (version 6), acteurs en liste plate, matériaux en données** : la conversion de
  scène est une écriture de document (P8) ; les réglages TOML de P1 n'ont pas à être lus par Trillion3D.
- **Compilateur d'assets en Rust**, lancé comme programme séparé (DEC-077), avec une version `wasm32-wasip1-threads` de
  17,6 Mo qui exige une page isolée : preuve que le mainteneur sait servir COOP/COEP ; le lecteur de jeu en dépend-il ?
  **non vérifié**.
- **Physique Jolt en WebAssembly, dans un worker** : même bibliothèque que le natif (P5) ; l'export fait correspondre les
  réglages.
- **Scripts TypeScript sur le fil principal, aucune voie pour de la logique Rust** : DEC-041 impose un module
  WebAssembly, une liste d'appels au moteur et un pont généré, soit une **demande à Trillion3D** (T3D-12) décrite par P8.
- **Interface rendue dans la page** (éléments + ARIA, T-UI-12) : l'arbre d'interface devient des éléments de page.
- **Géométrie virtualisée recompilée à partir de sources triangulées** : la nôtre n'est pas importable.
- **Budgets du web** : réglages de l'**export**, jamais limites du moteur natif.

Tout ce qui précède dans cette sous-section est une **inférence** tirée de l'étude citée.

---

