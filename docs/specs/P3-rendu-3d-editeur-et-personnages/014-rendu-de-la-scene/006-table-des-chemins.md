# Rendu de la scène — 3.13 Les groupes de tramage et les dessins indirects (D7, EX-7, EX-9, Q-3, Q-8, SCN-R3, T-GPU-11) … 3.22 Table des chemins (DEC-142, DEC-148) (partie 2/2)
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

### 3.22 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS, iPadOS (Metal) | PlayStation | Autres (WebGPU, chemin 2 de l'export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| dessin indirect à compte écrit par la carte (groupes de tramage) | exécution indirecte à compte | dessin indirect à compte ; sinon dessins multiples mis à zéro par la carte | tampon de commandes indirectes encodé par la carte (`010-carte-graphique/001-gpu-sommaire-et-validation.md` P-1) | interface du kit | dessin indirect, un par groupe (quatre au plus) | boucle de dessins indirects | Metal : à mesurer ici (B-GPU-6) ; autres : conçus sans être mesurés |
| shaders de maillage, lancement direct | modèle 6.5 | `VK_EXT_mesh_shader` | Apple7 et plus | kit | refusé, nommé (T-WEB-13) | chemin `instances` | Metal : à mesurer ici ; autres : conçus |
| shaders de maillage, lancement indirect | exécution indirecte de maillage | indirect à compte | famille Apple9 et plus (l'appel existe depuis macOS 13 et iOS 16) | kit | refusé | lancement direct, ou `instances` | **bloqué ici** (Apple8) ; conçu sans être mesuré |
| chemin `indices` (liste compacte de triangles) | oui | oui | oui | kit | oui | `instances` | Metal : à mesurer ici |
| élimination par triangle (chemin `indices`) | allumée sans mesure | éteinte sans mesure sur une carte à tuiles lue, allumée sinon | éteinte sans mesure (tuiles) | kit | éteinte | éteinte | Metal : à mesurer ici ; autres : conçus |
| tampon de visibilité en deux plans | oui | oui | oui | kit | oui | — | Metal : à mesurer ici |
| tampon de visibilité empaqueté (atomiques 64 bits) | modèle 6.6 | `shaderInt64` et atomiques sur image | min et max sur Apple8 macOS seulement ; complètes Apple9 | kit | absent | deux plans | Metal macOS : à mesurer ici (B3) ; iOS d'avant Apple9 : bloqué, deux plans |
| pyramide en un lancement (atomique de portée appareil, dernier groupe) | oui | oui | oui | kit | selon le navigateur | un lancement par groupe de niveaux | Metal : à mesurer ici |
| opérations de groupe (compaction, sommes) | modèle 6.0 et plus | sous-groupes du cœur 1.1 | fonctions de groupe SIMD | kit | sous-groupes si accordés | mémoire partagée du groupe | Metal : à mesurer ici ; demande G-R1 (§13.6) |
| état dynamique du sens des faces | non (un pipeline par sens) | cœur 1.3 | état de l'encodeur | kit | non | un pipeline par sens | lu ; conçu |
| stéréo en un tour (`multiview`) | instanciation de vues | multivue (cœur 1.1) | amplification de sommets (Apple6, 8 vues au plus) | kit | absent | une passe par œil | conçu sans être mesuré (aucun casque ici) |
| fovéation fixe (`variable_rate`) | taux d'ombrage variable | taux d'ombrage de fragments, densité de fragments | carte de taux de tramage | kit | absent | taux plein | conçu sans être mesuré |
| mémoire partagée processeur et carte | selon l'adaptateur (architecture lue) | type de mémoire lu | toujours sur les puces d'Apple | kit | non | copie des voies une fois par pas | mesuré ici (partagée) ; séparée : conçue sans être mesurée |
| lecture différée des compteurs et des listes de rangement | lecture de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.13 | idem | idem | kit | `mapAsync` | — | Metal : à mesurer ici |
| parcours par tours (géométrie dense) | oui | oui | oui | kit | oui | — | Metal : à mesurer ici ; autres : conçus |
| parcours par fils persistants (géométrie dense) | permis, attente bornée, barrières du producteur et du lecteur ; la garantie, lue si la demande (c) aboutit, lève la borne | permis (le modèle mémoire et sa portée appareil sont requis par Vulkan 1.3, le plancher de `010-carte-graphique/001-gpu-sommaire-et-validation.md`) | permis si le langage lu est MSL 3.2 ou plus (macOS 15, iOS 18) **et** la carte une carte d'Apple ; sinon, par tours (Mac à carte séparée) ; garantie lue dès Apple11 | kit | **par tours seulement** (atomiques relâchés, aucune barrière de portée appareil) | par tours (relais à la fin de chaque lancement) | écrit partout ; choisi carte par carte par la mesure |
| arité lue de la largeur SIMD (G-R1) (géométrie dense) | largeur des vagues | taille de sous-groupe | largeur d'exécution | kit | sous-groupes si accordés | le réglage | conçu |
| lecture du format (opérations de bits) (géométrie dense) | `countbits`, `firstbithigh` | `bitCount`, `findMSB` | `popcount`, `clz` | kit | `countOneBits`, `firstLeadingBit` | format du §3.7 | Metal : à mesurer ici |
| lecture du disque (géométrie dense) | DirectStorage (demande (b)) | `io_uring` (Linux) ; lecture asynchrone du système (Android) | `MTLIOCommandQueue` (demande (a)) | kit (DirectStorage et décompresseur matériel sur Xbox) | lecture du navigateur | tâches bloquantes de la famille de service, puis `t3dd_io` | repli : écrit partout ; chemins natifs : conçus, demandes (a) et (b) |
| couche générale décompressée par le système ou la carte (géométrie dense) | **après `flux-gdeflate`**, GDeflate par DirectStorage (demande (b)) | **après `flux-gdeflate`**, `VK_EXT_memory_decompression` ou `VK_NV_memory_decompression`, sinon le noyau GDeflate publié (Apache-2.0) porté en Slang (demande (b)) | la file de Metal, sur **sa variante du conteneur** (`lz4`, `lzBitmap`) | décompresseur matériel de la console | — | décodée sur les tâches de fond | conçus ; macOS : à mesurer ici |
| codage de disque (géométrie dense) | sur la carte (`dense_decode.slang`) quand la couche y est décodée, sinon tâches de fond | idem | tâches de fond (mémoire unifiée), ou la carte | selon le kit | tâches de fond | tâches de fond | écrit partout ; temps de carte compté |
| ressources éparses (géométrie dense) | réservées, liées par tuiles | liaison éparse, lue | à placement, Metal 4, Apple8 et plus | kit | absent | réserve de blocs sous-allouée sans miroir (point 4.7) | P10 ; la réserve sous-allouée est le chemin de P3 partout |
| dessin logiciel par atomique de 64 bits (géométrie dense) | modèle 6.6 : tampons bruts ; textures typées si accordées | `shaderBufferInt64Atomics` ; images par `VK_EXT_shader_image_atomic_int64` (`shaderImageInt64Atomics`), lus | Apple8 macOS : minimum et maximum ; Apple9 et plus : partout | kit | absent | plan B en deux passes de 32 bits, ou circuit seul | Metal macOS : à mesurer ici ; iOS d'Apple8 : plan B ; autres : conçus |
| plan B en deux passes de 32 bits (géométrie dense) | oui | oui | oui | kit | oui | circuit seul | essayé sur la référence |
| mémoire partagée ou séparée pour l'envoi des blocs (géométrie dense) | selon l'adaptateur | type lu | partagée sur les puces d'Apple | kit | non | copie au point de service | partagée : mesurée ici ; séparée : conçue |

Les lignes la géométrie dense rangent la Xbox dans la colonne des consoles (son décompresseur matériel).

Une capacité absente est **bloquée et dite** (`render.status` : la capacité, le chemin pris, la
raison, lus de `010-carte-graphique/001-gpu-sommaire-et-validation.md` `PathState`), jamais absente.

