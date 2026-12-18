# Géométrie dense : le problème, les morceaux, la hiérarchie et le format

La géométrie dense est le sous-module `render_dense` du module `render` : hiérarchie de paquets, choix du détail par groupe, résidence par groupe, disque compressé, dessin logiciel des triangles minuscules. Les points de cette partie sont numérotés comme dans toutes les références du design (« point 4.2 », « point 11 bis »).

1. **Résumé pour le mainteneur.** Sur une scène faite d'**un seul maillage énorme** (une grotte, une
   statue numérisée, un relief de cent millions de triangles), le moteur étudié affiche à peu près
   autant de triangles qu'il y a de pixels, quelle que soit la taille du maillage ; il dessine les
   triangles minuscules par un programme de calcul ; il ne garde sur la carte que le détail dont la vue
   a besoin, lu du disque à la demande ; et il garde sur disque un format compressé. Sans la géométrie dense, ce design ne choisirait le détail qu'**objet par objet** : un maillage énorme vu de l'intérieur aurait
   gardé tout son détail, même au loin, et perdu (§13.2). La géométrie dense avance **six morceaux**, et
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
   - **Détail objet par objet** (sans la géométrie dense) : le niveau retenu est celui qu'exige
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
     la géométrie dense en fait environ 18 : il faut un codage propre au disque, plus serré que le sien.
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
   - **Coordonnées de texture** sur la plage du paquet (`uv_ranges`, R1.6), sur
     `render.dense.uv_bits` bits, **16 par défaut**, sur une grille commune au jeu : **sans fissure de
     texture**.
   - **Le format à 10 bits** (normales et coordonnées sur 10 bits) reste **une option mesurée**, prise
     seulement si son image reste strictement plus fidèle que celle du moteur étudié (point 12).
   - **Couleurs de sommet** : celles R1.5, inchangées.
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
