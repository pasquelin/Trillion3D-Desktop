# Étude de recherche : l'herbe en temps réel et en cinéma — partie 3/3
Index : [etude-herbe.md](007-etudes-etude-herbe.md)

## 6. Ce que l'interface de l'éditeur doit offrir pour l'herbe

### 6.1 Ce que font les autres (état de l'art de l'outil)

| Outil | Ce qu'il offre | Source | Limite relevée |
|---|---|---|---|
| L'app de référence, herbe de paysage | une variété d'herbe liée à une couche peinte ; densité, distances de coupe, échelle, boîtes d'exclusion | spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` | placement par le processeur, retard, pas de vue de coût dédiée (inférence) |
| L'app de référence, mode Foliage | peinture à la main, règles de pente, d'altitude, de couche, de collision, remplissage | spec | un composant par type et par cellule (TVG, spec) |
| Le PCG de l'app de référence | graphe de nœuds ; exécution GPU en bêta ; édition manuelle non destructive en 5.8 | doc PCG GPU ; annonce 5.8 | instances GPU sans collision, rayons, HLOD |
| Unity, détails du terrain | pinceau de détail, maillage instancié ou texture d'herbe (billboard), densité, bruit, variation de couleur, trous | doc Unity 6.3 | lots de 1 023 ; instancié : ni sondes ni cartes de lumière ; pas de budget affiché |
| Vegetation Studio Pro (Unity) | biomes, règles d'apparition, masques par texture ou polygone, paquets de végétation réutilisables | page forum Unity, fiche d'asset (rapporté) | outil tiers payant |
| Houdini | biomes (température, précipitations, sol), scatter, instances à la demande du rendu, PointInstancer USD | docs SideFX, NVIDIA Learn OpenUSD | aucun temps réel |

Constat (**inférence**) : aucun de ces outils ne montre **le coût de l'herbe en direct à côté de l'endroit où on la peint**, ni ne propose un **profil jeu / cinéma** d'un clic, ni ne traite la peinture, l'aperçu des niveaux de détail et les réglages du vent dans un même panneau.

### 6.2 Ce que l'interface doit offrir (une « interface enrichie »)

Tout est un **composant** (DEC-265) : champs, curseurs, listes, onglets sont ceux de l'interface commune, jamais dessinés à la main. Tout réglage vient du schéma (REG-9) ; toute action est une commande (règle 3). Ce qui suit est la demande à l'éditeur (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, P3/P6) :

