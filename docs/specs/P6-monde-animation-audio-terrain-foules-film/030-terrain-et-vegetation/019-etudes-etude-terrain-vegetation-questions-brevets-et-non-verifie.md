# Étude de recherche : terrain et végétation — mise à jour du 2026-12-18, partie 3/3 : réponses aux questions, brevets, bancs, non vérifié

Index : [017 le terrain](017-etudes-etude-terrain-vegetation-mise-a-jour-du-2026-12-18.md) · [018 la végétation](018-etudes-etude-terrain-vegetation-vegetation-2024-2026.md) · études existantes : [herbe](007-etudes-etude-herbe.md), [arbres](002-etudes-etude-arbres.md).

Date : 2026-12-18. Agent : recherche (DEC-140, DEC-313, DEC-323). Même code de marques que 017 : **source**, **rapporté**, **inférence**, **non prouvé**, **non vérifié**. Les recommandations sont des propositions : seul le mainteneur décide (DEC-323).

## 1. Réponses aux questions de la section 14 de 001

Pour chaque question : les options, la preuve publiée, la recommandation, le gain face à l'app de référence. Les Q-5, Q-6 et Q-16 à Q-18 sont déjà traitées (DEC-302, DEC-299, études 007 à 012) et ne sont pas refaites.

### Q-1 — Représentation du sol et taille de partie chargeable

| Option | Preuves | Défaut ou limite |
|---|---|---|
| A. Champ de hauteurs en tuiles, maillage déduit par le GPU (quadtree ou clipmap) | Far Cry 5, Call of Duty, Ghost of Tsushima, Ghost of Yōtei : tous des cartes de hauteurs (017, 2.1) | un champ de hauteurs ne fait ni grotte ni surplomb |
| B. Terrain en maillage à grappes cuit | l'app de référence : éteint par défaut, maillage périmé après une retouche (001, TVG-F9) | reconstruction ; aucune publication d'un autre jeu livré qui le fasse |
| C. A + géométrie unique posée en plus | Far Cry 5 (falaises procédurales et géométrie de déplacement, plan des diapositives lu) ; T-MON-10 : grottes en volumes facultatifs | deux chemins à fusionner dans le même passage de matière |

**Recommandation : A pour la vérité, C pour les falaises et grottes.** Le relief est un champ de hauteurs en tuiles ; les surplombs et grottes sont de la géométrie posée, pas du terrain. Taille : une feuille de 64 m avec 129 échantillons au demi-mètre est une valeur **éprouvée** par deux studios (Far Cry 5 ; Call of Duty : secteurs de 64 m) ; Tsushima prend 200 m et 513 échantillons (0,4 m). Le pas et la taille de feuille sont des **réglages** (règle 4), pas des constantes. La partie chargeable est la cellule du monde (DEC-302) ; la feuille s'y emboîte (**inférence**). Banc : quadtree contre clipmap, `prep-monde-terrain` (T-MON-10). Gain : plus de composant de taille imposée (001, section 12) ; sélection sur GPU avec occlusion (017, 2.1).

### Q-2 — Stockage de la hauteur et des poids, précision

| Option | Preuves |
|---|---|
| A. Textures de rendu RGBA8 (hauteur sur deux canaux) | l'app de référence (001, TVG-F11) : pas vertical 0,78 cm à 2 cm |
| B. Cartes 16 bits par tuile, plage propre à la tuile, copie 32 bits pour la physique | FC5 (R16 par tuile) ; Tsushima (2 octets + 4 octets pour la physique) ; Jolt (plage par bloc) |
| C. Tuiles virtuelles seules | Call of Duty, FC5 : pour la **matière**, pas pour la hauteur |

**Recommandation : B.** Calcul (**inférence**) : pas de 1,5 cm pour 1 000 m de dénivelé dans la tuile. Les poids n'existent plus : une carte d'indices de matière (Q-3). Gain : le pas ne dépend plus de la taille du monde (EX-8).

### Q-3 — Mélange des couches de matière

| Option | Preuves | Coût |
|---|---|---|
| A. Un masque de poids par groupe de quatre couches | l'app de référence ; Call of Duty « avant » | mémoire et coût de pixel qui croissent avec les couches ; 32 couches au plus chez Activision |
| B. Tableaux de textures + 4 plus forts de 16 poids | doc d'un greffon de terrain (Terrain3D, **rapporté**) ; Unity (6 lectures pour 4 couches) | coût encore lié au nombre de couches |
| C. Carte d'indices + texture virtuelle (mélange composé une fois par tuile) | FC5 (256 matières, 150 utilisées, 4 lectures par échantillon final) ; Call of Duty (une matière par sommet + AVT) ; Tsushima | transitions raides sans astuce ; budget de 32 textures par biome (FC5) |

