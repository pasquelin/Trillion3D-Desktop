# Étude de recherche : les ombres, de la carte virtuelle au rayon — partie 2/2
Index : [etude-ombres.md](002-etudes-etude-ombres.md)

## 7. Bancs de préparation proposés

Sur la machine de mesure du moment ; chacun dit sa machine, sa commande, son commit (règle
d'or, DEC-148). Un chiffre d'ici ne vaut pas pour une autre plateforme.

| Banc | Question | Mesure | Décision |
|---|---|---|---|
| **B-om-1 « gel »** | Que coûte une image où rien ne bouge ? | ms GPU et CPU, passes enregistrées, avec 1, 8, 64 lumières à pages | valide EX-1 ; fixe le budget |
| **B-om-2 « 32 bits »** | Un `min` atomique 32 bits suffit-il pour une page ? | ms et exactitude des pages, comparées à un rendu matériel | lève ou non Q-11 |
| **B-om-3 « éparse »** | Texture éparse vs table dans le shader | ms de lecture, latence d'un changement de mappage | chemin de base |
| **B-om-4 « pages »** | Taille de page (64 à 256), mips, table dense vs à deux niveaux | ms de gestion, mémoire, vues par passe | taille et structure |
| **B-om-5 « loin »** | Champ de distance vs niveau grossier de page | ms, erreur, scintillement, 1 à 40 km | ombre lointaine |
| **B-om-6 « foule »** | 100 à 2 000 lumières : atlas, stochastique, rayons | ms, erreur contre référence, stabilité | répartition en zones |
| **B-om-7 « pénombre »** | Blocage+filtre vs rayons dans la carte vs rayons matériels | ms, erreur FLIP sur masque | étagement de §2.5 |
| **B-om-8 « cheveux »** | Volume + cuit + proxy vs opacité profonde | ms, erreur contre référence | palier standard / cinéma |
| **B-om-9 « loin de l'origine »** | Dérive du bord d'ombre à 0, 10, 100, 1 000 km | texels de dérive | règle de précision |
| **B-om-10 « soleil mobile »** | Cycle jour-nuit : quantification + roulement | ms moyen et au 1 %, artefacts | pas angulaire |
| **B-om-11 « référence »** | Erreur de masque par lumière contre N rayons | FLIP, centiles, stabilité | critère C-11 d'ombre |
| **B-om-12 « étalons »** | FidelityFX (MIT) et SIGMA (hors dépôt) vs notre filtre | ms, erreur | débruiteur à nous |

---

## 8. Les dix recommandations

1. **Rien ne bouge, rien ne coûte** : un compteur de version des ombres ; sans changement,
   aucune passe d'ombre n'est enregistrée et le masque est relu (EX-1, D16).
2. **Pages sans atomiques 64 bits** : le rendu d'une page d'ombre n'écrit que de la
   profondeur ; chemin 32 bits écrit d'abord, chemin matériel et éparse en option (B-om-2, B-om-3).
3. **Gestion de pages proportionnelle à l'occupation** : table à deux niveaux, pages sales
   par compteurs de génération, marquage temporel (VSM-F1, F2).
4. **Pages pour le soleil et quelques lumières héros, pas pour la foule** : budget borné,
   réglable ; le reste par atlas puis stochastique (l'éclairage à très grand nombre de lumières de l'app de référence l'impose en pratique).
5. **Atlas à cache pour les lumières moyennes** : statique/dynamique séparés, omni
   octaédrique, mises à jour réparties (HypeHype).
6. **Soleil mobile traité** : direction quantifiée, pages rafraîchies en roulement.
7. **Visibilité en trois segments** : tracé d'écran, puis carte, puis rayon ; une seule question
   de visibilité pour surfaces, brouillard, translucides, cheveux (§2.6, §2.9).
8. **Pénombre en étages** : blocage sur les mips, rayons dans la carte aux seuls pixels
   incertains, rayons matériels pour les héros ; bruit fixe et gel à l'arrêt.
9. **Débruiteur d'ombre à nous**, par lumière, sans réservoir (DEC-149) ; SIGMA écarté
   (licence), FidelityFX comme étalon (MIT).
10. **Chaque matériau déclare son ombre** (complète, simplifiée, proxy, rien) ; cheveux par
    visibilité cuite + volume + proxy ; feuillage à transmission mince ; tout calculé relatif
    à la caméra avec pages adressées par entiers 64 bits (grands mondes).

---

## 9. Changements proposés, spec par spec et chantier par chantier

- `docs/specs/P10-rendu-avance/025-ombres-detaillees/001-etude-reference.md` : EX-13 « défauts par palier lu au démarrage » ; §1 retirer
  consoles, mobiles, multi-GPU des exclusions ; Q-11 : « chemin 32 bits » sous réserve de B-om-2.
- `P10` : le seuil « M2 + macOS 15 » pour les ombres devient « atomique 32 bits sur image » (le
  seuil vient de l'app de référence).
- `P3` : réserver le compteur de version et l'interface de visibilité (+ emplacement des
  ombres dans la frame). `P3b` : visualisations (pages, cases, cascades).
- `P3c` : cascades, atlas, contact, filtrage, gel, tracé d'écran, registre des projeteurs,
  lecture des nuages et du brouillard ; premiers bancs d'ombres.
- `P4` : invalidation par flux de maillages. `P6`, `P6c` : ombre lointaine et végétation.
  `P6b` : cheveux, ombres de PNJ nombreux.
- `P10` : pages (3 chemins), débruiteur à nous, rayons héros, foule par arbre.
- `P8b` : palier d'export (atlas, cascades, pas de rayons ; DEC-060).
- `docs/regles/03-techniques-de-pointe/00-sommaire.md` : inscrire les dix recommandations avec chantier et
  mesure (condition de verrouillage de DEC-150) ; `decisions.md` : une décision par question
  de la section 10.

## 10. Questions pour le mainteneur (recommandation en premier)

1. **Les lumières « foule » ont-elles toutes une ombre ?**
   - **Recommandé** : oui, mais **une ombre à coût borné** (atlas puis un rayon stochastique
     par échantillon), plafonnée par un budget ; au-delà, contact écran seul.
   - Autre : seules les lumières héros ont une carte ; les autres n'ont pas d'ombre.
2. **Chemin 32 bits pour les pages : le prendre comme base ?**
   - **Recommandé** : oui, sous réserve de B-om-2 ; l'atomique 64 bits n'est qu'un chemin de plus.
   - Autre : exiger les 64 bits (suit l'app de référence, exclut M1 et la plupart des appareils).
3. **Texture éparse matérielle comme base ou option ?**
   - **Recommandé** : option, tranchée par B-om-3 ; la table dans le shader est la base.
   - Autre : base, avec table en repli.
4. **Débruiteur d'ombre** : le nôtre, avec FidelityFX (MIT) en étalon ?
   - **Recommandé** : oui ; SIGMA n'entre pas (licence NVIDIA non admise).
   - Autre : utiliser FidelityFX tel quel comme base.
5. **Cheveux : visibilité cuite + volume + proxy comme chemin standard ?**
   - **Recommandé** : oui ; opacité profonde seulement en cinématique.
   - Autre : opacité profonde partout.
6. **Soleil mobile : quantifier la direction ?**
   - **Recommandé** : oui, pas angulaire réglable, rafraîchissement en roulement.
   - Autre : invalidation totale à chaque changement (comme l'app de référence).
7. **Brevets** : faire vérifier par un conseil les familles possiblement couvertes (cartes
   virtuelles à pages et cache, ombres hybrides, débruiteurs d'ombre) avant le design P10 ?
   - **Recommandé** : oui, comme pour DEC-149 ; mon étude ne les a pas trouvés et ne le
     garantit pas.
   - Autre : s'appuyer sur l'ancienneté des publications (2001, 2005, 2007).
8. **Réserver dès P3 le compteur de version et l'interface de visibilité ?**
   - **Recommandé** : oui, deux lignes dans `P3-renderer.md`.
   - Autre : attendre P3c.

---

## 11. Ce qui n'est pas vérifié

- **Aucun coût en ms publié pour des cartes d'ombre virtuelles** : ni l'app de référence ni d'autres.
  Le blog technique d'un jeu de l'éditeur de l'app de référence (l'app de référence, 2022-2023) m'a refusé l'accès (403) ; ce qu'on en lit
  ci-dessus est un résumé de moteur de recherche. La présentation de l'app de référence sur la géométrie virtualisée de l'app de référence
  (SIGGRAPH 2021) n'a pas été trouvée.
- **Jeux récents** : cartes d'ombre d'Alan Wake 2, Cyberpunk 2077, Horizon, Black Myth,
  Doom Eternal/The Dark Ages : non lues ; la limite de recherche en ligne de la session a été
  atteinte avant d'avoir pu les chercher. La présentation DOOM Eternal de 2020 n'a pas d'ombre.
- **Code de Bend** : licence non lue ; présentation de 2023 non lue ; aucun ms.
- **SDSM** : chiffre d'une milliseconde et présentation d'Arm : via résumé ; licence du code
  d'exemple : non indiquée.
- **Billet de MJP** : date inconnue ; matériel ancien.
- **Moment shadow maps** : cité d'après la page de l'auteur seulement.
- **Atomiques 32 bits suffisantes** : raisonnement appuyé sur la spec de géométrie ; aucun banc.
- **Vulkan** : résidence éparse, atomiques 64 bits sur images : de mémoire, page de registre
  non relue.
- **Matériel de rayons de M3** : le tableau Apple ne le dit pas ; seule mention de mémoire.
- **PlayStation, multi-GPU, mobile à matériel de rayons** : aucune source.
- **God of War 2019, adaptive volumetric shadow maps (2010), LTC** : cités sans relecture.
- **Brevets** : aucun examen des brevets sur les cartes d'ombre virtuelles, PCSS, SDSM, MSM,
  débruiteurs d'ombre. NRD est sous licence NVIDIA, lue ; aucune analyse de brevet. Pas un
  avis juridique.
- **Qualité contre référence** : méthode proposée, jamais exécutée.
- **Aucun chiffre de cette étude n'est une mesure de notre moteur.**

---

## Sources

L'app de référence, documentation : [Virtual Shadow Maps](https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine),
[Distance Field Soft Shadows](https://dev.epicgames.com/documentation/en-us/unreal-engine/distance-field-soft-shadows-in-unreal-engine),
[Large World Coordinates](https://dev.epicgames.com/documentation/en-us/unreal-engine/large-world-coordinates-rendering-in-unreal-engine-5).
Advances in Real-Time Rendering, SIGGRAPH 2025 ([programme](https://www.advances.realtimerendering.com/s2025/index.html)) :
[l'éclairage à très grand nombre de lumières de l'app de référence](https://www.advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf),
AC Shadows, HypeHype, Indiana Jones (cheveux),
[idTech 8](https://www.advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf) ;
[Frostbite, cheveux 2019](https://www.advances.realtimerendering.com/s2019/hair_presentation_final.pdf) ;
[DOOM Eternal 2020](https://advances.realtimerendering.com/s2020/RenderingDoomEternal.pdf).
Papiers : [Olsson et al. 2014](https://research.chalmers.se/en/publication/192178),
[SDSM 2011](https://www.intel.com/content/www/us/en/developer/articles/technical/sample-distribution-shadow-maps.html),
[PSSM 2007](https://developer.nvidia.com/gpugems/gpugems3/part-ii-light-and-shadows/chapter-10-parallel-split-shadow-maps-programmable-gpus),
[PCSS 2005](https://http.download.nvidia.com/developer/presentations/2005/SIGGRAPH/Percentage_Closer_Soft_Shadows.pdf),
[PCSS GDC 2008](https://developer.download.nvidia.com/presentations/2008/GDC/GDC08_SoftShadowMapping.pdf),
[PCSS temporel 2013](https://www.cg.tuwien.ac.at/research/publications/2013/SCHWAERZLER-2013-FPCSS/SCHWAERZLER-2013-FPCSS-draft.pdf),
[Moment Shadow Mapping 2015](https://momentsingraphics.de/I3D2015.html),
[Heitz et al. 2018](https://eheitzresearch.wordpress.com/705-2/),
[SVGF 2017](https://research.nvidia.com/publication/2017-07_spatiotemporal-variance-guided-filtering-real-time-reconstruction-path-traced),
[Deep Opacity Maps 2008](https://cemyuksel.com/research/deepopacity/).
Blogs et dépôts : [MJP](https://therealmjp.github.io/posts/shadow-maps),
[Bend](https://bendstudio.com/blog/inside-bend-screen-space-shadows),
[AMD Hybrid Shadows](https://gpuopen.com/download/GPUOpen_Hybrid_Shadows.pdf),
[FidelityFX Denoiser](https://gpuopen.com/fidelityfx-denoiser/) (licence MIT),
[NRD](https://github.com/NVIDIA-RTX/NRD) (licence NVIDIA RTX SDKs),
[FLIP](https://github.com/NVlabs/flip), [Nubis³](https://www.guerrilla-games.com/read/nubis-cubed).
Plateformes : [Metal Feature Set Tables, 2026-10-23](https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf),
[D3D12 tiled resources](https://learn.microsoft.com/en-us/windows/win32/direct3d12/volume-tiled-resources),
[wgpu 30.0.2](https://docs.rs/wgpu/latest/wgpu/struct.Features.html).
