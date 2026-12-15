# renderer — amendements 3
Index : [renderer.md](../renderer.md)

### Amendement 3 (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après sept lectures de conformité et sa relecture des reprises de la septième (`5ca0da6bd`), point 20 porté (`9c6771a31`)**, avant tout code, comme DEC-319 le demande ; écrit par l'architecte, branche `design/geometrie-massive`, partie de `develop` à `e1758dd0d`, `develop` repris à `0420b3821` ; **repris après quatre conformités** (la première : G1 à G3, M1 à M9, F1 à F9 ; la seconde : G-1 à G-4, M-a à M-g, f1 à f8 ; la troisième : G-A à G-C, M-1 à M-11, f-1 à f-14 ; la quatrième : G-1 à G-3, M-A à M-I, f-a à f-h ; la cinquième : G-1, M-1 à M-8, f-1 à f-7 ; la sixième : G-1, M-1 à M-5, f-1 à f-6 ; la septième, qui le juge validable : M-1 à M-4, f-1 à f-8) et après deux précisions du mainteneur du 2026-12-14 (« faire mieux » qu'Unreal, pas pareil, et signaler les meilleures techniques trouvées ; « il faut que ça fonctionne sur tous les OS, pas uniquement sur Apple ») ; les décisions de l'agent qui conduit (DEC-090) aux points 4.2, 4.4, 4.7, 4.8, 12 et 19 ; numéro vérifié le 2026-12-14 sur `develop` et sur les branches locales : aucun autre amendement 3 ; **pour DEC-319** (« Avancer la géométrie massive ») : la part de la géométrie virtualisée de P10 qu'il faut pour **ne jamais faire moins bien que le moteur étudié sur la scène « énorme maillage » de CMP-2, ni en images par seconde, ni en mémoire de géométrie résidente, ni en taille sur disque (visée : **strictement moins**), ni en fidélité d'image, ni en vitesse d'arrivée du détail, ni en temps de construction** (DEC-069), **sur toutes les plateformes** (DEC-148, DEC-142), et rien de plus ; **la question 8 du §13.4 est tranchée (b) par le mainteneur** ; **aucune promesse retirée (DEC-264)** : ce que ce design promettait reste (le format du §3.7 reste celui des maillages sans hiérarchie), et P10 garde tout ce qui n'est pas avancé (point 5) ; **un sous-module neuf, `render_dense`** ; **trente-huit réglages neufs**, et huit réglages existants qui prennent un sens de plus ; **six lots neufs** (`geometrie-compacte`, `rendu-hierarchie`, `rendu-flux-geometrie`, `flux-gdeflate`, `rendu-tramage-micro`, `bench-cmp-massive`, ce dernier découpé de `bench-cmp`), **trois lignes de lot changées** (`geometrie-niveaux`, `geometrie-hierarchie`, `bench-prep-tramage-micro`) et **quatre demandes à `gpu.md`** (point 14 ; leurs numéros accordés à la fusion par l'agent qui conduit) ; aucune crate neuve ; **deux dépendances externes neuves**, en Rust pur et sous licence MIT, un écart à la stack déclaré (point 4.8) : `lz4_flex` 0.14.2 et `ruzstd` 0.9.1, sans leurs options par défaut, sans aucune dépendance tirée ; aucun `unsafe` neuf hors des frontières. Le statut et le bloc « Validation » ne changent pas.) : la géométrie dense, avancée de P10

1. **Résumé pour le mainteneur.** Sur une scène faite d'**un seul maillage énorme** (une grotte, une
   statue numérisée, un relief de cent millions de triangles), le moteur étudié affiche à peu près
   autant de triangles qu'il y a de pixels, quelle que soit la taille du maillage ; il dessine les
   triangles minuscules par un programme de calcul ; il ne garde sur la carte que le détail dont la vue
   a besoin, lu du disque à la demande ; et il garde sur disque un format compressé. Ce design, tel que
   validé, ne choisissait le détail qu'**objet par objet** : un maillage énorme vu de l'intérieur aurait
   gardé tout son détail, même au loin, et perdu (§13.2). Cet amendement avance **six morceaux**, et
   seulement eux : (a) la **construction de la hiérarchie** des paquets de triangles ; (b) un **format
   en mémoire qui garde la précision du format validé** ; (c) le **choix du détail par morceau de
   surface**, à l'erreur d'un pixel, avec une marge contre le clignotement ; (d) le **tri des paquets
   par la carte**, caché ou pas, sans retard ; (e) la **résidence par morceau sous un budget plus petit
   que le sien, et la lecture du disque compressé à la demande**, sans jamais de trou ; (f) le **dessin
   logiciel des triangles minuscules**, pris seulement là où la mesure le dit plus rapide. **Chaque
   morceau a son chemin sur chaque plateforme** (Windows, Linux, Android, macOS, iOS, consoles ; point
   14) : la machine de mesure n'en est qu'une. **La première image 3D n'attend rien de neuf** : aucun
   de ces lots n'est sur son chemin ; ils passent avant toute mesure de CMP-2. **Restent à P10** : le
   transcodage des pages par la carte comme chemin par défaut, les ressources éparses, les ombres
   virtuelles, les rayons, le feuillage, les objets déformés. Le point 11 bis dit, honnêtement, **ce qui est meilleur que lui, ce
   qui est seulement à égalité, et ce qui viendra plus tard**.

