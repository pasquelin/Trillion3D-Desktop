# Étude des matières difficiles, de la scène de rendu et de l'éclairage direct (état de l'art au 18 novembre 2026) — partie 3/3
Index : [etude-matieres-eclairage.md](005-etudes-etude-matieres-eclairage.md)

## 4. Ce que les designs doivent prévoir, et où le reste se range

Aucun design de P3 ni de P3 n'est encore écrit pour ces sujets : ce qui suit va à leurs
architectes comme conditions d'entrée.

- **`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (P3)** : scène GPU à identifiant stable et deltas à l'instance ; culling GPU en
  deux passes sans lecture en retard ; description de vue commune ; visibility buffer 64 bits avec
  plan B ; classe de complexité par tuile ; **la frame réserve la place des cheveux (tampon de
  couches), de l'eau, du verre et du brouillard local** (DEC-065).
- **`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (P3)** : contrat OpenPBR + surensemble ; multi-diffusion et four blanc ;
  identifiant de matière 32 bits ; grille unique (opaque, translucide, décalques, brouillard) ;
  arbre au-delà d'un seuil ; LTC ; **aucun réservoir de choix de lumière conservé** (DEC-149) ; table
  de 2.15.
- **`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3)** : les cinq paliers de 2.15 comme départ ; bornes de brins,
  échantillons de peau, mode d'OIT en réglages (règle n° 4).
- **`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (P3)** : OIT par palier, interaction avec l'upscaler, brouillard local sur
  le volume partagé, ordre eau/translucide (CL-14).
- **P3** : aperçu de matière ; import OpenPBR à prévoir. **P4** : cuisson des brins (ordre
  aléatoire, bornes), cartes dérivées, tables de matière, décalques cuits. **P6** : simulation des
  cheveux, animation de l'œil. **P6, P6** : océan, rivières, pluie. **P8** : éditeur de
  matière, peigne de cheveux. **P8** : chaque matière ramenée à ce que Trillion3D sait faire
  (étude web, vague 5). **P10** : brins dans l'arbre de rayons, verre tracé, peau par marche
  aléatoire.

## 5. Bancs de préparation (machine de mesure du moment ; un seul banc à la fois)

| Banc | Question | Mesure |
|---|---|---|
| B1 | culling GPU en deux passes contre variantes, 1 M d'instances | ms, compteurs, scène immobile |
| B2 | G-buffer en mémoire de tuile contre visibility buffer, GPU à tuiles | ms, bande passante |
| B3 | VB 64 bits contre deux écritures 32 bits ; un lancement par matière | ms, nombre de lancements |
| B4 | matière contre référence : sphères par famille, FLIP HDR, four blanc | erreur, énergie perdue, stabilité |
| B5 | peau et tissu : séparable à nous, échantillons 7/11/21, sheen LTC | ms, erreur FLIP, stabilité |
| B6 | cheveux : rastériseur logiciel borné, niveaux de brins, cartes | ms par passe et par palier, mémoire |
| B7 | transparence : WBOIT, MBOIT, voxels adaptatifs, mémoire de tuile | ms, mémoire, erreur contre tri exact |
| B8 | eau : FFT en cascades, reflets | ms, mémoire |
| B9 | décalques à grappes, 10 à 1000 | ms, plafond par cellule |
| B-lum | grappes, arbre, tirage par tuile sans réservoir, 100 à 100 000 lumières | ms, erreur, stabilité, mémoire |

Gagnant au sens de DEC-130 : le plus rapide au-delà du bruit à qualité égale ; pour B4, la
qualité d'abord.

## 6. Les dix recommandations les plus importantes

1. **OpenPBR comme contrat d'import, surensemble à nous en interne**, multi-diffusion compensée,
   test « four blanc » par lobe (2.1).
2. **Visibility buffer 64 bits classé par matière, plan B 32 bits, chemin mémoire de tuile**,
   classe de complexité par tuile (2.2).
3. **Scène GPU persistante, culling GPU en deux passes, une description de vue pour toutes les
   vues, aucune lecture en retard** (2.3).
4. **Grille de lumières unique + arbre de lumières à tirage par pixel, sans réservoir conservé** ;
   tirage par tuile en variante sans réservoir (2.4).
5. **Lumières surfaciques par LTC**, tables refaites par nous (2.5).
6. **Peau : diffusion séparable à nous ; profil de Burley évité** (brevet actif, 2.6).
7. **Cheveux : brins rastérisés en calcul, bornes dures réglables, troncature de brins, autoombrage
   cuit, cartes en repli, rien repris de l'app de référence** (2.7).
