# Rendu de la scène — 3. Architecture … 3.12 Niveaux de détail (EX-11, Q-7, SCN-R10) (partie 2/2)
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

### 3.8 Les vues : une table commune, des projections, des sortes (Q-10, T-PV-1, T-FILM-12, T-XR-3)

**Une vue** est ce qu'on dessine d'un point de vue : une caméra, une cible, une résolution, des
règles d'élimination. **La table des vues** de l'image (`ViewTable`) est un tableau de la carte que
toutes les passes de géométrie lisent, et que la géométrie virtualisée et les ombres liront (EX-12,
T-RND-1 amendé : « une description de vue commune à toutes les vues d'une image »).

| Champ d'une vue | Rôle |
|-----------------|------|
| sorte (`ViewKind`) | `Main`, `Editor`, `Capture`, `Eye` (paire stéréo), `Wall` (portion de mur d'un plateau), `Shadow` (P3c) |
| projection (`Projection`) | `Perspective` (champ, rapport, plan proche ; plan lointain infini), `OffAxis` (les quatre bords du plan image au plan proche : un mur de LED vu d'une caméra suivie, T-PV-1), `Orthographic`, `Physical` (focale, capteur, décentrement : la caméra de cinéma de T-FILM-12, ramenée à une projection ; distorsion et ouverture vont à l'image finale de P6e) |
| profondeur | **inversée** et en flottant 32 bits, plan lointain infini : la précision la meilleure connue pour une projection en perspective (« dans toute projection en perspective, prenez un tampon de profondeur flottant avec la profondeur inversée », NVIDIA, *Depth Precision Visualized*, https://developer.nvidia.com/content/depth-precision-visualized) |
| bloc de caméra | l'adresse du bloc de l'image qui porte la caméra (position en deux flottants, rotation, projection, gigue de l'agrandisseur), lu par la passe `view_setup` ; **aucune passe ne copie la caméra** |
| calques, biais de détail, règles | masque de calques, biais de niveau de détail, occlusion permise ou non, seuil d'erreur en pixels propre à la vue (le mur extérieur d'un plateau à qualité réglable, T-PV-1) |
| historiques de la vue | les bits de visibilité, les niveaux retenus, le τ et les matrices de son image d'avant : des historiques possédés par le graphe (§3.17), jamais dans la scène |

**La passe `view_setup`** (un groupe de calcul par image) lit les blocs de caméra **à leur adresse**
(donc après la réécriture du verrou de la caméra par `present`, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11) et écrit les
constantes de chaque vue : matrices relatives à la caméra, plans du tronc de vision, facteur de
projection de l'erreur en pixels, matrices de l'image d'avant pour la vitesse. Toutes les passes
lisent ces constantes, jamais la caméra du processeur. Ainsi la caméra verrouillée au dernier instant
vaut pour l'élimination comme pour le tramage, sans rien réenregistrer.

**Plusieurs vues dans une image.** Les vues d'une même sortie (les quatre vues de l'éditeur, une
capture) s'éliminent **dans un seul lancement** par phase (une dimension par vue), écrivent chacune
leur liste, et partagent la scène. Le nombre de vues n'est pas écrit : `render.views.max_per_image`
se déduit de la mémoire (l'état d'une vue coûte un octet et un bit par instance, plus les bits de
paquets).

**Stéréo (T-XR-3, module `render_xr`).** Une paire `Eye` est éliminée contre l'**union** des deux
troncs (un test par instance et par paquet), puis tramée **en un seul tour** par la voie du matériel
(amplification de sommets sous Metal, multivue sous Vulkan, instanciation de vues sous Direct3D 12 :
capacité `multiview` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.5) dans un tampon de visibilité à deux couches ; sans la
capacité, une passe par œil. La **fovéation** (T-XR-4) suit la voie du matériel (carte de taux de
tramage, taux d'ombrage variable, capacité `variable_rate`) et reste **fixe** : la fovéation pilotée
par le regard attend la lecture des brevets par le conseil (T-NON-21). Conçu sans être mesuré : la
machine de mesure n'a pas de casque.

#### Précisions de réalisation des vues (`rendu-L1`)

1. **Une seule élimination par sortie et par monde.** Une passe élimine toutes les vues d'un monde sur une
   sortie, une dimension par vue. Le §3.9 se lit ainsi : la section `Geometry` de chaque vue commence par sa
   part de cette passe commune, puis trame.
2. **L'étendue d'une vue est lue à chaque image.** Les textures d'une vue ont l'étendue entière de la sortie.
   Une vue plus petite dessine dans leur premier coin. Changer l'étendue ne compile rien. Une vue plus grande
   que sa sortie est refusée par `render.view_over_capacity`. Une vue ouverte avant sa sortie attend.
3. **La passe finale montre** la vue `Main` de la sortie, sinon sa première vue `Editor`.
4. **Un crochet en échec est laissé de côté.** Le module essaie d'abord tous les crochets. En cas d'échec, il
   les essaie un par un, dans l'ordre des sections, chacun avec ceux qui ont réussi. Il dit chaque crochet
   laissé (`render.view_section_failed`). Un essai comprend la mise en ordre des passes par le graphe
   (`PassSet::check`), passe finale comprise. Une section vide que les autres lisent, un export jamais écrit
   ou un cycle retire donc le crochet seul, jamais l'image des vues. Un crochet s'ancre seulement sur une
   passe du rendu. Un crochet de la section `Scene` s'exécute une fois, avec la première vue.
5. **L'image d'une vue** (`ViewImage`) donne sa place parmi les liaisons et le numéro de sa dernière image. La
   place change seulement quand la texture change. Le module demande alors une image à ceux qui la montrent.
   Il ne touche pas à l'arbre de l'interface.
6. **Une contribution se redonne seulement quand sa déclaration change** : vues, crochets, génération de la
   scène, taille de la liste visible. La liste visible double quand elle manque de place. Elle rétrécit sous
   le quart.
7. **`render.views.max_per_image` vide** applique la règle : l'état des vues tient sous 1 % de
   `memory.budget_bytes`, une vue au moins.
8. **Une caméra détruite laisse la vue en place.** La vue garde la dernière position de cette caméra.
9. **Une vue s'ouvre aussi quand la carte n'est pas encore là.** La table a alors son nombre de places par
   défaut. La mémoire de la carte le corrige ensuite.
10. **Le tramage divise par la capacité des textures**, pas par l'étendue de l'image. La capacité a une marge
    (`render_graph.extent.headroom_permille`).

### 3.9 L'assemblage d'une sortie : la scène une fois, puis les sections de chaque vue (EX-1 du shading, Q-10)

`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` reçoit des **contributions** ; les ressources d'une contribution ne se nomment que
par les poignées de son propre constructeur. Or une image est faite de passes de plusieurs modules (la
géométrie ici, les matières et la lumière de `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, l'agrandissement de `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`) et
de plusieurs vues. Ce design en tire la règle : **le renderer construit une seule contribution par
sortie** ; elle porte **une fois** la **section de la scène** (copies, `scene_upload`, `scene_apply`,
`blocks_refit` : §3.5, §3.6, §3.10), puis, pour chaque vue que la sortie montre, les **sections de la
vue**, dans lesquelles les autres modules déclarent leurs passes par des **crochets de section**
(`SectionHook`), avec les poignées des ressources de la vue (`ViewResources` : tampon de visibilité,
profondeur, liste des paquets visibles, liste des instances visibles et leurs placements à τ, vitesse,
couleur de la vue, constantes de la vue). On dit « section » pour ne pas confondre avec les étages de
`002-boucle-d-image/001-frame-sommaire-et-validation.md` (piste, image, carte).

| Section (`ViewSection`) | Qui la remplit | Contenu |
|-------------------------|----------------|---------|
| `Scene` (une fois par sortie, pas par vue) | ce design | §3.5, §3.6 |
| `Setup` | ce design | `view_setup` |
| `Geometry` | ce design | la **chaîne d'élimination** puis le tramage, phase 1, pyramide, phase 2 (§3.10 à §3.14) |
| `AfterGeometry` | `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (classement et shading des matières), ce design (vitesse, identifiants, sélection) | |
| `Lighting` | `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` ; sans son module (et en P3 avant lui), la lumière simple de ce design (§3.16) | |
| `Shadows` | P3c (`025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md`) ; réservée parce que T-RND-29 exige dès P3 l'interface de visibilité et le compteur de version (§3.21) | vide en P3 |
| `Atmosphere` | P3c (`ciel-et-atmosphere.md`) : nuages et brouillard lisent la profondeur après les opaques et se composent avant le translucide ; la perspective aérienne s'applique aux opaques en une lecture | vide en P3 |
| `Translucent` | P3c | vide en P3 |
| `Resolve` | `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` | agrandissement, historique |
| `Helpers` | ce design (§3.18) | dessins d'aide, grille, poignées |
| `Export` | ce design | la sortie de la vue (§3.20) |

Une section vide ne déclare **rien** : aucune passe, aucun coût. Une section est une **ancre** du
graphe (`anchor_after`) : l'ordre entre sections est fixe, l'ordre à l'intérieur se déduit des usages,
et le graphe réordonne librement pour la mémoire (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.8). Un module qui change ses
passes (un réglage, un module allumé) demande au renderer de **refaire la contribution de la sortie**,
hors de l'image ; le graphe la recompile en fond. Un crochet qui échoue (une passe mal déclarée) laisse
la vue sans cette section, compté et dit (`render.view_section_failed`), jamais sans image. **Ce design
ne fixe pas la structure de la frame après la géométrie** : `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` la décrit (brief de P3) ;
ce design lui donne le mécanisme et les noms de section, que `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` peut compléter par
amendement.

**Les coutures entre lots** (pour que les lots du §14 ne se disputent aucun fichier) : la section
`Geometry` est une **chaîne de passes nommées** (`cull_instances`, `cull_meshlets`, `build_draws`,
`raster`, puis, quand leurs lots sont là, `depth_pyramid`, `cull_phase2`, `raster_phase2`) ; un lot
ajoute sa passe à la chaîne par **une ligne** de la liste de la section (`src/view/sections.rs`),
dite à son départ, et ses fichiers neufs. Il en va de même des réglages, des commandes, des recettes
du manifeste, des lignes de la politique mesurée et des sections du manuel (§14).

### 3.10 L'élimination : blocs, instances, paquets, deux phases (T-RND-1, EX-6, EX-10, Q-1, Q-6, SCN-R1, SCN-R4, SCN-R5)

**Entièrement sur la carte.** Le processeur ne teste aucun objet. Trois niveaux, puis deux phases.

**Niveau 1 : les blocs.** Les instances **immobiles** sont rangées en **blocs** de
`render.cull.block_instances` places voisines dans l'espace (ordre de Morton des centres, au point de
service), chaque bloc avec sa boîte ; les instances **mobiles** forment une **liste à part**, testée
instance par instance. Un lancement teste les blocs contre les troncs de toutes les vues (et contre
la pyramide en phase 2) ; seules les instances des blocs gardés sont testées. Coût par vue : le
nombre de blocs (10⁶ instances en blocs de 128 : environ 8 000 tests), plus les instances des blocs
visibles. Au-delà de `render.cull.block_levels_from` blocs, un niveau de plus (des blocs de blocs),
parcouru **par niveaux** (un lancement par niveau, aucun fil persistant : la carte d'Apple ne garantit
pas la progression entre groupes avant Apple11 ; voir `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.5).

**Toujours juste sur la carte, optimisé par le processeur en retard.** Une instance immobile qui se
met à bouger reste dans son bloc : `scene_apply` marque le bloc ; la passe `blocks_refit` recalcule
la boîte des seuls blocs marqués, **avant** l'élimination de l'image : l'élimination est donc juste
dans l'image même. Le **rangement** (sortir une instance mobile de son bloc, ranger dans un bloc une
instance au repos depuis `render.cull.still_after_steps` pas) se décide au point de service, à partir
d'une courte liste que la carte compacte (instances qui ont changé de classe, avec leur position) et
que le processeur lit **en retard, sans jamais l'attendre** (lecture de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.13). Une instance
`Still` ne quitte jamais son bloc (sa boîte grandit) ; une `Moving` est toujours dans la liste.

**Niveau 2 : les instances.** Pour chaque instance d'un bloc gardé ou de la liste des mobiles :
placement de l'instance **pour cette vue** (le dernier état publié pour une immobile ; l'interpolation
à τ de la vue pour une mobile, §3.6 ; le bloc `late_placements` pour une tardive), calques de la vue,
distance de dessin (au plus proche et au plus loin de la sphère, sans zone de fondu implicite), tronc de
vision (sphère, puis boîte orientée si la sphère coupe un plan), choix du **niveau de détail** (§3.12).
Une instance « sans maillage » ou « sans placement » est sautée. Les instances visibles écrivent leur
placement de la vue dans la liste transitoire des instances visibles, et leur plage de paquets du niveau
retenu dans une liste compacte (une somme préfixe sur les nombres de paquets, noyau commun de `010-carte-graphique/001-gpu-sommaire-et-validation.md`
§3.15, puis une recherche dichotomique par fil de paquet : la répartition de travail variable sans
fil persistant).

**Au premier lot** (`rendu-L1`, DEC-316), un groupe de fils parcourait seul les paquets de chaque
instance. `rendu-L2` a remplacé ce lancement par la forme ci-dessus, sans rien garder de l'ancienne. RE
Engine mesure de 0,54 à 0,05 ms en passant à une répartition plus fine (REAC 2025, §8).

**Niveau 3 : les paquets.** Pour chaque paquet candidat : tronc (sphère), **cône de faces arrière**,
taille à l'écran (un paquet qui ne couvre aucun centre de pixel est éliminé, dans le respect de la
gigue), occlusion (phase 2). Les paquets gardés sont ajoutés à la **liste des paquets visibles** de la
vue, triés par groupe de tramage (§3.13).

**Les deux phases, sans retard.**

1. **Phase 1, « ce qui était visible »** : les paquets dont le **bit de visibilité de l'image
   d'avant** est levé, et qui passent le tronc de cette image, sont tramés. Ils sont les meilleurs
   occulteurs connus.
2. **La pyramide de profondeur** est construite sur la profondeur de la phase 1 (§3.11).
3. **Phase 2, « tout le reste, contre la profondeur fraîche »** : tous les paquets candidats sont
   testés contre la pyramide **de l'image courante** ; ceux qui passent et n'ont pas été tramés en
   phase 1 sont tramés. Chaque paquet testé reçoit son **nouveau bit** : visible contre cette
   pyramide.

Pourquoi cette forme (Q-6). (1) **Aucune reprojection** : la phase 2 compare des objets de l'image
courante à une profondeur de l'image courante ; il n'y a ni erreur de reprojection, ni boîte à
élargir, ni cas particulier de caméra qui saute (au pire, après un saut, la phase 1 est pauvre et la
phase 2 plus chargée : le résultat reste juste). (2) **Conservatrice par construction** : un paquet
n'est éliminé que s'il est caché derrière de la géométrie effectivement tramée dans cette image ; la
pyramide garde, pour chaque case, la profondeur la plus lointaine ; un paquet testé contre une
pyramide qui le contient lui-même est toujours gardé. (3) **Aucune lecture** : rien ne revient au
processeur. Les objets qui apparaissent derrière un mur sont tramés **dans l'image même** où ils
apparaissent.

**D'où vient cette forme.** Les deux temps viennent de Haar et Aaltonen
(SIGGRAPH 2015,
https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf),
qui testent contre la pyramide de l'image d'avant puis retestent ; la **mémoire de la visibilité de
l'image d'avant** comme premier temps est une forme publiée (REAC 2024 : dessins « visibles » puis « précédemment éliminés », par grappe de
géométrie, une tranche de maillage à un état de rendu). La présentation de Vulkanised 2026
(*GPU-Driven Rendering in the Quest 2 and 3*,
https://vulkan.org/user/pages/09.events/vulkanised-2026/1415-Lucas-Silva-DevshGraphicsProgramming.pptx.pdf)
**décrit ce schéma puis l'abandonne** sur ses casques, pour son coût sur carte à tuiles (ci-dessous) et
au profit de boîtes englobantes votées contre une profondeur de basse résolution. La géométrie
virtualisée peut aussi tester les paquets de l'image courante
contre la pyramide de l'image d'avant.
Cette forme a des problèmes de précision connus, qui peuvent marquer à tort des
objets cachés.
Elle n'est pas plus rapide sur toutes les scènes.
D'où la mesure, et le réglage `render.cull.occlusion` par vue.

**Le piège pour P10, écrit dès maintenant.** Une hiérarchie de paquets ne peut pas suivre
l'ensemble visible de l'image d'avant : quand le niveau de détail se choisit **par paquet** dans
une hiérarchie et que le chargement retire des paquets, l'ensemble d'hier ne nomme plus les paquets
d'aujourd'hui. Notre phase 1 tient en P3 parce que le niveau se choisit par instance et que les bits
d'une instance qui change de niveau sont déclarés caducs (ci-dessous). Avec la hiérarchie de P10, la
phase 1 garde des bits par paquet et par groupe ; la pyramide d'avant ne sert qu'aux listes de rejet
(géométrie dense, point 4.5) ; la forme de l'état de vue (un historique du
graphe, §3.17) ne l'empêche pas.

**Sur les cartes à tuiles, une réserve mesurée.** La présentation de Vulkanised 2026 chiffre, sur un
GPU de casque à tuiles, l'aller-retour en mémoire d'une profondeur de 32 bits pour « reprendre une
passe de rendu » entre deux phases à **plus de 0,5 ms** : la coupure entre phase 1 et phase 2 a un prix sur une carte à
tuiles. La table de politique du renderer (§3.13) porte donc, par carte, `two_phase` contre `single`
(une seule phase, sans occlusion, toute la géométrie de la vue en une passe) ; `bench/rendu-occlusion`
la remplit ; la machine de mesure (Apple, à tuiles, mémoire unifiée large) la remplit en premier.

**Les bits, et leur mémoire.** Le bit d'une instance et les bits de ses paquets vivent dans les
historiques de la vue (§3.17). Les bits de paquets coûtent un bit par paquet du **niveau le plus fin** (les niveaux plus
grossiers en ont moins et réemploient les premiers bits) ; leur total est borné par
`render.cull.meshlet_bits_budget_mib` ; une instance qui n'a pas de bits de paquets (budget atteint,
ou pression mémoire) retombe sur son **bit d'instance** : en phase 1, tous ses paquets du tronc sont
tramés si l'instance était visible. C'est plus de travail, jamais une erreur. Un **changement de
niveau de détail** rend les bits de paquets de l'instance caducs pour une image (ils parlaient des
paquets d'un autre niveau) : cette image-là, la phase 1 prend le bit d'instance, et la phase 2 écrit
les bits du niveau nouveau.

**Figer l'élimination** (`render.cull.freeze`, module `render_diag`) garde les listes et les bits
d'une vue tels quels pendant que la caméra bouge : on voit ce que la vue avait gardé.

**Les compteurs (EX-13)**, par vue et par phase, écrits par la carte dans un petit tampon lu au point
de service, des images plus tard, jamais attendu : blocs testés et gardés, instances testées et
visibles, paquets candidats, éliminés par tronc, par cône, par taille, par occlusion, tramés,
triangles tramés, dessins ; débordements. `render.cull.read` les rend.

**Débordement d'une liste, sans trou dans l'image** (leçon D-13 de Trillion3D). Les listes de paquets
ont la capacité `render.cull.visible_capacity`, selon la règle de la liste visible (§3.14).
Une instance dont les paquets ne trouvent plus de place **n'est pas perdue** : elle est écrite dans la
**réserve grossière** de la vue avec les paquets de son **niveau le plus grossier**. Cette réserve est
dimensionnée **exactement** au point de service : la somme, sur les instances de la scène, du nombre de
paquets du niveau le plus grossier de leur maillage (le processeur connaît chaque maillage et le nombre
de ses instances) ; elle ne peut donc pas déborder. L'image montre alors l'objet plus grossier, jamais
un trou. Le débordement est compté (`render.cull_overflow`), la capacité grandit au point de service,
et à défaut (budget) la vue relève son seuil d'erreur de détail de `render.cull.overflow_coarsen_px`
par image tant que la demande dépasse la capacité, puis le redescend quand la demande retombe sous
`render.cull.overflow_release_permille` de la capacité (la marge, contre le va-et-vient). Jamais en
silence. Essai `overflow_never_leaves_a_hole`.

**Les fils persistants, plus tard et seulement où ils sont sûrs.** Un parcours de hiérarchie par des
fils qui se passent le travail économise du travail (gain à mesurer : une optimisation, pas une
exigence) ; il demande que la carte garantisse la progression entre groupes, qu'Apple ne garantit
qu'à partir d'Apple11 (fiche des capacités de Metal du 23 octobre 2026, https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf). En P3, deux niveaux de blocs
n'en ont pas besoin, et rien n'en est écrit ; P10 ajoutera à la table de politique (§3.13) une ligne
`traversal` (`levels`, ou `persistent` seulement là où la capacité `forward_progress` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.5
est lue), remplie par la mesure.

#### Précision de réalisation de l'élimination (`rendu-L2`)

`rendu-L2` réalise les instances et les paquets. Les blocs, les niveaux de détail et l'occlusion
restent aux lots `rendu-blocs`, `rendu-niveaux` et `rendu-occlusion`.

**La répartition des paquets** (`cull_instances.slang`, `cull_meshlets.slang`). Une passe commune sert
toutes les vues d'un monde.

1. Chaque instance gardée écrit une entrée : son nombre de paquets, puis sa place et son groupe.
2. Le noyau commun fait la somme préfixe de ces nombres, sur place. Elle couvre les emplacements que la
   scène a atteints, pas toute sa place : jusqu'à 1 024 emplacements, toutes vues ensemble, un seul lancement.
3. Un lancement indirect donne un fil à chaque paquet, par groupes de 64 fils.
4. Le premier fil d'un groupe cherche son entrée par dichotomie. Les autres cherchent à partir d'elle :
   une entrée a au moins un paquet, donc le fil n est au plus n entrées plus loin.
5. Les fils d'une même vue prennent leurs places dans la liste par une seule addition atomique.

C'est la recherche de *load balancing* de moderngpu, sans sa seconde borne par diagonales
(https://moderngpu.github.io/loadbalance.html).

**Le cône de faces arrière** (`cull_fine.slang`). Le test est celui de meshoptimizer, pour une sphère :
`dot(centre, axe) > longueur(centre) × sinus + rayon × (1 + sinus)`. Le terme en plus rend le test juste
pour tout point de la sphère
(https://github.com/zeux/meshoptimizer, fonction `meshopt_computeClusterBounds`). Le gain connu est au
plus d'un quart des triangles (https://zeux.io/2023/04/28/triangle-backface-culling/). Le banc du lot le mesure.

- Le cône ne sert pas à une surface à deux faces.
- Il ne sert pas non plus si les trois axes de l'échelle diffèrent : les normales tournent alors autrement.
- Une vue orthographique compare l'axe à sa direction, la même partout.

**La taille d'un paquet.** La sphère est projetée exactement sur chaque axe de l'image, par les deux
tangentes issues de l'œil (Mara et McGuire, *2D Polyhedral Bounds of a Clipped, Perspective-Projected 3D
Sphere*, JCGT 2013 ; https://zeux.io/2023/01/12/approximate-projected-bounds/). Un paquet sort s'il ne
couvre aucun centre de pixel, sur l'un des deux axes. Les échantillons sont aux centres
(https://docs.vulkan.org/spec/latest/chapters/primsrast.html). Une marge d'un seizième de pixel couvre
l'arrondi des sommets par la carte. Une sphère qui coupe le plan proche reste toujours. La gigue n'existe pas
encore : le lot qui l'apporte la donnera à ce test.

**Les deux tests sont des réglages** : `render.cull.backface_cone` et `render.cull.small_meshlets`.
`render.cull.read` compte les paquets écartés par chacun.

**Bornes de cette forme** :

- les vues d'un monde ont ensemble au plus 2³⁰ places d'instances ; au-delà, la déclaration est refusée ;
- la somme préfixe des paquets candidats d'un monde tient dans 32 bits, par rangées entières de
  groupes : 4 294 901 760 paquets au plus. Les groupes d'instances
  comptent aussi les retenues au-delà. S'il y en a trop, l'image ne dessine aucun paquet, et `overflow` donne le
  plus grand nombre de 32 bits. Aucun paquet n'est lu par une somme fausse. Essai
  `more_meshlets_than_a_sum_holds_are_refused`.

### 3.11 La pyramide de profondeur

Un passage de calcul construit, depuis la profondeur de la phase 1, une pyramide dont chaque case
garde **la profondeur la plus lointaine** de ce qu'elle couvre (profondeur inversée : la plus
petite valeur). Le niveau 0 a la moitié de la définition de la vue, arrondie au-dessus ; une case
d'un niveau impair lit 3 × 3 cases du niveau d'en dessous pour ne rien perdre au bord ; aucun
arrondi à une puissance de deux, aucune taille fixe.

**Un seul lancement** pour toute la chaîne quand l'appareil le permet : chaque groupe réduit sa tuile
sur plusieurs niveaux, et **le dernier groupe arrivé** (un compteur atomique) réduit les niveaux du
haut, sans attente active : c'est la forme du *Single Pass Downsampler* d'AMD (« un seul lancement pour
tous les niveaux », « une seule synchronisation entre groupes au lieu d'une par niveau »,
https://gpuopen.com/manuals/fidelityfx_sdk/techniques/single-pass-downsampler/), écrite par nous en
Slang, et compatible avec l'absence de progression garantie (aucun groupe n'attend un autre). Sans
atomique de portée appareil, un lancement par groupe de niveaux. Test d'occlusion : le rectangle
d'écran de la sphère ou de la boîte projetée choisit le niveau où il couvre au plus `render.cull.occlusion_texels` × `render.cull.occlusion_texels` cases (2 par défaut ; 4 × 4 et 8 × 8 sont plus coûteux à tester mais plus fins selon la taille des paquets à l'écran) ;
la profondeur la plus proche de l'objet est comparée à la plus lointaine des cases. La pyramide est
une ressource transitoire du graphe (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.10) : elle ne survit pas à l'image, et
partage sa mémoire avec les autres transitoires.

### 3.12 Niveaux de détail (EX-11, Q-7, SCN-R10)

**Le choix**, par instance et par vue, sur la carte, au niveau 2 de l'élimination : l'erreur de chaque
niveau (en mètres, dans l'espace du maillage) est mise à l'échelle par **le plus grand axe** de
l'échelle de l'instance (leçon D-5 de Trillion3D : le plus petit axe
coupait trop grossier une forme écrasée), projetée à la **distance la plus proche** de la sphère de
l'instance, et comparée au seuil `render.lod.error_px` (multiplié par le biais de la vue et de
l'instance) ; on prend le niveau le plus grossier dont l'erreur projetée est sous le seuil.

**La marge (contre SCN-R10).** Le niveau retenu à l'image d'avant (un octet par instance, dans un historique de la vue)
est gardé tant que l'erreur projetée reste dans la bande [seuil × (1 − `render.lod.hysteresis`),
seuil] ; une caméra qui oscille à la frontière ne fait plus basculer l'objet à chaque image.
**Déterministe** : même vue, même état, même niveau.

**Forcer** : par instance (`RenderedMesh.lod.forced`), par vue (`render.view.set {forced_lod}`),
globalement (`render.lod.forced`) ; le biais de même.

**La transition** : le saut se fait sous le seuil d'un pixel par défaut, caché par l'agrandisseur
temporel (le choix des systèmes à erreur sous le pixel). Le **fondu tramé**
(les deux niveaux dessinés avec un motif complémentaire pendant `render.lod.dither_ms`) est écrit dans
le tramage et la matière neutre, éteint par défaut (`render.lod.dither = off`), mesuré par la mire
`object-detail` ; il ne coûte rien éteint (une constante de pipeline, `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.5).

**Grain** : l'instance pour un maillage sans hiérarchie ; le groupe de paquets pour un maillage à
hiérarchie (géométrie dense).

