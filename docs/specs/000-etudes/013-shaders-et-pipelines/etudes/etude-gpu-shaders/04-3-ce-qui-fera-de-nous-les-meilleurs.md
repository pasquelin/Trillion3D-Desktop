# Étude de la couche GPU, des shaders et du render graph (état de l'art au 18 novembre 2026) — partie 4/4
Index : [etude-gpu-shaders.md](../etude-gpu-shaders.md)

## 3. Ce qui fera de nous les meilleurs

### 3.1 La combinaison d'ensemble

1. **Un modèle de liaison unique** (R1) : tas + indices + données poussées + résidence ; les trois API le traduisent. Le graphe et les shaders de tri ne voient jamais un « jeu » ou une « table ».
2. **Une couche GPU sans suivi d'état en production** (R2) : le graphe sait, la couche exécute ; un vérificateur strict en développement. Cela évite la perte
   observée sur certaines cartes quand on sur-synchronise (Blade) et la dette de l'app de référence où les états sont à la charge de l'appelant.
3. **Des files reliées par compteurs** (R3), l'asynchrone **mesuré puis allumé** par paire de passes.
4. **Un graphe compilé, gardé et réordonnant** (R4), avec alias, fusion à tuiles et rien d'alloué par image : la scène immobile ne coûte presque rien (C-5), là où le graphe de l'app de référence est reconstruit à chaque image.
5. **Un pilotage par le GPU en trois niveaux** (R5), le premier partout, les deux autres là où le matériel les porte.
6. **Mesh shaders et rayons comme chemins** (R6, R10), mesurés contre leurs repli.
7. **Aucune saccade de pipeline** (R7) : inventaire propre, pipelines en morceaux, caches exportés vers les formats des trois systèmes.
8. **Plusieurs GPU prévus dans l'API dès P2** (R8), un seul usage écrit au départ.
9. **Un plantage qui s'explique** (R9) : fil d'Ariane maison, plus les outils de vendeur quand ils sont là.

Pourquoi cela bat ce qui existe : l'app de référence est limité par ses choix (états à la main, graphe reconstruit, pas d'alias ni d'asynchrone sur Metal, compilation
des pipelines tardive : source, specs du dépôt). Les moteurs ouverts (Granite, Blade, wgpu) montrent des morceaux (fusion, absence de suivi, sûreté), aucun ne
réunit trois backends avec un graphe qui réordonne, des pipelines en morceaux et une gestion du second GPU (**inférence** ; je n'ai pas fait de revue exhaustive des
moteurs).

### 3.2 Les dix recommandations

| # | Recommandation | Chantier |
|---|----------------|----------|
| R1 | Un seul modèle de liaison : tas de descripteurs + indices + petites données poussées + résidence ; chaîne de repli par API | P2 `gpu.md` |
| R2 | Pas de suivi d'état par ressource en production ; le graphe émet des coupures groupées par passe ; vérificateur strict en développement | P2 `gpu.md`, `render-graph.md` |
| R3 | Compteurs monotones par file (sémaphore à compteur, fence, événement partagé) ; asynchrone par politique mesurée, jamais présumée | P2 |
| R4 | Render graph compilé et gardé, qui réordonne, alias les transitoires dans des tas placés sur les trois API, fusionne les passes sur GPU à tuiles ; T-GPU-8 passe en MUST pour ces GPU | P2, P3 |
| R5 | Pilotage par le GPU en trois niveaux sous un nom : indirect + compte GPU ; commandes générées ; graphes de travail optionnels | P2, P3 |
| R6 | Mesh shaders comme un chemin à mesurer contre le calcul indirect, jamais supposé gagnant | P3 |
| R7 | Slang en chaîne unique ; inventaire de pipelines propre exporté vers SODB, archive Metal, cache Vulkan ; pipelines en morceaux ; objets de shader pour l'itération seulement ; Rust-GPU en option | P2 `shaders-et-pipelines.md` |
| R8 | Un device par GPU, ressources et compteurs partageables entre devices dès l'API de P2 ; un seul usage au départ (calcul peu couplé sur le second GPU, module éteint) ; pas d'AFR | P2, P10 |
| R9 | Débogage en trois étages : marqueurs GPU maison toujours actifs ; validation en test ; crochets des outils de vendeur et des mécanismes d'API quand ils existent | P2 |
| R10 | Structures d'accélération comme ressource du graphe ; capacités de rayons lues séparément ; passes « rayons » et « mesh » séparées sur Metal | P2, P3c, P10 |

