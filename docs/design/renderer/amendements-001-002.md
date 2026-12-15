# renderer — amendements 1-2
Index : [renderer.md](../renderer.md)

## 15. Amendements

### Amendement 1 (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après la relecture complète du lot en deux tours, deux lectures de conformité et sa relecture des retouches de la seconde** ; écrit par l'implémenteur de `geometrie-L1` sur la branche `lot/geometrie-L1`, partie de `develop` à `a1f655b80` ; ce que le lot a dû fixer que le §3.7 et le §4 laissaient ouvert, et les corrections de sa relecture complète ; **aucune promesse retirée** (DEC-264) ; **deux réglages neufs** du module `render`, déclarés par `rendu-L1` (points 14 et 15) ; aucune dépendance externe neuve ; **une dépendance interne neuve, `t3dd_gpu` → `t3dd_math`** (point 13), couverte par DEC-072 (les maths viennent du socle, et de là seulement), faite par une exception de fichier nommée au point 13, **à valider** par l'agent qui conduit ; pendants : **`core.md` amendement 84** (ce que `t3dd_math` gagne) et **`gpu.md` amendement 63** (la dépendance de `t3dd_gpu`, la copie privée retirée), brouillons, à valider avec celui-ci ; aucun `unsafe`)

1. **Les mots de l'en-tête de paquet** (§3.7, `shaders/meshlet.slang`). Chaque champ est un mot de
   32 bits ou un vecteur de tels mots, pour que les trois API le lisent de même (aucune n'est tenue
   d'avoir des types de 8 ou 16 bits dans un tampon : DXIL n'a pas de type de 8 bits). Les 4 octets
   « cône et drapeaux » sont un mot : axe octaédrique 2 × 8 bits (bits 0 à 15), borne du sinus du
   cône sur 8 bits (code sur 255, arrondi vers le haut ; 255 : jamais éliminé en bloc ; bits 16 à
   23), drapeaux (bits 24 à 31). Les 4 octets « nombres et emplacement » sont un mot : nombre de
   sommets **moins un** (8 bits, 1 à 256), nombre de triangles moins un (8 bits), emplacement de
   matière (16 bits). La borne de déplacement est un demi-flottant dans la moitié basse de son mot.
