# renderer — amendement 3
Index : [renderer.md](001-renderer-sommaire-et-validation.md) · [amendements](../../P3/014-renderer-scene-et-culling/README.md)

### Amendement 3 (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après sept lectures de conformité et sa relecture des reprises de la septième (`5ca0da6bd`), point 20 porté (`9c6771a31`)**, avant tout code, comme DEC-319 le demande ; écrit par l'architecte, branche `design/geometrie-massive`, partie de `develop` à `e1758dd0d`, `develop` repris à `0420b3821` ; **repris après quatre conformités** (la première : G1 à G3, M1 à M9, F1 à F9 ; la seconde : G-1 à G-4, M-a à M-g, f1 à f8 ; la troisième : G-A à G-C, M-1 à M-11, f-1 à f-14 ; la quatrième : G-1 à G-3, M-A à M-I, f-a à f-h ; la cinquième : G-1, M-1 à M-8, f-1 à f-7 ; la sixième : G-1, M-1 à M-5, f-1 à f-6 ; la septième, qui le juge validable : M-1 à M-4, f-1 à f-8) et après deux précisions du mainteneur du 2026-12-14 (« faire mieux » que l'app de référence, pas pareil, et signaler les meilleures techniques trouvées ; « il faut que ça fonctionne sur tous les OS, pas uniquement sur Apple ») ; les décisions de l'agent qui conduit (DEC-090) aux points 4.2, 4.4, 4.7, 4.8, 12 et 19 ; numéro vérifié le 2026-12-14 sur `develop` et sur les branches locales : aucun autre amendement 3 ; **pour DEC-319** (« Avancer la géométrie massive ») : la part de la géométrie virtualisée de P10 qu'il faut pour **ne jamais faire moins bien que le moteur étudié sur la scène « énorme maillage » de CMP-2, ni en images par seconde, ni en mémoire de géométrie résidente, ni en taille sur disque (visée : **strictement moins**), ni en fidélité d'image, ni en vitesse d'arrivée du détail, ni en temps de construction** (DEC-069), **sur toutes les plateformes** (DEC-148, DEC-142), et rien de plus ; **la question 8 du §13.4 est tranchée (b) par le mainteneur** ; **aucune promesse retirée (DEC-264)** : ce que ce design promettait reste (le format du §3.7 reste celui des maillages sans hiérarchie), et P10 garde tout ce qui n'est pas avancé (point 5) ; **un sous-module neuf, `render_dense`** ; **trente-huit réglages neufs**, et huit réglages existants qui prennent un sens de plus ; **six lots neufs** (`geometrie-compacte`, `rendu-hierarchie`, `rendu-flux-geometrie`, `flux-gdeflate`, `rendu-tramage-micro`, `bench-cmp-massive`, ce dernier découpé de `bench-cmp`), **trois lignes de lot changées** (`geometrie-niveaux`, `geometrie-hierarchie`, `bench-prep-tramage-micro`) et **quatre demandes à `gpu.md`** (point 14 ; leurs numéros accordés à la fusion par l'agent qui conduit) ; aucune crate neuve ; **deux dépendances externes neuves**, en Rust pur et sous licence MIT, un écart à la stack déclaré (point 4.8) : `lz4_flex` 0.14.2 et `ruzstd` 0.9.1, sans leurs options par défaut, sans aucune dépendance tirée ; aucun `unsafe` neuf hors des frontières. Le statut et le bloc « Validation » ne changent pas.) : la géométrie dense, avancée de P10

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
   cumulée à 678 Mo, et l'auteur écrit « this problem has already been solved in de l'app de référence: their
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

