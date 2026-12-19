# Étude de recherche — Cheveux et poils : l'état de l'art 2024-2026

| | |
|---|---|
| **Date** | 2026-12-19 |
| **Sujet** | rendu des brins par logiciel, niveau de détail continu, cartes générées, simulation sur la carte, éclairage des fibres, ombre propre, fourrure, rayons, brevets |
| **Entrées** | étude d'Unreal `001` (ce dossier) ; étude des matières `015/007` §2.7 ; étude des brevets `015/003` §5.5 ; étude des ombres `025/003` §2.8 ; brief `P3/000/004-chantier-personnages.md` |
| **Méthode** | recherche sur internet le 2026-12-19 (DEC-313) ; chaque fait porte sa source ; **source** = lu ; **inférence** = déduit par nous ; **non vérifié** = pas lu |

## 1. Résumé

1. **Rastériser les brins en calcul est la norme des moteurs haut de gamme.** Deux voies publiées
   tiennent : trois couches de 64 bits plus une couverture (MachineGames, 2025), ou un seul
   échantillon par pixel, rendu différé, puis un filtre de reconstruction (Lipp et coll., 2026).
   La seconde est quatre fois plus rapide que la voie à mesh shaders, à qualité proche de 4× MSAA.
2. **Le niveau de détail continu par suppression aléatoire de brins** et épaississement des
   restants est la méthode commune. Lipp et coll. ajoutent une correction de profondeur pour les
   ombres. Huang et coll. (EGSR 2025) remplacent des grappes par des brins épais elliptiques : jusqu'à
   13 fois plus rapide.
3. **La simulation des guides sur la carte** a changé en 2024-2025 : les tiges de Cosserat stables
   (Hsu et coll., SIGGRAPH 2025) simulent 1,46 million de sommets en 7 ms sur une RTX 3090.
   L'interpolation guidée par la physique (Hsu et coll., SIGGRAPH 2024) corrige les brins rendus
   pour environ 20 % de plus que l'interpolation linéaire.
4. **Les cartes se génèrent automatiquement** par rendu différentiable (Zheng et coll., 2025), avec
   des transitions de niveau par textures partagées.
5. **Les rayons sur brins** ont une primitive matérielle chez un fabricant (sphères balayées, 2025)
   et des courbes dans l'API d'Apple (2023). Ailleurs, des boîtes par segment.
6. **Brevets.** Un brevet actif d'Electronic Arts (US 11,551,387 B2, jusqu'au 2041-09-10) couvre une
   rastérisation de cheveux par tuiles et grappes de profondeur. Les « hair meshes » de Yuksel sont
   protégés. Notre voie s'écarte des deux (§9).

## 2. Rendu des brins par logiciel

### 2.1 MachineGames, *Indiana Jones et le Cercle ancien* (SIGGRAPH 2025, Vulkanised 2026)

- Tous les cheveux et poils de visage en brins, sans repli à cartes ; environ 2 ms au pire sur
  console à 60 images par seconde (détail : étude `015/007` §2.7). **source**
- Rastériseur logiciel **conservateur** ; il garde les **trois fragments de cheveux les plus
  proches** par pixel ; niveau de détail de 65 000 à 32 000 brins avec brins épaissis. **source**
- Opacité profonde écartée ; ombre propre **cuite hors ligne** ; ombre sur la peau par un volume
  de densité de 48³ ; ombre sur le décor par maillage proxy. **source** (étude `025/003` §2.8)
- Poils d'animaux : « pas un succès complet ». **source**

