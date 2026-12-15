# Étude — Mondes ouverts, très grands mondes et planètes — partie 2/2
Index : [etude-monde-ouvert.md](../etude-monde-ouvert.md)

## 5. Par plateforme (DEC-148, DEC-142)

| Plateforme | Ce que cette étude change | Ce qui est conçu sans mesure |
|---|---|---|
| **Windows (x86-64, D3D12)** | lecture par DirectStorage (file profonde, décompression GPU), géométrie de terrain par mesh shaders ou calcul, texture éparse matérielle | tout ce qui est mesuré ici sur macOS ; DirectStorage jamais mesuré chez nous |
| **Linux (x86-64 et ARM64, Vulkan)** | io_uring, extensions de texture éparse Vulkan, mmap pour l'index de cellules | idem |
| **macOS (Metal 4, Apple Silicon)** | mémoire unifiée : la texture de terrain et la hauteur lue par le CPU et le GPU sans copie ; Metal IO | c'est la machine de mesure du moment, **pas** une référence : un chiffre d'ici ne vaut pas ailleurs |
| **Xbox, PlayStation** | SSD fixe et connu : le retard `L` d'un streaming est réglé une fois, le rayon de chargement peut être serré ; les kits ne sont pas accessibles ici | tout : aucun kit de console sur la machine ; chemin écrit, bloqué et visible (DEC-142) |
| **Android, iOS** | disque flash plus lent et partagé, mémoire de 4 à 8 Go (chiffre générique, **non vérifié** pour un modèle donné), chaleur : cascades d'océan en nombre réduit, terrain à tuiles plus petites, foule à budget bas, option d'origine flottante (2.3) | tout (aucune mesure sur appareil) |
| **Web (WebGPU, export)** | pas de texture éparse matérielle (table logicielle, T-IO-9) ; tuiles servies par requêtes HTTP à plage (3D Tiles s'y prête) ; mémoire de l'onglet limitée (**non vérifié** : la limite du moteur d'exécution WebAssembly est à lire) | tout ; la cible est Trillion3D (le moteur web) |
| **HDD ou réseau lent** (toutes plateformes) | `L` plus long : rayon de chargement plus large, deux niveaux de qualité en attendant (HLOD d'abord) | à mesurer par `prep-monde-prediction` avec profils de disque simulés |

**Version GPU (DEC-173).** Ce qui gagne à tourner sur GPU quand il a du temps libre, et ce qui
doit rester sur le CPU : *GPU* : placement de détail (herbe, cailloux, Horizon le fait sur GPU),
érosion de rafraîchissement local, FFT d'océan (GPU seulement, avec repli CPU de Gerstner),
déformation locale du sol, carte de vent, remplissage des tuiles de hauteur à partir du bruit.
*CPU, identique entre machines* : génération qui entre dans l'autorité (positions des objets de
jeu, routes, villes), sélection de cellules, priorités, écarts de sauvegarde, trafic simulé qui
touche au jeu. Règle : tout ce qui est généré par GPU et qui n'a pas d'effet sur l'autorité est
présentation ; ce qui a un effet est cuit ou généré sur CPU de façon déterministe.

---

## 6. Ce que les designs déjà écrits doivent prévoir dès maintenant

Les noms de designs et de sections ci-dessous sont ceux des fichiers de `docs/design/` lus pour
cette étude (`ecs.md`, `scene.md`, `frame.md`, `core.md`) ; je cite `scene.md` (limite de P1) et
`ecs.md` §3.12 et §3.17.2 ; le reste est à proposer à leurs auteurs.

| Design | Section | À prévoir |
|---|---|---|
| `ecs.md` | §3.12 (positions) | un type de **clé de cellule** entier, sans conversion de repère implicite (EX-26) ; le même type sert de clé de `group_by` (T-ECS-4) ; une conversion f64 → relatif caméra écrite une fois dans `t3dd_math` |
| `ecs.md` | §3.17.2 (plancher du retour) | une classe d'origine « cellule déterministe » : un chargement dont le contenu est une fonction pure de (empreinte de cellule, écart) et qui se rejoue par re-chargement ; elle ne monte pas le plancher (section 7) |
| `scene.md` | limite de P1, nœud S4, StableId | identité des objets d'une cellule générée = empreinte (graine, clé de cellule, règle, index) ; le niveau de départ d'un écart est identifié par l'empreinte de la cellule |
| `frame.md` | chargement daté (DEC-169) | un évènement « la cellule X, version H, entre au pas N » qui est une entrée de la simulation, comme une commande |
| `core.md` / socle | générateur aléatoire | un générateur à compteur, identique sur x86-64 et arm64, avec test (T-ECS-6) ; pas de dépendance au `rand` de la bibliothèque pour la génération |
| `reglages.md` | tout | rayon, vitesse de référence, taille de cellule, budgets, hystérésis, cascades d'océan, nombre de niveaux de trafic : tous réglables (règle 4) |
| `commandes.md` | pilotage | `world.cell.load/unload/state`, `world.source.*`, `world.layer.*`, `world.seed.get/set`, `world.delta.save/load` (règle 3) |

---

## 7. Où le reste se range dans le plan, chantier par chantier

**P1 d'abord.** *La limite connue* (inférence, à concevoir avec P6 et P9) : **deux classes de
contenu de cellule.** (a) *Présentation* : jamais dans le monde simulé, donc aucun plancher ;
magasin de rendu hors photo. (b) *Autorité* : entre par un lot d'origine nouvelle « cellule
déterministe », dont le contenu est fonction de l'empreinte de cellule et de l'écart sauvé ; le
retour en arrière le rejoue comme une commande datée au lieu d'un service non rejouable. C'est le
« chargement daté » de DEC-169, cellule par cellule. En attendant, P1 garde la limite documentée
et le test qui la montre. Ajouter au socle la clé de cellule et le générateur à compteur.

- **P2** : rien ; texture éparse et mesh shaders servent le terrain (T-IO-9).
- **P3, P3c** : matrices en double pour la reprojection temporelle ; ombre lointaine relative à
  la caméra (T-RND-39) ; vernis d'humidité par cellule.
- **P4** : paquet par cellule (T-IO-6), descripteurs légers en mémoire projetée, clé de contenu
  des règles de génération, cuisson des tuiles de hauteur, de navigation et d'arbres de physique,
  format des écarts de sauvegarde, décodeur 3D Tiles (partagé avec P11).
- **P5** : arbres statiques et origine locale par cellule (T-PHY-3) ; flottaison (T-PHY-14).
- **P6** : clé de cellule, sources multiples, prédiction `v × L + r`, budget, hystérésis, deux
  classes, couches, HLOD à clé de contenu, graine, temps du monde et météo déterministes, écarts de
  sauvegarde, événements d'activation (T-IA-4), conversion de repère unique.
- **P6c** : terrain, eau, végétation, module `planete` ; **océan après la lecture du brevet**.
- **P6d** : graphe de routes par cellule, quatre niveaux de circulation, population semée.
- **P8** : panneau de monde, cook par cellule en fond, verrous par région, aperçu par graine,
  outils de terrain. **P8c** : IA qui propose un relief, jamais en chemin livré.
- **P9** : pertinence par clé, chargement daté (DEC-169), sauvegarde par écart côté serveur.
  **P9b** : zones = ensembles de cellules, migration par extraction (T-ECS-8), brevets de
  partition lus avant le design.
- **P10** : photogrammétrie et très gros maillages par la géométrie virtualisée, HLOD par le même
  arbre. **P11** : module `geo`, sources avec licence et mention obligatoire.

---

## 8. Bancs de préparation (sur la machine de référence, à publier avec matériel et commit)

| Banc | Question | Mesures |
|---|---|---|
| `prep-monde-activation` | une cellule de 10³, 10⁴, 10⁵, 10⁶ entités s'active-t-elle en lots sous 1 ms par image ? | 99,9e centile du temps d'image à 120 Hz, activation allumée et éteinte ; nombre d'images d'étalement |
| `prep-monde-prediction` | de quelle avance a-t-on besoin selon la vitesse et le disque ? | taux de cellules en retard à 5, 55, 278 m/s, avec profils de latence simulés (NVMe, SATA, HDD, mobile, réseau) ; retard `L` mesuré par étape |
| `prep-monde-precision` | l'erreur en pixels et en mètres à 10, 100, 1 000, 6 400 km, avec matrices en double ? | écart de sommet, dérive des ombres lointaines, reprojection temporelle, avec et sans double-simple (rejoint B-om-9 et `prep-physique-cellules`) |
| `prep-monde-cle` | clé 64 bits contre 128 bits, tableau contre table de hachage, 10⁶ cellules | recherche par seconde, mémoire, tri |
| `prep-monde-terrain` | quadtree piloté par le GPU contre clipmap, 100 km² | temps GPU, jointures, mémoire ; sur chaque famille de GPU |
| `prep-monde-eau` | cascades FFT 256² et 512², 3 et 4 cascades, avec repli de Gerstner | temps GPU par image et sur l'image la plus lourde (le piège du dépôt cité), mémoire |
| `prep-monde-genese` | déterminisme et coût de la génération (bruit, érosion, placement) | résultat identique bit à bit x86-64 / arm64 pour la part « autorité » ; temps par km² au cook et sur GPU |
| `prep-monde-cook` | cook d'un monde de 100 km², entier et incrémental | durée, nombre de cellules refaites après un changement de règle |
| `prep-monde-ecarts` | sauvegarde par écart : 10⁴ et 10⁶ objets modifiés | taille, temps d'écriture en fond sans bloquer, relecture, migration de version |
| `prep-monde-3dtiles` | sélection et chargement d'un jeu de 10⁵ tuiles | débit, mémoire, temps d'image pendant un survol rapide |

La circulation partage `foule-120` de P6d. Le chargement de niveau partage
`bench/chargement-niveau` (C-S2) et la traversée `bench/cmp-traversee` (CMP-3, C-6, C-10).

---

## 9. Les dix recommandations

1. **Garder `f64` absolu sans origine mobile** (DEC-154) et ajouter une **clé de cellule
   entière hiérarchique** (64 bits pour un monde de la taille de la Terre, 128 bits pour la plage
   complète) ; rendu relatif à la caméra, matrices en double. P1 (type), P6.
2. **Streaming par sources multiples, prédiction par vitesse** (rayon `v × L + r`, `L` mesuré par
   disque), **budget en ms**, hystérésis, dégradation en HLOD plutôt que gel. P6.
3. **Séparer le contenu de cellule en autorité et présentation** ; seule l'autorité entre dans le
   monde simulé, par une origine « cellule déterministe » qui ne monte pas le plancher du retour
   en arrière. P1 (amendement), P6, P9 (DEC-169).
4. **Générer en deux étages, déterministe** : le lourd au cook (relief érodé, rivières, routes,
   villes), le léger sur GPU à l'exécution ; même graine, générateur à compteur, clé de contenu,
   identités stables des objets générés. P1 (générateur), P4, P6, P6c.
5. **Terrain : champ de hauteurs par tuile de cellule + maillage piloté par le GPU**, trous par
   masque, grottes en volumes voxel facultatifs (Transvoxel à relire), déformation locale. P6c.
6. **Eau : un champ de hauteur unique** lu par physique, son, navigation et rendu ; océan par FFT
   en cascades avec repli de Gerstner ; rivières par primitives ; **après la lecture du brevet
   US 8,232,999 par le conseil**. P6c, P5.
7. **Météo, vent et temps du monde déterministes** (graine + temps daté) ; un champ de vent en
   grille de cellules ; un joueur qui rejoint retrouve la même météo sans l'avoir reçue. P6, P3c.
8. **Sauvegarde par écarts de cellule**, avec version de génération et migration déclarée ; fichiers
   par région écrits en fond. P4, P6, P9.
9. **Pertinence réseau par clé de cellule ; zones de serveurs = ensembles de cellules** (P9b),
   sans concevoir de flux de « visibilité par région de vue » (brevet US 9,489,762). P9, P9b.
10. **Données réelles par un lecteur de 3D Tiles 1.1 écrit en Rust** (module `geo`), sources avec
    leur licence montrée, les tuiles à conditions strictes jamais cuites ; **l'IA générative
    reste un outil d'éditeur** (P8c), jamais un chemin livré. P11, P8c.

---

## 10. Questions pour le mainteneur (recommandation en premier)

1. **Contenu de cellule en deux classes (autorité / présentation).** Recommandé : **oui**,
   avec une origine « cellule déterministe » pour l'autorité. Autres options : (b) chaque
   cellule monte le plancher et on le dit ; (c) un monde ouvert n'a pas de retour en arrière
   au-delà de la cellule courante. Effet : (a) garde la prédiction réseau sur un monde ouvert ;
   (b) et (c) la cassent.
2. **Génération : cook d'abord, GPU pour le léger ?** Recommandé : **oui**, deux étages ;
   WFC en module facultatif. Autre : tout à l'exécution (bon pour des mondes infinis, pas
   reproductible sur serveur sans effort).
3. **Brevet de l'océan (US 8,232,999).** Recommandé : **faire lire** par le conseil avant le design de P6c ;
   le repli de Gerstner reste prévu. Autre : écrire l'océan et lire plus tard (risque de refaire).
4. **Lecteur de 3D Tiles : le nôtre en Rust (recommandé)** ou lier cesium-native (C++ ; refusé par
   la règle « tout en Rust »). Le lecteur a un coût de développement ; la norme est libre de
   redevance.
5. **Données de Google (Photorealistic 3D Tiles) : une source en ligne seulement, conditions
   visibles, jamais cuite (recommandé)**, ou ne pas la prendre en charge.
6. **Serveurs par zones : concevoir en P9b, pas avant (recommandé)** ; P9 reste « un serveur, des
   cellules ». Autre : concevoir tôt (dépense sans mesure).
7. **Option d'origine flottante pour appareils modestes** : écrire en option mesurée (recommandé,
   DEC-142), ou refuser (le monde de ces appareils se limite alors à ce que `f64` tient).