### 3.3 Techniques à la mode qui ne conviennent pas (ou pas encore)

- **Graphes de travail comme cœur du moteur** : pas portables (AMD sur Vulkan, expérimental ; aucun équivalent Apple trouvé) ; en option seulement.
- **Objets de shader comme chemin principal** : la spécification tolère 150 % du coût processeur d'un dessin statique ; hors NVIDIA, les dessins ne sont
  pas aussi rapides (source : proposition Vulkan) ; réservés à l'itération.
- **Répartition alternée des images sur deux GPU** : aucun retour récent de moteur trouvé ; latence et reconstruction temporelle s'y opposent (inférence).
- **S'appuyer sur la seule API de barrières renforcées pour gagner** : une thèse n'y trouve pas de gain ; le gain est dans les barrières évitées (source : thèse ; Blade).
- **Rust-GPU comme langage par défaut** : alpha, compilateur de nuit, pas de sortie directe vers Metal ni D3D12.

---

## 4. Ce que les designs et specs doivent prévoir dès maintenant

| Document | Section ou point | Changement proposé |
|---|---|---|
| `docs/regles/03-techniques-de-pointe.md` T-GPU-1 | tableau | citer le tas de descripteurs de Vulkan (EXT, janvier 2026) et Metal 4 (tables d'arguments + ensembles de résidence) en tête de chaîne ; garder les anciens en repli |
| T-GPU-2 | tableau | Vulkan 1.3+ reste ; ajouter « barrières renforcées D3D12, barrières d'étape Metal 4 » ; résoudre DEC-049 par un banc |
| T-GPU-3 | tableau | remplacer « plusieurs files avec timelines à vérifier » par « compteur monotone par file, trois traductions » ; lever le `[à vérifier]` : événements partagés de Metal 4 couvrent le besoin (source) |
| T-GPU-4 | tableau | « un device **par GPU**, un seul par défaut ; la scène et l'UI partagent le device principal » |
| T-GPU-5 | tableau | ajouter SODB, archive Metal 4, bibliothèque de pipelines Vulkan, caches exportables |
| T-GPU-8 | SHOULD vers MUST pour GPU à tuiles | R4 |
| `gpu.md` § 3 (modèle de threads, ressources) | à écrire | R1, R2, R3, R8, R9, R10 ; capacités lues (liste de DEC-142 + : tas de descripteurs, commandes générées, graphes de travail, mesh indirect, rayons séparés, GPU à tuiles, mémoire unifiée ou non, taille des descripteurs) |
| `gpu.md` § frontières non Rust | à écrire | un dossier DEC-083 qui refait la comparaison avec `wgpu` (2.11) et inscrit les crates-frontière |
| `render-graph.md` | déclaration des passes | « candidate à l'asynchrone » ; « fusionnable » ; « mode d'accès aux rayons » ; ordre libre (réponse à Q-8, Q-13) ; alias placés (Q-4, Q-10) |
| `render-graph.md` | réutilisation | grain par sous-graphe avec empreinte des déclarations (Q-1, Q-2), mesuré par B-GPU-9 |
| `shaders-et-pipelines.md` | chaîne et cache | inventaire propre, trois exports, pipelines en morceaux, pipeline souple de Metal 4, politique du pipeline imprévu (réponse à Q-2) |
| `presentation.md` | présentation hybride | lire quel GPU possède l'écran ; coût de la copie de présentation en marqueur de latence |
| `docs/specs/P2/000-chantier/P2-gpu-et-presentation.md` | « Machine de référence » | corriger : Metal 4 n'est pas « annoncé », il est la principale voie ; ajouter les bancs B-GPU-* |
| `docs/specs/000-etudes/010-gpu/etude-reference.md` | exigences | ajouter une exigence « structures d'accélération » et une exigence « ressources partagées entre devices » (les specs décrivent de l'app de référence : l'ajout se fait côté design) |

---

## 5. Où le reste se range dans le plan, chantier par chantier

- **P2.** Tout ce qui précède : `gpu.md`, `render-graph.md`, `shaders-et-pipelines.md`, `presentation.md`. Les trois backends sont écrits ; Vulkan et D3D12 sont vérifiés
  par des pilotes logiciels en CI (DEC-148), ce qui ne dit rien de leur vitesse. La liste des chemins conçus sans être mesurés est dans le rapport.
- **P3.** Mesh shaders contre calcul indirect (B1 de l'étude du rendu) ; fusion à tuiles sur les passes du renderer ; premier usage des commandes
  générées par le GPU pour le tri des objets.
- **P3c.** Capacités de rayons lues ; passes de lumière qui profitent de l'asynchrone ; structures d'accélération en repli logiciel.
- **P8.** Rechargement à chaud avec objets de shader ; visionneur des rapports de plantage ; liste des GPU dans l'éditeur.
- **P8b.** Chaîne WebGPU : à traiter dans l'étude de l'export web.
- **P10.** Rayons matériels, réordonnancement, micro-cartes d'opacité, second GPU en production, graphes de travail.
- **Études voisines.** `etude-affichage-latence.md` (présentation hybride, CASO, régularité), `etude-ombres.md` et `etude-image-temporelle.md` (usage du second GPU pour les images intermédiaires).

---

## 6. Les bancs de préparation à écrire (sur la machine de mesure du moment, avec tableau des autres machines à venir)

Tous se lancent un à la fois, sur le M2 Max ; ceux qui demandent un autre matériel sont écrits et bloqués (DEC-142).

| Banc | Mesure | Décide | Matériel |
|------|--------|--------|----------|
| B-GPU-1 liaison | coût de mise à jour du tas, d'ajout et retrait de résidence, de lecture par indice, selon le nombre de ressources | R1 ; Q-4, Q-11, Q-12 de `rhi.md` | M2 Max ; D3D12 et Vulkan à venir |
| B-GPU-2 barrières | placement des barrières (aucune, par passe, par ressource) sur chaînes de passes indépendantes et dépendantes, au sens de Blade | R2 | M2 Max (Metal : suivi du pilote activé) ; autres à venir |
| B-GPU-3 asynchrone | paires de passes (bande passante contre calcul), deux files de Metal 4, gain ou perte | R3 ; Q-9 | M2 Max |
| B-GPU-4 tuiles | passes fusionnées avec attachements sans mémoire contre passes séparées | R4 ; T-GPU-8 ; C-10 | M2 Max |
| B-GPU-5 alias | tas placés avec alias contre ressources dédiées : mémoire, temps de création, coût de barrière d'alias | R4 ; Q-4, Q-10 | M2 Max |
| B-GPU-6 pilotage GPU | dessin indirect, tampon de commandes indirect encodé par le GPU, par lot de 1 000 à 1 000 000 d'objets ; sur D3D12 les graphes de travail si possible | R5 | M2 Max (Metal), autres bloqués |
| B-GPU-7 pipelines | temps de création Metal 4 (compilateur explicite), chargement d'archive, pipeline souple contre pipelines spécialisés, concurrence du sérialiseur | R7 ; C-3 | M2 Max |
| B-GPU-8 shaders | même shader en Slang vers MSL contre MSL écrit à la main : temps de compilation, instructions, vitesse ; couverture de Rust-GPU | R7 ; R-20 | M2 Max |
| B-GPU-9 graphe immobile | coût processeur du graphe gardé contre reconstruit, scène immobile | R4 ; C-5 | M2 Max |
| B-GPU-10 second GPU | bande passante et latence d'une copie entre deux devices ; gain d'un déchargement | R8 | **bloqué** : exige deux GPU |
| B-GPU-11 plantage | coût du tampon de marqueurs ; validation de shaders ; rapport sur un plantage provoqué | R9 | M2 Max |
| B-GPU-12 rayons | intersection en calcul sur Apple8 ; unité dédiée sur Apple9 ; repli P3c | R10 | M2 Max ; M3 et après bloqué |

---

## 7. Questions pour le mainteneur (recommandation en premier)

1. **Plancher des API.** Quelle version minimale par API ?
   *Recommandation* : D3D12 avec modèle de shader 6.6, Vulkan 1.3 avec chaîne de repli (tas de descripteurs, tampon de descripteurs, indexation), Metal 4 principal avec chemin Metal 3 écrit. Autres choix : Vulkan 1.4 obligatoire (perd du matériel), ou un plancher plus bas (plus de chemins).
2. **Le tas de descripteurs de Vulkan est-il le chemin principal alors qu'il n'est encore qu'EXT et peu présent ?**
   *Recommandation* : oui comme tête de chaîne, avec le tampon de descripteurs en repli, parce que la forme est celle de D3D12 et que la proposition dit viser le noyau. Autre choix : tampon de descripteurs d'abord, plus de pilotes aujourd'hui.
3. **Second GPU.** Quelle portée en P2 ?
   *Recommandation* : API prête (ressources et compteurs entre devices), un seul usage écrit (calcul peu couplé), module éteint, pas d'AFR. Autres choix : rien avant P10 (risque de refaire l'API) ou répartition par régions d'image dès P2 (coût élevé sans machine pour la mesurer).
4. **Graphes de travail.** Les écrire dès P2 ?
   *Recommandation* : oui, comme module optionnel D3D12, derrière le niveau 1 qui marche partout ; Vulkan AMDX seulement en expérience. Autre choix : attendre une norme multi-constructeurs.
5. **Rust-GPU.** Quelle promesse ?
   *Recommandation* : option admise, vérifiée en CI à vide, aucune promesse avant B-GPU-8. Autre choix : le retirer du brief P2 (risque R-20).
6. **Le convertisseur de shaders d'Apple et les bibliothèques DXIL de Microsoft** sont-ils admis comme outils de compilation, à côté du moteur, sans entrer dans le jeu livré ?
   *Recommandation* : oui comme outils de build, après lecture de leurs licences ; jamais dans le jeu livré. Autre choix : se limiter à Slang seul, avec le risque Metal.
7. **Rapports de plantage.** Envoyés à quelqu'un ?
   *Recommandation* : écrits en local seulement, partageables par commande, rien envoyé sans accord explicite du joueur.

---

## 8. Ce qui reste un pari

- Gain réel de l'asynchrone sur Apple (aucun chiffre trouvé) ; gain de la fusion de passes sur Apple (aucun chiffre Apple trouvé, mais forte inférence).
- Qualité du code Metal généré par Slang (« expérimental ») ; stabilité du compilateur Metal 4 sous plusieurs threads.
- Utilité d'un second GPU : tout dépend du bus et du travail choisi.
- Mesh shaders contre calcul : les sources vont de 1,3 fois (NVIDIA, Lucy, RTX 3090) à une perte, selon la charge.
- Disponibilité réelle d'Advanced Shader Delivery hors Xbox App.

---

## 9. Ce qui n'est pas vérifié

- **Recherches échouées par épuisement du budget web** : convertisseur DXIL vers Metal d'Apple (existence connue de mémoire, licence inconnue) ; `VK_KHR_pipeline_binary` ; déchargement sur un second
  GPU (mesures récentes, cadence d'images, bande passante) ; état 2026 des graphes de travail dans Vulkan et de leurs nœuds de mesh en D3D12 « retail » ; brevets (2.13).
- **Licences non lues** : ash, objc2-metal, windows-rs, Rust-GPU, Granite, Naga, SPIRV-Cross, bibliothèques DXC de Microsoft. Aucune ne doit entrer avant lecture de sa licence contre `deny.toml` (DEC-061).
- **Chiffres de seconde main** : +39 % des graphes de travail (presse, méthode non vue) ; 95 % du temps de chargement avec ASD sur Forza Horizon 6 (presse) ; « le M4 double les rayons du M3 »
  (site secondaire) ; 20,7 contre 7,4 milliards de triangles par seconde (via un blog, matériel non lu) ; CASO 16 % et 27 % (via un site japonais, chiffres du constructeur).
- **Étude Blade** : date de juillet 2026, page lue **tronquée** (46 731 caractères non lus), auteurs non nommés, charges synthétiques ; pas relue par des pairs à ma connaissance.
- **Disponibilité** : tas de descripteurs sur les pilotes AMD, Intel, Mali, Adreno ; mesh shaders sur Mali ; profil de base d'Android ; SDK d'agilité 1.619 et SM 6.9 (une seule source secondaire) ; support de DXR 1.2 par AMD, Intel et Qualcomm.
- **Apple** : pas de page lue sur le fonctionnement de la mémoire « sans mémoire » sur Metal 4 dans ce tour ; pas de mesure de coût de l'ensemble de résidence ; un seul GPU sur Apple Silicon, y compris les
  puces multi-puces (de mémoire, non vérifié) ; plantage du sérialiseur de Metal 4 rapporté sur macOS 27.2 bêta.
- **PlayStation** : rien de public ; tout est à lire dans le kit du constructeur.
- **D3D12** : les fences comme compteurs, ExecuteIndirect et SM 6.6 sont connus de mémoire dans cette étude hors de la proposition Vulkan.
- **Moteurs concurrents** : aucune revue exhaustive de ce que font d'autres moteurs (au-delà de l'app de référence, de Granite, de Blade et de wgpu).

---

## Sources (consultées le 18 novembre 2026, sauf mention)

- Phoronix, « Vulkan 1.4.340 Released With Descriptor Heap & Other New Extensions », 23 janv. 2026 ; Phoronix, « Mesa 26.1 RADV merges descriptor heap » ; GamingOnLinux, janv. 2026.
- Khronos, « Simplifying Vulkan one subsystem at a time » (5 févr. 2026) ; Khronos, « Vulkan introduces Roadmap 2026 and new descriptor heap extension » ; Phoronix, « Vulkan Roadmap 2026 Milestone ».
- docs.vulkan.org : proposals `VK_EXT_descriptor_heap`, `VK_EXT_shader_object`, `VK_EXT_device_generated_commands`, `VK_EXT_device_fault`, `VK_AMDX_shader_enqueue`, `VK_EXT_ray_tracing_invocation_reorder` ; guides « Tile Based Rendering Best Practices », « Device Groups », « External Memory and Synchronization » ; tutoriels « Timeline Semaphores », « Crash Handling ».
- Apple : WWDC25 session 205 « Discover Metal 4 » ; documentation « Understanding the Metal 4 core API », « Resource synchronization », « Using the Metal 4 compilation API », `MTL4Archive`, `MTL4PipelineDataSetSerializer`, « Indirect command encoding », « Multi-GPU systems », `MTLDevice.peerGroupID` ; WWDC20 session 10616 ; page « Support for Metal on Apple devices » ; fils du forum développeurs 844755 et 856142.
- Microsoft : blog Xbox Game Dev, « GDC 2026: Advanced Shader Delivery on Windows » (12 mars 2026) ; docs D3D12 « Multi-engine », « Shared heaps », « Supporting CASO » ; spécification D3D12 Enhanced Barriers ; DirectX Developer Blog, « Announcing DXR 1.2 … GDC 2025 ».
- AMD GPUOpen : « GPU Work Graphs mesh nodes in Microsoft DirectX 12 » (juillet 2024, mis à jour 24 nov. 2025) ; « GPU Work Graphs in Vulkan » ; GDC 2017 « Asynchronous Compute Deep Dive » ; « Maxing out GPU usage in nBodyGravity » ; Radeon GPU Detective 1.1.
- NVIDIA : diapositives GDC 2019 « Nsight GPU Trace » (L. Bavoil) ; blogs « New Vulkan device generated commands », « Using mesh shaders for professional graphics » ; Nsight Aftermath SDK.
- « Global Pass Barriers Without Per-Resource RHI Tracking: A Cross-Vendor Study with Blade », juillet 2026, huggingface.co/papers/2607.26506.
- Arm : diapositives GDC 2020 (zeux.io/data/gdc2020_arm.pdf) ; blog « Diagnosing VK_ERROR_DEVICE_LOST on Mali GPUs » ; Newsroom (Mali G1-Ultra, G2-Ultra NX) ; Vulkanised 2026 « Mobile Ray Tracing Demystified ».
- Khronos, présentation « Slang in action » (2026) ; communiqué Slang (nov. 2024) ; dépôt Slang (licence) ; docs.rs `shader-slang`.
- Rust GPU : dépôt, blog (avril 2025), PenguinPulse (avril 2026).
- Tom's Hardware, Neowin, PC Gamer, 3dtested sur DXR 1.2 ; Intel, « Multi-Adapter with Integrated and Discrete GPUs » (GDC 2020) ; Tom's Hardware (Intel HD 530 + RX 480) ; pc.watch.impress.co.jp (CASO) ; planet.kde.org (31 juill. 2026).
- JCGT 12(2), 2023 (mesh shaders) ; blog johannesugb.github.io ; Jon Peddie Research / UL (3DMark mesh shader) ; Qualcomm « Adreno GPU on Mobile: Best Practices » ; Phoronix « Mesa 26.2 ».
- Granite (dépôt de H.-K. Arntzen) ; Vulkanised 2026 (diapositives sur un render graph) ; GamingOnLinux (Fossilize, 2020) ; thèse sur les barrières renforcées (uppsatser.se) ; PCPer (Time Spy, 2016, et limites multi-GPU Vulkan, 2017).
- Dépôt : `docs/specs/000-etudes/010-gpu/etude-reference.md`, `shaders-et-pipelines.md`, `render-graph.md`, `docs/specs/P2/000-chantier/P2-gpu-et-presentation.md`, `docs/regles/03-techniques-de-pointe.md`, `docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/etude-rendu.md`, `docs/specs/000-etudes/suivi/decisions.md` (DEC-140 à DEC-150).