1. **Espèces mêlées** : une liste d'espèces (herbe haute, herbe courte, fleurs, trèfle, mousse, buissons bas) avec, par espèce : hauteur, largeur, courbure, raideur, couleurs racine/pointe, variation, force de touffe, **poids par couche de terrain** (une espèce peut vivre sur plusieurs couches avec des poids), pente et altitude permises, résistance au vent, sensibilité aux pas, **réponse à la coupe**. Plusieurs espèces sur un même sol ; l'ordre de préséance est un réglage visible. Une « palette » d'espèces préconfigurées par biome.
2. **Peinture de densité** : pinceau (taille, dureté, force) avec **aperçu GPU immédiat** ; effacer, lisser, remplir par règle ; peinture **non destructive** par couches (comme les couches de terrain, `etude-editeur.md`, T-EDI-23) ; boîtes et volumes d'exclusion ; annulation par différences de tuiles (T-EDI-4). Une retouche ne recalcule que la tuile touchée (D10).
3. **Aperçu des niveaux de détail** : vue de diagnostic colorée des bandes (brins pleins, brins fins, touffes, sol coloré) ; nombre de brins par mètre carré ; carte des **brins écartés** (hors champ, occlusion, orientation) ; vue du **surdessin** ; vue des couches d'ombre (dynamique, figée, contact). Un curseur « caméra virtuelle » pour voir ce qu'une autre distance donnerait sans bouger la caméra.
4. **Réglages du vent** : direction, force, rafales (fréquence, durée), échelle du bruit, sources locales (tourbillon, souffle) posées dans la scène ; **flèches de champ de vent dans la vue 3D** ; un bouton « figer le vent » ; le vent est celui du monde, partagé avec les arbres, les particules, l'audio (EX-14).
5. **Profils jeu et cinéma** : un sélecteur (`fast`, `game`, `high`, `cinema_live`, `cinema_frame`, `custom`) **par plateforme** ; la comparaison **avant/après** (deux profils côte à côte, curseur de séparation), avec le coût de chacun ; un résumé « ce que ce profil change » (portée, densité, segments, ombres, indirect).
6. **Panneau de mesure du coût en direct** : temps GPU **par étage** (tri, semis, compaction, dessin, ombres, éclairage), brins générés / gardés / dessinés par niveau, appels de dessin, mémoire, pages d'ombre invalidées, **barre de budget** (vert, orange, rouge) face au budget du profil, historique sur quelques secondes, export JSON. Il se lit par commande (C-8) et s'exporte avec les bancs.
7. **Régulation** : l'interrupteur « tenir le budget » (densité qui baisse en douceur) avec un témoin visible quand il agit ; avertissement quand le plafond de brins est atteint.
8. **Interaction et coupe à l'essai** : un « pousseur » de test qu'on promène dans la vue pour voir couchage, relevé, coupe et repousse ; réglage du relevé en secondes ; indication du coût ; choix du champ de déformation : plan 2D (défaut) ou **volume** (créatures hautes, effets ; piste de la conférence ARK de 2024, 2.20).
9. **Simuler une autre machine** : bascule « comme sur un GPU intégré / une console portable » (chemin C) pour voir le résultat sur le bas de gamme sans le posséder (DEC-148).
10. **Photo et cinéma** : bouton « image de référence » (accumulation d'images, flou de mouvement), utilisé aussi par les bancs C-11.
11. **Aide intégrée** : chaque réglage porte sa description et son unité (schéma) ; pas de formulaire écrit à la main.

**Comment faire mieux** (**inférence**) : (a) le coût **dans le même panneau** que la peinture ; (b) un **budget** qui s'applique, pas seulement s'affiche ; (c) des **profils** qui changent aussi l'éclairage et les ombres, pas seulement la densité (l'app de référence ne change que la densité par `densityScale` : **source**, lecture du source par la session de l'audit) ; (d) un aperçu **fidèle** : ce qu'on voit dans l'éditeur est le chemin du jeu, pas une approximation ; (e) l'éditeur suit chaque nouveau réglage du moteur (essai qui le garde).

## 7. Les mesures

### 7.1 Protocole (un seul banc à la fois ; plein écran ; machine, commande et commit publiés)

- **Trois régimes**, chacun 10 tours pour lisser le bruit : **caméra fixe** (D16, C-5), **en marche** (≈ 2 m/s), **très vite** (véhicule, ≈ 30 m/s, et rotation brusque de la caméra).
- **Une mire dédiée** `herbe` : une prairie à graine fixée, un nombre de brins connu, trois zones (proche, moyenne, lointaine), un champ de contre-jour, une zone avec pousseur, un champ de vent réglable ; plus une scène de monde ouvert complète (`cmp-*`).
- **Résolutions** : plein écran de l'écran du mainteneur et une résolution plus basse (les fragments comptent).
- **Mesures** : temps GPU par étage (requêtes de temps), temps d'image moyen et 1 % le plus lent, brins générés / gardés / dessinés, taux de rejet de chaque test, surdessin, mémoire, consommation si lisible ; **stabilité** : écart d'image à image sur une séquence rejouée (scintillement) ; **écart à la référence** : image accumulée (64 images ou plus) du même moteur, puis, pour C-11, la référence hors temps réel de l'app de référence (DEC-075).
- **Face à l'app de référence** (DEC-069, C-10, C-11) : même scène (même terrain, même couche, même densité visuelle), **trois configurations de l'app de référence** : herbe de paysage par défaut, PCG sur GPU, et, séparément, le feuillage de la géométrie virtualisée de l'app de référence pour les arbres de la scène (jamais pour l'herbe). L'app de référence se lance sur la machine pour comprendre (DEC-068), **jamais pendant un banc**.