Sources : [diapositives SIGGRAPH 2025](https://www.advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20(Post-Conference).pdf) ;
[Vulkanised 2026, Kulikov et Choi](https://vulkan.org/user/pages/09.events/vulkanised-2026/1145-Jiho-Choi-NVIDIA%201.pdf).

### 2.2 Lipp, Jarabo, Wimmer, Bode (PACMCGIT vol. 9 n° 4, I3D 2026)

« High-Performance Real-Time Implicit Strand-Based Hair Rendering via Software Rasterization ».
DOI 10.1145/3820015 ; arXiv 2607.04230. **source**

| Fait | Valeur |
|---|---|
| machine | RTX 5080, 1920×1080, 127 000 brins |
| rastériseur logiciel, 1 échantillon, sans niveau | 3,1 ms contre 13,6 ms pour la voie à mesh shaders |
| avec filtre de reconstruction, loin | 4,5 ms (contention des atomiques) ; avec niveau de détail : **0,4 ms** (127 000 → 21 000 brins) |
| proche et mi-distance, niveau de détail actif | 12 % et 28 % de gain |
| qualité | filtre : détail proche de MSAA 4 à 8 pour un coût proche de MSAA 2 |
| matériel demandé | calcul avec lancement indirect ; **atomique min sur 64 bits** (24 bits de profondeur) ; repli par tampon si l'image ne porte pas les atomiques |
| niveau de détail | pré-passe en calcul, un fil par faisceau ; nombre de brins par faisceau selon l'empreinte à l'écran, décalage aléatoire par faisceau pour adoucir les transitions |
| ombre et niveau | la suppression de brins rend la carte d'ombre « vieille » ; correction : rapprocher les brins selon la part supprimée |

Leçon pour nous : un seul échantillon, un filtre et un niveau de détail en calcul pur battent les
voies à mesh shaders. Le papier part des « hair meshes » (brins générés) ; la rastérisation et le
filtre valent aussi pour des brins explicites. **inférence**

Sources : [arXiv 2607.04230](https://arxiv.org/abs/2607.04230) ;
[version HTML](https://arxiv.org/html/2607.04230v1) ;
[page TU Wien](https://www.cg.tuwien.ac.at/research/publications/2026/LIPP-2026-HAIR/).

### 2.3 Bhokare, Montalvo, Diaz, Yuksel (SIGGRAPH 2024)

« Real-Time Hair Rendering with Hair Meshes » : 100 personnages de 100 000 brins chacun en environ
2 ms sur une RTX 4090 avec 8× MSAA ; 1,7 Mo pour les 100 modèles. **source** La page dit les
« hair meshes » **protégés par brevets** ; toute utilisation commerciale passe par l'auteur.
**source** Rejeté comme représentation (§9) ; retenu comme chiffre à battre.
Source : [page du projet](https://cemyuksel.com/research/hairmesh_rendering/).

### 2.4 Frostbite (Tafuri, 2019)

Rastériseur logiciel de brins, opacité profonde et transmittance en couches ; 10 000 brins longs :
4,5 ms de rendu sur PS4 en 900p. **source** (étude `025/003` §2.8)
Source : [présentation 2019](https://www.advances.realtimerendering.com/s2019/hair_presentation_final.pdf).

## 3. Niveau de détail

| Méthode | Gain publié | Retenue ? |
|---|---|---|
| suppression aléatoire de brins et épaississement (Cook et coll. 2007 ; Lipp 2026) | 4,5 → 0,4 ms au loin | **oui**, défaut |
| brins épais elliptiques par grappe, avec un modèle de diffusion propre (Huang et coll., EGSR 2025, CGF 44) | jusqu'à 13× | **option à mesurer** : demande une cuisson de grappes et un modèle de lumière à part |
| réduction de points par seuil d'angle | courant | **oui**, à la cuisson |
| cartes puis maillage au très loin | courant | **oui**, repli de distance |

Sources : [Huang et coll., arXiv 2405.10565](https://arxiv.org/abs/2405.10565) ;
[PDF EGSR 2025](https://sites.cs.ucsb.edu/~lingqi/publications/paper_egsr25_hairlod.pdf).

## 4. Cartes générées

Zheng, Huang, Su et coll. (2025), « Auto Hair Card Extraction for Smooth Hair with Differentiable
Rendering » : groupement des brins en cartes, projection en splines 2D dans la texture, optimisation
en deux étages, cartes croisées et calotte pour les cheveux courts ou crépus, **transitions de
niveau par textures partagées**. **source** Leçon : le générateur peut vivre dans la cuisson, sans
bibliothèque d'apprentissage ; une optimisation par gradient s'écrit en Rust. **inférence**
Source : [arXiv 2505.18805](https://arxiv.org/abs/2505.18805).

## 5. Simulation

| Méthode | Fait publié | Retenue ? |
|---|---|---|
| **Tiges de Cosserat stables** (Hsu, Wang, Wu, Yuksel, SIGGRAPH 2025) | optimisation séparée des positions et des rotations ; mise à jour d'orientation fermée par Gauss-Seidel ; stable à grand pas ; 1 464 704 sommets en 7 ms sur RTX 3090 ; « plus rapide de plusieurs ordres » que XPBD et les tiges élastiques discrètes | **oui**, solveur des guides |
| **Interpolation guidée par la physique** (Hsu et coll., SIGGRAPH 2024, TOG 43-4) | 106 000 brins pour 128 guides : 0,34 ms contre 0,28 ms en interpolation linéaire | **oui**, niveau `haut` et au-dessus |
| Masse-ressort augmenté (Amador Herrera et coll., arXiv 2412.17144, 2024) | ressorts plus une forme de repos fantôme ; brins denses en temps réel | non : moins stable en raideur que Cosserat stable **inférence** |
| ADMM sur tiges élastiques (Daviet, NVIDIA, SIGGRAPH 2023) | milliers de tiges avec frottement de Coulomb | non : solveur global plus lourd |
| Réseaux appris (Neuralocks, Meta, arXiv 2507.05191 ; Quaffure, arXiv 2412.10061) | rapides par coiffure entraînée | non : demandent un entraînement par coiffure ; contraire à « cuisson reproductible » |
| XPBD par système de particules (Unreal) | voir `001` | non |

Collisions avec soi-même : grille de vitesse et viscosité (méthode classique). Collisions avec le
monde : liste des collisionneurs d'effets de `027` §3.17. Vent : champ météo de `024`.
Sources : [Stable Cosserat Rods](https://graphics.cs.utah.edu/research/projects/stable-cosserat-rods/) ;
[Physically Guided Hair Interpolation](https://graphics.cs.utah.edu/research/projects/physically-guided-hair-interpolation/) ;
[AMS](https://arxiv.org/abs/2412.17144) ; [ADMM](https://research.nvidia.com/labs/prl/admm_hair/) ;
[Neuralocks](https://arxiv.org/abs/2507.05191) ; [Quaffure](https://arxiv.org/html/2412.10061v2).

## 6. Éclairage des fibres et ombre propre

- Modèles d'origine : Marschner et coll. 2003 (R, TT, TRT) ; d'Eon et coll. 2011 (conserve
  l'énergie) ; Chiang, Bitterli, Tappan, Burley 2016 (rugosité azimutale logistique, un lobe pour
  les ordres élevés). **source** (étude `015/007` §2.7)
- Diffusion multiple : diffusion double de Zinke et coll. 2008 ; Huang et coll. 2025 la corrigent
  (énergies des lobes redistribuées, série de chemins en plus). Un papier de CGF 42-4 dit que la
  diffusion double rend mal les cheveux clairs. **source**
- L'approximation temps réel d'Unreal (Karis 2016) **ne s'écrit pas** chez nous (DEC-071).
- Ombre propre : visibilité cuite par sommet (MachineGames) ; volume de densité ; opacité profonde
  en cinématique (T-RND-38, étude des ombres). Correction de profondeur sous niveau de détail
  (Lipp 2026). **source**

Sources : [d'Eon 2011](https://diglib.eg.org/bitstreams/8a98b91f-3616-4330-93ef-a9e81a815fd1/download) ;
[Zinke 2008](https://history.siggraph.org/?p=76443) ;
[CGF 42-4](https://diglib.eg.org/bitstream/handle/10.1111/cgf14895/v42i4_15_14895.pdf).

## 7. Fourrure

- Coques et ailerons (Lengyel, Praun, Finkelstein, Hoppe, 2001) : peu coûteux de loin ; trous aux
  angles rasants ; surdessin si beaucoup de couches. **source**
- Brins de fourrure simulés : 130 000 brins en temps réel (AMD, GDC 2014). **source**
- MachineGames : brins sur animaux « pas un succès complet ». **source**
- Notre voie : poils courts **générés à la cuisson** depuis une carte de densité et de direction,
  rendus par le même rastériseur avec un niveau de détail plus fort ; coques au très loin.
  **inférence**, à mesurer.

Sources : [Lengyel 2001](https://hhoppe.com/proj/fur/) ;
[AMD GDC 2014](https://fr.slideshare.net/DevCentralAMD/grass-fur-and-all-things-hairy-amd-at-gdc14).

## 8. Rayons

| Plateforme | Primitive | Source |
|---|---|---|
| NVIDIA série 50, Vulkan | sphères balayées linéaires (`VK_NV_ray_tracing_linear_swept_spheres`) | [registre Vulkan](https://docs.vulkan.org/refpages/latest/refpages/source/VK_NV_ray_tracing_linear_swept_spheres.html) |
| NVIDIA, D3D12 | même primitive par la bibliothèque du fabricant | [NVAPI](https://docs.nvidia.com/nvapi/struct__NVAPI__D3D12__RAYTRACING__GEOMETRY__LSS__DESC.html) |
| Apple (Metal) | courbes (Bézier, Catmull-Rom, B-spline, linéaire), courbes plates pour le loin | [WWDC23 10128](https://developer.apple.com/videos/play/wwdc2023/10128/) |
| autres | boîtes par segment et intersection écrite | **inférence** |

Gain publié avec sphères balayées : rayon primaire des cheveux 1,71 → 0,7 ms, construction de
l'arbre 2,03 → 1,23 ms, mémoire 155 → 43 Mo (RTX 5080, 1440p). **source** (étude `015/007` §2.7)

## 9. Brevets lus et voie prise

| Brevet | Revendication 1, en résumé | État | Notre voie |
|---|---|---|---|
| **US 11,551,387 B2** (Electronic Arts, « Systems and methods for hair rasterization », priorité 2020-09-16) | éliminer les segments cachés par l'opaque ; classer les segments en seaux par tuile ; **classer chaque seau en grappes par profondeur** ; rastériser **la grappe la plus proche** de chaque tuile en **accumulant couleur et opacité** ; assembler les tuiles en une **couche de cheveux posée sur l'image** | actif ; échéance prévue 2041-09-10 ; aussi en Corée et en Chine | **aucune grappe par profondeur dans une tuile, aucune couleur accumulée pendant la rastérisation** : la rastérisation écrit seulement profondeur et identité de segment (atomique min), l'ombrage est différé, la composition passe par l'image des surfaces de `015`. Le conseil relit avant le lot (DEC-332) |
| « hair meshes » (Yuksel, brevets américains et internationaux, numéros non lus) | représentation par cage et opérateurs de coiffure | annoncés actifs | **pas de cage** : nos brins sont explicites, cuits depuis les courbes importées |
| modèles de fibres de Disney (Chiang 2016) | non cherché | **non vérifié** | modèle à nous tiré de Marschner et d'Eon ; le conseil relit (`015/003` §5.5) |

Sources : [Google Patents US11551387B2](https://patents.google.com/patent/US11551387B2/en) ;
[page des hair meshes](https://cemyuksel.com/research/hairmesh_rendering/).

## 10. Licences

Aucune dépendance tierce n'est proposée. Les articles se lisent, rien ne se lie. Le lecteur Alembic
est celui de `018` (notre code).

## 11. Recommandations pour la spec

| # | Recommandation | Gain attendu | Banc |
|---|---|---|---|
| R1 | Rastériseur de brins en calcul, différé : atomique min 64 bits (profondeur et identité), un échantillon, filtre de reconstruction ; trois couches au niveau `haut` et au-dessus | ≥ 4× face à une voie matérielle à échantillons multiples | `bench/cheveux-rasterisation` |
| R2 | Repli sans atomiques 64 bits : 32 bits à profondeur réduite par tuile ; puis lignes matérielles | fonction présente partout (DEC-142) | même banc, chemin forcé |
| R3 | Niveau de détail continu par suppression aléatoire, épaisseur compensée, correction de profondeur d'ombre ; cartes puis maillage au très loin | 10× au loin | `bench/cheveux-niveaux` |
| R4 | Cartes générées à la cuisson par optimisation à nous, reproductibles | aucun outil externe | `bench/cheveux-cartes` |
| R5 | Guides par tiges de Cosserat stables sur la carte ; interpolation guidée par la physique | stabilité à grand pas | `bench/cheveux-simulation` |
| R6 | Modèle de fibre à nous ; diffusion multiple par table cuite | C-11 face à la référence | `bench/cheveux-lumiere` |
| R7 | Ombre propre cuite plus volume de densité ; opacité profonde au niveau sans plafond | coût indépendant du nombre de lumières | `bench/cheveux-ombres` (B-om-8) |
| R8 | Fourrure : poils courts générés à la cuisson, même rastériseur ; coques au très loin | animal entier en brins | `bench/cheveux-fourrure` |
| R9 | Rayons : sphères balayées, courbes de Metal, boîtes ailleurs | rayon primaire 2× plus vite là où porté | `bench/cheveux-rayons` (P10) |