2. **Le test du cône**, écrit avec le format : un paquet est vu de dos en entier depuis la caméra
   `c` quand `dot(d, axe) > |d|·s + r·(1 + s)`, `d = centre − c`, `r` le rayon de la sphère, `s` la
   borne du sinus. L'axe est la moyenne des normales unitaires ; `s` est mesuré depuis l'axe **tel
   que la carte le décode** (8 bits), donc l'arrondi de l'axe est compris. Un triangle d'aire nulle
   ne compte pas (il n'est jamais vu). Essai `bounds_and_cones_are_conservative`.
3. **Les drapeaux** : le bit 0 dit « découpé » : le paquet s'est fermé, ni plein ni dernier de sa
   partie, **alors qu'un triangle refusé pour l'étendue de 16 bits y aurait encore tenu par les
   nombres** (ses sommets à ajouter sous la borne, mesurés à la fermeture ; décision de l'agent qui
   conduit, 2026-12-14). Un refus pour l'étendue d'un triangle qui ne tiendrait plus par les
   nombres à la fermeture ne le pose pas ; essai `split_flag_says_the_span_closed_the_meshlet`,
   un cas de chaque sorte ; « déformé après coup » et « deux
   faces » n'ont pas encore de bit : rien ne les écrit en `geometrie-L1` ; le lot qui les écrit
   (`rendu-mobiles` ou celui de la déformation, et la matière à deux faces) prend les bits 1 et 2.
4. **L'enregistrement d'un sommet**, en mots de 32 bits : deux mots de position (trois décalages de
   16 bits, puis 16 bits de drapeaux du sommet, dont le **signe de la tangente**, bit 0) ; un mot de
   normale, un mot de tangente (octaédriques 2 × 16 bits, codage **précis** : des quatre codes
   voisins, celui dont la direction décodée est la plus proche) ; un mot par jeu de coordonnées de
   texture ; deux mots de couleur. `AttributeSet` dit les attributs présents, `VertexLayout` la
   place de chacun.
5. **Les couleurs de sommet**, que le §3.7 ne dit pas : quatre demi-flottants linéaires (rouge,
   vert, bleu, alpha), au-delà du plus grand demi-flottant ramenées à lui.
6. **Les coordonnées de texture « relatives à la plage du paquet »** : la plage ne tient pas dans
   les 64 octets de l'en-tête. Elle vit dans un tableau à part du maillage construit, `uv_ranges`
   (`UvRange { min: [f32; 2], scale: [f32; 2] }`, une par paquet et par jeu ainsi rangé ; la valeur
   est `min + code × scale`). **Comme les positions, ces plages sont sur une grille commune au jeu,
   pour tout le maillage** : un pas en puissance de deux par coordonnée (le plus fin qui met la plus
   large plage d'un paquet dans 16 bits, et toute valeur du jeu sous 2²⁴ pas), un début de plage
   multiple du pas ; la carte calcule `min + code × scale` exactement en simple précision, et un
   sommet que deux paquets partagent revient à la même valeur depuis les deux : **aucune fissure de
   texture** (essai `shared_vertices_decode_the_same_texture_coordinates`). Le choix, que le §3.7 laisse à « quand elle dépasse la précision d'un
   demi-flottant », est fait **jeu par jeu, pour tout le maillage, par la plus petite erreur
   maximale** mesurée sur ses sommets : demi-flottants, ou 16 bits sur la plage du paquet (égalité :
   demi-flottants, sans tableau). Aucun réglage : la règle compare deux erreurs. Essai
   `texture_coordinates_take_the_storage_that_loses_least`. Au plus huit jeux (`MAX_UV_SETS`, le
   masque des jeux rangés sur un octet).
7. **Les erreurs au premier niveau** : erreur propre 0, erreur du parent `+∞` (aucun niveau plus
   grossier) ; `geometrie-niveaux` les écrit ensuite.
8. **La couture de `geometrie-niveaux`** : `LodParams` et le champ `lod` de `BuildParams` (§4) ne
   sont pas écrits par `geometrie-L1` (ils seraient sans effet, donc du code mort) ; `geometrie-niveaux`
   les ajoute. La table des coutures du §14 doit donc nommer, pour ce lot, **`G/src/input.rs`** (le
   champ `lod` de `BuildParams`) et **`G/src/build.rs`** (l'appel de la chaîne de niveaux après le
   premier niveau), en plus de `G/src/lib.rs`.
9. **Le sens des faces** : aucun design ne le fixait ; `MeshData` le dit : la face avant est celle
   d'où les trois coins tournent dans le sens inverse des aiguilles d'une montre, normale
   `(b − a) × (c − a)` ; les formes de base le suivent (essai `each_basic_shape_builds_outward`).
10. **Ce que la construction refuse ou écarte** : les codes `geometry.*` du §9 sont complétés
    (`indices_not_triangles`, `index_out_of_range`, `attribute_length_mismatch`, `too_many_uv_sets`,
    `part_out_of_range`, `not_finite`, `direction_zero`, `precision_out_of_range`, `shape_invalid`,
    `too_large`) ; un triangle dont deux coins sont le même sommet est écarté et compté au rapport ;
    un tore dont le tube est aussi large que l'anneau est refusé.
11. **La grille relevée** a deux causes, dites au rapport (`CoarseningCause`) : un triangle de plus
    de 65 535 pas (§3.7), et un maillage qui s'étend à plus de 2³¹ − 1 pas de son origine (l'origine
    du paquet est sur 32 bits) ; essai `oversized_meshlet_is_split_or_its_grid_coarsened`.
12. **La structure générée** : `src/shaders/generated.rs` est écrit à la main en attendant
    `shader-build-L1` (sans `LAYOUT_HASH`, que le générateur calcule) ; l'essai
    `meshlet_header_follows_its_slang_source` compare d'ici là les noms, l'ordre et les décalages des
    champs avec la source ; `shared_structs_match_their_slang_source` reste en attente.
13. **La conversion en demi-flottant vit dans `t3dd_math`** (DEC-072 : les maths viennent du socle,
    et de là seulement). Le lot l'écrivait une deuxième fois, après celle, privée, du moteur de
    référence de `t3dd_gpu` (`reference/execute.rs`, l'effacement d'une texture de demi-flottants).
    Elle devient le module public `t3dd_math::half` (`to_half`, `from_half`, `F16_MAX`), employé
    par les deux crates ; ses essais (l'aller-retour des 65 536 valeurs, l'arrondi au plus proche
    pair, les sous-normaux, l'infini, NaN) y vont avec elle. **Exception de fichier** de
    `geometrie-L1`, hors de sa crate : `crates/t3dd_math/src/half.rs` (nouveau),
    `crates/t3dd_math/src/lib.rs` (le module déclaré), `crates/t3dd_gpu/Cargo.toml` (la dépendance
    à `t3dd_math`, absente de toute signature publique), `crates/t3dd_gpu/src/reference/execute.rs`
    et `execute/tests.rs` (la copie privée retirée). Aucun résultat ne change : les deux écritures
    donnaient les mêmes bits. La dépendance neuve `t3dd_gpu` → `t3dd_math` (socle vers socle, sans
    cycle) est couverte par DEC-072 ; la retouche de `t3dd_gpu` est faite par cette exception de
    fichier nommée, **validée** par l'agent qui conduit le 2026-12-14 (`gpu.md` amendement 63). **Avec elle,
    par la même exception**, passent dans `t3dd_math` (`core.md` amendement 84) : le codage
    octaédrique (`t3dd_math::octahedral`, `crates/t3dd_math/src/octahedral.rs`, déplacé de
    `t3dd_geometry` avec ses essais), la normale et l'aire d'un triangle (`t3dd_math::triangle`,
    `src/triangle.rs`, et la dimension `TRIANGLE_CORNERS` dans `src/fixed.rs`, que
    `t3dd_geometry` réexporte), les vecteurs en 64 bits (`t3dd_math::double`, `src/double.rs` ; la
    décomposition polaire de `src/stored.rs` prend son produit scalaire, sa copie privée
    retirée). `t3dd_geometry` n'écrit plus aucune de ces maths. **`f16`** : pas stable dans Rust
    1.100.0 (E0658 ; https://github.com/rust-lang/rust/issues/116909, encore ouvert, lu le 2026-12-14) ; la
    crate `half` 2.7.1 (MIT OR Apache-2.0) n'apporte que de la vitesse, hors de tout chemin d'image,
    au prix d'une dépendance : notre conversion, essayée au bit près, est gardée, `t3dd_math::half`
    restant la seule porte (raison complète : `core.md` amendement 84, point 1).
14. **Le poids de la dispersion des normales** (réglage neuf `render.meshlet.cone_weight`, flottant,
    défaut **0,5**, bornes 0 à 1, sans unité, portée projet, prise d'effet au rechargement : les
    maillages se reconstruisent en fond ; `BuildParams::cone_weight`). Entre deux triangles qui
    ajoutent autant de sommets, le découpeur prend celui de moindre coût
    `(1 − w)·d/ρ + w·|n − a|` : `d` la distance de son centre au centre du paquet, `ρ` le rayon d'un
    disque de `max_triangles` triangles d'aire moyenne de la partie, `|n − a|` la corde entre sa
    normale et la normale moyenne du paquet (de 0 à 2, à peu près l'angle tant qu'il est petit, donc
    qui croît comme `d/ρ` sur une surface courbe). **`w = 0` rend l'ordre par la distance seule**
    (le comportement d'avant). Provenance du défaut : meshoptimizer pondère de même la dispersion
    des normales (`cone_weight`, 0,25 conseillé quand on élimine par cônes, pour **son** score,
    multiplicatif ; https://github.com/zeux/meshoptimizer, README, « Clusterization » ; version 1.0,
    https://meshoptimizer.org/v1) ; sur **notre** score, additif, l'essai
    `cone_weight_narrows_the_cones` montre des cônes plus étroits à 0,5 et à 0,75 sur un tore et une
    surface ondulée, et l'effet de 0,25 y est mêlé : 0,5 est le point de départ, **à mesurer** par
    `bench/geometrie-paquets` (taux d'élimination par cônes sur la carte contre nombre de paquets).
    Code `geometry.cone_weight_out_of_range` pour une valeur hors de [0, 1].
15. **La borne des formes de base** (réglage neuf `render.mesh.max_shape_triangles`, entier, défaut
    **2²⁴ = 16 777 216** triangles, bornes 12 (une boîte) à 2³² − 1, portée projet, prise d'effet
    immédiate pour la forme suivante ; `BuildParams::max_shape_triangles`). Les subdivisions d'une
    forme sont des `u16` sans plafond : une sphère de 65 535 segments ferait 4,3 × 10⁹ triangles et
    demanderait des dizaines de Gio avant toute erreur. Les nombres de sommets et de triangles sont
    calculés **avant toute allocation** ; au-delà de la borne, `geometry.shape_invalid` ; des
    sommets ou des indices au-delà de 32 bits, `geometry.too_large` ; une borne sous 12, les
    triangles d'une boîte, est refusée par la vérification des paramètres
    (`geometry.max_shape_triangles_out_of_range`). `build_shape` vérifie les paramètres **avant**
    de compter ou de faire la forme (essai
    `shape_parameters_are_checked_before_the_shape_is_made`). Provenance du défaut : deux
    écrans 4K à un triangle par pixel (2 × 8,3 × 10⁶) ; une forme de base n'en montre jamais plus,
    et le maillage construit tient alors en moins d'un Gio. Essai
    `shapes_too_finely_cut_are_refused_before_anything_is_allocated`.
16. **Les vecteurs en 64 bits** : la demande à `core.md` qu'écrivait ce point est sans objet. Les
    opérations sont dans `t3dd_math::double`, par l'exception du point 13 et `core.md` amendement 84 ;
    `src/vector.rs` est retiré de `t3dd_geometry`.
17. **Les bornes comme la carte les lit** : sphères, cônes et boîte du maillage sont calculés sur la
    position que la carte décode, `(origine + décalage) × pas` en simple précision. (Une coordonnée
    tirée d'une position de 32 bits sur une grille en puissances de deux garde au plus 24 chiffres
    significatifs : elle tient exactement dans un flottant de 32 bits, même au-delà de 2²⁴ pas ; le
    calcul suit tout de même la lecture de la carte, et l'essai `bounds_hold_past_2_to_the_24_steps`
    le tient à 30 km de l'origine.)
18. **Piste pour `bench/geometrie-paquets` : l'ordre des triangles et des sommets dans un paquet.**
    meshoptimizer 1.0 réordonne chaque paquet pour la localité (`meshopt_optimizeMeshlet`), et
    zeux.io montre que cet ordre compte pour le tramage sur certaines cartes (« Meshlet triangle
    locality matters », 2024, https://zeux.io/2024/04/09/meshlet-triangle-locality/). Le banc mesure
    sur la carte un réordonnancement à nous contre l'ordre de croissance d'aujourd'hui ; s'il gagne
    au-delà du bruit (DEC-130), il entre au format par un amendement (l'ordre ne change pas la
    disposition, seulement le contenu).
19. **`t3dd_geometry` n'a pas de clé `kind`** (§3.2 corrigé) : `core.md` ne connaît que `socle`,
    `module` et `tool` ; une crate sans `kind` est une bibliothèque, comme `t3dd_gpu`. La phrase du
    §3.2 « `t3dd_geometry` est une bibliothèque (`kind = "library"`) sans module » se lit
    « `t3dd_geometry` est une bibliothèque, sans clé `kind` et sans module », et la ligne de
    `docs/architecture/crates.md` et `tools/crates.tsv` du §13.6 perd « manifeste `kind = "library"`
    pour `t3dd_geometry` » ; la ligne `geometrie-L1` du §14 perd « manifeste `kind = "library"` ».
20. **`t3dd_collections` n'est pas employé** par `t3dd_geometry` : le §10 la nommait ; la crate
    dépend de `t3dd_math`, `t3dd_base` et `bytemuck` seulement (ses tables sont des `Vec` indexés,
    aucune table de hachage).
21. **Les sources des bornes** (DEC-313, lues le 2026-12-14).
    - **La sphère** : le plus petit de deux candidats, la sphère centrée sur la boîte et celle de
      Ritter (J. Ritter, « An Efficient Bounding Sphere », *Graphics Gems*, 1990 ; décrite à
      https://en.wikipedia.org/wiki/Bounding_sphere, « Ritter's bounding sphere »). Plus serrées :
      la plus petite sphère exacte (Welzl, 1991 ; le *Miniball* de Gärtner,
      https://people.inf.ethz.ch/gaertner/subdir/software/miniball.html) et la sphère « extremal
      points optimal sphere » de Larsson (2008), qui règle vitesse contre justesse. **Piste pour
      `bench/geometrie-paquets`** : le rayon gagné (donc les paquets éliminés en plus sur la carte)
      contre le temps de construction, sur le corpus du banc ; la plus serrée entre si elle gagne
      au-delà du bruit (DEC-080, DEC-130).
    - **Le test du cône** : dérivé ici (point 2) d'une borne de l'angle entre les normales et
      l'axe ; l'élimination en bloc des paquets vus de dos par un cône de normales est celle de
      G. Wihlidal, « Optimizing the Graphics Pipeline with Compute », GDC 2016
      (https://www.gdcvault.com/play/1023109/Optimizing-the-Graphics-Pipeline-With), et de
      meshoptimizer (`meshopt_computeMeshletBounds`, README, « Clusterization »,
      https://github.com/zeux/meshoptimizer) ; notre forme borne la sphère entière plutôt qu'un
      sommet du cône, et mesure la borne sur l'axe tel que la carte le décode.
22. **Les lignes des tables du design** (à porter à la validation ; ⊕ = ligne neuve, ✎ = ligne
    changée).

    Table des coutures du §14 :

    | Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
    |---------|-----------------------|-----------------------|
    | ⊕ les paramètres d'une construction | `G/src/input.rs` (`geometrie-L1`) | le champ `lod` de `BuildParams` et sa vérification (`geometrie-niveaux`) |
    | ⊕ la construction d'un maillage | `G/src/build.rs` (`geometrie-L1`) | l'appel de la chaîne de niveaux après le premier niveau (`geometrie-niveaux`) |

    Table des réglages du §9 :

    | Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
    |---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
    | ⊕ `render.meshlet.cone_weight` | flottant | 0,5 ; point de départ (point 14), à mesurer par `bench/geometrie-paquets` | 0 à 1 | — | projet | rechargement (les maillages se reconstruisent en fond) | — |
    | ⊕ `render.mesh.max_shape_triangles` | entier | 2²⁴ ; deux écrans 4K à un triangle par pixel (point 15) | 12 (une boîte) à 2³² − 1 | triangles | projet | immédiat (la forme suivante) | — |

    Ces deux réglages sont déclarés par `rendu-L1`, qui les lit et les passe à `BuildParams`.

    Ligne `geometrie-L1` du §14 (✎) : dans la colonne du contenu, « codage octaédrique » se lit
    « codage octaédrique **par `t3dd_math::octahedral`** », et « manifeste `kind = "library"` »
    disparaît (point 19) ; la colonne des fichiers par exception gagne ceux du point 13 :
    `crates/t3dd_math/src/{half,octahedral,triangle,double}.rs`, `crates/t3dd_math/src/lib.rs`,
    `fixed.rs` et `stored.rs`, `crates/t3dd_gpu/Cargo.toml`,
    `crates/t3dd_gpu/src/reference/execute.rs` et `execute/tests.rs`, `docs/design/core.md`
    (amendement 84) et `docs/design/gpu.md` (amendement 63).

### Amendement 2 (2026-12-14 ; **note jumelle, validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`a3772a4c4`)** ; écrit par l'architecte, branche `design/frame-canaux-modules`, partie de `develop` à `e6db950c7`, à la demande de l'agent qui conduit après la première conformité de `frame.md` amendement 57 (M5), **repris après sa seconde, sa troisième et sa quatrième** (une valeur par ligne ; la case de tête ; plus d'en-tête de bloc ; le fait « une ligne de rendu a bougé » établi par `SceneIntake` sur sa table entité → place, arrêté à la première fiche qui a une place ; la règle de `scene_version` ; les lignes 348, 416, 446-448, 1121, 1122, 1136 et 1194 réécrites ; la source du maillage gardée à côté de la fiche) ; **jumeau de `frame.md` amendement 57** (points 2, 4 et 8) ; numéro vérifié le 2026-12-14 sur `develop` et sur les branches locales : aucun amendement 2 ; **aucune promesse retirée (DEC-264)** : le fait « la scène vue a bougé à ce pas », le drapeau « complet » et les retraits restent dits à chaque pas, sous une forme qui tient sans copie ; tout changement de `RenderedMesh` arrive encore ; **la promesse « scène et caméra immobiles : aucune passe » reste tenue** ; aucun réglage, code, commande ni dépendance neufs ; un compte mémoire neuf ; aucun `unsafe`. Le statut et le bloc « Validation » ne changent pas.) : ce que l'écriture des canaux par `ChannelOut` change à l'extraction et à `SceneIntake`

1. **Une valeur par ligne, au plus** (§3.4, `MOST_PER_ROW = 1` pour `DrawDeltas` et pour `AddedPlacements`). **La règle** : une ligne qui reçoit `RenderedMesh` (une ligne neuve pour le rendu) donne **un seul `Add`**, qui porte tout `RenderedMesh` (source du maillage, matières, drapeaux, calques, niveau, distance, teinte, identifiant) ; une ligne dont `RenderedMesh` a changé donne **une seule valeur**, de sorte **`Changed`**, qui porte aussi tout `RenderedMesh` : les sortes `Mesh`, `Materials` et `Flags` d'aujourd'hui deviennent cette seule sorte, qui remplace tout l'état de l'instance ; une ligne donne au plus un `AddedPlacement`, avec son `Add`. **Les retraits** (`Remove`, lus dans le journal de structure) **vont dans la case de tête** de l'écrivain (`PER_REMOVAL = 1`), après l'en-tête du pas, jamais dans une case de bloc ; un retrait d'une entité que le rendu ne tient pas (le journal ne filtre pas les types) est ignoré par `SceneIntake`, comme un index qu'il ne tient pas (§3.4). **Aucun en-tête de bloc** : la longueur d'une voie dit combien de valeurs elle tient. **La forme déclarée** : `DrawDeltas` : `MOST_PER_ROW = 1`, `PER_REMOVAL = 1`, `HEAD = 1` ; `AddedPlacements` : `1, 0, 0`. **Essai** au lot `rendu-L1` : `a_rendered_row_gives_one_value` (une ligne neuve, et une ligne dont la source, les matières et les drapeaux changent au même pas, donnent chacune une seule valeur ; un retrait va dans la tête ; faute posée : une valeur par champ changé)
2. **La source du maillage gardée à côté de la fiche** (§3.5) : un `Changed` porte la source du maillage même quand elle n'a pas bougé ; pour ne pas chercher sa clé dans la table des maillages à chaque `Changed`, `SceneIntake` garde, **par place d'instance**, **la source seule** reçue au dernier `Add` ou `Changed` (16 octets, alignée sur 8 octets : aucun remplissage), dans une table du processeur faite par blocs avec la table entité → place (`render.scene.block_slots` places, grandie au point de service, sans allocation à l'image) ; **le `MeshId` n'y est pas répété** : la fiche fixe le porte déjà (`InstanceRecord`, champ « maillage »), lu dans sa copie processeur. Un `Changed` dont la source est la même au bit près reprend le `MeshId` de la fiche sans recherche ; seule une source neuve est cherchée (et, inconnue, part en construction de fond, l'instance attendant « sans maillage », comme aujourd'hui). **Compte mémoire** : `render.scene.mesh_sources` ; **16 octets par place, soit 16 Kio pour 10³ instances, 1,5 Mio pour 10⁵, 15 Mio pour 10⁶** ; il suit les blocs de places, rendu avec eux. **Le tableau du §6 gagne une ligne** : « sources des maillages (`render.scene.mesh_sources`) | processeur, 16 o par place, en blocs de `render.scene.block_slots` places | celle des places | 15 Mio pour 10⁶ instances »
3. **L'en-tête du pas** (§3.4, ligne « L'extraction du module… » ; §4, le commentaire de `PublishChannel<DrawDelta>`). L'extraction est un système de `publish` découpé par blocs, qui écrit chaque bloc dans sa propre case (`frame.md` amendement 57 point 4). **La case de tête** (`HEAD = 1`) porte, à chaque pas où l'extraction est appelée, **même sans aucune ligne**, une valeur `DrawDelta` de sorte **`Header`** dont **le mot des drapeaux porte `COMPLETE`** quand `PublishSince::since()` vaut `None` (un monde vidé, ou la publication complète d'un monde vide : `SceneIntake` retire alors toute instance de ce monde), puis les retraits. La sorte `Header` prend une valeur du champ « sorte » de `DrawDelta` (4 octets « sorte, drapeaux, sorte de source ») ; sa taille ne change pas (64 octets). La sortie rangée par bloc et son état de l'art : `frame.md` amendement 57 point 16 (c)
4. **Le fait « une ligne de rendu a bougé à ce pas » sort des canaux** (§3.4, « Le système compte aussi, par pas, les lignes de rendu dont le placement a changé… publie ce compte dans l'en-tête du pas de `DrawDelta` » ; §3.17). **`SceneIntake` l'établit lui-même** sur les voies de placement qu'il prend déjà comme consommateur des emplacements (`frame.md` amendement 55 point 3, `placements(step)`) : il lit chaque fiche, dans l'ordre, cherche son index dans **sa copie processeur de la table entité → place**, et **s'arrête à la première qui a une place** : le fait est vrai. Une fiche d'une entité sans place (une lumière, une caméra, toute entité sans `RenderedMesh`) ne le rend jamais vrai : **la promesse « scène et caméra immobiles : aucune passe » reste tenue** quand seules de telles entités bougent. **Coût** : une lecture de la table par fiche, jusqu'à la première qui a une place ; une seule d'ordinaire quand une ligne de rendu bouge ; toutes les fiches du pas quand aucune n'en a (le pire : un pas où ne bougent que des entités sans place, une lecture de 4 octets par fiche) ; rien sans fiche. **Pourquoi c'est moins cher que l'en-tête de l'extraction** : l'extraction n'a plus de seconde requête (`AnyRowsChanged<GlobalPlacement>` sur les lignes qui portent `RenderedMesh`, un parcours des marques de bloc de deux types à chaque pas où un placement bouge), l'ECS n'a pas de prise neuve (un masque des lignes changées par type), et `SceneIntake` lit des fiches qu'il tient déjà, en s'arrêtant tôt. **Essai** au lot `rendu-L1` : **`a_moving_entity_without_a_place_keeps_the_view_held`** (une lumière et une caméra d'une autre vue bougent, aucune ligne de rendu ; la scène et la caméra de la vue immobiles : aucune passe de la vue, `last_render_move_step` ne bouge pas ; **faute posée : la somme des longueurs des voies** prise pour le fait)
5. **Ce qui fait monter `scene_version`, et seulement cela** (§3.17) : **un `Add`, un `Changed`, un `Remove` d'une instance tenue, un `Header` qui porte `COMPLETE`**. Rien d'autre : ni un placement (son fait est `last_render_move_step`, point 4), ni un `Remove` d'un index que le rendu ne tient pas, ni un `Header` sans `COMPLETE`. **« `SceneIntake` n'a rien pris »** (§3.4, les passes de la scène éteintes ; §3.17, `scene_upload`) suit **la même règle** : aucune de ces quatre valeurs n'est arrivée
6. **Les lignes du design réécrites.** (a) **Ligne 348** (§3.4, la table de `DrawDelta`, champ « sorte, drapeaux, sorte de source ») : « `Header`, `Add`, `Changed`, `Remove` ; `DrawFlags` (16 bits, dont les 2 bits de `MotionHint`, et `COMPLETE` dans un `Header`) ; asset, forme ou nom ». (b) **Ligne 416** (§3.5, la fiche fixe `InstanceRecord`) : « à un `Add` ou à un `Changed` qui la change ; la case de mobile, par la carte » ; et, à côté de la fiche, la source du maillage du point 2. (c) **Lignes 446-448** (§3.4, « Qui écrit quoi », point 1) : « il range la liste des changements et des pas à appliquer, avance le numéro de pas du processeur, et **monte la version de la scène** si un `Add`, un `Changed`, un `Remove` d'une instance tenue ou un `Header` qui porte `COMPLETE` est arrivé (point 5) ; il établit le fait « une ligne de rendu a bougé » sur les voies de placement prises (point 4) ». (d) **Ligne 1121** (§3.17, `scene_version`) : « montée par `SceneIntake` à un `Add`, à un `Changed`, à un `Remove` d'une instance tenue, à un `Header` qui porte `COMPLETE`, et à rien d'autre (point 5) ». (e) **Ligne 1122** (`last_render_move_step`) : « le dernier pas pris dont une fiche de placement a une place dans la table entité → place (lue jusqu'à la première, point 4) ». (f) **Ligne 1136** (`blocks_refit`) : « aucun pas pris n'a de fiche de placement d'une entité qui a une place (point 4) ». (g) **Ligne 1194** (le configurateur) : « changer une couleur, une jante, une finition = un `Changed` de 64 octets dans le canal, une fiche fixe de 32 octets réécrite sur la carte, la source du maillage comparée sans recherche (point 2) ; toutes les variantes de pipelines sont dans l'inventaire (`shaders-et-pipelines.md` §3.17) ; aucune recompilation, aucune image qui attend ». (h) **§4**, le commentaire des deux canaux : « written by `ChannelOut` (`DrawDeltas`: at most one value per row, `Add` or `Changed` carrying the whole `RenderedMesh`, the step `Header` with `COMPLETE` and the removals in the head case; `AddedPlacements`: at most one per row); whether a render row moved is read by `SceneIntake` on the placement lanes it takes, through its copy of the entity → place table »
7. **`SceneIntake` lit deux listes de voies par pas** (§3.4, « Qui écrit quoi », point 1 ; §3.5) : `TakenSlot::channel(channel, step)` rend `StepLanes { head, blocks }` (`frame.md` amendement 57 point 8 (b)) : les voies de tête (en-tête du pas et retraits de chaque écrivain, dans l'ordre des rangs) d'abord, puis les voies des blocs, dans l'ordre ; `TakenSlot::placements` ne change pas. Rien n'est copié : les voies prises sont rendues à la réserve après le compteur des images en vol
8. **Défauts, C-10 et C-11.** **D4** oui : aucune allocation dans l'image, la table des sources grandit par blocs au point de service ; *vérification* : `image_allocates_nothing_once_warm`. **D7** oui : rien ne change au rendu piloté par la carte ; *vérification* : les essais de `rendu-L1`. **D16** oui : `scene_version` ne monte qu'aux quatre valeurs du point 5, et une entité sans place qui bouge n'allume aucune passe ; *vérification* : `a_moving_entity_without_a_place_keeps_the_view_held`. **D15** oui : rien n'attend ; *vérification* : le même essai d'allocation et la latence de §12, inchangés. Les autres défauts : sans objet pour cette note (aucun objet, aucun shader, aucune I/O, aucun réseau neufs) ; *vérification* : la relecture. **C-10** : moins de travail par pas (plus de seconde requête dans l'extraction, une recherche de maillage seulement quand la source change, aucune passe quand ne bougent que des entités sans place) ; **C-11** : l'image ne change pas
9. **État de l'art (DEC-313) : sans objet pour les méthodes propres de cette note**, vérifié le 2026-12-14 : une seule valeur qui remplace l'état d'une instance, une valeur gardée par place pour éviter une recherche, et un parcours arrêté au premier trouvé sont des choix locaux, sans algorithme neuf, que rien de publié ne fait mieux à ce grain ; l'état de l'art de ce qui est neuf ici (la sortie rangée par bloc, le curseur du lecteur, l'échange des tampons) est celui de `frame.md` amendement 57 point 16
10. **Ce qui change au lot `rendu-L1`** : l'extraction écrit par `ChannelOut<DrawDeltas>` et `ChannelOut<AddedPlacements>`, après sa requête, par suite de lignes (`fill(view.block(), …)`), sa tête par `head`, et lit `PublishSince` ; elle n'a plus de seconde requête sur `GlobalPlacement` ; `SceneIntake` garde la source du maillage par place (compte `render.scene.mesh_sources`), établit le fait « une ligne de rendu a bougé » sur sa table entité → place, et suit la règle de `scene_version` du point 5 ; ses essais : la publication complète (le drapeau de tête, même pour un monde vide), `a_rendered_row_gives_one_value`, `a_moving_entity_without_a_place_keeps_the_view_held`, et `a_changed_row_keeps_its_mesh_source` (un `Changed` à source inchangée ne cherche pas la clé ; faute posée : une recherche à chaque `Changed`). Ce lot attend `frame-canaux-modules`, comme il l'attendait déjà (§14.1)