### 7.2 Chiffres à battre

**Aucun chiffre publié n'est utilisable comme cible dure** (2.17). Les chiffres à battre sont donc **à mesurer d'abord sur l'app de référence**, sur la même machine, avec la configuration équivalente. Les repères externes (non comparables) : ≈ 83 000 brins pour ≈ 2,5 ms (Ghost of Tsushima, rapporté) ; 250 µs de placement (Horizon, source) ; 0,1 ms pour 100 000 os (vent d'arbres de la géométrie virtualisée de l'app de référence, source). Plancher : strictement plus d'images par seconde que l'app de référence, en moyenne et sur le 1 % le plus lent ; cible : le double (C-10), **lu avec** l'écart à la référence (C-11 : l'image doit être plus proche de la référence et plus stable).

### 7.3 Bancs de préparation à écrire avant de choisir

| Banc | Question | Contrôle |
|---|---|---|
| B-herbe-1 | compute + dessin indirect : temps par étage et brins gardés, trois régimes, avec et sans occlusion | le coût de base et la part rejetée |
| B-herbe-2 | mesh shaders (là où la famille le porte) face à B-herbe-1 | le chemin A vaut-il d'être adopté ? |
| B-herbe-3 | semis emboîté contre LOD par tuile : stabilité d'image à image, coût caméra fixe contre rapide | aucun saut, coût égal |
| B-herbe-4 | élargissement sous le pixel avec probabilité égale à la largeur : couverture, bruit, comportement sous TAA et sous upscaler | la couverture est-elle conservée sans scintillement ? |
| B-herbe-5 | ombres : deux couches contre ombre complète ; coût et invalidations quand le vent bouge ; auto-ombrage décalé | le vent coûte-t-il des images ? |
| B-herbe-6 | transmission : coût du lobe et de l'ombre de transmission ; contre-jour de référence | gain de réalisme par ms |
| B-herbe-7 | interaction : coût du champ à 30 et 120 images/s, relevé identique en secondes | indépendance de la cadence |
| B-herbe-8 | petits triangles sur GPU à tuiles (Apple) : 1, 2, 4 pixels de large ; rastérisation compute des brins sous-pixel avec **minimum atomique 64 bits** (profondeur et identifiant empaquetés ; **disponible en Apple8 sous macOS**, vérifié) | le chemin de base tient-il sur la machine de mesure ? |
| B-herbe-9 | scène immobile (C-5) : herbe active, caméra, vent, pousseurs immobiles | coût ≈ 0 en CPU et GPU |
| B-herbe-10 | cinéma : temps par image, convergence selon le nombre d'images, flou de mouvement ; lancer de rayons sur courbes, BVH partitionné + micromaps, cages de vent (si le matériel existe) | quel nombre d'images donne une image de référence ; quelle structure tient l'herbe animée |
| B-herbe-11 | `cmp-herbe` : face à l'app de référence, trois configurations | C-10 et C-11 |

## 8. Ce que les designs déjà écrits ou à écrire doivent prévoir dès maintenant

- `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` (à écrire, P6) : toute la partie 3 ; section « herbe » ; le module `sward` (DEC-101) ; les replis (3.2) ; le plafond de brins et le régulateur ; les profils et le catalogue de réglages (partie 5) ; les 16 défauts D1 à D16 (D7 : aucun appel par brin ; D4 : listes dimensionnées par `max_blades_per_frame` ; D13 : aucune relecture ; D16 : étages sautés).
- `docs/design/terrain.md` (P6) : hauteurs et normales **lisibles par le GPU en 16 bits ou plus** ; poids de couche **par espèce** lisibles par le GPU ; mipmap du poids maximal par bloc (tri par tuile) ; couleur et normale du sol lisibles pour la racine (équivalent d'une texture virtuelle) ; **retouche sans relecture bloquante**.
- Design du **vent de monde** (EX-14) et de la **liste de pousseurs** lisible par le GPU (personnage, corps physiques, véhicules).
- `ombres-virtuelles` (P3) : les deux couches d'ombre d'herbe, l'invalidation par page, la décision « vent dans l'ombre » quantifiée, l'ombre de transmission (T-RND-38, T-RND-39).
- `renderer-shading-et-eclairage` (P3, P3) : le drapeau « feuille mince », la couleur de transmission en racine carrée, la lumière indirecte prise au sol, les vecteurs de mouvement par brin ; Apple **vérifié** (tableau du 2026-10-23) : pas de dessin de maillage indirect en Apple8 ; atomiques 64 bits min/max en Apple8 sous macOS seulement, jeu complet dès Apple9 : le design doit déclarer les familles exigées pour le chemin A et le rastériseur logiciel.
- `upscaling-temporel` : le masque de géométrie fine et ses entrées par API.
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` : la partie 6.2.
- `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3) : le groupe `foliage` reçoit les profils (partie 5) ; ce que l'export web réduit.

## 9. Où le reste se range dans le plan

| Chantier | Ce qu'il porte |
|---|---|
| **P6** | le design `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md`, le code de `sward`, le banc `bench/herbe` et la mire, l'éditeur de la végétation |
| P3 / P3 | le tampon de surfaces avec drapeau « feuille mince », les ombres d'herbe, l'indirect pris au sol |
| P6 | le vent de monde partagé avec les particules et l'audio ; le champ de déformation lisible par elles |
| P8 | l'export web : chemin B, profil plafonné |
| P10 | le chemin cinéma : lancer de rayons sur courbes, structures par clusters, accumulation ; le rastériseur logiciel sous-pixel si la géométrie virtualisée le partage |
| P6 (usages hors jeu) | l'export USD du semis, le rendu image par image |

## 10. Ce qui n'est pas vérifié

- **RAGE (RDR2, GTA V/VI)** : aucune source technique primaire trouvée (une seule page sur les réglages d'un guide tiers) ; l'affirmation « un masque végétation/peau est rangé dans l'alpha du G-buffer de GTA V » n'a **pas** été confirmée (la page de l'étude citée ne la contient pas) ; les pages de fans sur GTA VI ne sont pas des sources.
- **Zelda Tears of the Kingdom, Frostbite, RE Engine, Call of Duty (IW)** : rien de sérieux trouvé ou cherché ; **Far Cry 5** : seulement le terrain et le vent d'orientation (rapporté). **Snowdrop (Avatar)** : placement automatique et tests de visibilité sur GPU, pas de détail d'herbe (articles de presse et de Massive).
- **Ghost of Tsushima** : les diapositives et la vidéo n'ont pas été lues ; les chiffres (83 000 brins, 2,5 ms, 15 et 7 sommets, 3 brins sur 4) viennent d'un blog tiers qui cite la conférence et **n'indique pas le matériel**.
- **Horizon Forbidden West** : le deferred texturing est lu (page de Guerrilla), mais sans chiffre ; l'année de la conférence n'a pas été lue.
- **Graphes de travail** : le gain « 1,64× » est **retrouvé** à la troisième passe (AMD GPUOpen, RX 7900 XTX, pilote préliminaire, 2024-03-15, « super early numbers », démo non herbe) ; l'état en Vulkan est **expérimental** (AMD) ; NVIDIA et Intel : non établi. HPG 2025 (3,13 ms, RX 7900 XTX) : relevé sur la page de l'institut de recherche, périmètre exact non relu dans le papier.
- **Troisième passe (2026-12-15)** : la liste complète de ce qui reste non prouvé est dans [04-verification-par-preuves.md](012-etudes-etude-herbe-verification-par-preuves.md), section 6.
- **Apple Metal** : **vérifié** par lecture du tableau d'Apple du 2026-10-23 (famille exigée pour le dessin de maillage indirect, atomiques 64 bits). **Restent non lus** : les atomiques 64 bits sur Vulkan et D3D12 ; le comportement réel du dessin par maillage sur Apple8 (un banc).
- **Vulkan sur mobile** : couverture des extensions de maillage sur Adreno et Mali non trouvée.
- **Lecture du source de l'app de référence** : **revérifiée** le 2026-12-15 dans le source local (tableau en 2.20) : les valeurs et formules citées sont confirmées, trois points sont **corrigés** (niveaux de qualité d'herbe, détection de géométrie fine du TSR, types de texture virtuelle) ; **non revérifiés** : la force d'occlusion du feuillage de l'éclairage global de l'app de référence, la dépréciation de certains modèles d'ombrage en 5.7, `SimpleGrassWind` (fichier binaire, formule déduite), les chemins:lignes exacts (les valeurs, elles, sont retrouvées). Aucune n'entre dans nos réglages.
- **Documentation de l'app de référence** : la page « le feuillage de la géométrie virtualisée de l'app de référence » est titrée pour la 5.9 ; la page de PCG GPU aussi ; les notes de version 5.8 de dev.epicgames.com n'ont rendu que leur titre : le contenu de 5.8 vient du message d'annonce des forums.
- **NVIDIA GDC 2026** : démo à 80 images par seconde sur RTX 5090 rapportée par la presse, non confirmée par NVIDIA ; l'ouverture du code annoncée par la presse n'est pas dans le billet de NVIDIA.
- **DLSS, FSR, XeSS** : le guide de programmation de DLSS n'a pas été lu ; rien trouvé sur les vecteurs de mouvement d'un vent animé ; les comparatifs sont des tests de jeux, pas des bancs.
- **Interaction de Horizon Forbidden West** : fil de forum, non vérifié.
- **Assassin's Creed Shadows** : vent par simulation de fluide dit par un extrait de recherche, page non rouverte.
- **Plan web de l'audit** : toutes ses estimations (0,15 à 0,25 ms, 0,8 à 1,1 ms, 1,5 ms et 0,7 ms de cibles) sont des estimations, **aucune mesure**.
- **Licences** : aucun code de référence n'est repris ; aucune bibliothèque n'est recommandée ; les brevets sur la transmission, l'ombrage ou l'invalidation des ombres n'ont pas été cherchés (à confier au conseil, comme `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md`).
- **Budget de recherche** : première passe ≈ 40 recherches et 35 pages ; seconde passe ≈ 17 recherches et pages. Les publications de 2023 à 2026 sur l'herbe **seule** n'existent presque pas (2.20) ; **non lus** : les textes des papiers HPG 2025 et HPG 2026 (chiffres rapportés par la presse et GPUOpen/Jon Peddie), le papier NVIDIA sur le feuillage tracé (résumé seulement, venue et année non lues), les diapositives REAC 2024 de Remedy, les programmes complets de SIGGRAPH Advances 2024-2025, I3D, EGSR et JCGT 2023-2026 (recherche par moteur seulement).

## Sources

Ouvertes et lues pendant cette étude (le 2026-12-15) sauf mention.

**Jeux et moteurs**
- Ghost of Tsushima, « Procedural Grass in Ghost of Tsushima », GDC 2021 (page de session) : https://gdcvault.com/play/1027214 (résumé ouvert ; diapositives non lues). Résumés : https://gist.ly/youtube-summarizer/procedural-grass-systems-in-ghost-of-tsushima-achieving-art-direction ; https://tigerabrodi.blog/what-we-can-learn-from-grass-in-ghost-of-tsushima-renders ; ré-implémentation : https://cainrademan.github.io/Unity-Grass/
- Ghost of Tsushima, vent : https://gamedeveloper.com/design/using-vorticles-to-simulate-wind-in-i-ghost-of-tsushima-i- (2021-07-23)
- Ghost of Yōtei, tech deep dive (2025-10-23) : https://blog.playstation.com/?p=411201
- Horizon Zero Dawn, placement GPU, GDC 2017 : https://www.slideshare.net/slideshow/gpubased-procedural-placement-in-horizon-zero-dawn/72897079 ; PDF : https://www.guerrilla-games.com/media/News/Files/GDC2017_VanMuijden_GPUBasedProceduralPlacementInHorizonZeroDawn.pdf
- Horizon Forbidden West, deferred texturing : https://www.guerrilla-games.com/read/adventures-with-deferred-texturing-in-horizon-forbidden-west
- l'app de référence, le feuillage de la géométrie virtualisée de l'app de référence (doc, expérimental) : https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage ; PCG GPU (bêta) : https://dev.epicgames.com/documentation/en-us/unreal-engine/using-pcg-with-gpu-processing-in-unreal-engine ; annonce 5.8 (2026-06-17) : https://forums.unrealengine.com/t/unreal-engine-5-8-released/2729274
- l'app de référence, test PCG GPU, 80.lv (2025-09-12) : https://80.lv/articles/replacing-unreal-engine-s-grass-with-gpu-pcg-shows-4-times-better-fps
- Unity, détails du terrain : https://docs.unity.com/en-us/engine/6000.3/manual/creating-environments/script-terrain/terrain-grass ; Book of the Dead (2018-06-29) : https://unity.com/blog/industry/book-of-the-dead-quixel-wind-scene-building-and-content-optimization-tricks
- RDR2, réglages (2019-11-19) : https://www.shacknews.com/article/115067/red-dead-redemption-2-pc-graphics-settings-guide
- Assassin's Creed Shadows, Q&R technique (2025-03-12) : https://www.ubisoft.com/en-gb/game/assassins-creed/news/4XbPPtFyQEtIMWrA9xVDmZ/assassins-creed-shadows-tech-qa (extrait de recherche)
- Crysis, GPU Gems 3 ch. 16 : https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch16.html (2008)

**Recherche et matériel**
- Jahrmann et Wimmer, I3D 2017 : https://www.cg.tuwien.ac.at/research/publications/2017/JAHRMANN-2017-RRTG/
- AMD GPUOpen, herbe en mesh shaders (2024-03-20) : https://gpuopen.com/learn/mesh_shaders/mesh_shaders-procedural_grass_rendering/
- AMD GPUOpen, génération procédurale par graphes de travail (2024-07-18) : https://gpuopen.com/learn/work_graphs_mesh_nodes/work_graphs_mesh_nodes-procedural_generation/ ; Microsoft, nœuds de maillage : https://devblogs.microsoft.com/directx/d3d12-mesh-nodes-in-work-graphs/ ; Khronos, graphes de travail en Vulkan (expérimental) : https://www.khronos.org/news/permalink/amd-blog-gpu-work-graphs-mesh-node-are-now-in-vulkan
- Kuth et coll., « Real-Time GPU Tree Generation », HPG 2025 : https://diglib.eg.org/handle/10.2312/hpg20251168 (résumé)
- Apple, « Transform your geometry with Metal mesh shaders », WWDC 2022 : https://developer.apple.com/videos/play/wwdc2022/10162 ; limites Metal : https://developer.apple.com/metal/limits ; WWDC 2020 session 10632 : https://developer.apple.com/videos/play/wwdc2020/10632
- Vulkan, VK_EXT_mesh_shader : https://registry.khronos.org/vulkan/specs/1.3-extensions/man/html/VK_EXT_mesh_shader.html
- Microsoft, CLAS et PTLAS (2026-10-28) : https://devblogs.microsoft.com/directx/clas-ptlas-preview/
- NVIDIA, innovations RTX et foliage (2026-03-10) : https://developer.nvidia.com/blog/nvidia-rtx-innovations-are-powering-the-next-era-of-game-development ; presse : https://www.tweaktown.com/news/110865/witcher-4-rtx-mega-geometry-foliage-demo-runs-at-almost-60-fps-on-an-rtx-4070-and-80-fps-at-4k-on-a-rtx-5090/index.html
- NVIDIA, hair en temps réel avec linear swept spheres : https://developer.nvidia.com/blog/render-path-traced-hair-in-real-time-with-nvidia-geforce-rtx-50-series-gpus
- Habel, Kusternig, Wimmer, translucidité des feuilles (2007) : https://www.cg.tuwien.ac.at/research/publications/2007/Habel_2007_RTT/
- Codrops, « False Earth » (2026-04-21) : https://tympanus.net/codrops/2026/04/21/false-earth-from-webgl-limits-to-a-webgpu-driven-world/
- Disney, Zootopia vegetation (2016) : https://www.disneyanimation.com/publications/art-directable-procedural-vegetation-in-disneys-zootopia/ ; Pixar, canopées (2014) : https://history.siggraph.org/?p=159708 ; SideFX, scatter et biomes : https://www.sidefx.com/docs/houdini/solaris/support/scatter_instances.html ; OpenUSD PointInstancer : https://docs.nvidia.com/learn-openusd/latest/asset-modularity-instancing/authoring-point-instancing/point-instancing-intro.html
- Diapositives « Game development: the example of grass » (D. Elahee, 2025) : lien Google Slides trouvé par recherche (auteur secondaire).

**Seconde passe (2026-12-15)**
- Apple, « Metal Feature Set Tables » (daté du 2026-10-23, lu en entier) : https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf
- AMD, HPG 2026, cages tétraédriques, et NVIDIA, feuillage tracé (articles de presse) : https://www.jonpeddie.com/news/amd-nvidia-rework-foliage-rendering/ ; NVIDIA, « Real-time Path Tracing of Massive Dynamic Foliage » (résumé) : https://www.citedrive.com/en/discovery/real-time-path-tracing-of-massive-dynamic-foliage-51/
- HPG 2025, arbres par graphes de travail (presse) : https://www.pcgamer.com/hardware/graphics-cards/graphics-researchers-have-created-a-gpu-run-procedural-algorithm-for-creating-an-equivalent-35-6-gb-worth-of-trees-leaves-and-brushes-from-just-52-kb-of-data
- GDC 2024, ARK : https://gdcvault.com/play/1034799/Technical-Artist-Summit-GPU-Based ; Remedy, squelettes de végétation : https://gdcvault.com/play/1034310/Large-Scale-GPU-Based-Skinning et https://remedygames.com/article/how-northlight-makes-alan-wake-2-shine
- Unity 6.6, détails : https://docs.unity.com/en-us/engine/6000.6/manual/creating-environments/script-terrain/terrain-grass ; Godotfest 2025 : https://media.ccc.de/v/godotfest2025-plants-polygons-and-pixels-large-scale-vegetation-rendering-in-godot ; CWD-Sim : https://mdpi.com/2076-3417/14/2/548 ; DiffWind : https://arxiv.org/abs/2603.09668
- Source local de l'app de référence (valeurs et formules relues, rien de copié) : chemin dans `.ue-ref/chemins.md`.

**Hors de l'étude, déjà dans le dépôt** : la lecture de l'app de référence par la session de l'audit (rapportée), l'audit d'une démo commerciale d'herbe WebGPU étudiée le 2026-12-15 (rapporté), le plan web de la même session (estimations seulement).

**Ligne proposée pour le tableau des études d'entrée de `docs/specs/P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/003-chantier-terrain-vegetation.md`** (non ajoutée ici : une autre branche s'en charge) :
`| etude-herbe.md | herbe : brins sans mémoire triés sur GPU, couverture constante, transmission, deux couches d'ombre, vent et interaction partagés, profils jeu/cinéma, budget par niveau, panneau de mesure |`
