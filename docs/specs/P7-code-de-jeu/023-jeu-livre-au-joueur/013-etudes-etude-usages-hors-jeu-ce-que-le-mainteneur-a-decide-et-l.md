# Étude — Le moteur au-delà du jeu : cinéma, industrie, production virtuelle, réalité virtuelle — partie 1/2
Index : [etude-usages-hors-jeu.md](012-etudes-etude-usages-hors-jeu.md)

## 1. Ce que le mainteneur a décidé, et la question

DEC-177 : le moteur vise aussi le **cinéma et la vidéo**, l'**architecture et l'industrie**, la
**production virtuelle et la télévision**, la **réalité virtuelle et augmentée**. Chaque usage est
un module (DEC-101) : un jeu qui ne le choisit pas ne le paie pas. Règle d'or DEC-148 : toutes
les plateformes et tous les matériels à égalité. DEC-142 : aucune fonction absente ; un chemin
sans matériel est écrit, bloqué, et visible. Le séquenceur, resté sans chantier dans O-3, entre
dans cette étude.

**La question que l'étude tranche** : qu'est-ce que les sept designs de P1 doivent contenir dès
maintenant pour ne fermer aucun de ces usages, et où mettre chaque usage dans le plan ?

**La réponse courte.** P1 est bien placé : positions `f64` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12), pas fixe en entiers
exacts (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.3), `as_fast_as_possible`, composition avec variantes (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9).
Il manque cinq choses à poser maintenant, parce qu'elles touchent des
types ou des formats que tout le reste utilisera : (1) une cadence **fractionnaire** (24000/1001
images par seconde ; aujourd'hui `frame.sim.rate_hz` est un entier, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9) et un type
**code temporel** ; (2) un mode d'horloge **image par image** qui ne saute rien et rend un
instant choisi, pas « le dernier état » ; (3) des **courbes animables par identité** avec un
temps entier, pas flottant, dans le format de scène ; (4) un moyen de **piloter l'horloge de
l'extérieur** (carte de synchronisation, code temporel, casque) ; (5) **plusieurs sorties** et
**plusieurs vues** au lieu d'un seul étage de sortie. Tout le reste peut attendre son chantier.

---

## 2. Cinéma et vidéo

### 2.1 Le séquenceur : ce que font les autres

Un séquenceur est un montage de pistes (caméra, objets, son, événements) sur une horloge, avec
des clés et des courbes.

- **Formats ouverts de montage et de temps.** OpenTimelineIO (Academy Software Foundation) : une
  timeline, des pistes, des clips, des vides, des marqueurs, des transitions ; le temps y est
  une paire (valeur, cadence), donc **rationnel** (**source** : documentation OTIO v0.13 à v0.15,
  lue par recherche ; licence Apache-2.0, **source** : dépôt GitHub de l'ASWF). Le noyau de
  temps est une bibliothèque sans dépendance (**source**, même dépôt). Les détails de
  RationalTime n'ont pas pu être relus sur page : **non vérifié**.
- **USD** (OpenUSD) porte le temps par échantillons (`timeSamples`), un décalage et un facteur
  de temps par couche, et, depuis la 25.08 (2025-07-31, **source** : forum AOUSD), un aperçu
  d'**animation par splines** et un aperçu d'**OpenExec** (calcul de comportements dans la
  scène). La 26.05 ajoute un guide « Temps et valeurs animées » (codes temporels, décalages de
  couche) (**source** : blog AOUSD 26.05, page mise à jour le 2026-05-26).
- **Ce que le web fait déjà chez le mainteneur** : le séquenceur de Trillion3D a des temps
  entiers en microsecondes « jamais de secondes flottantes, la dérive s'accumule » (**source** :
  `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/001-trillion3d-sequenceur-et-navigation.md` §2.1). C'est une notion à garder.
- **L'app de référence** (comparaison) : séquenceur à pistes avec clés par propriété ; rendu de film par une
  file à échantillons temporels et spatiaux (2.2) (**source** : documentation de l'app de référence).
- **Blender, Houdini, Maya, Omniverse, Twinmotion, Godot, Notch, Disguise, Unity** : aucune page
  lue ; **non vérifié**. Seul fait lu : Disguise accepte OpenTrackIO (4.2).

**Ce qui fait un bon séquenceur, d'après les formats lus** (**inférence**) :

1. un temps **entier** (ticks) plus une cadence **rationnelle** de la séquence ;
2. des pistes qui visent une **propriété par identité stable** (pas un chemin de noms) ;
3. des courbes à plusieurs interpolations (pas, linéaire, Hermite/Bézier, splines) et à bords
   déclarés (répétition, prolongation) ;
4. des **sous-séquences** avec un décalage et une échelle de temps (comme les couches d'USD) ;
5. des **plans** (« shots ») : une caméra, un intervalle, des surcharges de scène par plan ;
6. des pistes d'événements et d'appels de commandes, **datées sur le temps de la séquence** ;
7. un export vers OpenTimelineIO (montage) et USD (animation) pour sortir du moteur.

**Pourquoi P1 :** les points 1 à 3 sont des choix de **format** et de **type** ; les changer
après coup coûte une migration de chaque document.

### 2.2 Le rendu image par image, hors du temps réel

Le but : une image par image, en qualité maximale, sans dépendre de l'horloge réelle.

- **La file de rendu de l'app de référence** (comparaison) accumule des **échantillons temporels** (le temps
  d'ouverture de l'obturateur découpé en tranches) et des **échantillons spatiaux** (décalages
  sous-pixel) ; il vaut mieux mettre les échantillons en temporel qu'en spatial, car ce qui ne
  bouge pas reçoit le même anticrénelage et ce qui bouge est flouté (**source** : documentation
  de l'app de référence, référence 4.26 et page « Cinematic rendering image quality settings »). Elle met en
  garde contre trop d'échantillons temporels et demande de couper « verrouiller sur la cadence
  d'affichage » (**source** : même documentation et un fil de forum) : le moteur y devine le temps
  au lieu de le recevoir, ce que notre mode « image par image » doit éviter.
- **Débruitage** : Intel Open Image Denoise, licence Apache-2.0, périphériques CPU, Intel (SYCL),
  NVIDIA (CUDA), AMD (HIP) et **Apple (Metal, depuis la 2.2)** ; branche 2.4 vue avec support
  RDNA 3.5 (**source** : site et notes de version OIDN, lus par recherche ; dates de version non
  confirmées). Des modèles de débruitage servent à raccourcir l'accumulation. Un chemin sans
  débruiteur reste le plancher : l'accumulation pure converge toujours.
- **Rayons complets** : niveau à rayons en P10 (DEC-138) ; la famille ReSTIR reste écartée
  (DEC-149). Pour le film : accumulation avec les passes du temps réel, puis niveau à rayons.
- **Flou de mouvement et profondeur de champ exacts** : en accumulation, on tire N instants dans
  l'obturateur et N points dans l'ouverture (**inférence** : c'est la définition de la méthode
  par accumulation). **Conséquence de design** : l'extraction de la scène doit accepter un
  **instant arbitraire dans le pas**, pas seulement « le dernier état publié » (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9
  ne garde que deux états par entité en mouvement, ce qui suffit pour un obturateur linéaire,
  pas pour une trajectoire courbe d'animation : la courbe elle-même doit être évaluée à
  l'instant, **inférence**).

### 2.3 Sorties : images, vidéo, passes

| Sortie | État de l'art | Licence / brevet | Ce qu'on en fait |
|--------|---------------|------------------|------------------|
| EXR multicouche, flottant 16 et 32 bits | OpenEXR (ASWF), BSD-3-Clause, « fort soutien multi-parties, multi-canaux » (**source** : dépôt) ; crate Rust `exr`, pur Rust, sans `unsafe`, BSD-3-Clause, multi-parties oui, compressions DWA absentes, données profondes **partielles** (**source** : docs.rs et README, états contradictoires selon la version ; **non vérifié** pour la version actuelle) | permissive, admise | écrivain EXR maison par-dessus `exr`, ou ajout de ce qui manque |
| Vidéo AV1 | encodeur logiciel Rust `rav1e` (BSD-2-Clause, **non vérifié** : de mémoire) ; encodage GPU par Vulkan Video : extension AV1 publiée avec Vulkan 1.3.302 ; Intel Arc via Mesa ANV en 2026-08 (**source** : Phoronix, 2026-08-12) ; NVIDIA H.264/H.265 vérifié sur RTX 4090 par un projet tiers, AV1 NVIDIA **non confirmé** | AV1 sans redevance par la fondation (**non vérifié**) | module de sortie vidéo, chemin GPU là où il existe |
| H.264 / H.265 | codecs du système (VideoToolbox sur Apple, Media Foundation sur Windows, VAAPI/Vulkan sous Linux) — **non vérifié** pour les versions exactes | brevets de pool (MPEG LA, Access Advance) : non étudiés | passer par le système, jamais lié au moteur |
| ProRes | Apple licence et certifie les produits tiers ; les implémentations d'FFmpeg sont « non autorisées » selon Apple (**source** : page « Apple ProRes and ProRes RAW Authorized Products » et livres blancs) | **licence fermée** | ne pas écrire d'encodeur ; encodeur du système sur macOS seulement, **non vérifié** |
| EXR + Cryptomatte | Cryptomatte : BSD-3-Clause, spécification dans le dépôt ; ID par **hachage de nom**, manifeste JSON dans l'en-tête EXR, canaux flottants lus comme entiers (**source** : dépôt et rendus tiers) ; la spécification « Deep IDs » d'OpenEXR se présente comme son évolution (**source** : openexr.com) | admise | AOV d'ID dans le visibility buffer de P3 |

**Passes de composition (AOV)** : profondeur, normales, vecteurs de mouvement, albédo, éclairage
direct, indirect, ombre, ID d'objet, ID de matière. **Inférence** : le visibility buffer de P3
possède déjà l'ID de triangle et d'instance ; les écrire dans une passe d'ID coûte peu.

### 2.4 Gestion des couleurs

- **OpenColorIO 2.5** : BSD-3-Clause (**source** : dépôt ASWF) ; livrée en septembre 2025
  (Autodesk dit octobre : écart de date, **source** : notes de version OCIO et Autodesk) ; les
  configurations **ACES 2.0** (Studio et CG) sont intégrées ; le support de **Vulkan** apparaît
  dans les notes (**source** : notes de version OCIO 2.5, par recherche). Le dépôt ne décrit pas
  la génération de shaders GPU dans la page lue : **non vérifié** (mais OCIO en fait depuis
  2.0, de mémoire).
- **ACES 2.0** : publiée par l'Académie en 2025 (**source** : article Variety, par recherche ;
  date exacte non relue).
- **Inférence pour le moteur** : une **étiquette d'espace colorimétrique** doit exister sur
  chaque valeur de couleur dès `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (sinon une couleur écrite dans un
  document ne dit pas dans quel espace). Les transformations elles-mêmes (ACES, vue d'écran, HDR)
  sont le travail de P3 et de P2 (affichage HDR, DEC-155 à DEC-158), pas de P1.
- **Option** (inférence) : OCIO est en C++, donc `unsafe` de frontière (DEC-083). Écrire en Rust
  les opérateurs utiles (matrice, courbe, LUT) et **lire le format de configuration** évite la
  dépendance ; choix de P3.

### 2.5 Ferme de calcul

Outils connus de mémoire (OpenCue, Open Job Description, Deadline) : **non vérifié**, aucune page
lue. **Inférence** : le moteur a déjà des travaux reprenables, des voies ordonnées
(`ordonnanceur.md` §3.14), des serveurs (P9) et un hôte sans fenêtre (`HostProfile::Headless`,
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Une ferme n'a besoin que de commandes `render.job.*` (soumettre, suivre, annuler,
reprendre). Rien de plus en P1.

---

## 3. Architecture et industrie

### 3.1 Formats ouverts et passerelles

| Format | Ce que c'est | Lecture et licence | Place |
|--------|--------------|--------------------|-------|
| **glTF 2.0** | échange d'objets et de matières, extensions Khronos | **non vérifié** (de mémoire : crate `gltf` MIT/Apache) | P4 |
| **OpenUSD** | description de scène en couches, composition en sept arcs (LIVRPS), temps par échantillons | OpenUSD sous licence « Tomorrow Open Source Technology License 1.0 », **version modifiée d'Apache-2.0 dont la seule différence est la section 6 sur les marques** (**source** : fichier de licence du dépôt, lu). La crate Rust `openusd` (MIT, une partie du schéma sous la licence TOSL ; versions lues : 0.4.0 le 2026-05-28, 0.8.0 le 2026-10-11, développement actif, API instable avant 1.0) lit et écrit `.usda`, `.usdc`, `.usdz`, compose sous-couches, références, charges différées, variantes, héritages, spécialisations, relocalisations, décalages de couche, clips, et passe les tests de composition de l'AOUSD (**source** : docs.rs et README) | P4, module `usd` |
| **IFC 4.3 (ISO 16739)** | modèle d'information du bâtiment | IFC 4.3.2 est la version prise par les éditeurs en 2026 (**source** : documentation Tekla 2026) ; **IFC 5** : sérialisation JSON « IFCx », très inspirée d'USD, encore en alpha dans les forums buildingSMART (**source** : article de 2026 présenté à une conférence de construction ; pas de communiqué officiel trouvé) | P4, module `bim` ; IFC 5 : **à suivre**, rien à figer |
| **STEP (ISO 10303), AP203/214/242** | surfaces NURBS exactes (B-rep) de la CAO | crates Rust : `truck` (Apache-2.0, plus de 2 800 commits, tessellation et `truck-stepio` ; **source** : dépôt, état de maintenance non daté), `arris` (noyau B-rep, lecteur STEP, tessellation à tolérance de corde ; NURBS en opérations booléennes non supportées ; cite Open CASCADE comme LGPL 2.1, **donc exclue** ; **source** : docs.rs, version 0.8.0), `step2glb` (convertisseur, besoin d'un compilateur C++ par défaut), `foxtrot` (Apache-2.0 ou MIT, expérimental, échantillonnage fixe) (**source** : docs.rs et dépôts) | P4, module `cao` |
| **3D Tiles 1.1 (OGC)** | diffusion par tuiles de très grands jeux de données, tuilage implicite en quadtree/octree, contenu glTF direct | norme communautaire OGC, valide depuis 2023-01 (**source** : OGC, document 22-025r4) | P4/P6 : lire pour de très grandes maquettes |

**Logiciels fermés (Revit, Rhino, SolidWorks…)** : on lit **IFC, STEP, USD, glTF** qu'ils
exportent ; une connexion en direct viendra plus tard (**inférence**).

**Pourquoi le STEP seul ne suffit pas.** Il porte des surfaces NURBS : il faut les **tessellater**
(les découper en triangles) à une tolérance qui dépend de la distance de vue. **Inférence** : le simplificateur et les niveaux de détail du cook (DEC-146, P4) doivent
accepter de **re-tesseller depuis la source** ; `plan-action.md` demande déjà à P4 de « conserver
les sources triangulées » ; il faut y ajouter « conserver la **source exacte** d'un objet de CAO
quand elle existe ». Aucun banc publié comparant ces crates : **non vérifié**, d'où B5.

### 3.2 Maquettes de très grande taille

- **Précision** : un `f32` a 24 bits de mantisse ; à 10 km de l'origine, un pas fait environ 1 mm
  (**inférence** de calcul : 10 000 m ÷ 2²³ ≈ 1,2 mm). Un `f64` fait environ 10⁻⁹ m à 6 400 km
  (rayon de la Terre). Nos positions de monde sont déjà en `f64` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12, **source** :
  le design) : bien, et on reste à `f32` relatif à la caméra pour le rendu. **Rien à changer.**
- **Nombre** : une entité placée coûte 56 octets (`Placement`) plus 64 (`GlobalPlacement`)
  (**source** : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12), soit environ 120 octets sans marques ; 10⁷ objets font donc
  environ 1,2 Go **rien que pour les positions** (**inférence** de calcul). Une maquette de
  bâtiment ou d'usine peut dépasser 10⁷ pièces (**non vérifié**, ordre de grandeur de métier).
  Il faut donc **ne pas tout projeter**. `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.11 projette déjà « sous budget » ; la
  condition à ajouter : un objet ou un sous-arbre peut être **déclaré chargé à la demande**
  (équivalent d'une charge différée d'USD), et la projection partielle est une propriété du
  document, pas une astuce d'un chantier.
- **Instancier** : un boulon répété 10⁵ fois est une instance de la même géométrie (`instance_of`
  existe pour les documents ; la géométrie instanciée est le travail de P3/P4).
- **Rendu** : la géométrie virtualisée de P3 (DEC-138, DEC-146) est faite pour cela ; l'étude
  `etude-rendu.md` la traite.

### 3.3 Métadonnées, variantes, configurateurs

- **Métadonnées de BIM** : un objet IFC porte des **jeux de propriétés** (pièce, matériau,
  coût, résistance au feu, GUID). Dans notre document, elles ont leur place comme **composant
  libre** dont les champs ne sont pas typés par le moteur ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4 garde déjà les blocs
  inconnus (**source** : le design). **Inférence** : déclarer un composant `meta.properties`
  (table clé/valeur) dans le **document** et **ne le projeter dans l'ECS qu'à la demande** :
  1 million d'objets × 40 propriétés n'a pas à vivre dans des colonnes de la boucle chaude.
- **Identité d'origine** : un objet importé garde la clé de sa source (GUID d'IFC ou identifiant de
  produit STEP) pour que la **réimportation par différence** reconnaisse l'objet. **Inférence** :
  champ `source_key` facultatif sur l'objet ; sans lui, chaque réimport crée des doublons (c'est
  ce qui rend les synchronisations « pénibles » citées plus haut, **inférence**).
- **Variantes et configurateurs** : le moteur a déjà `[[variant]]` et les surcharges par identité
  (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9). C'est ce qu'il faut pour un configurateur de produit (couleur, option,
  finition) : **un changement de variante est une commande** (`scene.instance.set variant`). Rien
  de plus en P1. Reste, pour P8/P11 : un panneau de configuration et un export de l'état choisi.

### 3.4 Jumeaux numériques et données en direct

**Inférence** : une valeur liée à une source externe (OPC UA, MQTT) est une liaison qui écrit une
propriété ; elle vient en P11. En P1, il suffit que toute propriété écrivable par commande soit
adressable (règle 3 du dépôt, déjà posée).

### 3.5 Rendu physiquement exact

- **Unités réelles** : lumens, candelas, lux, nits ; les unités sont déjà déclarées par la
  réflexion (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` Q-3). **À poser** : l'énumération d'unités du socle doit
  contenir les unités photométriques, sinon une lumière « en candelas » ne peut pas se déclarer
  proprement (**inférence**, à vérifier dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
- **Profils IES** (ANSI/IES LM-63) : format texte de distribution d'intensité d'un luminaire ;
  lecture simple, aucun frein de licence connu (**non vérifié**). P3.
- **Ciel physique** : étudié dans `etude-rendu.md` (moteur de ciel, DEC-138).
- **Caméra physique** : focale, ouverture, obturateur, sensibilité, mise au point, capteur,
  distorsion. OpenTrackIO transporte ces grandeurs (4.2) : le composant caméra de P3 s'y aligne
  (**inférence**).

### 3.6 Visites et revue en réalité virtuelle

**Inférence** : une visite est un jeu sans mécanique : modules `xr` et `cao`, navigation (P6/P7),
annotations partagées en réseau (P9 ; DEC-136 couvre déjà la revue à plusieurs).

---

## 4. Production virtuelle et télévision

### 4.1 Murs d'écrans LED et rendu en frustum intérieur

Principe (**source** : documentation de l'app de référence « In-Camera VFX », et guide d'une école de cinéma lu
par recherche) : un mur d'écrans LED affiche un décor ; la **caméra de cinéma est suivie** ; la
zone vue par la caméra (le **frustum intérieur**) est rendue avec le point de vue de la caméra et
la bonne focale, à pleine qualité ; le reste du mur (le **frustum extérieur**) est rendu avec une
qualité plus basse (25 % dans le guide lu) et sert d'éclairage et de reflets.

**Ce que cela demande du moteur** (**inférence**) :

1. une **projection hors axe** (frustum oblique) pour chaque portion de mur : une caméra n'est pas
   toujours « au centre de son image » ;
2. **plusieurs vues** par machine et **plusieurs machines** pour un mur ;
3. une **pose de caméra reçue de l'extérieur** à chaque image, datée, avec la focale, le zoom, la
   mise au point, la distorsion (voir 4.2) ;
4. la **mise en phase** de l'image avec l'obturateur de la caméra réelle (genlock, 4.3) ;
5. de la **couleur calibrée** pour l'écran LED (OCIO, 2.4).

**Brevets** : les recherches n'ont pas trouvé de brevet accordé couvrant une méthode de rendu
en frustum intérieur ; la seule famille trouvée vise du **matériel** (panneaux avec réflecteurs
infrarouges pour le suivi : US 11,902,691, US 12,477,073, WO 2023/132843) (**source** : USPTO,
pages lues par recherche) — pas un procédé de rendu. **Non vérifié** pour tout le reste :
je n'ai pas pu chercher par titulaire (Industrial Light & Magic, Disney, fournisseurs de murs).

### 4.2 Suivi de la caméra réelle

- **OpenTrackIO** (SMPTE RIS-OSVP) : protocole **libre et ouvert** de suivi de caméra, version 1
  publiée en janvier 2025, documentation 1.0.1 (**source** : ris-pub.smpte.org et sommet SMPTE
  2024). Il transporte : positions en mètres et angles (pan, tilt, roll) par rapport à
  l'origine de la scène ; coefficients de distorsion de la famille Brown-Conrady ; valeurs de
  mise au point, d'iris et de zoom normalisées et brutes ; focale, nombre f et t, distance de
  mise au point ; **code temporel SMPTE** (y compris drop-frame et sous-image) ; horodatages ;
  **état de synchronisation** (genlock, vidéo, PTP, NTP) ; données statiques envoyées environ
  toutes les 2 secondes ; **UDP**, multicast conseillé (`239.135.1.n`, port 55555 par défaut),
  charge en JSON ou CBOR, entête « OTrk » avec numéro de séquence et somme de contrôle
  Fletcher-16 (**source** : page lue). Disguise, l'app de référence (depuis la version 5.6), Mo-Sys et Sony
  l'ont adopté (**source** : résultats de recherche). Canon a publié une sortie de distorsion
  compatible OpenLensIO (**source** : Mo-Sys, 2025-10). La licence exacte de la spécification
  et de CamDKit (dépôt SMPTE, Python et C++) n'est **pas indiquée** sur la page lue : **non
  vérifié**. Le format est assez simple pour qu'un lecteur en Rust sûr existe sans bibliothèque
  (**inférence**, avec la page en main).
- **FreeD** : protocole historique binaire — **non vérifié**, de mémoire ; à écrire en second.

### 4.3 Plusieurs machines et écrans synchronisés

Ce que fait nDisplay (comparaison seulement) (**source** : documentation de l'app de référence, « Synchronization
in nDisplay », lue) :

- **genlock** (une horloge maîtresse), **framelock** (cartes graphiques en guirlande) ou les deux,
  le plus recommandé pour un plateau ;
- matériel : GPU professionnels NVIDIA et carte de synchronisation (Quadro Sync II) ;
- politiques : aucune (arrachement), attente du retour de balayage, matériel NVIDIA, ou un mode
  « avancé » que la documentation dit peu fiable ;
- des **barrières** de fils entre machines ; sans matériel, « au moins une image de retard ».

**Côté API graphiques** : l'extension Vulkan `VK_NV_present_barrier` (NVIDIA, « non ratifiée »,
**source** : registre Vulkan) sert aux murs d'images ; un utilisateur NVIDIA rapporte qu'il n'a pas
pu créer plus d'une chaîne d'échange avec elle sur deux GPU et une carte Sync II, alors que le
chemin OpenGL (groupes d'échange) fonctionnait (**source** : forum NVIDIA ; un cas isolé).
`VK_KHR_present_wait` et son successeur `present_wait2` permettent d'attendre l'affichage ;
`VK_EXT_present_timing` existe en proposition (**source** : documentation Vulkan). D3D12 et Metal :
**non vérifié**.

**Trois couches** (**inférence**) : (a) une **horloge commune** (PTP, IEEE 1588 ; `linuxptp` existe,
**non vérifié**) ; (b) un **pas daté** sur cette horloge, que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` sait ancrer ; (c) une
**barrière de présentation**, matérielle si possible. (c) tient au matériel : P2 et P9 ; (a) et (b)
se préparent en P1 (section 9).

### 4.4 Code temporel

- **SMPTE ST 12-1** : code temporel en heures, minutes, secondes, images, avec **drop-frame**
  pour 29,97 et 59,94 images par seconde ; **LTC** : le même code porté par un signal audio de 80 bits
  codé en biphase (**non vérifié**, de mémoire). Le projet n'a pas besoin d'une bibliothèque : le
  décodage est court et sans licence. (Une bibliothèque libre existe, `libltc`, **LGPL** : exclue
  par DEC-061, **non vérifié** pour la licence exacte.)
- Source de temps : LTC (audio), code temporel dans la vidéo (SDI, ST 2110), OpenTrackIO, PTP
  (ST 2059 mappe PTP sur le code temporel de diffusion, **non vérifié**).
- **Conséquence pour P1** : un type `Timecode` avec drop-frame et ses conversions, et une cadence
  rationnelle. Voir section 9.

### 4.5 Entrées et sorties vidéo professionnelles

| Voie | Standard / produit | Licence | Remarque |
|------|--------------------|---------|----------|
| **NDI** | vidéo sur IP, kit de développement gratuit mais **propriétaire** : l'application peut embarquer les bibliothèques d'exécution, avec lien vers ndi.video, mention de marque déposée « NDI® est une marque de Vizrt NDI AB », interdiction de redistribuer les outils NDI ; les codecs AAC/H.264/H.265 demandent leur propre licence ; le kit « Advanced » est sous redevance (**source** : docs.ndi.video, « Licensing », lu) | fermée, redistribuable | pas de licence de la liste blanche ; **traiter comme DEC-156** (outil de fabricant chargé à l'exécution, jamais lié) ; les crates Rust (`grafton-ndi`, annoncée Apache-2.0 dans un ancien README ; `ndi-sdk`, MIT, mais envoi/réception non implémentés) sont des liaisons : elles demandent la bibliothèque NDI et du code `unsafe` (**source** : docs.rs et lib.rs) |
| **SMPTE ST 2110** | vidéo, audio, métadonnées en flux IP séparés, synchronisés par PTP (ST 2059) | norme payante de SMPTE ; implémentation libre : **Intel Media Transport Library**, **BSD-3-Clause**, couvre ST 2110-10, -20, -21, -30, -40 et ST 2022-7 ; le chemin noyau (sockets) sert de repli ; l'espacement serré des paquets demande une carte Intel E810 ou E830 avec DPDK ; Ubuntu 24.04 est la seule version testée sur matériel nu (**source** : dépôt, lu). Bibliothèque en C : une liaison Rust demande `unsafe` | admise comme licence, **pas comme code Rust** | module `st2110` écrit, bloqué sans carte (DEC-142) |
| **SDI** | cartes de capture/sortie de Blackmagic, AJA, Bluefish… | kits fermés (**non vérifié**) | module par fabricant, chargé à l'exécution, **conçu sans être mesuré** |
| **Incrustation (keying)** | clé d'un fond uni, ou clé externe (alpha fournie) | technique ouverte ; pas de brevet recherché | P3, module de post-traitement |
| **Graphismes de diffusion** | habillage, bandeaux, incrustations en direct, sortie avec **alpha** | — | interface en jeu (P6) + sortie fill/key |

**Disguise RenderStream** : recherche refusée ; **non vérifié**, à lire avant le design du module.

---

## 5. Réalité virtuelle et augmentée

### 5.1 OpenXR

- **OpenXR 1.1** (Khronos, avril 2024) : promeut en cœur des extensions déjà répandues, dont la
  vue **« Stereo with Foveated Rendering »** (ex-`XR_VARJO_quad_views`, deux vues
  grand angle + deux vues centrales à haute résolution), le sol local (`LOCAL_FLOOR`), 13 profils
  d'interaction de plus (**source** : UploadVR, Road to VR, Varjo, avril 2024). Le groupe de
  travail compte Meta, Pico, HTC, Valve, Varjo, Unity… mais **pas Apple** (**source** : UploadVR).
- **Apple** : visionOS n'utilise pas OpenXR ; il passe par **Compositor Services** et Metal, avec
  une carte de **cadence de rastérisation variable** fournie par le système pour le rendu fovéal,
  et des poses prédites par image (**source** : la page Apple n'a pas pu être lue en détail ;
  résumé général, **non vérifié**). **Inférence** : le moteur a donc **deux fronts** pour un
  casque : un module OpenXR (tous les autres casques) et un module visionOS. La vue stéréo, la
  boucle de pose et la fovéation sont la partie commune.
- **Crate `openxr`** : Apache-2.0 ou MIT, liée à la spécification 1.1 (**source** : dépôt, maintenance
  non datée) ; elle enveloppe une API C (`unsafe` interne) : à faire accepter par la conformité
  (**inférence**).
- **Rendu stéréo** : Vulkan 1.1 a le rendu multivue en cœur ; Metal a l'amplification de sommets ;
  D3D12 a l'instanciation de vues (**non vérifié**, de mémoire de ces API). L'idée : un seul tour
  de géométrie pour deux yeux. Avec le visibility buffer (P3), **inférence** : on rend le
  triangle ID par vue, on mutualise la culling et le travail de sommets.
- **Rendu fovéal** : réduire la résolution de rendu hors du regard. Trois voies selon le matériel :
  carte de densité de fragments ou de taux d'ombrage (Vulkan) ; cadence de rastérisation variable
  (Metal, visionOS) ; vues inset (quad views d'OpenXR 1.1) ; suivi du regard quand le casque
  l'a. L'étude de 2022 (arXiv 2205.04529) classe les méthodes sans donner de chiffre (**source** :
  résumé lu) ; la page Meta lue n'en donne pas non plus : **non vérifié**, banc B8.
- **Suivi du regard et des mains** : extensions OpenXR, **non vérifié**. **Inférence** : le regard
  est une donnée **sensible**, jamais journalisée ni répliquée sans accord explicite.
- **Passthrough** (mélange des caméras du casque et du monde virtuel) : **non vérifié**, aucune
  page lue.

### 5.2 Latence mouvement-photon et reprojection

- La reprojection est déjà étudiée (`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md`, DEC-166/167) : **la reprojection
  de rotation seule est libre** (brevet Microsoft US 9,514,571 jusqu'au 2033-12, revendication
  1 écartée car elle exige un afficheur qui décale lui-même les pixels) ; la reprojection avec
  profondeur et décalage de position (6 degrés de liberté) reste **non tranchée** ; l'extrapolation
  d'image avec vecteurs de mouvement et profondeur de Meta (US 11,783,533, jusqu'au 2042-02) est « à
  contourner » ; Qualcomm US 11,455,705 vise le rendu à distance (**source** : cette étude,
  sections 3 et 5). **Rien de nouveau ici** : le module `xr` s'appuie sur la reprojection de
  rotation libre, éteinte par défaut tant que les brevets ne sont pas tranchés.
- **Latence** : DEC-157 (marqueurs du moteur seuls). **Inférence** : pour un casque on publie
  « de la pose prédite à la soumission », jamais un « motion-to-photon ».
- **Rythme** : en XR, le temps d'affichage prévu vient du runtime (`xrWaitFrame`, **non vérifié** pour
  le nom exact) : c'est une **horloge externe**. Comme le code temporel d'un plateau, elle
  pilote la boucle (voir section 9, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`).

### 5.3 Réalité augmentée sur téléphone

ARKit (Apple) et ARCore (Google) : pose, plans, lumière, ancres. **Non vérifié**, aucune page lue.
**Inférence** : un module `ar` par plateforme derrière une interface commune ; les liaisons Rust
seront de l'`unsafe` de frontière, à étudier au design.

---

## 6. Brevets relevés

**Couverture faible.** Je n'ai pu lire que des résumés ; aucune revendication n'est relue ici.
Les trois premières lignes relèvent des résumés de la recherche ; pour les autres, la table des
brevets du rendu (`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md`) fait foi.

| Brevet | Titulaire | Sujet | Statut | Effet sur nous |
|--------|-----------|-------|--------|----------------|
| US 10,649,524 B2 et US 11,269,409 B2 | Intel | rendu fovéal : « logique de contrôle de la fovéation » qui commande deux ou plusieurs étages de traitement à partir de l'oeil suivi | accordés (**source** : résumés, pages tierces) | **à lire** avant le design de la fovéation (revendications non lues) |
| US 11,262,839 B2 | Intel | prédiction et mise à jour tardive du regard envoyé au GPU | accordé (**source** : résumé) | **à lire** : le rendu fovéal par regard est justement ce que fait un module `xr` |
| US 11,176,637 ; demande US 2022/0076373 ; US 12,141,935 | Meta (ex-Facebook) | « Foveated rendering using eye motion » : tuiles autour du regard, rayon de la fovéa réglé par la position du regard et sa distance au bord | accordé (le premier, nov. 2021) ; continuation (**source** : résumés) | **à lire** |
| US 6,686,918 | Avid Technology | montage non linéaire d'animations 3D : éléments en clips sur des pistes d'une ligne de temps | accordé le 2004-02-03 (**source** : Google Patents) ; **inférence** : déposé vers 1999-2000, donc **expiré** | séquenceur libre (à confirmer par le conseil) |
| US 8,134,558 B1 | non lu | édition d'une animation sur plusieurs paires de clés, la plage de temps déplace plusieurs paires | demande de 2007-12-06 ; accord **non confirmé** ; si accordé, échéance **vers 2027** (**inférence**) | **à lire** avant le design du séquenceur ; un séquenceur à « paires de clés » peut y toucher |
| US 9,514,571 ; US 11,783,533 ; US 11,455,705 | Microsoft ; Meta ; Qualcomm | reprojection tardive ; extrapolation avec profondeur ; rendu à distance | voir `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` | déjà arbitrés (DEC-166, DEC-167) |

**Non couvert** : brevets de production virtuelle (rendu en frustum intérieur, suivi de caméra
couplé au rendu, calibrage de mur LED), de séquenceurs modernes (temps rationnel, splines),
de configurateurs, de jumeaux numériques, de diffusion IP. **À faire par le conseil en brevets**
(DEC-161, DEC-172 en donnent le modèle) avant le design de chaque module. Aucun de ces brevets
n'interdit en soi d'écrire un chemin éteint par défaut.

---

## 7. Bibliothèques et licences contre la liste blanche

Liste blanche de `deny.toml` (**source** : le fichier) : MIT, Apache-2.0, Apache-2.0 avec exception
LLVM, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, BSL-1.0, CC0-1.0, Unicode-3.0. Rien d'autre sans
décision du mainteneur (DEC-061).

| Bibliothèque | Version lue | Licence | Admise ? | Remarque |
|--------------|-------------|---------|:--------:|----------|
| `openusd` (Rust) | 0.8.0 (2026-10-11) | MIT ; fichiers de schéma sous TOSL 1.0 (**source** : docs.rs et README) | **partielle** | TOSL = Apache-2.0 sauf marques (**source** : fichier de licence) ; **question 4** |
| OpenUSD (C++) | 26.11 en branche | TOSL 1.0 | **non listée** ; C++ | à n'utiliser que comme **banc de référence**, pas comme dépendance |
| `exr` (Rust) | série 1.x | BSD-3-Clause | oui | multi-parties ; DWA absente, profondeur partielle (**source** : docs.rs) |
| OpenEXR (C++) | — | BSD-3-Clause (**source** : dépôt) | oui (licence) | C++ : non lié |
| OpenColorIO | 2.5.x | BSD-3-Clause | oui (licence) | C++ : lire les configurations, écrire les opérateurs en Rust |
| OpenTimelineIO | — | Apache-2.0 | oui (licence) | lire/écrire le format JSON ; temps rationnel |
| Cryptomatte | — | BSD-3-Clause | oui | spécification, à écrire |
| Open Image Denoise | 2.x | Apache-2.0 | oui (licence) | bibliothèque C++ : frontière `unsafe` ; **non vérifié** si une liaison Rust existe |
| `openxr` (Rust) | liée à 1.1 | Apache-2.0 ou MIT | oui | enveloppe une API C (`unsafe` interne) |
| Intel Media Transport Library | — | BSD-3-Clause | oui (licence) | bibliothèque C ; chemin DPDK |
| NDI SDK | 6.x | propriétaire redistribuable | **non** (pas une licence de la liste) | traité comme DEC-156 |
| `truck`, `arris`, `foxtrot` | divers | Apache-2.0 ; non lue ; Apache-2.0 ou MIT | à confirmer crate par crate | `arris` cite Open CASCADE (LGPL 2.1) comme **test seulement** : à vérifier qu'elle ne le lie pas |
| Open CASCADE | — | LGPL 2.1 (**source** : `arris`) | **non** | exclu |

---

## 8. Par plateforme

Règle d'or DEC-148 : rien de ce qui suit ne suppose la machine du mainteneur.

| Plateforme | Cinéma et vidéo | Industrie | Production virtuelle | Réalité virtuelle et augmentée |
|------------|-----------------|-----------|----------------------|--------------------------------|
| **Windows** | encodage GPU par le système (Media Foundation), Vulkan Video ; NVIDIA Quadro pour la synchro matérielle | import CAO/BIM complet ; connecteurs aux logiciels Windows (Revit, Rhino, SolidWorks) | plateforme dominante des plateaux (cartes de synchro, SDI, `VK_NV_present_barrier`) ; **non mesuré ici** | OpenXR (runtimes des casques) ; D3D12 et Vulkan |
| **Linux** | Vulkan Video via Mesa (Intel Arc 2026) ; ferme de rendu | import complet ; serveurs sans fenêtre | ST 2110 testé par Intel seulement sous Ubuntu 24.04 ; PTP libre ; **non mesuré ici** | OpenXR (Monado et runtimes de fabricants, **non vérifié**) |
| **macOS** (machine de mesure) | VideoToolbox ; ProRes par le système (**non vérifié**) ; Metal ; débruiteur OIDN sur Metal | import ; tessellation CPU | NDI et PTP possibles ; **pas de synchro matérielle de plusieurs GPU connue** (**non vérifié**) | **pas d'OpenXR d'Apple** ; casque = visionOS |
| **iOS, iPadOS, visionOS** | encodage par le système | revue de maquette (USDZ) | — | ARKit ; Compositor Services ; chemin **conçu sans être mesuré** |
| **Android** | encodage par le système | visionneuse | — | ARCore ; OpenXR natif pour les casques Android ; **non mesuré** |
| **Xbox, PlayStation** | non vérifié (contrats de plateforme) | — | — | PlayStation a un casque propre (non vérifié) |

**Inférence** : tout module d'usage se compile partout et dit « non disponible, raison » là où le
matériel manque (DEC-142) ; aucun n'est mesuré hors macOS tant qu'une machine manque.

---