8. **Verre et effets : OIT à voxels adaptatifs unifié avec le brouillard local, WBOIT en repli ;
   mouillé = vernis d'eau ; décalques à grappes** (2.10 à 2.13).
9. **Œil analytique à réfraction de calotte ; duvet par sheen LTC multi-diffusion** (2.8, 2.9).
10. **Banc de calibration permanent et table « capacité, chemin, repli » avec un palier par
    technique** (2.14, 2.15).

## 7. Changements proposés, spec par spec et chantier par chantier

- **`renderer-scene-et-culling.md`** : ajouter une exigence « une description de vue pour toutes les
  vues d'une image » ; répondre Q-1 (culling GPU hiérarchique), Q-3 (listes de dessins
  construites par le GPU), Q-6 (deux passes, pas de requêtes), Q-10 (vues non bornées, réglable) ;
  EX-10 : latence d'occlusion d'une image au plus.
- **`renderer-shading-et-eclairage.md`** : Q-1 oui, tout l'opaque par le visibility buffer, cheveux
  et verre par leurs tampons ; Q-2 identifiant 32 bits et classes ; Q-3 politique par palier ;
  Q-4 grille écran × profondeur ; Q-5 rien reconstruit si rien ne change ; ajouter lumières
  surfaciques, multi-diffusion, four blanc, décalques à grappes, un seul empaquetage ; § 15 : les
  parties « non lues » (modèles de shading, rect lights, IES, eau, cheveux, brouillard) sont
  couvertes par cette étude (question 5).
- **P3** : T-RND-3 devient « visibility buffer 64 bits avec plan B » ; T-RND-15 passe de SHOULD à
  MUST pour la compensation de multi-diffusion ; ajouter T-RND-20 (lumières surfaciques LTC).
- **P3 / nouveau chantier** : T-RND-17 (OIT) liste trois voies ; peau, cheveux, œil, tissu dans un
  chantier propre (question 1).
- **`docs/regles/03-techniques-de-pointe/00-sommaire.md`** : au verrouillage, y inscrire les dix
  recommandations avec chantier et banc.
- **`docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`** : ajouter à « à faire confirmer » US 9,659,404 (Disney), les
  tirages par tuile à réservoir, puis OIT, modèles de cheveux, sheen.

## 8. Questions pour le mainteneur (recommandation en premier)

1. **Où placer peau, cheveux, yeux, tissu ?** *Recommandation : un chantier « personnages »
   (P3) entre P3 et P4, chaque matière avec son banc.* Autres : dans P3 ; dans P6.
2. **OpenPBR en contrat d'import, notre modèle plus large en interne ?** *Oui.* Autre : modèle
   entièrement à nous, sans import.
3. **Cheveux : brins pour les héros, cartes en repli de palier ?** *Oui.* Autre : cartes d'abord,
   brins en P10.
4. **Peau : écarter le profil de Burley (brevet actif) et écrire le nôtre ?** *Oui ; le faire lire
   par un conseil si l'on veut un jour le modèle de Burley.*
5. **Lire chez l'app de référence les parties « non lues » des specs (rect lights, IES, eau, cheveux,
   brouillard) avant les designs ?** *Non : cette étude suffit ; ne lire que ce qu'un design
   demande.* Autre : un lecteur-spec les lit.
6. **Verre : OIT à voxels adaptatifs en principal, WBOIT en repli ?** *Oui, après le banc B7.*
7. **FLIP : notre version en Rust ou l'outil de NVIDIA hors ligne ?** *Notre version (BSD-3,
   texte publié) et l'outil en contrôle.*
8. **Adopter l'enveloppe 120 images par seconde (3.3) comme cible de design ?** *Oui, comme cible
   à valider par bancs, pas comme engagement.*

## 9. Sources principales

- OpenPBR 1.1.2 : https://academysoftwarefoundation.github.io/OpenPBR/ ; dépôt :
  https://github.com/AcademySoftwareFoundation/OpenPBR ; arXiv 2512.23696 ; MaterialX :
  https://github.com/AcademySoftwareFoundation/MaterialX
- Turquin (ILM, 2019) : https://blog.selfshadow.com/publications/turquin/ms_comp_final.pdf ;
  Fdez-Agüera, JCGT 2019 : https://www.jcgt.org/published/0008/01/03/paper.pdf ; EON : arXiv
  2410.18026 ; Zeltner et al., matières neuronales (SIGGRAPH 2024) :
  https://research.nvidia.com/labs/rtr/neural_appearance_models/