**Recommandation : C**, avec un mélange par hauteur sur les quatre échantillons voisins (FC5) et, en option, deux indices + un poids pour les transitions larges (**inférence**). Indices sur **16 bits** (au lieu de 8) pour lever la limite de 256 (inférence). Les routes et décalques se composent dans la même texture virtuelle (FC5). Renvoi : spec 031. Gain : coût de pixel constant, aucune permutation de shader (EX-9), mémoire qui suit la carte d'indices. Brevets : `non vérifié` pour les méthodes d'Activision (section 2).

### Q-4 — Éclairage global et ombres lointaines du terrain

**Recommandation : le terrain est une surface comme une autre** (une seule représentation pour le rendu, les rayons et l'eau), avec un horizon par champ de hauteur pour les ombres très lointaines (T-RND-39, 017 2.4). Preuve : Yōtei et AC Shadows mettent le terrain dans leurs scènes de rayons ; HPG 2025 donne une ombre de relief en une passe. **Ne pas** faire la lumière rebondie du sol par carte vue d'en haut (brevet, section 2). Renvoi : 022, 024. Gain : l'app de référence redessine son terrain jusqu'à cinq fois (TVG-F17).

### Q-7 — Forme du vent

| Option | Preuves |
|---|---|
| A. Bruit défilant seul | démo étudiée (011, 016) : pas de souffle local |
| B. Un vecteur + bruit de Perlin dans le temps + « vorticles » (sphères de vent), lu par tout | Tsushima (GDC 2021, diapositives et billet de presse), Yōtei (**rapporté**) |
| C. Courbes par zone | pratique d'outil, aucune preuve publiée trouvée (**non prouvé**) |
| D. Vent par plante simulé (champ + cages) | AMD, NVIDIA 2026 (rayons) |
| E. Source qui ne touche qu'un format d'arbre | l'app de référence (001, CL-12) |

**Recommandation : B, déjà fixé par T-MON-13** (grille de cellules + vortex locaux, déterministe), lu par la végétation, les particules, le son et la physique. Pour les plantes lointaines : **une distance d'arrêt d'animation**, déduite des bornes d'erreur de mouvement, au-delà de laquelle la plante est rigide (NVIDIA 2026, 018 3.2). Gain : un seul vent pour tout (TVG-F7) ; aucun coût d'ombre quand il est nul (CL-6).

### Q-8 — Versions lointaines des arbres et de l'herbe

| Option | Preuves | Limite |
|---|---|---|
| A. Imposteurs 3D (un sommet par arbre, un dessin par espèce et par tuile) | MSFS (GDC 2022) : 23 millions d'arbres générés, 6,3 millions dans le champ | pas de relumière sans effort (EGSR 2025 « reshadable impostors » : **rapporté**) |
| B. Voxels de 4×4×4, au plus 128 par grappe | l'app de référence 5.7 : expérimental, éteint par défaut | brevet de l'éditeur **non vérifié** ; aucun banc comparatif publié |
| C. Grappes réutilisables entre niveaux + micro-cartes d'opacité + fusion agrégée | NVIDIA 2026 : 60 M de plantes, 3 M d'instances | pensé pour les rayons ; mémoire avant tout |
| D. Végétation basse « estampillée » dans le terrain | NVIDIA 2026 (section 8) ; Yōtei (imposteurs d'herbe cuits dans le terrain) | perte de la parallaxe de près |
| E. Élagage à la source, cuisson des montagnes en textures | Yōtei : plus d'un million d'éléments → environ 60 000 dessinés | demande une cuisson |

**Recommandation (DEC-298 (4) : cinq sortes de versions lointaines)** : choisir **par erreur d'écran**, par arbre : instances de pièces de près, maillage simplifié ou fusionné au milieu, **volume en imposteur re-éclairable** au loin (A), herbe et plantes basses **estampillées dans le sol** (D, déjà EX-31), élagage stochastique à distance maximale (Yōtei, Tsushima). La voie des voxels (B) reste une **option après banc et relecture du conseil**. Gain : un seul représentant par arbre, sans fondu double (EX-16) ; pas de squelette au loin.

### Q-9 — Ombrer la végétation lointaine sans invalider à chaque image

Options : (a) vent coupé dans les niveaux lointains de l'ombre du soleil, quantifié par puissances de 2 (l'app de référence, 001, CL-6) ; (b) ombres de l'herbe lointaine **stochastiques** (Tsushima) ou en **imposteurs d'ombre** sur le sol (Yōtei) ; (c) ombre de couronne moyenne au-delà du bord de la carte d'ombre (démo publique tierce, **rapporté**) ; (d) horizon de hauteur pour le relief (017, 2.4).
**Recommandation : (a) + (b)**, par couches : proche = carte d'ombre avec vent ; moyen = cache avec vent figé et quantifié ; loin = texture d'ombre sur le sol. Renvoi : spec 024 (c'est elle qui tranche les couches). Gain : coût d'ombre indépendant du nombre d'instances au loin (EX-15).

### Q-10 — Placement procédural : édition, cuisson ou exécution ; graphe commun ?

**Recommandation : un seul graphe de règles, deux exécuteurs** (EX-19) : l'exécuteur **lourd** (écosystème, érosion, compétition entre espèces) tourne à la cuisson ou à l'édition et son résultat est cuit ; l'exécuteur **léger** (herbe, cailloux, fleurs) tourne sur GPU avec le même hachage. C'est T-MON-7 et T-MON-8. Preuves : Horizon (GPU, 250 µs), MSFS (masques cuits dans le nuage + Halton au chargement), Tsushima (« croissance procédurale cuite par GPU »), Oasis 2025 et Staffordshire 2024 (la simulation d'écosystème en temps réel existe, mais en recherche : **ne pas** la rejouer à l'exécution sans banc). Gain : l'app de référence a deux systèmes qui ne se parlent pas (TVG-F16), des tuiles de 100 m répétées (dix motifs) et un résultat qui dépend de l'ordre.

### Q-11 — Terrain modifiable en jeu : périmètre et collision

**Recommandation** : voir 017, 2.5. Deltas creux par tuile + `SetHeights` par blocs alignés sur une forme clonée et échangée au bord du pas de physique ; traces passagères en tampon torique. Preuves : Jolt (code et notes), Asobo (GDC 2022), SBGames 2024. Gain : l'app de référence n'a rien (TVG-F18). **Risque à mesurer** : la précision perdue aux bords de blocs quand on recompresse ; la course de données (clone obligatoire).

### Q-12 — Contenu du fichier d'un monde de dizaines de kilomètres

**Recommandation** : le fichier garde la **source** (relief de base, vecteurs, règles, instances posées à la main, deltas) ; les tuiles cuites sont un **cache** reconstruit par le cuiseur (T-MON-7, 018 chantier assets). Calcul (**inférence**) : 16 bits à 0,5 m = 8 Mo/km² ; carte d'indices sur 8 bits à 0,5 m = 4 Mo/km² ; soit 12 Mo/km² et 1,2 Go pour 100 km² **avant** compression, contre environ 107 Mo/km² pour Tsushima (toutes cartes cuites, y compris occlusion ambiante, humidité, écoulement, herbe : 017, 2.7). Ces valeurs se confirment au banc `prep-monde-cook`.

### Q-13 — Plafonds de coût par niveau de rendu

**Recommandation : un budget en millisecondes par étage, plafond de brins ou d'instances en conséquence, régulateur sans lecture bloquante** (EX-41 à EX-43). Preuves de budgets de studio, **non comparables entre eux** : terrain ≈ 2 ms (FC5), herbe ≈ 2,5 ms (Tsushima, rapporté), arbres 3,13 ms (HPG 2025, RX 7900 XTX). Aucun de ces nombres n'est une cible dure (DEC-141, DEC-148). Gain : l'app de référence n'a qu'un facteur de densité par qualité (1,0 en cinéma : TVG-F19, 008) ; nous avons un budget visible.

### Q-14 — Splines : données ou retouches

**Recommandation : données** du terrain, rastérisées sur GPU **par tuile touchée, depuis la copie d'origine** (017, 2.6). Preuves : Bruneton 2008 ; Asobo 2022. Gain : la retouche manuelle reste séparée ; pas de couche réservée (CL-15).

### Q-15 — Suivi du terrain changé par la végétation

**Recommandation** : (1) herbe : rien à recoller (EX-27, générée à partir de la hauteur courante) ; (2) arbres posés : l'instance stocke **sa hauteur au-dessus du sol**, résolue au chargement de la tuile et à chaque delta (MSFS le fait au chargement : « CPU : lire le relief ⇒ régler la hauteur » ; Tsushima : « coller les objets au terrain à la compilation »), avec un réglage « ancré » ou « libre » (DEC-299 (4)) ; (3) sol creusé en jeu sous un arbre : au-delà d'un seuil, l'arbre devient un objet qui tombe ou disparaît (module de destruction, **inférence**) ; (4) l'ancienne herbe reste dessinée tant que la nouvelle n'est pas prête (EX-20). Un piège publié : aplatir les arbres de force à l'exécution donne des **pops** de niveau de détail (MSFS 2022, diapositives). Gain : l'app de référence ne recolle rien par défaut (TVG-F15).

## 2. Brevets

« Active » ou « expirée » vient des pages de Google Patents : une supposition, pas une conclusion juridique. Aucune technique brevetée n'est recommandée (DEC-332). Tout est à confier au conseil avant le design.

| Brevet | Revendication 1 (résumée, lue) | Voie différente proposée | Statut du texte lu |
|---|---|---|---|
| **US 12,263,404 B2** (Take-Two, 2025-04-01) | carte de lumière rebondie vue d'en haut (RVB par texel) + carte de profondeur de même taille + lumière rebondie par pixel depuis le sol + échantillonnage de la carte | lumière indirecte par le système global (022), pas de carte du sol vue d'en haut relue par pixel | revendications 1 à 4 lues |
| **US 11,534,688 B2** (Take-Two, 2022-12-27, expire 2039-04-02) | carte du monde → type de terrain dynamique ; enregistrement des marques hors de la vue, rejoué dans une carte de traces quand le lieu devient proche ; shader de surface choisi selon le type | deltas = état du monde (pas de rejeu d'un enregistrement hors vue) ; un seul chemin de déformation dont le type ne change que des **paramètres** (017, 2.5) | revendication 1 et dépendantes 2 à 5 lues |
| US 7,436,405 B2 (Microsoft, clipmaps de géométrie) | grilles emboîtées, zone de transition w = min(n/10, min_width), mélange z' = (1 − α)z + αz_c dans un vertex shader | quadtree sur GPU en voie principale ; clipmap seulement au banc | page : « expiré », fin ajustée 2024-09-27 (**supposition**) |
| US 12,589,303 B2 (Activision, 2026-03-31) | nuage de points (position + normale) autour d'une partie du paysage → maillage → simplification en maillages substituts rendus au fil des niveaux de détail | simplifier le maillage source (pas de nuage de points d'imageurs virtuels) ; versions lointaines de DEC-298 (4) | revendication 1 lue ; à **faire relire** |
| US 8,115,765 B2 et US 8,368,686 B2 (Sony Online, dépôt 2004-06-25) | règles de terrain procédurales en couches avec limites, filtres, modificateurs, zone de mélange, forme textuelle, ajout ou retrait de règle | graphe de règles de P6 : relire avant le design | revendication 1 lue ; **durée de vie non vérifiée** (vingt ans depuis 2004-06-25 : environ 2024-06-25 plus ajustement : **inférence**) |
| US 2013/0278608 A1 (demande, Ragozin et Belyaev) | modèle d'animation inertielle de Featherstone pour l'interaction des plantes ; dépendantes : niveaux de détail par blocs de plantes, poids par brin | pas de Featherstone dans nos plantes ; retrait des brins par seuil de hachage (**art antérieur à relire**) | **demande**, issue non vérifiée |
| LERC (Esri) | brevet cité par Esri ; usage libre « pour les sciences de la Terre » | **écarté** : quantification par blocs de notre fabrication | **source** (NASA, Esri) ; texte du brevet non lu |
| Activision US 2023/0149812 A1 (demande, biomes à couches) | non lue | à relire | **non vérifié** |
| Brevets de l'éditeur de l'app de référence sur les voxels de feuillage et les assemblages | non cherchés | à chercher avant d'écrire la voie des voxels | **non vérifié** |

Le brevet de Take-Two sur la **lumière de rebond** est déjà relevé par DEC-332 ; le brevet sur les **traces** l'est aussi. Aucune recherche n'a trouvé de brevet sur le vent par vorticles, la génération d'herbe en deux passes de calcul, ni l'indice de matière par pixel : **non prouvé** (l'absence d'un résultat n'est pas une autorisation).

## 3. Licences et code ouvert utile

Seules les licences de la liste blanche de `deny.toml` (MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib…) comptent (DEC-061).
- `bevy_terrain` (Kühnert ; reprise de 2026-04-29) : MIT ou Apache-2.0, **source** (pages du dépôt). Lié à Bevy : **lecture seule** pour UDLOD et le clipmap en morceaux ; jamais en dépendance du moteur.
- Terrain en clipmap pour Bevy (dépôts tiers de 2026) : MIT ; mêmes réserves.
- `LERC` : Apache-2.0 pour le code, brevet à part : **non utilisé**.
- Jolt : sa licence est déjà tranchée par le chantier physique ; les appels `SetHeights` / `GetHeights` sont relus dans son dépôt.
- Aucune des démonstrations de tiers (billets, blogs) n'est copiée.

## 4. Ce que les designs et la spec 001 doivent prévoir

| Où | Quoi |
|---|---|
| `docs/design/terrain.md` (à venir) | tuile de hauteur 16 bits avec plage propre ; copie 32 bits pour la physique ; carte d'indices de matière 16 bits ; deltas creux ; trous en un bit lu partout (EX-63) ; un seul représentant pour rendu, rayons et eau |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` (à venir) | herbe en deux passes de calcul sans relecture ; hachage par cellule ; seuil par brin pour l'amincissement ; vent par grille + vortex ; distance d'arrêt d'animation ; végétation basse estampillée dans le sol ; arbre = représentant choisi par erreur d'écran |
| Spec 001, EX-60 | remplacer « aucun moteur lu ne l'offre en natif » par : présent dans Microsoft Flight Simulator 2024 (entretien) et, pour la couleur et l'alpha des feuilles, dans Assassin's Creed Shadows (SIGGRAPH 2025) ; absent de l'app de référence en natif |
| Spec 001, EX-31 | passe de « non prouvé » à **prouvé** (Tsushima, Yōtei) |
| Spec 001, EX-27 | ajouter l'art antérieur Spore 2007 (Halton incrémental, densité par rejet) et dire pourquoi un hachage par cellule lui est préféré (motif de tuile) |
| Spec 001, section 15 (dernier point) | « T3D-11 » : les valeurs que l'étude de Trillion3D classe « d'origine à établir » sont maintenant établies comme venant de l'app de référence (bandes de garde, défauts du feuillage, tuile de 100 m et graine 42, fondu tramé, grille de 256 m, branchement 16) : **mettre à jour 015, section 8.3** |
| Étude de Trillion3D 015, section 8.3 | idem : déplacer ces lignes en 8.2 à la prochaine passe sur Trillion3D (non fait ici : lecture du moteur web requise, non lancée) |

## 5. Où le reste se range dans le plan

| Sujet | Chantier ou spec |
|---|---|
| Tuiles de hauteur, texture virtuelle de matière | P6 (030), spec 031 (P10) |
| Ombres lointaines, horizon de hauteur | spec 024 (P3) |
| Lumière indirecte du sol | spec 022 (P10) |
| Géométrie dense, voxels, grappes | spec 021 (P10) ; la 014 couvre la scène |
| Chargement des tuiles, cache froid | spec 017 (P4) |
| Collision du terrain modifié, `SetHeights` | spec 027 (P5) |
| Vent en grille, météo locale | P3 (DEC-334), P6 |

## 6. Bancs de préparation proposés (à écrire avant de choisir)

Un seul banc à la fois, plein écran, machine, commande et commit publiés, trois régimes (caméra fixe, en marche, très vite). Noms proposés.
1. `prep-monde-terrain` (existant) : ajouter **plage de hauteur par tuile** (raccord aux bords, essai par paire de niveaux) et **sélection de tuiles avec occlusion** contre sélection sans occlusion.
2. `prep-terrain-matiere` : carte d'indices 8 et 16 bits + texture virtuelle contre masques par couche, nombre de couches 4, 16, 64 ; temps GPU par pixel, mémoire, scintillement aux transitions.
3. `prep-terrain-deltas` : 1 000 cratères et une traînée de roues ; temps du compute par tuile touchée ; `SetHeights` sur une forme clonée ; course de données.
4. `prep-herbe-seuil` (= B-herbe-3) : seuil par brin tiré du hachage contre tuile de bruit bleu progressive contre Halton emboîté : stabilité d'image à image, motif visible, coût.
5. `prep-vegetation-estampille` : végétation basse estampillée dans le sol contre instances, de 100 m à 2 km : mémoire, temps, silhouette.
6. `prep-arbre-lointain` : imposteurs 3D contre voxels contre simplification fusionnée, à erreur d'écran égale : temps et mémoire par arbre.
7. `prep-vent-arret` : distance d'arrêt d'animation selon la force du vent : erreur en pixels.
8. `cmp-terrain-vegetation` : même scène que l'app de référence dans trois configurations ; plancher : strictement plus d'images par seconde en moyenne et sur le 1 % le plus lent (C-10) ; cible : le double.

## 7. Ce qui n'est pas vérifié

- **GTA VI, RDR2, Far Cry** : aucune source technique primaire sur la végétation ; Rockstar n'a rien publié (billet de tiers du 2026-11-28). Tout reste « rapporté » ou « non vérifié ».
- **Ghost of Tsushima, brin en Bézier cubique** : seul le mot « Bézier » est dans les diapositives lues ; « cubique », « un brin sur quatre », « 83 000 brins pour 2,5 ms » viennent de résumés ou de transcriptions de tiers.
- **Les diapositives de Tsushima, FC5, Call of Duty et Yōtei** : texte extrait, lu en partie ; les images et animations ne se lisent pas. Les nombres des diapositives de Tsushima sans unité (« 0,3 contre 12 ») sont lus comme des Mo par inférence.
- **Matériel des chiffres de studio** : FC5, Tsushima, MSFS : non nommé dans ce qui a été lu. Les chiffres de NVIDIA et d'AMD portent leur matériel (RTX 4090 ; RX 7900 XTX ; RX 9070 XT).
- **AMD HPG 2026** : 500 contre 585 millions de triangles : écart non expliqué. **Oasis 2025** : matériel et licence non lus.
- **Brevets** : revendications des brevets de Sony Online, de la demande Activision de 2023, de la demande Ragozin et de tout brevet de l'éditeur de l'app de référence non lues ou non cherchées. Le statut juridique de chaque brevet vient d'une page d'index et n'est pas un avis.
- **Le feuillage de la géométrie virtualisée de l'app de référence en version 5.8** : notes non lues.
- **Mesh shaders pour le terrain** : aucun banc publié trouvé ; Apple8 (M2 Max) n'a pas le dessin de maillage indirect (étude herbe 012).
- **Un terrain en grotte (volumes)** : Transvoxel à relire avant adoption (T-MON-10) ; non cherché ici.
- **Un exposé de GDC 2013 sur un clipmap guidé par l'erreur verticale** : cité par un dépôt public, conférence non lue.
- **Listes complètes de SIGGRAPH, HPG, EGSR et I3D 2024 à 2026** : non lues ; seules les pages trouvées par recherche l'ont été (I3D 2025 : un article sur des voxels en SVDAG, **non lu** ; EGSR 2025 : « impostors re-éclairables », résumé seul).
- **Terrain sur Apple (Metal)** : aucune mesure ; tout le terrain de cette étude reste « conçu sans être mesuré » sur la machine de mesure du moment (DEC-148).

## 8. Nouvelles questions pour le mainteneur

Q — La plage de hauteur est-elle propre à chaque tuile ? ; **A (recommandé)** : oui, 16 bits avec décalage et échelle par tuile, plus une copie 32 bits pour la physique — le pas ne dépend plus de la taille du monde (1,5 cm pour 1 000 m de dénivelé dans la tuile : calcul), preuves FC5, Tsushima, Jolt ; **B** : une plage fixe pour tout le monde — plus simple, mais le pas grandit avec le dénivelé (l'app de référence : 0,78 cm à 2 cm sur ±256 m ou ±655 m).

Q — Combien de bits pour l'indice de matière du sol ? ; **A (recommandé)** : 16 bits, avec un second indice et un poids en option pour les transitions larges — lève la limite de 256 matières ; coût mémoire à mesurer (`prep-terrain-matiere`) ; FC5 emploie 8 bits (256 matières, environ 150 utilisées) ; **B** : 8 bits comme FC5 — moins de mémoire, 256 matières au plus.

Q — Comment loger la végétation basse très lointaine ? ; **A (recommandé)** : l'estampiller dans la géométrie du terrain, une carte par classe de taille, composée par OU exclusif — NVIDIA 2026 : 60 M de plantes avec 3 M d'instances ; Yōtei cuit l'herbe dans le sol ; **B** : une instance par plante jusqu'au bout — plus simple, mais 4 milliards d'instances au plein détail (NVIDIA 2026).

Q — Que devient un arbre posé quand le sol est creusé pendant le jeu ? ; **A (recommandé)** : il garde sa hauteur au-dessus du sol, recalculée à chaque delta, et passe en objet qui tombe ou disparaît si le creux dépasse un seuil — MSFS recale au chargement, Tsushima à la compilation ; **B** : il reste en l'air — aucun coût, mais le défaut de l'app de référence (TVG-F15).

Q — Les arbres lointains animent-ils jusqu'au bout ? ; **A (recommandé)** : non, une distance d'arrêt d'animation déduite des bornes d'erreur de mouvement ; au-delà la plante est rigide — NVIDIA 2026, 60 images/s à 3 M d'instances ; **B** : vent par squelette à toute distance — c'est la voie de l'app de référence 5.7 (expérimental), plus coûteuse en grande population (billet d'artiste, rapporté).

Q — Confie-t-on les brevets de la section 2 au conseil avant les designs ? ; **A (recommandé)** : oui, les neuf lignes (dont Sony Online, Activision, Ragozin, voxels de l'app de référence) — DEC-332 interdit toute technique brevetée ; **B** : seulement les deux brevets de Take-Two déjà relevés — plus rapide, mais les voies de 017 (cratères) et de 018 (voxels) restent sans relecture.

Q — Quelle ombre pour l'herbe lointaine ? ; **A (recommandé)** : une texture d'ombre posée sur le sol au-delà de la portée des brins (Yōtei : imposteurs d'ombre), brins ombrés de près ; **B** : ombre de brin sur toute la portée — plus fidèle, coût d'ombre qui croît avec la portée (RDR2 : réglage commun à l'herbe et à ses ombres, guides de tiers). À trancher avec la spec 024.

## 9. Compte des recherches

Environ 30 recherches web et 2 lectures de brevets en entier (Google Patents), 6 lectures de page (Esri, Google Patents, documentation de l'app de référence 5.7, pages ACM, Eurographics), et le texte extrait de 4 jeux de diapositives de studio (FC5, Call of Duty, Tsushima streaming, Yōtei GDC 2026). Le budget de 90 n'est pas atteint : voir la section 7 pour ce qui manque. Aucune requête ne contenait le nom du projet ou du mainteneur, un chemin ou un détail du dépôt.

## Sources (ouvertes pendant cette étude, 2026-12-18 sauf mention)

**Terrain.** Terrain Rendering in Far Cry 5, GDC 2018 : https://media.gdcvault.com/gdc2018/presentations/TerrainRenderingFarCry5.pdf · Call of Duty, Large Scale Terrain Rendering, Advances 2023 : https://advances.realtimerendering.com/s2023/Etienne(ATVI)-Large%20Scale%20Terrain%20Rendering%20with%20notes%20(Advances%202023).pdf · Tsushima, Zen of Streaming, GDC 2021 : https://archive.thedatadungeon.com/ghost_of_tsushima_2020/documents/gdc_2021/ghost_streaming_gdc2021.pdf · Yōtei, GDC 2026 : https://media.gdcvault.com/gdc2026/Slides/Wohllaib_Eric_Ambient_Diffuse_Lighting_in_Ghost_of_Yotei.pdf · MSFS, Designing the Terrain System, GDC 2022 : https://media.gdcvault.com/GDC+2022/Speaker+Slides/Designing_Terrain_System_Fuentes_Lionel.pdf · GPU Gems 2, ch. 2 : https://developer.nvidia.com/gpugems/gpugems2/part-i-geometric-complexity/chapter-2-terrain-rendering-using-gpu-based-geometry · Bruneton et Neyret 2008 : https://maverick.inria.fr/Publications/2008/BN08/article.pdf · bevy_terrain : https://github.com/kurtkuehnert/bevy_terrain et https://github.com/mate-h/bevy_terrain · Jolt, en-tête de la forme « champ de hauteurs » (HeightFieldShape), dépôt https://github.com/jrouwe/JoltPhysics (lu le 2026-12-18) ; discussion de 2025-06-25 : https://github.com/jrouwe/JoltPhysics.js/discussions/280 · Cratères sur GPU, SBGames 2024 : https://sol.sbc.org.br/index.php/sbgames/article/view/32332 · Ombres par horizon, HPG 2025 : https://elib.dlr.de/216096/1/hpg20251171.pdf · Mesh shaders pour terrain (mémoire, 2025-01-27) : https://cez02.github.io/inzynierka.pdf · LERC : https://github.com/Esri/lerc ; note NASA 2016-02-09 : https://www.earthdata.nasa.gov/news/blog/esri-contributes-compression-algorithm-tiled-storage-format.

**Végétation.** Procedural Grass in Ghost of Tsushima, diapositives GDC 2021 : https://archive.thedatadungeon.com/ghost_of_tsushima_2020/documents/gdc_2021/gdc_2021_procedural_grass_in_got.pdf · Blowing from the West, GDC 2021 : https://media.gdcvault.com/GDC+2021/Rockenbeck-Bill-Blowing+from+the+West.pdf ; billet 2021-07-23 : https://www.gamedeveloper.com/design/using-vorticles-to-simulate-wind-in-i-ghost-of-tsushima-i- · Yōtei, blog PlayStation 2025-10-23 : https://blog.playstation.com/2025/10/23/ghost-of-yotei-tech-deep-dive ; Digital Foundry 2025-10-29 : https://www.digitalfoundry.net/features/sucker-punch-reveals-all-on-ghost-of-yoteis-surprise-rt-features · Horizon Forbidden West, texturation déférée : https://www.guerrilla-games.com/read/adventures-with-deferred-texturing-in-horizon-forbidden-west ; Digital Foundry 2024-03-22 : https://www.digitalfoundry.net/articles/digitalfoundry-2024-the-big-horizon-forbidden-west-pc-tech-interview · NVIDIA, Real-time Path Tracing of Massive Dynamic Foliage, 2026-06-29 : https://dl.acm.org/doi/full/10.1145/3820021 · Jon Peddie Research, 2026-10-20 : https://www.jonpeddie.com/news/amd-nvidia-rework-foliage-rendering · HPG 2025, Real-Time GPU Tree Generation : https://diglib.eg.org/items/93fc78c0-71fa-4511-8564-a7e5268bf27a · App de référence 5.7 : pages de documentation « feuillage » (géométrie virtualisée), « assemblages » et notes de version 5.7, sur le site de développeurs de son éditeur (ouvertes le 2026-12-18 ; adresses non reproduites ici : la vérification de conformité refuse ces chemins) · AC Shadows, SIGGRAPH 2025 : https://advances.realtimerendering.com/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin%27s%20Creed%20Shadows.pdf · MSFS 2024, entretien 2024-11-29 : https://gamerant.com/microsoft-flight-simulator-2024-interview-details-2020-improvements ; 2024-11-19 : https://www.rockpapershotgun.com/how-microsoft-flight-simulator-2024-uses-machine-learning-ai-and-how-much-of-your-data-it-might-need · Willmott, Fast Object Distribution, Spore, 2007 : https://www.cs.cmu.edu/~ajw/s2007/0312-ObjectDistribution.pdf · Stealthy Blue Noise, 2026-11-09 : https://doi.org/10.1145/3842562 · EGSR 2025, impostors re-éclairables : https://doi.org/10.1111/cgf.70183 · I3D 2025 (programme) : https://i3dsymposium.org/2025/papers.html · GPUOpen, herbe en mesh shaders, 2024-03-20 : http://gpuopen.com/learn/mesh_shaders/mesh_shaders-procedural_grass_rendering · Rockstar : https://feed4gamers.com/article/334838/gta-vi-developers-reveal-how-the-game-s-graphics-were-created-from-water-and-weather-to-lighting.htm ; https://ben3d.ca/blog/gta-6-graphics-rendering-what-we-know-so-far ; Digital Foundry RDR2, 2018-10-25 : https://www.digitalfoundry.net/articles/digitalfoundry-2018-red-dead-redemption-2-tech-analysis.

**Brevets.** US 12,263,404 B2 : https://patents.google.com/patent/US12263404B2/en · US 11,534,688 B2 : https://patents.google.com/patent/US11534688B2/en · US 7,436,405 B2 : https://patents.google.com/patent/US7436405B2/un · US 12,589,303 B2 : https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12589303 · US 8,115,765 B2 : https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/8115765 · US 2013/0278608 A1 : https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/20130278608 · US 2023/0149812 A1 : https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/20230149812.