8. **IA générative pour le monde** : outil d'éditeur seulement, en P8c (recommandé).

---

## 11. Ce qui n'est pas vérifié

- Les diapositives de Horizon (placement procédural, GDC 2017 et streaming, GDC 2023), de
  Far Cry 5 (Advances 2018) et d'Asobo (terrain de Flight Simulator) n'ont pas pu être lues
  (plus de 10 Mo) ; leurs chiffres et leurs détails restent à vérifier.
- Les présentations GDC de Spider-Man (Ruskin, Santiago) : résumés seulement.
- Aucun temps d'océan complet, aucun temps de terrain par image, aucun temps de charge d'une
  traversée à 120 Hz n'a été trouvé dans une source primaire.
- Le texte exact des revendications des brevets US 8,232,999 et US 9,489,762 (seule la première
  revendication du premier a été résumée ; celles du second non lues) ; les statuts juridiques
  (Google les donne en hypothèse).
- Le sort de la demande US 2010/0113159 ; l'absence de brevet sur le WFC, Transvoxel et
  l'érosion : absence de résultat, pas preuve.
- Les conditions exactes de l'usage commercial du MNT Copernicus, d'USGS 3DEP, d'OpenStreetMap
  et d'Overture Maps.
- La licence du dépôt `terrain-diffusion` ; le contenu de l'article VMV 2024 sur les cartes de
  hauteurs à couches et de l'article CGF 2024 d'enrichissement (accès refusé) ; les chiffres
  des billets de blog (Cinevva, Hashnode) ; le format de sauvegarde de No Man's Sky.
- La limite mémoire d'un onglet WebAssembly, la mémoire des appareils mobiles par modèle.
- Aucune mesure sur Windows, Linux, console, téléphone ou navigateur : tout cela est conçu sans
  être mesuré (DEC-148).
- Toute valeur numérique de cette étude qui commence par « calcul » ou « inférence » est un
  raisonnement, pas une mesure de notre moteur.