- Burns et Hunt, JCGT 2013 : https://jcgt.org/published/0002/02/04/paper.pdf ; Eidos-Montréal :
  https://eidosmontreal.com/news/deferred-next-gen-culling-and-rendering-for-dawn-engine/ ;
  The Forge 1.57 : https://github.com/ConfettiFX/The-Forge/releases/tag/v1.57 ; MJP :
  https://therealmjp.github.io/posts/bindless-texturing-for-deferred-rendering-and-decals ;
  Haar et Aaltonen : https://advances.realtimerendering.com/s2015/
- Olsson et al., HPG 2012 : http://www.cse.chalmers.se/~uffe/clustered_shading_preprint.pdf ;
  Conty et Kulla : https://fpsunflower.github.io/ckulla/data/many-lights-hpg2018.pdf ; Moreau et
  al. : https://cdn.pharr.org/dynamic-manylight.pdf ; Yuksel :
  https://www.cemyuksel.com/research/stochasticlightcuts ; HypeHype :
  https://www.advances.realtimerendering.com/s2025/content/s2025_stb_lighting_v1.1_notes.pdf ;
  LTC : https://www.advances.realtimerendering.com/s2016/s2016_ltc_rnd.pdf ; sheen LTC :
  https://github.com/tizian/ltc-sheen
- Jimenez et al. : https://iryoku.com/separable-sss/ ; Golubev (Unity) :
  https://www.advances.realtimerendering.com/s2018/Efficient%20screen%20space%20subsurface%20scattering%20Siggraph%202018.pdf ;
  brevet : https://patents.google.com/patent/US9659404
- Chiang et al. : https://diglib.eg.org/handle/10.1111/cgf12830 ; Kulikov (SIGGRAPH 2025) :
  https://www.advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20(Post-Conference).pdf ;
  Kulikov et Choi (Vulkanised 2026) :
  https://vulkan.org/user/pages/09.events/vulkanised-2026/1145-Jiho-Choi-NVIDIA%201.pdf ;
  Lipp et al. : https://arxiv.org/abs/2607.04230
- Unity, œil : https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@13.1/manual/eye-shader.html ;
  Animal Logic : https://animallogic.com/wp-content/uploads/2024/08/Eye_Refraction_Siggraph_Submission_.pdf
- Rare, SIGGRAPH 2018 : https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf ;
  Lagarde : https://seblagarde.wordpress.com/2013/04/14/water-drop-3b-physically-based-wet-surfaces/
- WBOIT : https://www.jcgt.org/published/0002/02/09/paper.pdf ; MBOIT :
  https://momentsingraphics.de/I3D2018.html ; AVBOIT :
  https://www.advances.realtimerendering.com/s2025/content/AVBOIT_SIG2025_MDROBOT-final.pdf ;
  Hillaire : https://www.ea.com/frostbite/news/physically-based-unified-volumetric-rendering-in-frostbite
- FLIP : https://github.com/NVlabs/flip ; capacités de Metal : https://developer.apple.com/metal/capabilities/
- Dépôt : `etude-rendu.md`, `docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`, les deux specs, `P3-renderer.md`,
  `P3-image-complete.md`.

## 10. Ce qui n'est pas vérifié

- **Aucun chiffre ne vient de notre moteur** ; tous les ms viennent d'autres jeux, contenus et
  matériels, nommés ; aucun n'a été reproduit.
- **Limite du moteur de recherche** atteinte en cours de travail : yeux (une page Unity, un exposé
  Animal Logic), eau (un texte de deux pages sans ms), tissu, brouillard local (résumé de page,
  aucun ms), décalques (un seul blog) reposent sur peu de sources ; *Horizon Forbidden West* et
  les présentations antérieures à 2025 ne sont pas lus en entier.
- **Brevets** : seul celui de Disney sur la diffusion normalisée a été trouvé (statut lu dans un
  résumé ; page directe en 503). Rien de cherché pour OpenPBR, les compensations, les modèles de
  cheveux, le sheen LTC, les OIT (AVBOIT compris), le tirage par tuile de HypeHype, la primitive
  LSS. **Pas un avis juridique.**
- **Licences non lues** : tables LTC de Heitz, code de sheen de Zeltner, code de MBOIT, code de la
  diffusion séparable, pbrt, Mitsuba, Cycles.
- **Capacités hors Apple** (D3D12, Vulkan, Adreno, PlayStation) : de mémoire.
- **Tirés d'un résumé de recherche et non du texte** : 0,39 ms de la diffusion séparable sur PS4 ;
  « environ quatre fois plus rapide » de Lipp et al. ; le contenu de la présentation de
  Guerrilla ; les remarques d'Adreno de 2026.
- **Moreau et al.** : « sous 1 ms » et « 16,1 ms » lus dans le texte ; tables non relues ligne à ligne.
- **L'enveloppe de 3.3** est une proposition, pas une mesure.
