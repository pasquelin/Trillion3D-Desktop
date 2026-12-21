# Étude des matières difficiles, de la scène de rendu et de l'éclairage direct — mise à jour du 18 décembre 2026 (suite) — partie 5/5
Index : [etude-matieres-eclairage.md](005-etudes-etude-matieres-eclairage.md)

Cette partie suit [013](013-etudes-etude-matieres-eclairage-mise-a-jour-du-2026-12-18.md) (sections 0 à 2.3). Mêmes marques : **source**, **inférence**, **non vérifié**. Aucun chiffre n'est une mesure de notre moteur.

## 2. L'état de l'art mis à jour (suite)

### 2.4 Lumières à surface : cosinus à transformation linéaire (LTC)

**Source.**

- Bevy 0.19 (2026-06-19, Apache-2.0 selon l'API de GitHub) livre des lumières rectangulaires par LTC. Le texte dit « la méthode standard pour les lumières à surface en temps réel ». Limites actuelles : pas d'ombre, pas d'anisotropie ; il faut le drapeau `area_light_luts`. Preuve qu'un moteur ouvert en Rust le fait. [E22]
- Le code LTC de Heitz, Dupuy, Hill, Neubelt a une licence de type BSD : mention obligatoire de l'article, copyright, clause de non-garantie. Le code du sheen LTC (Zeltner, Burley, Chiang) est sous **Apache-2.0**. [E27] Cela corrige « licence non indiquée » de 007 § 2.5. Nos tables restent « refaites par nous » (T-RND-20) ; le code est un étalon.
- Epic taille ses lumières rectangulaires avec leurs volets pour réduire le nombre de cellules touchées. [E2]
- Brevets : une recherche (2026-12-18) sur les LTC et le sheen LTC ne remonte aucun brevet. **Non vérifié** (une seule recherche) ; voir 015.

**Comment battre Unreal (inférence).** Chaque lumière à surface de la liste d'une tuile est intégrée **sans bruit**, avec ses volets et sa texture filtrée. MegaLights échantillonne ces lumières. Le gain est visible sur les reflets : aucune variance sur la lumière à surface elle-même. À mesurer contre le tracé de chemins (banc B4).

### 2.5 Matière : modèle, énergie, couches

**Source.**

- **OpenPBR 1.1.2** : spécification du 2026-10-28, étiquette du 2026-11-05. La 1.1.2 ne contient que des corrections (couleur de sous-surface en paroi mince appliquée deux fois, cas du bord du métal, unité par défaut des longueurs : le centimètre). Dépôt Apache-2.0. [E20] Autodesk en fait le matériau par défaut de Maya, 3ds Max et Arnold depuis les versions 2026 ; NVIDIA Omniverse a un gabarit OpenPBR. [E37]
- **MaterialX 1.39.6** (2026-12-02, Apache-2.0). [E35]
- **Test du four blanc** : Bevy 0.19 l'ajoute. Il a trouvé deux défauts réels : des coutures sur la carte d'environnement générée, et des matériaux partiellement métalliques qui absorbaient de l'énergie. [E22] Cela soutient le choix MUST de T-RND-21.
- **EON** (JCGT, 2025-03-31) : diffus rugueux de type Oren-Nayar **qui conserve l'énergie** par compensation analytique, avec code GLSL et échantillonnage CLTC. [E21] Le journal des modifications d'OpenPBR cite l'équation d'Oren-Nayar : le diffus rugueux de la norme est de cette famille. [E20] Unreal prend Lambert, ou le modèle de Chan quand l'option est allumée (001 § 18.1, 18.3). **Licence du code d'EON : non lue.**
- **Substrate** (Unreal) : « prêt pour la production » en UE 5.7 ; couches et mélanges physiquement justes ; « le nouveau modèle de matière couvre toutes les plateformes cibles d'UE5 » (UE 5.8). [E4], [E5] La barre des matières à couches est donc atteinte chez Unreal.
- **Matière hybride neuronale-microfacette** (EGSR 2026) : un modèle GGX **plus** une petite correction par réseau. À mémoire égale, meilleur que les modèles neuronaux publiés ; les paramètres analytiques restent modifiables par les artistes. Mesure : RTX 5080, 1080p, tracé de chemins à 7 rebonds : base analytique 1,1 ms ; avec réseau 2,94 ms (vecteurs coopératifs) ou 5,57 ms (sans) ; 1,6 ms et 1,9 ms si le réseau ne s'applique qu'au premier impact. [E23] **Contexte tracé de chemins, pas raster** : aucune valeur pour notre cible.
- **Inférence par réseau à partir du tampon de visibilité** (Inferred Shading, 2026-12-15) : un réseau fait texturage et éclairage à coût fixe ; « plus de 200 fois » plus rapide qu'un tracé de rayons. Entraîné par scène, hors périmètre. **Non vérifié** au-delà du résumé. [E36]

**Comment battre Unreal (inférence).**

1. Image : diffus qui conserve l'énergie (EON) **plus** multi-diffusion du spéculaire compensée **plus** four blanc automatique par lobe et par couche. Unreal n'allume pas la conservation d'énergie des matériaux fixes par défaut (001 § 18.1). Le gain se mesure au banc B4 (erreur FLIP, énergie perdue).
2. Coût : la matière à couches de Substrate se paie par « closure » et par octet de G-buffer. Notre identifiant de 32 bits plus les classes de tuiles (013 § 2.2) bornent ce coût **par classe**, pas par pixel pire cas.
3. Contrat : OpenPBR 1.1.x en import, MaterialX 1.39.x pour les nœuds ; le modèle interne reste un surensemble à nous (DEC-162).
4. Option neuronale : module éteint, derrière une interface « petit réseau par pixel » qui a trois accès (§ 2.7). **Jamais seul chemin.** Cela suit DEC-162 et DEC-146.

### 2.6 Peau, cheveux, eau, verre : ce qui a bougé

| Sujet | Fait | Source | Effet |
|-------|------|--------|-------|
| Peau | brevet Disney US 9,659,404 relu sur Google Patents : « actif », **expire le 2035-03-24** | [B3] | confirme 003 § 5.2 ; DEC-166 inchangé |
| Peau | arXiv 2611.14451 (2026-11-10, *Computers & Graphics*) : estimation différentiable des paramètres d'un flou de sous-surface en espace écran, à partir d'une capture à une lumière | [E38] | pour l'outillage de P8 ; aucun profil n'est repris |
| Peau | exposé NVIDIA SIGGRAPH 2025 « sous-surface par ReSTIR-tracé de chemins hybride et diffusion » | [E39] | famille ReSTIR : écartée (DEC-149) |
| Cheveux | Lipp, Jarabo, Wimmer, Bode, HPG 2026 : rastérisation logicielle différée de brins à partir de maillages de cheveux, un échantillon par pixel avec filtrage et reconstruction, niveaux de détail, « matériel minimal » | [E31], [E28] | confirme 007 § 2.7 ; **le chiffre « quatre fois plus rapide » reste non vérifié** (le résumé n'en donne aucun) |
| Cheveux | arXiv 2605.17557 (SIGGRAPH Asia 2026) : reconstruction neuronale du G-buffer de cheveux sous-échantillonné | [E40] | piste de palier haut ; hors plan |
| Verre | Activision : page de recherche d'AVBOIT datée 2026-05-13 ; PS5, 4K : 4,967 ms avec OIT et culling, 4,4 ms sans OIT (même mesure qu'en 007 § 2.11) | [E32] | aucun fait neuf ; brevet : voir 015 |
| Réfraction | JCGT 15(1), 2026-04-19 : réfraction et caustiques en espace écran par la méthode de Newton à la place du pas de rayon | [E41] | piste pour le verre « héros » (007 § 2.11) ; code et licence non lus |

### 2.7 Matériel et API : ce que les tables d'Apple, de Microsoft et de Khronos disent aujourd'hui

**Metal (tables d'Apple datées du 2026-10-23, source).** La machine de mesure M2 Max est de la famille **Apple8**. [E16]

| Capacité | À partir de | Ce que cela change pour nous |
|----------|-------------|------------------------------|
| Identifiant de primitive, coordonnées barycentriques | Apple7 | le tampon de visibilité et l'interpolation différée sont possibles sur M2 Max |
| Produit de matrices par groupe SIMD ; tenseurs et « encodage d'apprentissage » de Metal 4 | Apple7 | petits réseaux en shader, sans unité dédiée sur M2 Max |
| Atomiques 64 bits : minimum et maximum seulement, macOS seulement | Apple8 | tampon de visibilité 64 bits sur Mac ; jeu complet à Apple9 |
| Compression de textures avec pertes | Apple8 | piste mémoire pour le G-buffer ; **effet non mesuré** |
| Appels de dessin de maillage indirects | Apple9 | plan B en calcul sur M2 Max (déjà 007 § 2.0) |
| Mise en cache dynamique des registres | Apple9 (M3) ; seconde génération sur M5 | moins de pression des registres sur les gros shaders ; absente sur M2 Max |
| **Test de bornes de profondeur** | **Apple10** (A19, M5) | corrige 001 § 17.3 pour ce matériel ; absent sur M2 Max |
| Réduction min/max dans les échantillonneurs ; décalage de LOD d'échantillonneur | Apple10 | pyramide de profondeur et pages d'ombre en un échantillon |
| Compression universelle de textures | Apple10 | non mesurée |
| Famille Apple11 (série M6) | Apple11 | garanties d'avancement en calcul, dénormalisés FP32 |

M5 (annonce Apple, 2025-10-15) : un « accélérateur neuronal » par cœur de GPU, plus de 4 fois le calcul de pointe pour l'IA par rapport à M4, mise en cache dynamique de seconde génération. Exposé Apple de 2026-03-20 : les écritures de textures en calcul sont compressées automatiquement. [E17] **Aucun chiffre de rendu raster pour M5 n'a été lu.**

**Direct3D 12 (source).** Le modèle de shader 6.9 est publié (Agility SDK 1.619, 2026-02-26) : vecteurs longs, réordonnancement (SER), micro-cartes d'opacité ; les opérations 16 bits, 64 bits et de vague deviennent obligatoires. Les « vecteurs coopératifs » sont **dépréciés** au profit d'une conception unifiée (matrice-matrice et matrice-vecteur) prévue au modèle 6.10. [E18] Le README du SDK de compression neuronale de NVIDIA note que le chemin 6.10 est « pour test seulement, ne rien livrer avec ». [E24]

**Vulkan (source).** Vulkan 1.4.370 (2026-12-04) ajoute `VK_EXT_cooperative_vector`, **ratifié**, écrit par NVIDIA, AMD, Qualcomm, Imagination Technologies et Google. Un pilote bêta de NVIDIA l'expose le jour même. [E19]

**Conséquence (inférence).** Un accès « petit réseau par pixel » existe désormais sur trois API (Metal, Vulkan ; D3D12 en transition). Il reste instable : on le réserve, derrière un module éteint, sans le prendre pour chemin principal. Les capacités se lisent au démarrage (DEC-105, DEC-148).

## 3. Mémoire : les textures sans codec neuronal

**Ce que les codecs neuronaux promettent (source).**

- SDK de compression neuronale de NVIDIA (v0.10.1-beta, 2026-11-04) : pour un jeu de textures de 2048×2048 (albédo, normale, rugosité, métal, occlusion) : brut 32 Mo, BCn 12 Mo, **NTC « à la charge »** 2,5 Mo sur disque et sur le bus, 12 Mo en mémoire vidéo ; **NTC « à l'échantillon »** 2,5 Mo en mémoire vidéo. Le README annonce 2 à 4 fois plus de débit d'inférence avec les vecteurs coopératifs sur les GPU Ada et Blackwell (la référence de comparaison est tronquée dans mon extrait). [E24]
- AMD, *Neural Texture Block Compression* (EGSR 2024) : jusqu'à environ 70 % de stockage en moins, sans changer les shaders. [E42]
- HPG 2025 (Belcour, Benyoub) : jeux de 4K, 9 canaux, filtrage anisotrope, 1080p : 28 Mo de mémoire vidéo par jeu de textures, 0,55 ms, sur Intel B580 avec vecteurs coopératifs. [E25]
- AMD (arXiv 2608.27888, 2026-08-28) : décodeurs partagés + regroupement de textures : 25 à 52 % de divergence en moins, jusqu'à 8,48 fois plus vite sur Radeon RX 9070 XT. [E25]
- arXiv 2612.12666 (2026-12-08) : grilles de traits « compressibles à l'octet », **sans inférence au rendu** (reconstruction BC7 au chargement) ; meilleur que BCn optimisé par Oodle sur disque seulement à des taux élevés. [E25]

**Les brevets changent la décision (source : 015).** NVIDIA US 12,802,279 (accordé 2026-11-17) revendique le transcodage par réseau d'un jeu de textures vers un format matériel (BC). NVIDIA US 12,810,486 (2026-11-24) revendique la compression d'un jeu de textures en pyramide de niveaux à deux grilles. AMD US 12,777,173 (2026-10-27) couvre deux réseaux qui prédisent des extrémités et des couleurs de blocs BC. Arm a deux demandes publiées. **T-RND-14 prévoit « le chemin à la charge (transcodage en BC ou ASTC) avant le chemin à l'échantillon » : c'est la revendication 1 de US 12,802,279.** Les grilles de traits de arXiv 2612.12666 ressemblent aux niveaux à deux grilles de US 12,810,486 : **non tranché**.

**Voie sans codec neuronal (inférence).**

1. BC7, BC5, BC4 sur Mac et PC ; ASTC sur Apple et mobiles ; Basis Universal pour l'export web (DEC-214). Les deux sont sous Apache-2.0 : `ctt` (utilisé par Bevy 0.20, qui le dit meilleur que Basis Universal en qualité, **non vérifié par moi**) et Basis Universal. [E26], [E35]
2. Optimisation débit-distorsion (RDO) à l'encodage et compression générale du conteneur (T-IO-6). Zéro inférence au rendu.
3. Le codec neuronal reste « réservé dans le conteneur » (DEC-167), non écrit.
4. **Comment battre Unreal sur la mémoire** : sur les textures, aucun gain démontré ; Unreal a aussi BCn, ASTC et la texture virtuelle. Les gains viennent d'ailleurs : G-buffer fusionné (013 § 2.2), aucune structure d'accélération de rayons pour l'éclairage direct, indices de lumière en 16 bits empaquetés. **Inférence.**

## 4. Ce que les designs doivent prévoir (met à jour la partie 3, § 4 et § 7)

- **`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (P3).** Ajouter : grille de lumières à deux niveaux (lumières seulement) ; seuil réglable puis sous-tuiles brouillées, facteur par palier ; arbre à importance gaussienne sphérique au palier haut ; aucune liste de lumières reprojetée d'une image à l'autre ; indices de 16 bits empaquetés ; découpe par volets ; test du four blanc automatique ; diffus qui conserve l'énergie (EON) à comparer à Chan ; capacités en réglages avec dépassement signalé (EX-4, EX-16).
- **`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (014, validé).** Je ne le réécris pas. Il doit exposer trois points à `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` : (1) la taille de tuile commune (lumières, décalques, classes de matière) ; (2) le tampon de commandes de pixels ; (3) le nombre de permutations de shader, base du nombre de dispatchs.
- **`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3).** Le facteur de sous-échantillonnage des lumières, le seuil de lumières par tuile et la taille de tuile deviennent des réglages par palier.
- **Décalques.** Grille fine à **un seul niveau**, jamais dérivée d'une grille grossière (T-NON-33) ; mise à jour du G-buffer par tuiles marquées.
- **P4 (assets).** Plan de textures sans codec neuronal (§ 3). Reporter l'écriture du chemin « à la charge » neuronal de T-RND-14 jusqu'à l'avis du conseil.
- **P10 022 et 025.** DFTS demande une visibilité par lumière : elle vient des cartes d'ombre et des rayons de pénombre (T-RND-30, T-RND-35), pas d'un rayon matériel obligatoire.

## 5. Code ouvert, versions et licences (lues le 2026-12-18 par l'API de GitHub)

| Projet | Version | Licence | Usage proposé |
|--------|---------|---------|---------------|
| Bevy | 0.20.1 (2026-10-28) | Apache-2.0 | lecture : LTC (0.19), four blanc, nuanceurs de maillage ; **Solari (ReSTIR) : ne pas lire pour copier** (brevets, DEC-149) |
| wgpu | 31.0.1 (2026-12-05) | Apache-2.0 | cible de comparaison |
| OpenPBR | 1.1.2 (2026-11-05) | Apache-2.0 | contrat d'import |
| MaterialX | 1.39.6 (2026-12-02) | Apache-2.0 | contrat d'import |
| Slang | 2026.24.1 (2026-12-15) | Apache-2.0 avec exception LLVM | langage de shaders (lu dans le fichier LICENSE) |
| `VSGL` (SG de Tokuyoshi) | main (2026-08-05) | MIT | étalon pour l'arbre de lumières |
| Sheen LTC | 2022 | Apache-2.0 | étalon |
| Code LTC (Heitz et al.) | 2017 | type BSD, mention de l'article | étalon |
| FLIP | 2026-12-09 | BSD-3 | étalon (déjà DEC-162) |
| Wicked Engine | v0.72.156 (2026-12-02) | MIT | lecture : calcul de visibilité, décalques |
| The Forge | v1.63 (2025-03-21) | Apache-2.0 | lecture : tampon de visibilité 2.0 |
| ctt ; Basis Universal | 2026-12 | Apache-2.0 | encodeurs BCn et ASTC |
| NVIDIA RTX NTC / RTXNS | 0.10.1-beta ; 1.6.0 | **licence « NVIDIA RTX SDKs »** (fermée) ; RTXNS : fichier de licence introuvable | **refusés** (DEC-061) |
| Intel TSNC | 2026-11-23 | non déclarée par GitHub | non retenu |
| FidelityFX SDK | 2.4.0 (2026-10-28) | non déclarée par l'API ; 007 dit MIT (non vérifié) | **à relire avant tout emploi** |

## 6. Les sept techniques qui battent Unreal

| # | Technique | Gain visé contre Unreal | Preuve publiée (matériel) | Statut |
|---|-----------|-------------------------|---------------------------|--------|
| 1 | grille à deux niveaux + sous-tuiles brouillées, sans rayons ni réservoirs | tourne sans matériel de rayons ; coût réglable ; aucun bruit sous le seuil | DFTS : FLIP 0,0714 contre 0,1210 pour ReSTIR à temps égal, RTX 4090 ; MegaLights : 5,51 ms, PS5 1080p, 941 lumières [E6], [E2] | à mesurer (B-lum-2) |
| 2 | un dispatch par permutation, commandes de pixels, classes de tuiles 32×32 | CPU indépendant du nombre de matières ; moins de registres | DOOM : passe opaque 9,43 → 7,5 ms, Xbox Series X, 1440p [E7] | à mesurer (B-cmd, B-tuiles) |
| 3 | fusion texturage + éclairage sans G-buffer pour les tuiles simples | moins de mémoire et de bande passante | DOOM : 143 MiB de tampons à 1440p ; la fusion est son « travail futur » [E7] | **pari** (B-fusion) |
| 4 | décalques : grille fine unique + mise à jour du G-buffer par tuiles | zéro dessin CPU par décalque | DOOM Eternal : 50 µs ; DOOM TDA [E30], [E9] | à mesurer (B9) |
| 5 | lumières à surface par LTC avec volets et texture filtrée | aucun bruit sur les lumières à surface | Bevy 0.19 ; MegaLights échantillonne ces lumières [E22], [E2] | à mesurer (B4) |
| 6 | OpenPBR + EON + multi-diffusion + four blanc automatique | image plus juste, énergie conservée | Bevy : le four blanc trouve de vrais défauts [E22] ; EON [E21] | à mesurer (B4) |
| 7 | mémoire : textures BCn/ASTC avec RDO ; indices de lumière en 16 bits ; pas de BVH pour l'éclairage direct | moins d'octets sans brevet | NTC contre BCn : 12 → 2,5 Mo (NVIDIA, brevets) ; Epic : BVH = limite mémoire [E24], [E2] | à mesurer (B-textures) |

## 7. Bancs de préparation proposés (aucun n'est écrit ; un seul à la fois, machine de mesure du moment)

| Banc | Question | Mesure |
|------|----------|--------|
| B-lum-2 (étend B-lum) | boucle exacte, sous-tuiles brouillées, « tête exacte + queue », arbre SG, 100 à 100 000 lumières | ms, erreur FLIP contre tracé de chemins, stabilité, mémoire, M2 Max |
| B-lum-3 | grille à un niveau contre deux niveaux, construction chaque image contre persistante | ms de construction, lumières perdues, mémoire |
| B-cmd | commandes de pixels et dispatch par permutation contre un dispatch par bac | CPU en ms pour 10, 100, 1000 matières ; GPU |
| B-tuiles | tuiles de 8, 16, 32 pixels pour la classification | ms, occupation, nombre de permutations |
| B-fusion | texturage et éclairage fusionnés contre G-buffer, par classe de tuile | ms, octets par pixel, registres |
| B-VRCS | taux de nuançage 2×2 en calcul | ms, erreur FLIP |
| B9 (étendu) | décalques : liste en grille fine contre mise à jour du G-buffer par tuiles | ms, plafond par cellule |
| B4 (étendu) | diffus : Lambert, Chan, EON ; four blanc ; multi-diffusion | erreur FLIP, énergie perdue |
| B-textures | BC7 et ASTC avec RDO (`ctt`, Basis), taille et erreur | octets, FLIP ; aucun codec neuronal |

## 8. Ce qui n'est pas vérifié

- **Aucun chiffre ne vient de notre moteur.** Les chiffres d'Epic sont sur PS5 ; ceux de DOOM sur Xbox Series X et RTX 5080 ; ceux de DFTS sur RTX 4090.
- **Notes de version d'UE 5.8** : l'annonce officielle n'a pu être lue qu'en extrait de recherche (la page redirige sans fin). Le contenu de MegaLights en 5.8 repose sur cette annonce et sur la documentation lue. Les notes de version complètes ne sont pas lues.
- **Filtre de Bloom ou listes explicites** : incohérence entre le code lu (001) et les diapositives de 2025. Non tranchée.
- **« Jusqu'à 200 µs » de la classification de tuiles** et **« toujours plus rapide en séparé »** : source secondaire (billet qui traduit la présentation). Non retrouvé dans les diapositives.
- **Plateforme de la mesure VRCS (17,5 ms, 14,8 ms, 14,5 ms)** : non relevée dans l'extrait.
- **EON** : licence du code non lue. **ctt** : la qualité « meilleure que Basis » vient de l'annonce de Bevy.
- **FidelityFX SDK** : l'API de GitHub ne déclare aucune licence ; 007 dit MIT. À relire.
- **Intel TSNC, RTXNS** : licences non lues en entier.
- **Apple M5** : aucun chiffre de rendu. Les capacités Apple10 viennent de la table d'Apple, pas d'un banc.
- **Brevets** : voir 015 § 5 ; rien n'a été cherché sur Epic Games, ni sur Unity, ni sur Sony.
- **Substrate** : pas de mesure de coût trouvée ; la comparaison « par classe » est une inférence.
- **Hors budget** : yeux, tissu, brouillard local (déjà « non vérifié » en 007 § 10).

## 9. Sources

Les numéros `[B#]` renvoient à la liste de [015](015-etudes-etude-brevets-rendu-mise-a-jour-du-2026-12-18.md).

- [E1] SIGGRAPH 2026, Advances in Real-Time Rendering in Games : https://advances.realtimerendering.com/s2026/index.html
- [E2] Narkowicz, Costa, *MegaLights: Stochastic Direct Lighting in Unreal Engine 5*, SIGGRAPH 2025 (diapositives, PDF lu en texte) : https://advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf
- [E3] Documentation MegaLights : https://dev.epicgames.com/documentation/unreal-engine/megalights-in-unreal-engine
- [E4] UE 5.7 (2025-11-12) : https://www.unrealengine.com/news/unreal-engine-5-7-is-now-available
- [E5] UE 5.8 (annonce lue par un extrait de recherche) : https://www.unrealengine.com/news/unreal-engine-5-8-is-now-available
- [E6] Rock, Giesa, Selgrad, STAG 2026 : https://files.jonasrock.net/rock2026dfts.pdf
- [E7] Lazarek, Hammer, GPC 2025 : https://static.graphicsprogrammingconference.com/public/2025/talks/visibility-buffer-and-deferred-rendering-in-doom-the-dark-ages/Lazarek-Hammer-visibility-buffer-and-deferred-rendering-in-doom-the-dark-ages.pdf
- [E8] Fuller, Hammer, GPC 2025 : https://static.graphicsprogrammingconference.com/public/2025/talks/variable-rate-compute-shaders-in-doom-the-dark-ages/Fuller-Hammer-variable-rate-compute-shaders-in-doom-the-dark-ages.pdf
- [E9] Hammer, Lazarek, GDC 2026 : https://media.gdcvault.com/gdc2026/Slides/HAMMER_LAZAREK_RIP+%26+TEAR+-+BREAKING+DOWN+THE+RENDERING+OF+DOOM+THE+DARK+AGES.pdf
- [E10] Wihlidal, *Nanite GPU Driven Materials*, GDC 2024 : https://media.gdcvault.com/gdc2024/Slides/GDC+slide+presentations/Nanite+GPU+Driven+Materials.pdf
- [E11] Tokuyoshi et al., SIGGRAPH Asia 2024 : https://dl.acm.org/doi/10.1145/3680528.3687647 ; code : https://github.com/yusuketokuyoshi/VSGL
- [E12] Bokšanský, Meister, JCGT 14(2), 2025 : https://jcgt.org/published/0014/02/01
- [E13] arXiv 2505.11729 (SIGGRAPH 2025)
- [E14] arXiv 2612.25379 (2026-12-15)
- [E15] arXiv 2610.06762 (2026-10-05)
- [E16] Tables des fonctions Metal (PDF du 2026-10-23) : https://developer.apple.com/metal/capabilities/
- [E17] Apple, M5 (2025-10-15) : https://www.apple.com/newsroom/2025/10/apple-unleashes-m5-the-next-big-leap-in-ai-performance-for-apple-silicon/ ; exposé 2026-03-20 : https://developer.apple.com/videos/play/tech-talks/111431
- [E18] Microsoft, modèle de shader 6.9 (2026-02-26) : https://devblogs.microsoft.com/directx/shader-model-6-9-retail-and-more ; avenir des vecteurs coopératifs (2025-09-11) : https://devblogs.microsoft.com/directx/shader-model-6-9-and-the-future-of-cooperative-vector
- [E19] `VK_EXT_cooperative_vector` : https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_cooperative_vector.html ; Vulkan 1.4.370 : https://joho-todai.com/en/vulkan-1-4-370-gpu-vector-operations-ai
- [E20] OpenPBR, journal des modifications : https://github.com/AcademySoftwareFoundation/OpenPBR/blob/main/CHANGELOG.md
- [E21] EON, JCGT 14(1), 2025 : https://jcgt.org/published/0014/01/06
- [E22] Bevy 0.19 : https://bevy.org/news/bevy-0-19/ ; Bevy 0.20 : https://bevy.org/news/bevy-0-20/
- [E23] arXiv 2608.09604 (EGSR 2026)
- [E24] NVIDIA RTX NTC : https://github.com/NVIDIA-RTX/RTXNTC
- [E25] arXiv 2612.12666 ; 2608.27888 ; 2506.06040 (HPG 2025) ; 2606.26913
- [E26] `ctt` : https://github.com/cwfitzgerald/ctt ; Basis Universal : https://github.com/BinomialLLC/basis_universal
- [E27] Code LTC : https://github.com/selfshadow/ltc_code ; sheen LTC : https://github.com/tizian/ltc-sheen
- [E28] HPG 2026 : https://www.highperformancegraphics.org/2026/schedule/ ; I3D 2026 : https://i3dsymposium.org/2026/papers.html
- [E29] Wicked Engine, 2024-12-10 : https://wickedengine.net/category/devblog/2024/12/10/wicked-engines-graphics-in-2024/index.html
- [E30] MJP, décalques sans dessin : https://therealmjp.github.io/posts/bindless-texturing-for-deferred-rendering-and-decals ; Rendering DOOM Eternal (2020) : https://advances.realtimerendering.com/s2020/RenderingDoomEternal.pdf
- [E31] arXiv 2607.04230
- [E32] Activision, AVBOIT : https://research.activision.com/publications/2026/adaptive-voxel-based-order-independent-transparency
- [E33] Blog Cinevva, 2026-05-06 (source secondaire) : https://app.cinevva.com/blog/2026-05-06-open-world-browser-part-21-visibility-buffer
- [E34] Traduction commentée de la présentation DOOM, 2026-09-24 (source secondaire) : https://traceyang.com/2026/09/24/doom-the-dark-ages-visibility-buffer-deferred-rendering-part-2/
- [E35] API de GitHub, lue le 2026-12-18 : dépôts de MaterialX, wgpu, Slang, Bevy, RTXNS, FidelityFX, FLIP
- [E36] arXiv 2612.25612
- [E37] Autodesk et OpenPBR : https://dl.acm.org/doi/10.1145/3744199.3744632 ; NVIDIA Omniverse : https://docs.omniverse.nvidia.com/materials-and-rendering/latest/templates/OpenPBR.html
- [E38] arXiv 2611.14451
- [E39] NVIDIA, SIGGRAPH 2025 (diapositives) : https://advances.realtimerendering.com/s2025/content/sss-siggraph-2025-advances-published.pdf
- [E40] arXiv 2605.17557
- [E41] JCGT 15(1), 2026 : https://jcgt.org/published/0015/01/03/
- [E42] Fujieda, Harada, NTBC, EGSR 2024 : https://arxiv.org/html/2407.09543v2

## 10. Questions pour le mainteneur (recommandation en premier)

1. **Textures neuronales : on les écarte du plan jusqu'à l'avis du conseil ?** *Oui : BCn et ASTC avec RDO ; codec neuronal réservé dans le conteneur, jamais écrit ; chemin « à la charge » de T-RND-14 gelé (brevet NVIDIA US 12,802,279).* Autre : le garder en module éteint, écrit.
2. **Grille de lumières à deux niveaux pour les lumières, un seul niveau pour les décalques ?** *Oui : les décalques se rangent directement dans la grille fine.* Autre : un seul niveau pour tout (plus simple ; le coût de construction se mesure au banc B-lum-3).
3. **Fusion texturage + éclairage sans G-buffer pour les tuiles simples : on la mesure avant le design ?** *Oui, banc B-fusion d'abord ; le design garde G-buffer complet en repli.* Autre : G-buffer complet toujours.
4. **Machine de mesure : ajouter un Mac M5 (Apple10) aux bancs ?** *Oui, en second poste de mesure ; pour le test de bornes de profondeur et les accélérateurs neuronaux.* Autre : rester sur le M2 Max seul.
5. **Le conseil en brevets lit aussi US 12,361,633 (sous-ensemble de lumières « tenant dans le cache ») avant tout plafond par cellule ?** *Oui.* Autre : on écrit sans lecture, plafond en nombre de lumières.