2. **Le problème, chiffré** (ordres de grandeur **calculés**, non mesurés ; tous à mesurer par les
   bancs du point 12). Écran pris pour exemple : 4 112 × 2 658 pixels (1,09 × 10⁷, l'écran de la
   machine de mesure du moment, jamais une référence, DEC-148). Maillage de 10⁸ triangles, vu de
   l'intérieur.
   - **Détail objet par objet** (ce design avant l'amendement) : le niveau retenu est celui qu'exige
     le point le plus proche ; après le tronc de vision (de l'ordre du quart) et l'occlusion, il reste
     de l'ordre de **10⁷ à 2,5 × 10⁷ triangles**, presque tous plus petits qu'un pixel (§13.2) ; à
     10⁹ triangles de source, **dix fois plus** : le coût suit la taille du maillage.
   - **Détail morceau par morceau à un pixel d'erreur** : de l'ordre d'un triangle pour 1 à 4 pixels
     visibles, soit **3 × 10⁶ à 10⁷ triangles**, et ce nombre **ne dépend plus de la taille de la
     source** : il suit les pixels. Le moteur étudié est dans ce cas.
   - **Le dessin des triangles d'un pixel par le circuit de la carte** : la carte travaille par carrés
     de 2 × 2 pixels, donc au moins quatre fois le travail utile pour un triangle d'un pixel, et, sur
     les cartes à tuiles (Apple, Arm, Qualcomm), chaque triangle passe par le tampon des sommets de la
     tuile, dont le débordement coupe la passe (« rendu partiel », §3.14). À 2 × 10⁹ triangles par
     seconde (**ordre de grandeur supposé**, qu'aucun fabricant ne publie pour ce cas) : **5 à 12 ms**
     pour la première forme, **1,5 à 5 ms** pour la deuxième ; le dessin logiciel est donné « 3 fois
     plus rapide que le matériel en moyenne » par Karis (SIGGRAPH 2021, sur sa carte), soit **0,5 à
     1,7 ms**.
   - **La mémoire résidente** : le moteur étudié ne garde sur la carte que son **réservoir de flux, 512
     Mio par défaut, et ses pages racines** (spec §7 : 512 par défaut ; pages racines allouées d'abord
     par 2 048 pages de 32 Kio, soit 64 Mio, extensibles) : **au moins 576 Mio**. Tout garder résident
     coûterait 1,5 à 2,8 Gio pour 10⁸ triangles.
   - **Le disque** : il garde 11,4 octets par triangle de source **couche générale comprise** (Karis
     2021 : « Compressed sizes are on PC using Kraken at Compression Level 5 »). Le format en mémoire de
     cet amendement en fait environ 18 : il faut un codage propre au disque, plus serré que le sien.
   - **Conclusion** : sans hiérarchie, le plancher de C-10 est perdu d'un facteur de l'ordre de trois
     à dix ; avec la hiérarchie seule, le dessin des triangles minuscules garde un écart de l'ordre de
     trois ; il faut les deux ; et il faut la résidence à la demande et un disque compressé pour ne pas
     perdre en mémoire ni en disque.

3. **Ce qui est avancé, au minimum, et pourquoi chaque morceau est nécessaire pour CMP-2.** La colonne
   de droite ne dit que ce qui est **meilleur** que lui ; ce qui est seulement à égalité est au point
   11 bis.

   | Morceau | Pourquoi CMP-2 le demande (estimé, à mesurer) | Ce qui le livre | Ce qui y est meilleur que le moteur étudié |
   |---------|-----------------------------------------------|-----------------|---------------------------------------------|
   | (a) **la hiérarchie construite** : groupes de paquets voisins simplifiés ensemble, bords verrouillés, erreurs monotones, sphères emboîtées, une forêt d'arbres larges par maillage | sans elle, aucun choix du détail par morceau (point 2, premier tiret) | `geometrie-niveaux`, `geometrie-hierarchie` | erreurs en flottants de 32 bits (lui : demi-flottants, NAN-F10) ; construction bornée en mémoire (NAN-F11) et identique à l'octet quel que soit le nombre de fils (INV-7, non établi chez lui) |
   | (b) **le format en mémoire** : normales et coordonnées de texture en 16 bits comme le format validé, repère tangent compact, positions à largeur variable, bandes à accès direct, sommets partagés dans un groupe (point 4.2) | les octets lus par image | `geometrie-compacte` | une image plus fidèle par défaut : normales de 16 bits par axe (lui : 8 par défaut, jusqu'à 15, spec §7) ; tangentes gardées par défaut, angle sur 12 bits (lui : déduites au pixel par défaut, explicites en option sur 7 bits par défaut, jusqu'à 12, spec §7 : une égalité de capacité, un meilleur défaut) |
   | (c) **le choix du détail par groupe**, sous `render.lod.error_px`, **avec une marge** (point 4.3) | ramène 10⁷ à 2,5 × 10⁷ triangles à 3 × 10⁶ à 10⁷ | `rendu-hierarchie` | une marge qui garde la couverture exacte (lui : aucune) ; un fondu par groupe en option ; une erreur bornée par la taille du groupe |
   | (d) **le tri des paquets par la carte** : tronc, cône, taille, **occlusion en deux phases** avec bits par paquet et par groupe, listes de rejet par défaut (point 4.5) | vue de l'intérieur, la plus grande part est cachée (5 à 10 couches, estimé) | `rendu-hierarchie` sur `rendu-occlusion` | un débordement ne dessine jamais deux fois une surface ni n'en perd une, décidé avant la phase 1 (lui : troncature silencieuse, NAN-F6) |
   | (e) **la résidence par groupe et le disque compressé** (points 4.7 et 4.8) | sans elle, 2,5 à 5 fois sa mémoire résidente ; sans le codage, 1,6 fois son disque | `rendu-hierarchie`, `rendu-flux-geometrie` | une unité de résidence sept à huit fois plus fine que sa page ; un budget plus petit, racines comprises (de l'ordre de 50 à 110 Mio de moins à 4 112 × 2 658, estimé, place perdue de l'allocateur comprise) ; anticipation par le mouvement de la caméra (NAN-F2) ; jamais d'arrêt sur racines (NAN-F1) ; le disque : **à égalité visée, strictement moins à montrer** par le banc |
   | (f) **le dessin logiciel des triangles minuscules**, pris par la table mesurée (point 4.6) | un écart de l'ordre de trois sur le tramage | `rendu-tramage-micro` | les grands triangles au circuit **sans effet de bord dans le fragment** (l'élimination des surfaces cachées des cartes à tuiles gardée ; lui l'écrit par atomique, spec §4.1 point 7) ; un repli en deux passes de 32 bits sans atomique de 64 bits (lui : pas de géométrie virtualisée) |

   **Ce qui n'est pas avancé, parce que CMP-2 n'en a pas besoin** : le point 5.

4. **Comment, morceau par morceau.**

   4.1. **La hiérarchie construite** (`t3dd_geometry`, `geometrie-niveaux` puis `geometrie-hierarchie`).
   L'idée publiée vient de Cignoni et al. (*Batched Multi Triangulation*, IEEE Visualization 2005).
   Notre construction : (1) le premier niveau est celui de `geometrie-L1` ; (2) à chaque niveau, les
   paquets sont **regroupés** par voisinage (arêtes communes, puis proximité), en groupes d'environ
   `render.dense.group_target` paquets ; (3) chaque groupe est **simplifié** par notre simplificateur
   (`geometrie-niveaux`, DEC-146) à `render.lod.reduction_permille` de ses triangles, **les sommets
   partagés avec un autre groupe verrouillés** (par position) : **aucune fissure** ; (4) le résultat est
   redécoupé en paquets, qui forment le niveau suivant ; (5) un groupe dont la simplification garde plus
   de `render.dense.stall_permille` de ses triangles est **calé** : ses paquets deviennent des racines,
   compté (`stalled_groups`) ; la construction s'arrête quand il ne reste qu'un groupe, ou que tous
   calent. **Les racines sont bornées** par `render.dense.roots_max_permille` de la source (au-delà,
   dit au rapport, `roots_over_bound`) ; leur mémoire est comptée et entre dans le budget résident
   (point 4.7) ; un maillage dont les racines ne tiennent pas dans ce budget est refusé par le code
   existant `render.scene_over_budget`, jamais un arrêt. **Les deux coutures de `geometrie-L1`** :
   `G/src/grid.rs` reçoit la borne d'étendue d'un paquet de la disposition (16 bits pour le §3.7 ; 31
   bits pour le format du point 4.2) **et, pour ce format, borne aussi l'étendue du maillage à 2³¹ − 1
   pas** (f-1 : la borne de `grid.rs`, ±(2³¹ − 1) depuis l'origine, permettrait une étendue de 2³² − 2
   pas, qu'une racine ne tiendrait pas) : au-delà, la grille grossit, dit par
   `geometry.precision_lowered` ; `G/src/cluster.rs` reçoit cette borne en paramètre au lieu de 16 bits,
   et une entrée « région » qui découpe en paquets les triangles d'un groupe simplifié, arêtes de bord
   comptées. **Erreurs et sphères** : l'erreur d'un groupe est le maximum de l'erreur mesurée de sa
   simplification et de celles de ses enfants (monotone ; vérifiée, refus `geometry.error_not_monotone`
   sinon) ; la sphère de détail d'un groupe englobe celles de ses enfants. **L'erreur compte l'écart des
   normales**, comme le fait aussi le moteur étudié (sa simplification pondère normales, tangentes,
   couleurs et coordonnées, spec §4.1 point 4 ; c'est donc une égalité, point 11 bis) : le maximum de
   l'écart géométrique et de `render.dense.normal_error_weight` fois l'écart des normales ramené en
   mètres (le sinus de l'angle, multiplié par le rayon du triangle d'origine) ; **ce terme est déjà borné
   par la taille du triangle qui le porte** (le sinus ne dépasse pas 1), l'équivalent de la borne par
   l'aire cumulée des triangles que le moteur étudié applique à son erreur : une égalité. Des erreurs
   d'attributs trop hautes épuisent le budget de flux (zeux.io, *Billions of triangles redux*, 2026 :
   la borne par la longueur des arêtes fait passer la géométrie de 996 à 941 Mo, la borne par l'aire
   cumulée à 678 Mo, et l'auteur écrit « this problem has already been solved in Unreal Engine: their
   simplifier clamps the computed error to the accumulated triangle area ») ; **la borne par la plus
   longue arête du groupe reste en filet** ; `bench/rendu-dense` publie la mémoire résidente en fonction du poids. **Le
   simplificateur** doit savoir, en plus : verrouiller des sommets donnés, rendre l'écart des normales,
   et simplifier **une région** sur des tableaux locaux (zeux.io, 2025 : effacer un tableau à la taille
   du maillage par groupe dominait la construction). **L'en-tête** garde ses 64 octets ; son champ
   `group` porte **le groupe dont le paquet est un enfant** ; dans un maillage **sans** hiérarchie, il
   reste **0** (l'essai de `crates/t3dd_geometry/tests/build.rs` tient) ; dans un maillage à hiérarchie,
   une racine porte **`NO_GROUP = u32::MAX`**, écrit dans `shaders/meshlet.slang` et essayé
   (`root_meshlet_has_no_group`) ; `self_error` vaut l'erreur du groupe qui l'a produit (0 au premier
   niveau), `parent_error` celle du groupe dont il est l'enfant (`+∞` pour une racine). `page` reste
   réservé à P10. `MESHLET_FORMAT_VERSION` monte d'un cran. **L'indice d'un paquet dans la hiérarchie**
   est son rang dans le tableau des en-têtes du maillage, niveaux à la suite, et, dans un niveau,
   groupe-enfant après groupe-enfant (l'unité de résidence, point 4.7) ; c'est l'indice de ses bits de
   visibilité. Trois tableaux neufs, `Pod` : les **groupes** (`MeshletGroup`, 32 octets : sphère de
   détail, erreur en mètres, premier enfant, nombre d'enfants, niveau), les **origines** (4 octets par
   paquet : le groupe qui l'a produit, `NO_GROUP` au premier niveau) et la **forêt** (`TreeNode`, 48
   octets, point 4.4), générés d'une source Slang (`shaders/hierarchy.slang`). **Déterminisme** : mêmes
   octets avec 1, 4 ou tous les fils. **Mémoire de pointe** bornée par `render.dense.build_budget_mib` ;
   au-delà, refus `geometry.build_over_budget`, et le maillage suit le point 4.9. **Qui en reçoit une** :
   un maillage d'au moins `render.dense.min_triangles` triangles, quand `render_dense` est pris.
   **Esquisse** :

   ```rust
   // t3dd_geometry — lots geometrie-hierarchie and geometrie-compacte
   pub const NO_GROUP: u32 = u32::MAX;
   pub struct HierarchyParams { pub group_target: u16, pub reduction_permille: u16, pub stall_permille: u16,
                                pub roots_max_permille: u16, pub normal_error_weight: f32, pub tree_arity: u8,
                                pub build_budget_bytes: u64, pub compact: CompactParams }
   pub struct CompactParams { pub normal_bits: u8, pub tangent_angle_bits: u8, pub keep_tangents: bool, pub uv_bits: u8 }
   pub struct MeshletHierarchy { /* groups: [MeshletGroup], origins: [u32], nodes: [TreeNode], level_roots, depth, report; Pod arrays */ }
   #[repr(C)] pub struct MeshletGroup { /* 32 bytes, generated from shaders/hierarchy.slang */ }
   #[repr(C)] pub struct TreeNode { /* 48 bytes, generated from shaders/hierarchy.slang */ }
   pub fn build_meshlet_hierarchy(data: &MeshData<'_>, mesh: &BuiltMesh, params: &HierarchyParams)
       -> Result<MeshletHierarchy, GeometryError>;
   ```

   4.2. **Le format en mémoire** (`geometrie-compacte`). Il vaut pour les maillages à hiérarchie (une
   disposition `Compact` de plus dans `AttributeSet`) ; le format du §3.7 reste celui des autres. Chaque
   lecteur passe par **une seule bibliothèque de lecture**, `shaders/compact.slang`, importée par le
   tramage du circuit, le dessin logiciel et `surface.slang`. **La beauté prime** (décision de l'agent
   qui conduit) : la mémoire résidente est tenue par le budget du point 4.7, le disque par le codage du
   point 4.8, pas par des bits retirés.
   - **Positions à largeur variable** : l'origine du paquet dans la grille du maillage (les 12 octets du
     §3.7) et, dans les bits 16 à 30 du mot `displacement_bound` (le bit 31 reste réservé), **trois
     largeurs de 5 bits** (0 à 31 bits par axe) ; un sommet est un décalage entier, exactement la
     position du §3.7 ; deux paquets qui partagent un sommet le décodent à la même valeur : **aucune
     fissure**.
   - **Normales** octaédriques sur `render.dense.normal_bits` bits par axe, **16 par défaut** (le format
     validé ; lui : 8 par défaut, spec §7). **Tangentes** (M-9), quand le maillage les donne
     (`render.dense.tangents = stored`, le défaut, comme le format validé) : **un repère compact**, la
     normale ci-dessus plus **l'angle de la tangente autour d'elle** sur `render.dense.tangent_angle_bits`
     bits (**12 par défaut**) et le bit d'orientation (zeux.io, *Quantizing tangent frames*, 30 avril
     2026 : `oct11x2+a10` tient le repère en 32 bits avec une tangente à 0,09° d'erreur moyenne et une
     normale meilleure que le SNORM de 10 bits) ; à 2 × 16 bits plus 12 bits plus 1, soit 45 bits au lieu
     de 65 pour la forme du §3.7, l'angle tombe à 0,09° par pas, une erreur moyenne de l'ordre de 0,02°,
     sous les 0,033° du SNORM de 10 bits ; décodage : de l'ordre de 50 opérations (même source).
     `derived` (la tangente reconstruite au pixel, la forme du moteur étudié) reste une option mesurée.
   - **Coordonnées de texture** sur la plage du paquet (`uv_ranges`, amendement 1 point 6), sur
     `render.dense.uv_bits` bits, **16 par défaut**, sur une grille commune au jeu : **sans fissure de
     texture**.
   - **Le format à 10 bits** (normales et coordonnées sur 10 bits) reste **une option mesurée**, prise
     seulement si son image reste strictement plus fidèle que celle du moteur étudié (point 12).
   - **Couleurs de sommet** : celles de l'amendement 1 point 5, inchangées.
   - **Indices en bandes généralisées à accès direct** (Kuth et al., 2024 ; le moteur étudié range aussi
     ses index en bandes, spec §4.1 point 6 : une égalité de principe). Par paquet, **trois masques de
     bits par triangle** (quatre mots de 32 bits chacun pour 128 triangles) : **redémarrage** (le
     triangle ouvre une bande neuve et émet trois coins), **côté** (de quel côté la bande tourne),
     **neuf** (un bit par coin émis : le coin est un sommet propre neuf, rangé dans l'ordre du premier
     emploi, donc sans indice) ; puis la liste des indices de 8 bits des coins **repris**. **Le triangle
     `t` se décode seul** (f-2) : son premier coin émis a le rang `e = t + 2·r`, `r` le nombre de
     redémarrages avant `t` (`countbits` sur le masque des redémarrages) ; chaque coin émis de rang `k`
     vaut, s'il est neuf, le nombre de bits « neuf » avant `k` (`countbits`), sinon l'entrée de rang
     `k − ce nombre` de la liste des repris ; un triangle qui n'est pas un redémarrage reprend ses deux
     autres coins du triangle d'avant, choisis par le bit de côté, et, si le côté vient de changer, du
     dernier triangle de l'autre côté, trouvé par `firstbithigh` sur le masque des côtés ; une dizaine
     à une vingtaine d'opérations sur entiers. **Ordonnanceur glouton**, l'optimal par programme linéaire
     en option du banc. **Recompté** (estimé) : 3 bits de masques par triangle plus environ un coin repris
     tous les quatre triangles à 8 bits, **environ 0,8 octet par triangle**.
   - **Comment chaque chemin de tramage les lit, et à quel coût** (estimé, à mesurer par
     `bench/rendu-dense`, sur chaque plateforme) : **`instances`** : chaque appel du shader de sommets
     décode son triangle et lit son sommet (trois décodages par triangle) ; **`indices`** : le calcul qui
     écrit la liste compacte décode une fois par triangle et écrit trois indices de 32 bits (12 octets
     transitoires par triangle tramé) ; **`mesh`** : une voie par triangle et une par sommet, chacun
     décodé une fois, la forme la moins chère ; **le dessin logiciel** suit la forme `mesh`. Le coût entre
     dans la table mesurée par carte (`raster_path`, §3.13).
   - **Table de réemploi des sommets** : un sommet appartient au premier paquet **du même groupe-enfant**
     qui l'emploie ; les autres le **nomment** par une **référence de 16 bits** (f-3) : bits 0 à 7, le
     rang du sommet dans son paquet propriétaire ; bits 8 à 15, l'écart entre le rang du paquet qui nomme
     et celui du propriétaire (1 à 255) ; deux références par mot, après les sommets propres. **Jamais
     hors du groupe**, l'unité de résidence (essai `references_never_leave_their_group`). **Le sens des
     champs de l'en-tête dans ce format** : « début des sommets » est l'indice du mot du flux des
     sommets où commencent les sommets propres, suivis du nombre de références puis des références ;
     « début des triangles » est l'indice du mot du flux des bandes où commencent les trois masques puis
     la liste des repris ; « nombre de sommets » compte les sommets propres.
   - **Taille en mémoire** (estimé, à mesurer) : par sommet propre, 3 × 11 bits de position, 32 bits de
     normale, 32 bits de coordonnées : environ 12 octets (environ 14 avec le repère tangent) ; environ
     0,5 sommet propre par triangle : 6 octets ; références : environ 0,35 ; bandes : environ 0,8 ;
     en-tête et plages : environ 0,8 ; tableaux de la hiérarchie : environ 0,05 ; soit **environ 8 octets
     par triangle de la hiérarchie** (environ 9 avec tangentes), et, à 2,04 triangles de hiérarchie par
     triangle de source (882 × 10⁶ pour 433 × 10⁶, Karis 2021), **environ 16 octets par triangle de
     source résident**. C'est le format que la carte lit ; le disque en garde un autre (point 4.8).
   - **Le risque, dit** : la lecture de champs de largeur variable coûte du calcul ;
     `bench/rendu-dense` mesure ce format contre le §3.7 sur chaque carte disponible ; un écart en
     défaveur des images par seconde au-delà du bruit est un défaut à corriger dans le format (largeurs
     alignées, lecture par mots), jamais une perte acceptée sans le dire au mainteneur.

   4.3. **Le choix du détail, par groupe, avec une marge.** Pour une vue, `e(G)` est l'erreur du groupe
   `G` projetée en pixels : son erreur en mètres, mise à l'échelle par le plus grand axe de l'instance
   (leçon D-5 de Trillion3D), au point de sa sphère le plus proche de la caméra, comparée au seuil
   `τ = render.lod.error_px` (multiplié par le biais de la vue et de l'instance, et exprimé en pixels
   **de la sortie** : quand la vue rend à une définition plus basse que la sortie, pour un agrandisseur,
   le détail ne baisse pas pour autant, f-11 ; EX-4 de la spec).
   - **La décision est une fonction pure, la même partout** : **`refine(G)`** vaut vrai si et seulement
     si (1) la sphère de `G` est dans le tronc, (2) les enfants de `G` sont résidents (la table de
     résidence **figée pour toute l'image**), et (3) `e(G) > τ`, ou bien le bit « à affiner » de `G`
     **dans la couche de l'image d'avant** était levé et `e(G) > τ·(1 − h)`,
     `h = render.dense.hysteresis`. Elle ne lit jamais la couche en cours d'écriture. Le groupe d'un
     paquet se lit dans son en-tête, celui qui l'a produit dans `origins` : toute passe, toute phase,
     avec ou sans listes de rejet, calcule la même décision.
   - **La règle de la coupe** : un paquet `c`, enfant de `Q` et produit par `P`, est **dessiné** si
     `refine(Q)` et non `refine(P)` (une racine : `Q = NO_GROUP`, toujours vrai ; un paquet du premier
     niveau : `P = NO_GROUP`, toujours faux).
   - **Pourquoi la couverture reste exacte** : il suffit que `refine(P)` entraîne `refine(Q)` pour tout
     `P` plus fin que `Q`. (1) Le tronc : la sphère de `P` est dans celle de `Q`. (2) La résidence : la
     règle de fermeture du point 4.7. (3) L'erreur : `e(P) ≤ e(Q)` ; avec la marge, si `refine(P)` vient
     du bit, `P` était à affiner à l'image d'avant, donc `Q` aussi (par récurrence depuis la première
     image), et `e(Q) ≥ e(P) > τ·(1 − h)`.
   - **La couche de l'image** : effacée d'abord ; le parcours y écrit `refine(G)` pour chaque groupe
     qu'il décide ; un groupe non décidé y vaut « pas à affiner ». C'est juste : le parcours n'élague que
     ce qui est hors du tronc ou ne peut contenir aucun groupe à affiner ; une région en « racines
     seules » (point 4.5) ne décide aucun groupe. Le bit est un **historique de la vue**, sous
     `render.cull.meshlet_bits_budget_mib` ; sans bits, la règle prend `τ` seul : juste, sans marge.
   - **Le coût de la marge** (estimé) : au pire **+38 %** de triangles à `h = 0,15` (`1/0,85²`), si toute
     la coupe était dans la bande ; **de l'ordre de +5 à +20 %** en mouvement. `render.dense.hysteresis`
     est réglé par `bench/rendu-dense` entre 0 et 0,3 (bascules par seconde contre triangles).
   - **Forcer** : un niveau forcé `k` devient le seuil en mètres `E_k`, la plus grande erreur des paquets
     du niveau `k` : la coupe reste exacte (`forced_level_gives_a_valid_cut`).
   - **Raccourci** : une instance dont aucun groupe producteur de ses racines ne peut être à affiner même
     avec la marge (sous `τ·(1 − h)`) dessine ses racines sans parcourir la forêt (la forme de
     `vk_lod_clusters`).
   - **Le fondu tramé par groupe**, en option éteinte : quand un groupe change d'état, ses enfants et ses
     sorties sont dessinés ensemble pendant `render.lod.dither_ms` sous deux motifs complémentaires ;
     l'âge du changement est un octet par groupe, en images, saturé à 255 ; allumé par
     `render.lod.dither`. Sur la surface, la couverture reste exacte pixel par pixel ; à la silhouette,
     les deux contours diffèrent d'au plus l'erreur du groupe, sous `τ` pixels : un pixel de cette bande
     peut montrer le fond une image sur deux pendant le fondu ; mesuré par la mire `object-detail`, d'où
     le défaut éteint.

   4.4. **Le parcours sur la carte : une forêt d'arbres larges, par tours.** **Un arbre par niveau du
   graphe**, comme l'étalon `clusterlod`, mais **de 32 enfants par nœud** (`render.dense.tree_arity`,
   une voie d'un groupe SIMD par enfant ; la largeur est lue de l'appareil, demande G-R1) et **sans
   arbre d'arbres** : les racines des arbres de niveau sont semées par l'étape des instances, qui saute
   un niveau dont aucun groupe ne peut être à affiner. **Pourquoi par niveau** : les erreurs d'un niveau
   sont du même ordre, l'élagage par l'erreur coupe net. **Pourquoi large** : 10⁸ triangles font de
   l'ordre de 5 × 10⁴ groupes au premier niveau ; 32 enfants les tiennent en **4 tours**, là où quatre
   enfants en demandent de l'ordre de 8. **La construction** : par étages, nœuds rangés par l'ordre de
   Morton du centre de leur sphère, pris par paquets de `tree_arity` ; le regroupement de l'étalon
   (`meshopt_spatialClusterPoints`) est comparé au banc (DEC-130). **Un nœud** (`TreeNode`, 48 octets) :
   la sphère qui englobe les sphères de son sous-arbre, la plus grande erreur de groupe, la plus petite
   erreur de production, premier enfant, nombre et sorte des enfants, et **les bornes de son sous-arbre**
   (nombres de nœuds, de groupes et de paquets). **Élagage prudent** : un sous-arbre est laissé quand
   aucun groupe ne peut être à affiner (sous `τ·(1 − h)` au point le plus proche) ou quand il est hors du
   tronc ; laisser un sous-arbre « trop grossier » n'est pas pris (la marge pourrait alors dessiner deux
   fois). **Deux formes du parcours, toutes deux écrites** (M-7, DEC-142), choisies par la ligne
   `traversal` de la table (`render.dense.traversal`) :
   - **par tours**, partout : un tour est un lancement indirect, un groupe SIMD par paire (instance,
     nœud) ; le dernier groupe arrivé (compteur atomique) écrit les arguments du tour suivant, sans
     attente active. Le nombre de tours est la plus grande profondeur d'arbre des maillages résidents,
     connue au point de service ; un maillage plus profond fait réenregistrer la contribution en fond, et
     d'ici là ses instances dessinent leurs racines, comptées ;
   - **par fils persistants** (Karis 2021 : « 25 % faster on average », sur PC) : un seul lancement, une
     file partagée, sans vidange entre niveaux, **permis sous toutes les API** (G-2 de la quatrième
     conformité). **Sûr sans garantie de progression** : un groupe qui trouve la file vide alors qu'il
     reste du travail en cours n'attend qu'au plus `render.dense.persistent_spin_limit` tours, puis sort ;
     aucun groupe n'attend donc sans fin un autre ; à la fin du lancement, tous les producteurs ont fini
     et tout est écrit, et **un lancement indirect de la forme par tours prend ce qui reste**. **Le
     protocole de la file** (M-3) : chaque case porte une **marque « prête »** (le numéro du passage
     d'écriture) ; un producteur prend sa case par une addition atomique sur la queue, y écrit l'élément,
     puis publie la marque par une écriture atomique de **relâche** ; un consommateur prend un indice par
     une addition atomique sur la tête, puis lit la marque par une lecture atomique d'**acquisition** ;
     s'il a pris une case **réservée mais pas encore prête**, il n'attend qu'au plus la même borne, puis
     **range l'indice pris dans une liste de reste** (addition atomique) et sort. **La liste de reste**
     tient au plus une entrée par groupe persistant (un groupe entier ne prend qu'un indice à la fois, par sa première voie, et sort aussitôt qu'il en range un) : sa
     capacité est le nombre de groupes du lancement, connu à l'enregistrement. **Un indice pris au-delà de
     la capacité de la file** est rendu sans lecture, et la poussée qui l'aurait rempli a déjà levé le
     bit « débordée » de son instance (point 4.5, région grossière). **Le relais par tours** lit la liste
     de reste et les cases de [tête, queue), **chacune seulement si sa marque vaut le numéro du passage**
     (la tête peut dépasser la queue quand des consommateurs prennent un indice sur une file vide : une
     case d'un passage d'avant n'est jamais reprise) ; aucun élément n'est perdu, aucun n'est repris deux
     fois. Un compteur des éléments en vol dit quand la file est finie. **L'ordre mémoire, par API, lu au
     démarrage** (sinon, la forme par tours) : Direct3D 12, tampons `globallycoherent`,
     `DeviceMemoryBarrier()` **entre l'écriture de l'élément et la marque, et après la lecture de la
     marque, avant la lecture de l'élément** (HLSL n'a pas d'atomique d'acquisition) ; Vulkan, le modèle
     mémoire (atomiques de portée `Device`, sémantique `Release` et `Acquire`) : `vulkanMemoryModel` et
     `vulkanMemoryModelDeviceScope` sont requises par Vulkan 1.3, le plancher de `gpu.md` (`vulkan-L1`),
     donc toujours présentes ; la lecture n'est qu'une vérification ; Metal, seulement si la version du
     langage lue est **MSL 3.2 ou plus et la carte une carte d'Apple** (famille Apple lue) : la
     spécification du langage de Metal (version 4.1, §4.8 `coherent(device)`, §6.16.2 `thread_scope`,
     §6.16.3 `atomic_thread_fence`) réserve ces fonctions aux puces d'Apple ; sur une carte séparée (Mac
     à processeur Intel), **par tours**, et le choix forcé `persistent` y est refusé et dit. **La forme
     selon la version** (§6.16.1) : sous MSL 3.2 à 4.0, une barrière ne prend que `memory_order_seq_cst`,
     donc des barrières `seq_cst` de portée `thread_scope_device` autour d'atomiques relâchés, les
     tampons de la file en `coherent(device)` ; dès MSL 4.1, la marque publiée en relâche et lue en
     acquisition ; consoles, le kit ; **sous
     WebGPU, des atomiques relâchés sans barrière de portée appareil : la forme par tours seulement**. La
     sûreté ne dépend plus de `[forward_progress]` ; seule la vitesse en dépend, ce qui est le repli que
     `gpu.md` donne à cette capacité (« algorithmes sans attente active »). **Contexte** (f-1) : Sorensen
     et al., *Specifying and testing GPU workgroup progress models*, OOPSLA 2021 (DOI 10.1145/3485508),
     montrent que les cartes d'Apple et d'ARM ne suivent pas le modèle de progression supposé jusque-là, et
     que la terminaison diffère d'un fabricant à l'autre : d'où une forme qui ne suppose **aucun** modèle
     de progression, la borne et le relais. **Choisie carte par carte** par la ligne `traversal` de la table,
     mesurée par `bench/rendu-dense` (les deux formes, sur chaque plateforme disponible). La demande à
     `gpu.md` de lire la garantie par fabricant devient **facultative** : là où la garantie est lue, elle
     lève seulement la borne. Essai **`persistent_traversal_finishes_without_progress_guarantee`** : sur
     le backend de référence, qui ordonnance à son gré, un groupe retenu exprès **avant** sa prise, puis un
     autre retenu **entre la réservation d'une case et son écriture**, et des cases d'un passage d'avant
     laissées en place ; **et, sur de vraies cartes**, sous l'étape des shaders scellés de la machine
     de mesure et dans `bench/rendu-dense` sur chaque carte disponible, un essai de type « litmus »
     (beaucoup de producteurs retenus au hasard, coupe comparée à la forme par tours, mille passages) :
     le backend de référence ne réordonne rien, et ne peut donc pas voir une barrière manquante ; le
     parcours se termine et donne la
     même coupe que la forme par tours.
   **Coût estimé** (à mesurer) : de l'ordre de 10⁵ à 10⁶ tests de 48 octets par image, soit 5 à 50 Mo
   lus, de l'ordre de 0,1 ms sur une carte de 400 Go/s (la machine de mesure du moment, un exemple, jamais
   supposé). **Plusieurs vues** : une dimension du lancement par vue (Q-12), les vues d'ombre de P3c
   comprises.

   4.5. **L'occlusion en deux phases, avec la hiérarchie, ses files et ses demandes.**
   - **La forme** du §3.10 reste : phase 1, ce qui était visible ; pyramide de la profondeur fraîche ;
     phase 2, tout le reste contre elle. **Le piège** du §3.10 est levé par les bits de groupe : chaque
     paquet dessiné lève son bit et ceux de son groupe-enfant `Q` et de son groupe-producteur `P` ; un
     paquet de la coupe va en phase 1 si son bit était levé ou, nouveau dans la coupe, si le bit de `P`
     ou de `Q` l'était ; jamais une erreur : la phase 2 reteste tout ce que la phase 1 n'a pas tramé.
   - **L'occlusion pendant le parcours, par listes de rejet, prise par défaut** (G-A ; la forme du moteur
     étudié, spec §4.1 points 4 et 6, et de `vk_lod_clusters`, `docs/raster_twopass_culling.md`) : la
     phase 1 du parcours teste aussi instances, nœuds et groupes contre la pyramide **de l'image
     d'avant** ; ce qui y est caché n'est pas descendu mais rangé dans des listes de rejet (instances,
     nœuds, groupes, masque des paquets rejetés), filtrées d'abord contre le tronc courant ; après la
     pyramide fraîche, la phase 2 ne reprend que ces listes. Les décisions de détail y sont les mêmes
     parce que `refine` est pure ; essai `reject_lists_change_no_decision` (un paquet dont la boîte
     dépasse la sphère de son nœud compris). Rien n'est éliminé sur la pyramide d'avant, seulement remis.
     `render.dense.traversal_occlusion` vaut `reject_lists` par défaut ; `off` reste une option, que le
     banc compare.
   - **Les demandes de flux et les âges s'écrivent après le test d'occlusion** (G-A) : un **paquet
     visible** de la coupe (tramé dans sa phase, la phase 2 contre la pyramide fraîche) **pose l'âge** du
     bloc de son groupe-enfant `Q` et **demande les enfants de son groupe producteur `P`** s'ils manquent
     et si `e(P)` dépasse le seuil d'anticipation (point 4.7). Un groupe caché ne demande rien et ne
     rajeunit pas : la mémoire suit **les surfaces vues**, pas les couches cachées.
   - **Les bits** : par instance à hiérarchie et par vue, un bit par paquet de tous les niveaux, deux bits
     par groupe et par couche (à affiner, visible ; deux couches) et, si le fondu est allumé, un octet par
     groupe ; sous `render.cull.meshlet_bits_budget_mib`, comptés par `render.scene.get`.
   - **Toutes les réserves se prennent avant la phase 1.** La passe **`dense_settle`**, entre la fin de la
     coupe (phase 1 du parcours) et le tramage de la phase 1, (1) vérifie qu'aucune poussée n'a été
     refusée par une file des tours (`render.dense.queue_capacity`), une liste de rejet
     (`render.dense.reject_capacity`) ou la liste de la phase 2 (`render.dense.candidate_capacity`), et
     que les bornes des sous-arbres rejetés tiennent dans ce qui reste ; (2) réserve, d'**une addition
     atomique par instance**, la place de toute sa coupe (phases 1 et 2, plus la borne de ses rejets) dans
     la liste visible (`render.cull.visible_capacity`, §3.14).
   - **Le repli, au grain de la région** (M-6) : un débordement ne touche que **le sous-arbre de niveau
     qui l'a causé**. Ce sous-arbre devient une **région grossière** : ses groupes sont tenus pour « pas à
     affiner » pour toute l'image, **dans tous les niveaux plus fins sur la même étendue** (la région est
     la sphère du nœud refusé, et la règle s'applique à tout groupe dont la sphère y est contenue), ce qui
     garde la fonction monotone, donc la couverture exacte : la région montre ses sorties plus grossières,
     le reste de l'instance garde son détail. Une liste des régions grossières, de capacité fixe
     (`render.dense.coarse_regions`), est lue par la fonction `refine` de l'image ; si elle déborde à son
     tour, l'instance entière passe en racines seules (le dernier repli). **Pour l'énorme maillage, le
     repli ne doit pas servir** : les capacités sont **dimensionnées dès l'enregistrement** par les bornes
     des arbres du maillage (une file d'au moins le nombre de nœuds de son plus grand arbre de niveau, une
     liste de la phase 2 d'au moins son nombre de paquets ; pour 10⁸ triangles, de l'ordre de 1 Mio et
     16 Mio) ; seules des milliers d'instances denses à la fois peuvent déborder, et alors une image au
     plus avant que la capacité grandisse ; ces images sont comptées dans C-6 et dans l'écart d'image du
     banc. Compteurs : `render.cull.stats` (`queue_overflow`, `reject_overflow`, `phase2_overflow`,
     `visible_reserve_refused`, régions grossières, instances en racines seules) ; événement
     `render.cull_overflow` (regroupé). Essais `queue_overflow_never_doubles_a_surface`,
     `visible_reserve_is_taken_before_phase_one`, `coarse_region_keeps_the_rest_of_the_instance`.

   4.6. **Le dessin logiciel des triangles minuscules** (`rendu-tramage-micro`).
   - **Le tri** : un paquet va au dessin logiciel si sa sphère se projette sur au plus
     `render.dense.micro_max_px` pixels de diamètre, s'il ne coupe pas le plan proche, et si la ligne
     `micro_raster` de la table de l'appareil dit `software` ; sinon au circuit (§3.13). Les deux sortes
     prennent leur case dans la réserve de l'instance (`dense_settle`), les matériels depuis le début,
     les logiciels depuis la fin.
   - **Le dessin** : un groupe de calcul par paquet ; sommets décodés une fois en mémoire partagée (par
     `compact.slang`), puis un fil par triangle : arêtes en virgule fixe à `render.dense.subpixel_bits`
     bits, la règle de couverture du circuit (centres de pixel, « haut et gauche »), rejet des faces
     arrière et des triangles sans aire, boîte d'au plus `micro_max_px` de côté ; chaque pixel couvert
     écrit **`atomic_max((profondeur inversée << 32) | charge utile)`** dans le **plan logiciel** (64 bits
     par pixel, transitoire, effacé une fois par image). Même code, même virgule fixe à chaque passage :
     même profondeur au bit près.
   - **L'ordre dans une phase** : le circuit d'abord (grands triangles, test de profondeur, élimination
     des surfaces cachées gardée), puis le calcul, qui lit la profondeur du circuit et saute ce qui est
     déjà plus proche.
   - **Le contrat reste un** : `shaders/surface.slang` et la pyramide lisent les deux plans du circuit et
     le plan logiciel et gardent le plus proche (à profondeur égale, la plus grande charge utile).
     `bench/rendu-dense` mesure le coût de cette lecture double (estimé : 8 octets de plus par pixel et
     par lecteur) contre une conversion plein écran, prise si elle gagne.
   - **L'effacement** du plan logiciel : en entier (83 Mio à 4 112 × 2 658), ou par les tuiles écrites à
     l'image d'avant (carte d'un bit par tuile de `render.dense.soft_clear_tile_px` pixels de côté : 21
     Kio au défaut) ; la ligne `soft_clear` tranche.
   - **Les atomiques de 64 bits, plateforme par plateforme** : Direct3D 12, modèle 6.6 (tampons bruts,
     obligatoire ; textures typées si `AtomicInt64OnTypedResourceSupported`) ; Vulkan,
     `shaderBufferInt64Atomics` (tampons) et `shaderImageInt64Atomics` de `VK_EXT_shader_image_atomic_int64`
     (images), lus au démarrage ; Metal, Apple8 sous macOS (minimum et maximum sur tampons et textures),
     Apple9 et plus partout ; consoles, le kit ; WebGPU (export), absent. **Sans elles** : le **plan B en
     deux passes de 32 bits**, par phase, séparées par une barrière, sur un plan de profondeur et un plan
     de charge effacés une seule fois par image : **passe A**, `old = atomic_max(profondeur, d)`, et, si
     le fil a relevé la profondeur, il remet aussitôt à 0 la charge de ce pixel ; **barrière** ; **passe
     B**, aux pixels où la profondeur du triangle est égale à celle du plan, `atomic_max(charge, payload)`.
     La remise à 0 empêche qu'une charge de la phase 1 reste à la profondeur d'un triangle plus proche de
     la phase 2 ; entre triangles de même profondeur, la plus grande charge l'emporte, quel que soit
     l'ordre. **Coût** (estimé) : la passe B, de 0,6 à 1 fois la passe A ; le plan B, de 1,6 à 2 fois le
     dessin en 64 bits ; la table le mesure contre le circuit seul.
   - **Aucune forme n'est supposée gagner** : `bench-prep-tramage-micro` mesure circuit contre calcul pour
     des triangles de 0,5 à 64 pixels (rendus partiels relevés là où l'outil du fabricant les donne) ; la
     table de chaque appareil prend l'option la plus rapide au-delà du bruit ; **sans mesure, `hardware`**.

   4.7. **La résidence par groupe, sous un budget.**
   - **L'unité** est **le groupe** : ses paquets enfants, voisins dans le tableau, avec leurs sommets et
     leurs bandes (aucune référence de la mémoire n'en sort) ; environ 2 000 triangles à 8 ou 9 octets,
     soit **16 à 18 Kio** au format du point 4.2 (« The streaming system operates at the granularity of
     geometry groups », `vk_lod_clusters`) : **sept à huit fois plus fin que la page de flux de 128 Kio**
     du moteur étudié (spec §3). **Un bloc par groupe** (M-D), de taille variable, sur disque comme en
     mémoire (point 4.8). Les racines sont toujours résidentes et
     comptent dans le budget.
   - **Le budget** suit **une règle par pixel** (M-2, DEC-148) : `render.dense.resident_bytes_per_pixel`
     octets par pixel de la plus grande vue qui montre un maillage à hiérarchie, plus
     `render.dense.resident_headroom_permille` de réserve pour le mouvement, plus les racines et les
     tableaux ; borné par le budget de `gpu.md` (pression `critical` comprise) ; `render.dense.resident_budget_mib`
     le remplace s'il est donné. Le réservoir du moteur étudié n'est pas un modèle : c'est le chiffre à
     battre. **Le calcul, avec la profondeur** (estimé, à mesurer), pour une vue de 1,09 × 10⁷ pixels, **au
     format par défaut, tangentes comprises, environ 9 octets par triangle de la hiérarchie** (M-H) :
     - **sans** demandes après l'occlusion, la mémoire suivrait toutes les couches du tronc, 5 à 10 fois
       la surface vue : de **0,4 à 2,7 Gio** ;
     - **avec** elles : la coupe vue (3 × 10⁶ à 10⁷ triangles) × 1,5 (le grain du groupe) × 1,5 (la marge
       d'anticipation et le mouvement) × 2 (les groupes plus grossiers que la fermeture garde : chaque
       niveau a la moitié des triangles du suivant) : de 1,35 × 10⁷ à 4,5 × 10⁷ triangles, soit **de 116
       à 386 Mio**, plus de l'ordre de 10 % pour les couches cachées, gardées à leurs niveaux grossiers :
       **jusqu'à 425 Mio (445,5 × 10⁶ octets), de 12 à 41 octets par pixel** (sans tangentes : jusqu'à 378
       Mio, 36 octets par pixel) ;
     - la bande d'anticipation par le mouvement (ci-dessous) **vit dans la réserve** : elle ne demande
       que tant que la réserve a de la place, et ne compte donc pas en plus ;
     - **la place perdue par l'allocateur de blocs** (ci-dessous) : la découpe est exacte, il n'y a donc
       pas de perte dans un bloc ; restent la **fragmentation externe** (des blocs de 4 à 32 Kio qui
       entrent et sortent sans cesse) et l'**arrondi au pas de copie** (`upload_align_bytes` de `gpu.md`,
       lu : moins de 1 % pour un pas de quelques centaines d'octets) ; la fragmentation externe n'a pas de
       chiffre publié vérifié pour cette charge (Masmano et al. la disent, pour leur allocateur, « un peu
       sous » celle du meilleur ajustement, sans chiffre lu ici) : **hypothèse de départ de 5 à 15 %, à
       mesurer** ; elle **vit dans la réserve de 200 ‰**, avec le mouvement, et `bench/rendu-dense` la
       publie ;
     - **si la réserve déborde** : par défaut (`render.dense.resident_overflow = grow`, décision de l'agent
       qui conduit), **la réserve grandit pour garder l'image**, **par pages** : des tampons de la carte de
       `render.dense.reserve_page_mib` chacun, ajoutés au point de service suivant **sans rien déplacer**,
       chacun sous-alloué par le même allocateur (qui tient déjà plusieurs blocs) ; une case de résidence
       porte **(page, décalage)** (16 bits de page, 32 bits de décalage), et les shaders lisent l'adresse
       de la page dans une petite table de la vue : **une indirection de plus par paquet** (une lecture de
       8 octets, gardée en mémoire partagée du groupe), jamais par sommet. La réserve s'arrête au budget de
       `gpu.md` ; **au-delà, c'est `coarsen`**, compté et dit. Les pages vides sont rendues au point de
       service quand la demande retombe. La mémoire est alors comparée de nouveau au banc, et, si elle
       passe au-dessus de la sienne, **c'est une perte en mémoire, dite au mainteneur** ; le choix
       `coarsen` garde le budget et montre plus grossier : une image **en deçà** de la sienne, dite au
       mainteneur. Essai `reserve_overflow_grows_by_pages_or_coarsens` (la réserve forcée petite : en
       `grow`, une page ajoutée, aucun bloc déplacé, l'image inchangée ; à la limite du budget, plus
       grossier et dit ; en `coarsen`, plus grossier et dit). Le moteur étudié, lui, quand son réservoir
       dépasse environ 85 % pendant deux images, baisse un facteur de qualité de 3 % par image (plancher
       0,3), ce qui agrandit son seuil de pixels : son image devient plus grossière, sans signal (spec,
       CL-10 et NAN-F8) ;
     - d'où le défaut de **41 octets par pixel**, plus **200 ‰** de réserve, plus racines et tableaux
       (environ 15 Mio pour 10⁸ triangles) : **environ 528 Mio** à 4 112 × 2 658, soit **de l'ordre de 50
       à 110 Mio de moins, estimé** que ses 576 Mio (50 avec tangentes, 110 sans) ; environ 108 Mio à
       1 920 × 1 080, où lui garde toujours ses 576 : la mémoire suit l'écran, pas un chiffre fixe.
     - **Les vues d'ombre** (M-G) **n'écrivent pas de demandes en P3** : elles prennent ce qui est
       résident, plus grossier pour ce que la caméra ne voit pas, et c'est dit (`render.status`) ; si
       `ombres.md` (P3c) les fait demander, il ajoute leurs pixels à la règle, par amendement.
     - `bench/rendu-dense` cherche **la plus petite règle** qui garde l'image et l'arrivée du détail
       meilleures que les siennes, sur chaque plateforme mesurée.
   - **La règle de fermeture** : les enfants d'un groupe `P` ne sont installés que si les enfants de
     chaque groupe `Q` qui contient une sortie de `P` sont résidents ; un bloc n'est retiré que si aucun
     bloc qui en dépend n'est résident (un compteur de dépendants résidents). C'est ce qui garde la
     couverture exacte (point 4.3). **Jamais de trou** : un groupe dont les enfants manquent montre ses
     sorties, plus grossières, en attendant.
   - **Les demandes** (point 4.5 : après l'occlusion) : un paquet visible demande les enfants de son
     producteur `P` quand `e(P)` dépasse `τ·(1 − render.dense.prefetch_permille / 1000)`, au plus une fois
     par image (le numéro de la dernière demande, la forme de `vk_lod_clusters`), priorité = `e(P)`.
     **L'anticipation par le mouvement** (M-4) se fait **dans le même parcours**, sans second parcours :
     le tronc et le test des sphères sont élargis par le mouvement prévu de la caméra, **position et
     orientation**, extrapolées de ses deux derniers blocs sur `render.dense.prefetch_ahead_ms`, **pour
     la seule écriture des demandes**. **Bornée** (M-F), parce que ces groupes, pas encore à l'écran,
     n'ont pas d'essai d'occlusion contre l'image courante : (1) ils sont testés contre la pyramide
     de l'image d'avant, recalée sur la caméra prévue, **pour la seule demande**, mais ce test est vide
     pour ce qui sort du tronc d'avant, c'est-à-dire justement la bande d'une caméra qui tourne (f-5) :
     **ce sont les bornes (2) et (3) qui tiennent la mémoire** ; (2) ils ne demandent **qu'un niveau au-delà du résident** ;
     (3) leurs demandes passent après celles de la vue, avec une priorité plus basse, et **seulement tant
     que la réserve du budget a de la place**, sous la capacité `render.dense.request_capacity`.
     **Coût** (estimé) : à 90°/s et 100 ms, 9° de plus de chaque côté d'un champ de 90°, de l'ordre de 20 %
     de nœuds testés en plus au parcours, seulement quand la caméra bouge ; en mémoire, rien au-delà de la
     réserve ; `bench/rendu-dense` publie la mémoire et les octets lus avec et sans la bande. Essai
     **`motion_prefetch_requests_ahead_of_rotation`** (une caméra qui tourne : les groupes qui entrent dans
     la vue sont demandés avant d'y entrer ; faute posée : l'orientation non extrapolée).
   - **Les âges et le retrait, gardés** (M-3) : un bloc reçoit son âge **à son installation** ; les âges
     sont lus des images plus tard, donc **aucun bloc vu depuis moins de `render.dense.evict_min_age_images`
     images n'est retiré** (défaut : le retard de lecture de `gpu.md` §3.13, lu, plus deux) ; parmi les
     autres, les plus anciens sans dépendant résident partent d'abord ; **si le budget est plein de blocs
     récents, aucune installation n'a lieu** : la vue reste plus grossière, `render.mesh_trimmed` part
     avec sa cause (`budget_full`), compté. **L'ordre du retrait** (f-1) : la case passe d'abord à « non
     résidente », par une écriture logée dans la bande de l'image `N` ; la plage n'est rendue à
     l'allocateur qu'**après le compteur de cette image `N`**, celle qui porte l'écriture, jamais d'une
     image d'avant (la règle du §3.5).
   - **Les installations** : au point de service, demandes triées par priorité, fermeture vérifiée,
     lectures lancées sous le budget de temps du flux (point 4.8) ; **la fermeture se vérifie aussi à
     l'arrivée** (M-1) : les arrivées sont asynchrones sur tous les chemins, si bien qu'un bloc peut
     arriver avant un groupe qu'il nomme ; un tel bloc **attend**, sa plage gardée, sans recopie, sa case
     non résidente, compté (`render.cull.stats` : blocs en attente de leur groupe nommé), jusqu'au point
     de service où chacun de ses groupes nommés est résident ou recopié avant lui dans la même soumission ; un bloc décodé est écrit dans la
     réserve par l'anneau d'envoi, sa case de résidence passe à « résident » au point de service
     suivant : la carte le voit à l'image qui suit, la table restant figée pendant une image.
   - **La réserve de blocs : l'allocateur à deux niveaux de `gpu.md`, seul, sans miroir** (G-1 des
     cinquième et sixième conformités). Des classes en puissances de deux perdraient de 28 à 50 % de la
     place. La forme à deux niveaux de listes libres, en temps constant et sans déplacement, est celle de
     TLSF (« Two-Level Segregated Fit », l'allocateur par défaut de VMA depuis sa version 3.0, 2022) et
     d'`OffsetAllocator` (S. Aaltonen, MIT, « similar to the two-level segregated fit (TLSF) algorithm »).
     **C'est l'allocateur du code de `gpu.md`** (`crates/t3dd_gpu/src/memory/suballoc.rs`, M-1) : une
     classe par puissance de deux, **coupée en 16 sous-classes par octave** (`SUBDIVISION_BITS = 4`,
     constante de structure ; les listes d'une classe dans un champ de 16 bits), **une découpe exacte** de
     la plage prise (le reste retourne libre), des nœuds tenus dans un tableau réservé à l'ouverture,
     aucune allocation du processeur pour prendre une plage. **Il n'est pas employé par un `RangeBuffer`**
     (sixième conformité, décision de l'agent qui conduit) : un `RangeBuffer` garde une copie entière de
     son tampon sur le processeur (environ 528 Mio de plus, une mémoire doublée sur une machine à mémoire
     unifiée), envoie la plage prise remise à zéro (un envoi qui pourrait passer après un décodage par la
     carte et effacer le bloc) et ajoute une copie. La réserve est **un tampon de la carte sous-alloué par
     cet allocateur, sans copie gardée et sans envoi de zéros** : prendre une plage ne rend qu'un
     décalage ; **le bloc y est écrit par son décodage lui-même** (une tranche de l'anneau d'envoi copiée
     vers la plage, ou la carte qui décode droit dans la plage) ; demande (d) à `gpu.md` (point 14).
     **La finesse** : celle du code, 16 sous-classes par octave ; le réglage
     `render.dense.block_fineness_log2` vaut **4** par défaut, de 0 à 4 (le champ de 16 bits) ; la demande
     (d) fait de cette constante un paramètre de la réserve, pour que le banc en essaie de plus grossières.
     **L'ordre, sur chaque chemin : plage prise → bloc écrit → case résidente.** (1) Repli des tâches de
     fond : au point de service, la plage est prise ; la tâche de décodage reçoit le numéro de **la région
     de l'anneau d'envoi ouverte pour l'image en préparation** et décode **dans le rappel
     d'`upload_write`** de cette région (la tranche ne vit que le temps du rappel, `gpu.md`) ; si la
     région est déjà soumise (`gpu.region_submitted`), rien n'a été écrit : la tâche refait la demande sur
     la région suivante, comptée (`stream_region_retries`), sans décodage perdu ; la copie de la tranche
     vers la plage se loge dans la bande de **l'image de cette région** ; la recopie des sommets nommés
     (point 4.8) après elle ; l'écriture de la case de résidence après les deux. (2) Chemins où la carte
     décompresse (DirectStorage, décompression de Vulkan, file de Metal vers un tampon de la carte) : la
     lecture écrit dans un tampon d'arrivée ; **le travail de la carte n'est logé dans une bande qu'une
     fois la valeur de la lecture lue atteinte, sans attente, au point de service** (barrière de
     DirectStorage, sémaphore à compteur de Vulkan, événement partagé de Metal, lus) : **ni l'image ni la
     carte n'attendent jamais une lecture du disque** ; la carte décompresse et décode alors **droit dans
     la plage**, recopie les sommets nommés, puis écrit la case. (3) File de Metal sur mémoire unifiée :
     même lecture de la valeur atteinte, puis le décodage sur les tâches de fond, comme (1). **Les
     coupures** (`SyncCut::Stages` de `gpu.md` §3.9, posées par le graphe ; sous Direct3D 12, une
     barrière globale renforcée ; sous Vulkan, une barrière mémoire de `synchronization2`) : (a) copie,
     puis recopie (écriture de transfert, lecture du calcul) ; (b) entre deux niveaux de recopie
     (écriture, puis lecture, du calcul) ; (c) recopie, puis écriture de la case (écriture du calcul,
     puis écriture de la case) ; (d) écriture de la case, puis parcours de l'image suivante (écriture,
     puis lecture) : l'ordre de soumission seul n'ordonne pas la fin des copies. Une
     plage rendue ne resert qu'après le compteur des images en vol. Aucun bloc déplacé ; la place perdue
     est comptée (`render.scene.get`), publiée par `bench/rendu-dense`, et **vit dans la réserve**
     (calcul ci-dessus).

   4.8. **Le disque compressé et la lecture à la demande** (`rendu-flux-geometrie` ; décision de l'agent
   qui conduit : la compression sur disque est avancée ; **visée : strictement moins que le moteur
   étudié**, G-1 de la quatrième conformité).
   - **Le conteneur** suit **T-IO-6** (MUST, DEC-150 : « un codec par bloc ») et **T-IO-9** (MUST : ce flux
     est le premier client du gestionnaire de résidence unique, avec son budget en millisecondes), avec
     **un écart déclaré** (M-D, décision de l'agent qui conduit) : **un bloc par groupe, de taille
     variable** (16 à 18 Kio en moyenne au format mémoire, moins sur disque), et non des blocs fixes de
     64 Kio qui mêleraient plusieurs groupes. **Pourquoi** : un bloc de plusieurs groupes oblige soit à
     installer tous ses groupes (la résidence retombe au grain du bloc, de l'ordre de sa page), soit à
     jeter les voisins décodés (lectures et décodages multipliés par 4 à 5 au pire). Le sommaire du
     conteneur dit, par groupe, son décalage, sa taille et son codec ; les blocs sont rangés par niveau et
     par ordre de Morton, pour que des demandes voisines lisent des octets voisins. Un bloc de plus de
     64 Kio sur disque (aux bornes des réglages) est coupé en morceaux de 64 Kio **pour la couche
     générale seulement** (GDeflate décode par blocs de 64 Ko, « streamed in 64 KB blocks », f-g), la
     résidence restant celle du groupe. Adressé par le contenu (la clé du maillage et l'empreinte des
     réglages, D10). La cuisson de P4 écrira le même conteneur ; si son design garde des blocs fixes de
     64 Kio pour les autres sortes de données, la géométrie dense garde cet écart, dit au §13.1.
   - **Un codage propre au disque, écrit par nous** (DEC-146), distinct du format en mémoire, **en flux
     alignés sur l'octet et rangés par sorte** (positions, normales, angles de tangente, coordonnées,
     références, topologie, en-têtes) avant la couche générale : des données qui ne tombent pas sur
     l'octet desservent une couche générale (Karis 2021 : « Pad data up to byte alignment »).
     - **Positions** : écarts entiers dans le groupe, dans l'ordre du premier emploi, repliés (zigzag) et
       rangés par octets ; la largeur suit l'étendue du groupe.
     - **Normales, angles de tangente, coordonnées** : écarts repliés au sommet précédent dans l'ordre du
       premier emploi, octets répartis par plans (l'idée du codec de sommets v1 de meshoptimizer,
       normalisé en `KHR_meshopt_compression` début 2026 ; ce codec lui-même n'est pas fait pour des
       paquets sérialisés un par un, note 11 du billet *redux*, d'où notre forme par groupe).
     - **Topologie sur disque, 5 bits par triangle au plus** (visée ; le moteur étudié : environ 5 bits,
       Karis 2021, « Disk - Topology encoding ») : les bandes du format mémoire, mais chaque coin repris
       codé comme **un petit écart depuis le plus haut sommet déjà vu** (les sommets étant rangés par
       premier emploi, les reprises sont proches), sur 5 bits avec un code d'échappement ; les bandes à
       accès direct sont rebâties au décodage, pour la mémoire seulement. L'idée du codec de paquets de
       meshoptimizer 1.1 (environ 6,5 bits par triangle sur Zorah) est mise au banc à côté.
     - **Références** (M-1) : les **références dans le groupe** du format en mémoire sont gardées sur
       disque telles quelles (environ 0,175 par triangle, point 4.2), et seuls **les sommets du bord du
       groupe** (de l'ordre de 15 à 20 % des sommets propres, estimé, à environ 2 000 triangles par
       groupe), qui existent aussi dans les groupes plus grossiers dont la **règle de fermeture** (point
       4.7) garantit la résidence quand ce bloc arrive, sont **nommés** (groupe, sommet) au lieu d'être
       répétés (la forme de Karis 2021, « Disk - Vertex deduplication », environ 30 % de ses sommets en
       références, pages parentes comprises). **La recopie des sommets nommés se fait toujours sur la
       carte** (décision de l'agent qui conduit) : un petit calcul (`dense_patch_refs.slang`) lit le bloc
       du groupe nommé et écrit le sommet à sa place, avant que la case de résidence passe à
       « résident » ; aucun cache du processeur, aucune relecture en chaîne. **L'ordre** : la recopie d'un
       bloc n'est lancée qu'**une fois son bloc entier écrit** (un bloc tient dans une seule tranche de
       l'anneau, ou une seule écriture de la carte) ; un bloc qui arrive avant un groupe qu'il nomme attend
       (point 4.7, les installations) ; dans un même point de service, les blocs se recopient
       **niveau par niveau, du plus grossier au plus fin**, si bien qu'un groupe nommé arrivé au même point
       de service est déjà recopié quand un bloc plus fin le lit ; le groupe nommé est compté parmi les
       dépendants dès la prise de la plage, et ne peut donc pas partir avant la fin de la recopie. Essai
       `named_vertices_are_copied_on_the_card` (un bloc et le groupe plus grossier qu'il nomme installés au
       même point de service ; **et le bloc fin arrivé un point de service avant son groupe nommé** : il
       attend, sa case non résidente, puis se recopie juste).
   - **Une couche générale par bloc** (T-IO-6 : aucune, LZ4, zstd, GDeflate), choisie par le banc, **par
     chemin de plateforme**. **Dépendances, en Rust pur** (M-I ; « Tout en Rust ») : **`lz4_flex` 0.14.2**
     (MIT), sans ses options par défaut, avec `std`, `safe-encode`, `safe-decode`, `checked-decode` : sans
     `unsafe` sur ces chemins et **aucune dépendance tirée** (lue le 2026-12-14 sur crates.io) ;
     **`ruzstd` 0.9.1** (MIT), sans ses options par défaut, avec `std` : un décodeur zstd en Rust,
     **aucune dépendance tirée** ; son codeur ne tient que des niveaux rapides (à vérifier au lot) : si son
     taux ne suffit pas, l'écriture zstd attend `t3dd_io`, sans aucune bibliothèque C. Les deux licences
     sont dans la liste blanche de `deny.toml`. **Écart à la stack** (`docs/regles/04`, qui ne les nomme
     pas), déclaré (f-3) : T-IO-6 nomme déjà LZ4 et zstd comme codecs de bloc, et, au format par défaut,
     le codage de disque seul reste de 10,5 à 11 octets par triangle de source (ci-dessous), à égalité
     avec les 11,4 du moteur étudié, couche comprise : la couche générale est ce qui peut le faire passer
     dessous. **Un dictionnaire par maillage** (M-2) sert à la couche générale de chaque bloc
     (`lz4_flex` et `ruzstd` décodent avec dictionnaire) : de petits blocs compressent mal sans lui ;
     `bench/geometrie-compacte` publie le taux de la couche selon la taille de bloc, avec et sans
     dictionnaire. **GDeflate** (M-7) : aucune crate en Rust pur ne l'écrit ni ne le lit (la crate
     `gdeflate` 0.4.1 lie une bibliothèque C par `gdeflate-sys`, vérifié le 2026-12-14) ; **son codeur et
     son décodeur sur le processeur sont écrits par nous, en Rust**, d'après la description du flux
     publiée à l'IETF (`draft-uralsky-gdeflate-00`, **un brouillon individuel, expiré le 2025-01-08**, pas
     une norme, f-1), au lot neuf `flux-gdeflate`, **qui porte aussi tous les chemins GDeflate** (M-5) ;
     d'ici là, le choix `gdeflate` n'est pas offert et la construction prend
     LZ4 ou zstd ; la cuisson de P4 prendra ce même codeur. Quand `t3dd_io` existera, les codecs y passeront (un seul endroit pour eux,
     T-IO-6, DEC-072).
   - **La lecture et le décodage, plateforme par plateforme** (précision du mainteneur : tous les OS ;
     T-IO-1) :

     | Plateforme | Lecture | Couche générale | Codage de disque | État |
     |------------|---------|-----------------|------------------|------|
     | **toutes, repli toujours présent** | tâches bloquantes de la famille de service (avant P4), puis `t3dd_io` (T-IO-8) | décodée sur les tâches de fond (`lz4_flex`, `ruzstd`) | **décodé sur les tâches de fond, droit dans l'anneau d'envoi** (« fast enough to sit in the streaming path », `vk_lod_clusters`) | écrit partout ; macOS : mesuré ici ; autres : conçus |
     | Windows (Direct3D 12) | DirectStorage (T-IO-1) | LZ4 ou zstd sur les tâches de fond ; **après `flux-gdeflate`, GDeflate décompressé par la carte** (DirectStorage 1.1 et plus) | sur les tâches de fond ; **sur la carte** quand la couche y est décodée (les octets sont dans sa mémoire ; le noyau `dense_decode.slang`) | conçu sans être mesuré ; demande (b) à `gpu.md` |
     | Linux, Android (Vulkan) | `io_uring` (Linux), lecture asynchrone du système (Android) | LZ4 ou zstd sur les tâches de fond ; **après `flux-gdeflate`**, GDeflate par la carte : `VK_EXT_memory_decompression` (ratifiée, méthode GDeflate 1.0) ou `VK_NV_memory_decompression`, lues ; sinon le noyau de calcul GDeflate publié (`microsoft/DirectStorage`, `GDeflate/shaders/GDeflate.hlsl`, **sous Apache-2.0 d'après son en-tête**, f-a : porté en Slang, une œuvre dérivée qui garde son avis de licence et un fichier `NOTICE` ; Apache-2.0 est dans la liste blanche) ; sinon les tâches de fond | sur la carte quand la couche y est décodée ; sinon sur les tâches de fond | conçu sans être mesuré ; demande (b) |
     | macOS, iOS (Metal) | **la file d'entrées-sorties de Metal** (`MTLIOCommandQueue`, macOS 13 et iOS 16) | **décompressée par elle** ; elle ne lit que **son propre format** (fichiers écrits par `MTLIOCompressionContext`, par morceaux, méthodes `lz4`, `lzBitmap`, `lzfse`, `lzma`, `zlib`) (M-B) : **une variante de plateforme du conteneur** (le même sommaire, les mêmes blocs de géométrie, la couche écrite par le contexte de Metal), un écart à « un seul conteneur » de T-IO-6, déclaré, et les choix `metal_lz4`, `metal_lzbitmap` de `render.dense.disk_codec`, **hors de la liste de T-IO-6**, dits ; ou bien la file lit des blocs sans couche, celle-ci décodée sur les tâches de fond ; le banc tranche. **Le grain de lecture sous Apple** (M-4) : la file décompresse par morceaux de taille fixe (`MTLIOCreateCompressionContext(path, type, chunkSize)`) ; chaque groupe commence sur une frontière de morceau, le morceau valant `render.dense.metal_chunk_kib` (8 Kio par défaut, la taille moyenne d'un groupe sur disque) : un groupe se lit en ses seuls morceaux, sans décompression en trop, au prix du bourrage de son dernier morceau ; le banc publie le facteur de lecture et la place perdue sur disque selon la taille de morceau | sur les tâches de fond, depuis le tampon partagé, quand la mémoire est unifiée ; **sur une carte séparée** (Mac à processeur Intel, macOS 13 et plus ; M-5), le type de mémoire lu au démarrage fait charger la file dans un tampon de la carte et décoder par `dense_decode.slang`, ou dans un tampon du processeur décodé sur les tâches de fond puis envoyé ; le banc tranche | macOS : mesuré ici dès la frontière ; carte séparée : conçue sans être mesurée ; demande (a) à `gpu.md` |
     | **Xbox, PlayStation et autres consoles** (f-b) | le kit | **le décompresseur matériel de la console** (le moteur étudié s'en sert aussi : « Hardware LZ decompression … In consoles now », Karis 2021) | sur la carte ou sur les tâches de fond, selon le kit | conçu |
     | export web (WebGPU) | lecture du navigateur | décodée par le processeur | idem | conçu |

     Chaque chemin est choisi au démarrage par les capacités lues ; un chemin absent est **bloqué et dit**
     (`render.status`), et le repli des tâches de fond est toujours là.
   - **Le coût, étape par étape** (M-E ; estimé, à mesurer), pour la règle de **16 Mio de format en
     mémoire par image** (le plafond du moteur étudié, 128 installations de 128 Kio) : sur disque,
     environ 7 à 9 Mio (ci-dessous). **Lecture** : environ 1 000 blocs d'environ 8 Kio par image ;
     **les demandes voisines se regroupent** (M-2) : les blocs étant rangés par niveau et par ordre de
     Morton, des blocs demandés séparés de moins de `render.dense.read_merge_gap_kib` se lisent en une
     seule requête, soit de l'ordre de 125 à 250 lectures par image (estimé, à mesurer ; lui : jusqu'à 128
     installations). Par `io_uring`, DirectStorage, la file de Metal et le kit, les lectures ne tiennent
     aucun cœur ; **sur le repli par tâches bloquantes**, elles en tiennent : de l'ordre de 125 à 250
     lectures à quelques dizaines de microsecondes chacune, soit de 6 à 12 ms de cœur bloqué par image,
     réparties sur les fils de service (estimé, compté dans `stream_ms_per_image`). **Couche générale, sur un cœur** : `none`, rien ; LZ4, de l'ordre de 2 à 4 ms (un décodeur
     sûr à quelques Go/s) ; zstd par `ruzstd`, de l'ordre de 8 à 15 ms (à mesurer : aucun chiffre publié
     lu pour lui). **Codage de disque, sur un cœur** : de 3 à 8 ms (2 à 5 Go/s, l'ordre des décodeurs de
     sommets de meshoptimizer, « multiple gigabytes per second » ; les « up to 10 GB/s » du billet *redux*
     ne valent que pour son codec de topologie). **Copie dans l'anneau d'envoi** : faite par le décodage
     lui-même. **Sur les chemins de la carte** (M-C) : la couche et le codage décodés par la carte
     coûtent **du temps de la carte**, sur la file de calcul asynchrone là où la table de `render-graph.md`
     l'accorde, sinon comme une passe déclarée de l'image, **comptée dans C-10** et dans
     `bench/rendu-dense` ; estimé : de l'ordre de 0,3 à 0,8 ms de carte par image à 20 à 50 Go/s (le moteur
     étudié transcode « ~50 GB/s » sur PS5, Karis 2021), seulement pendant l'arrivée du détail.
   - **Le budget du flux, en millisecondes** (M-E, T-IO-9) : `render.dense.stream_ms_per_image` est le
     **temps de travail cumulé** des fils de service (lecture lancée, couche, codage), **toutes tâches
     additionnées**, par image ; **le défaut est la règle** (le temps qu'il faut pour 16 Mio par image,
     mesuré au démarrage par le débit du décodeur sur un bloc d'essai du maillage) ; **le point de départ
     suit les coûts réels** (f-3) : **24 ms** cumulées sur le repli par tâches bloquantes (lectures bloquées
     de 6 à 12 ms, LZ4 de 2 à 4, codage de 3 à 8 : de 11 à 24 ms ; sur quatre fils de service, de 3 à 6 ms
     chacun, hors de l'image), de 5 à 12 ms là où les lectures ne tiennent aucun cœur. **La tension entre deux planchers**, dite : le plancher du disque pousse
     vers zstd (plus serré, plus lent), celui de l'arrivée du détail vers le débit (LZ4 ou rien). Le banc
     choisit par plateforme un `disk_codec` qui tient **les deux** ; **si aucun ne les tient**, le rapport
     le signale au mainteneur, chiffres à l'appui, au lieu d'en sacrifier un en silence.
   - **La taille sur disque, refaite étape par étape** (M-1 ; estimé, à mesurer ; par triangle de la
     hiérarchie, au format par défaut, normales et coordonnées de 16 bits) :
     - sommets propres : environ 0,5 par triangle **après** les références dans le groupe (point 4.2),
       moins les sommets de bord nommés dans un groupe plus grossier (15 à 20 %) : **environ 0,42** ;
     - par sommet propre, 97 bits bruts sans tangentes (3 × 11 de position, 32 de normale, 32 de
       coordonnées), 110 avec (13 de l'angle et de l'orientation) ; les écarts au sommet précédent dans
       l'ordre du premier emploi en retirent une part **supposée de 30 à 40 %**, faute d'une source sur des
       données déjà quantifiées (les chiffres de zeux.io portent sur des flottants) : environ 8 octets sans
       tangentes, environ 9 avec ; d'où **environ 3,4 octets** sans tangentes, **environ 3,8 avec** ;
     - références : 0,175 dans le groupe et environ 0,08 vers les groupes plus grossiers, de 0,25 à 0,28
       par triangle à 1,5 octet : **environ 0,4** ;
     - topologie : 5 bits visés, **de 5,5 à 6 bits plus probables** (environ 3 bits de masques et des coins
       repris à 5 bits) : **environ 0,7** ;
     - en-têtes de paquet sur disque (environ 32 octets pour une centaine de triangles) : **environ 0,3** ;
       tableaux de la hiérarchie : **environ 0,05** ;
     - soit **de 4,6 à 4,9 octets par triangle de la hiérarchie** sans tangentes, et, à 2,04 triangles de
       hiérarchie par triangle de source, **de 9,4 à 10,0 octets par triangle de source sans tangentes, de
       10,5 à 11 avec (le défaut)** (f-2), avant la couche générale ; sans aucun gain des écarts, environ 13.
     - **Face aux 11,4 octets du moteur étudié** (Kraken compris, et Karis annonçait déjà « ~20 %
       improvement since Early Access » et « Increased focus going forward ») : **à égalité visée** au
       format par défaut ; **strictement moins** dépend de la couche générale avec dictionnaire et de la part
       supposée des écarts. Tant que `bench/geometrie-compacte` ne l'a pas
       mesuré, le point 11 bis écrit **« à égalité visée, à mesurer »**, et le plancher (3) de
       `bench-cmp-massive` se lit contre **sa taille mesurée sur sa version 5.8**, pas contre le chiffre de
       2021.
   - **Ce qui reste à P10** : le transcodage par la carte comme chemin par défaut partout, et les
     ressources éparses (point 5).

