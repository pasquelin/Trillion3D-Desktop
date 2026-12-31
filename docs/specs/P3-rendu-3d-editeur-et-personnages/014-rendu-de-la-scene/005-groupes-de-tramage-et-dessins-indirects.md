# Rendu de la scène — 3.13 Les groupes de tramage et les dessins indirects (D7, EX-7, EX-9, Q-3, Q-8, SCN-R3, T-GPU-11) … 3.22 Table des chemins (DEC-142, DEC-148) (partie 1/2)
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

### 3.13 Les groupes de tramage et les dessins indirects (D7, EX-7, EX-9, Q-3, Q-8, SCN-R3, T-GPU-11)

**Un groupe de tramage** (`RasterGroup`) est une clé de pipeline stable du tramage de la visibilité :
`{opaque, découpé} × {une face, deux faces}`. Il n'y en a donc que **quatre**, quelle que soit la
scène : le tramage de la visibilité ne dépend pas de la matière (la matière est évaluée après, une
fois par pixel), sauf la découpe (un test d'alpha, lu par indice dans les paramètres de la matière,
une seule écriture branchée). Le sens des faces est un état dynamique là où l'API le porte (Metal :
état de l'encodeur ; Vulkan : état dynamique du cœur 1.3 ; Direct3D 12 : un pipeline par sens) ;
il reste une clé de groupe partout, pour qu'un dessin ait un seul sens.

**Le tri par comptage sur la carte.** Après l'élimination des paquets, un passage compte les paquets
par groupe, une somme préfixe donne le début de chaque groupe, un second passage range chaque paquet
à sa place : c'est un tri par comptage dont la clé est le groupe, **dans l'ordre opaques, puis
découpés** (puis translucides, en P3c) : Apple écrit que rejeter un pixel ou écrire la profondeur
dans le fragment « fait revenir au cas sans élimination » des surfaces cachées, et que l'ordre à suivre
est « d'abord les opaques, ensuite ceux qui rejettent des pixels, enfin les translucides », sans
entrelacer (WWDC20, session 10602, https://developer.apple.com/videos/play/wwdc2020/10602/) ; Qualcomm
donne la même règle pour ses cartes (https://docs.qualcomm.com/doc/80-78185-2/topic/mobile_best_practices.html).
Cet ordre ne coûte rien et garde l'élimination du matériel pour tous les opaques. C'est la même idée
que le « tri par comptage déguisé » dont la clé est le pipeline, de la présentation de Vulkanised 2026
citée au §3.10, et que les « seaux par état de pipeline » à indice persistant (REAC 2024).
Le même passage écrit les **arguments indirects** de chaque groupe (`IndirectBatch` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15) :
un enregistrement neutre par groupe, indice de pipeline compris, que le noyau commun encode dans la
forme de l'API (demande de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15). **Le processeur enregistre, par vue et par phase, au plus
quatre dessins indirects**, toujours les mêmes, que le graphe garde (bandes gardées) : huit par vue.

**Précision de réalisation (`rendu-L2`).** Une vue a deux groupes : opaque à une face, puis opaque à deux
faces. Les groupes à découpe viendront avec les matières. `rendu-L1` écrivait lui-même son seul dessin ;
rien n'en reste.

1. L'élimination compte les paquets de chaque groupe en même temps qu'elle les garde.
2. `write_groups` (`sort_groups.slang`) additionne ces comptes : la première place de chaque groupe. Il
   écrit aussi un enregistrement neutre par groupe.
3. `sort_groups` range les paquets. Un groupe de fils prend ses places d'une seule addition atomique par
   groupe de tramage.
4. Le noyau commun de l'encodage écrit les arguments des dessins, dans la même passe que le rangement : aucun
   des deux ne lit ce que l'autre écrit, donc aucune coupure ne les sépare. Le processeur enregistre deux
   dessins par vue.

- La liste d'avant le tri double la mémoire des paquets visibles.
- L'ordre des paquets dans un groupe peut changer d'une image à l'autre. L'image n'en dépend pas : la
  profondeur décide.
- Un paquet au-delà de la capacité est compté et n'est pas dessiné, comme au premier lot.
- Un groupe sans paquet dessine zéro sommet.
- `render.cull.read` ne donne plus `double_sided_as_one` : les deux faces sont dessinées.

**Précision de réalisation de la table (`rendu-L2`).** `RenderPolicy` a quatre lignes : le chemin de
tramage, le stockage de la visibilité, l'élimination par triangle, la forme de l'occlusion. Chaque ligne dit
`unmeasured` et donne le choix par défaut. L'élimination par triangle est éteinte sur une carte à tuiles.
`render.policy.set` force un choix pour la session. Le moteur refuse un choix que rien ne dessine encore.
`render.policy.measure` vient avec les bancs de chemins.

**Trois chemins de tramage, une interface** (T-RND-2). Les trois
lisent la même liste et le même format de paquet ; la **table de politique du renderer**
(`RenderPolicy`, par appareil, sur le modèle de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.11) choisit, mesure à l'appui :

| Chemin | Comment | Sur la machine de mesure |
|--------|---------|--------------------------|
| `instances` (défaut sans mesure) | un dessin indirect par groupe : autant d'instances que de paquets visibles, `max_triangles × 3` sommets ; le shader de sommets lit le paquet de son instance et le triangle de son sommet ; un triangle au-delà du compte du paquet est écarté par une position non valide | à mesurer ici |
| `indices` | un calcul écrit, pour les paquets visibles, la liste compacte de leurs triangles dans un tampon d'indices global ; un dessin indexé indirect par groupe ; le cache de sommets du matériel joue ; l'**élimination par triangle** (dos, taille) y est une option **éteinte par défaut sur les cartes à tuiles** : la présentation de Vulkanised 2026 la dit « contre-productive » sur Adreno, parce qu'elle refait le travail de classement du matériel ; la table mesurée la tranche par carte (le chiffre d'Adreno ne vaut pas pour Apple) | à mesurer ici |
| `mesh` | un lancement de shader de maillage par groupe : le shader d'objet élimine les paquets, le shader de maillage les émet ; **lancement direct** quand l'appareil n'a pas l'indirect (Apple8 : la grille couvre la capacité de la liste, les groupes au-delà du compte sortent aussitôt), **indirect** sinon : sous Metal, l'appel existe depuis macOS 13 et iOS 16 (`drawMeshThreadgroups(indirectBuffer:…)` de l'encodeur de Metal 3 ; sa forme à adresse de l'encodeur de Metal 4 depuis macOS 26), mais **la porte est la famille de la carte** : le dessin de maillage indirect demande Apple9 (fiche des capacités de Metal, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.2 P-3) ; Vulkan et Direct3D 12 : capacité lue | lancement direct à mesurer ici ; indirect **bloqué ici** (Apple8 : la famille manque), conçu sans être mesuré |

Le banc `bench/rendu-chemins` (la partie « mesh contre calcul et indirect » de B-GPU-6 et de B1) joue les trois sur les scènes `scale-render` et `scene-*` et écrit la table ; la règle
est celle de DEC-130 (l'option plus rapide au-delà du bruit). Les fils du forum d'Apple signalent de
mauvaises performances des shaders de maillage sur M1 : rien n'est présumé.

**Les pipelines** (D6, C-3, `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`). Chaque groupe de tramage et chaque passe de
calcul est une **recette** du manifeste de `t3dd_renderer` ; leurs variantes sont connues et
demandées **au chargement** (`Need::ForLoad`) : 4 groupes × 3 chemins au plus, plus les passes de
calcul ; aucune ne dépend du contenu. Chaque passe déclare au graphe, pour chaque recette qu'elle
pose, la variante spécialisée, la variante à branchements et la matière neutre (la règle de
déclaration demandée à `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` par `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.9). La **matière neutre**
du tramage est le groupe opaque à une face (une découpe ou un double sens perdus le temps du repli,
comptés) ; celle de la lumière simple, un gris uniforme.

### 3.14 Le tampon de visibilité (T-RND-3, Q-1 du shading)

**Le contrat** (logique, 64 bits par pixel) : **profondeur** (32 bits, flottante, inversée) et
**charge utile** (32 bits) = indice dans la liste des paquets visibles de la vue (les bits hauts) et
numéro du triangle dans le paquet (les 7 bits bas, puisque `max_triangles` ≤ 128). Le champ d'indice
borne la liste à 2²⁵ paquets par vue et par image ; la répartition des bits suit
`render.meshlet.max_triangles` (un champ de moins si les paquets ont au plus 64 triangles, et la
liste peut alors doubler). Ce n'est pas un réglage libre : c'est un invariant de structure déduit
d'un réglage, dit à la compilation de la vue.

**La règle de la liste visible** (la seule du design ; §2 Q-11, §3.10, §9 et §13.1 y renvoient).

- **Borne** : `B = 2^(32 − b)`, où `b` est le nombre de bits du numéro de triangle (7 jusqu'à 128
  triangles par paquet, donc `B = 2²⁵` au défaut de 124 ; 6 jusqu'à 64, donc `B = 2²⁶`). C'est un
  invariant de structure, dit à la compilation de la vue. **Ce qui reste** : `rendu-L1` fixe `b` à 7, dans le
  code et dans les shaders. `B` vaut donc `2²⁵` à tout réglage. `rendu-chemins`, qui mesure les tailles de paquet,
  déduira `b` de `render.meshlet.max_triangles`.
- **Capacité** (`render.cull.visible_capacity`, de 2¹⁰ à `B`) : **avant `rendu-niveaux`**, le nombre
  de paquets de toutes les instances de la scène, borné par `B` ; **à partir de `rendu-niveaux`**, un
  paquet pour 8 pixels de la plus grande vue, borné par `B`, plus la réserve grossière (§3.10). Dans
  les deux cas elle grandit seule au point de service, pour l'image suivante, jamais pendant l'image.
- **Une capacité par vue** (demande 387) : la règle `visible_capacity` d'une vue prend la place du réglage commun
  pour cette vue seule. Les vues d'un monde d'une sortie se partagent un tampon, en parts inégales qui se
  suivent. `view_setup` écrit la part de chaque vue (sa place, sa première case) dans les têtes de ses groupes ;
  les passes qui suivent la lisent là.
- **La somme bornée** : `render.cull.visible_capacity_total`, vide au défaut (le plus grand tampon que la carte
  lit). Au-delà, les plus petites demandes gardent tout, les autres descendent à un même niveau. L'événement
  `render.cull_room_reduced` le dit une fois. La part entière revient seule au point de service où la somme
  tient de nouveau. `render.view.get` rend la demande (`rules`) et la part (`resources`).
- **Écriture bornée** : la passe des paquets prend sa case par un compteur atomique et n'écrit que
  sous la capacité.
- **Débordement compté et dit** : chaque paquet refusé ajoute un au compteur de débordement de la vue,
  lu en différé (`render.cull.read`, `overflow`) ; l'événement `render.cull_overflow` part au point de
  service (regroupé, jamais un par image) ; `render.status` le dit.
- **Ce qui se passe au-delà, honnêtement** : **avant `rendu-niveaux`, le débordement est possible** et
  un paquet refusé n'est pas dessiné (un trou, compté et dit, jamais silencieux). Il suffit pour cela
  d'instances d'un **même** maillage, dont la géométrie n'est gardée qu'une fois : 10⁵ instances d'un
  maillage de 400 paquets font 4 × 10⁷ paquets, plus que `B = 2²⁵` (3,4 × 10⁷), et la mémoire ne
  l'empêche pas (la liste elle-même ne coûte que 8 octets par case, 256 Mio à la borne ; et une carte
  de 24 à 48 Gio tiendrait même 6,25 Gio (6,7 Go) de paquets distincts). À la borne, une vue montre 4,3 × 10⁹
  triangles, environ 390 fois les pixels d'un écran de 4 112 × 2 658 (pris pour exemple : l'écran de
  la machine de mesure du moment, DEC-148) : c'est une scène sans niveaux de détail. **À partir de
  `rendu-niveaux`**, la réserve grossière garantit qu'aucun débordement ne fait de trou (l'objet
  s'affiche plus grossier, avec une marge, compté).
- **Essai** `visible_overflow_is_counted_and_said` (capacité forcée à 1 024 sur une scène de 4 096
  paquets visibles : le compte vaut 3 072, l'événement part une fois).

**Le stockage en P3 : deux plans** — la cible de profondeur du matériel et une cible entière de 32
bits. Pourquoi, alors que T-RND-3 parle d'un tampon de 64 bits avec un plan B en deux écritures de 32 :
le format 64 bits empaqueté sert au **tramage logiciel**, qui écrit par un maximum atomique de 64
bits ; le tramage **matériel** de P3 a déjà son test de profondeur, et écrire la charge utile par un
atomique dans le fragment rendrait le shader « à effet de bord », ce qui **coupe l'élimination des
surfaces cachées** des cartes à tuiles (celles d'Apple : le matériel résout la visibilité de la tuile
avant d'exécuter les fragments ; documentation Apple *Tailor your
apps for Apple GPUs and tile-based deferred rendering*). Les deux plans sont **le chemin du matériel**
partout, et **le même contrat** que la forme empaquetée : le lot `rendu-visibilite-64` écrit la forme
empaquetée (cible `RG32Uint` vue en `ulong`, atomiques 64 bits de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.5, macOS seulement sur
Apple8) et `bench/rendu-chemins` (partie B3) mesure les deux ; la table la
prend si elle gagne. C'est un écart de forme, dit au §13.1, pas de contrat ; le tramage logiciel de P10
écrira la forme empaquetée.

**Ce que le tampon donne aux autres.** `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` lit, par pixel, le paquet et le triangle ;
reconstruit les attributs du triangle (positions relatives à la caméra, coordonnées barycentriques,
**dérivées exactes** par la différence des barycentriques entre pixels voisins, recalculées depuis les
sommets : la règle unique du design des matières, testée sur textures rayées) par une
**bibliothèque Slang de reconstruction** que ce design fournit (`shaders/surface.slang`), une seule
écriture pour tous ses lecteurs (matières, vitesse, identifiants, débogage). Le tampon est une
ressource transitoire de la vue, lue par les sections qui suivent.

**Deux réserves déclarées, mesurées.** (1) Le champ de **7 bits** du triangle fixe la borne de 128
triangles par paquet (§3.7) : c'est un choix, que `bench/rendu-chemins` éprouve de 64 à 128 ; passer à
256 coûterait un bit de la liste visible, par un format neuf. (2) Sur les puces d'Apple, les sommets
transformés vont dans un tampon de la tuile ; quand il est plein, la carte **coupe la passe** (« rendu
partiel ») ; Apple n'en donne ni seuil ni coût (WWDC20, session 10602). Le chemin `instances` n'écrit
par sommet qu'une position et un identifiant, ce qui limite le risque ; `bench/rendu-chemins` et
`bench/scene-geometrie-massive` relèvent le compteur de rendus partiels là où l'outil d'Apple le donne,
et le rapport le publie. Le fabricant de la machine de mesure recommande lui-même cette forme : « M5
permet un rendu efficace par tampon de visibilité : une première passe légère, seulement les
identifiants de primitive » (Apple, présentation technique 111431,
https://developer.apple.com/videos/play/tech-talks/111431/).

**Pas d'anticrénelage par échantillons multiples** dans le tampon de visibilité : l'anticrénelage
vient de l'agrandisseur temporel et de son masque de réactivité ; une
résolution multiéchantillon dans la tuile reste une voie de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.11 que `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`
peut prendre sur un chemin « G-buffer en tuile ».

### 3.15 La vitesse universelle et les masques (T-RND-43)

Une passe de calcul (`velocity`, section `AfterGeometry`) écrit, **pour tous les pixels**, le vecteur
de mouvement d'écran et le **delta de profondeur** : pour un pixel d'une instance mobile, le point du
triangle est reporté par le placement de l'instance à l'instant τ de l'image d'avant de la vue (§3.6)
et les matrices de l'image d'avant de la vue (son historique, §3.17) ; pour une instance immobile ou le fond, par la seule caméra. Les sommets déformés (P6b)
fourniront leur position d'avant (T-ANI-11). La cible de vitesse a trois **canaux de masque**
réservés (réactivité, translucidité, animation de pixel), écrits par les sections qui les connaissent
(translucide, effets, matières animées), lus par tous les agrandisseurs et ignorés par ceux qui ne
les lisent pas. Le format (deux demi-flottants pour la vitesse, un pour le delta de profondeur, un
octet de masques) est le contrat que `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` reçoit ; la vitesse est écrite **à la définition
de la vue**, jamais dans un tampon de vecteurs de plus basse définition recalé par la gigue (T-NON-5) ; sa bande passante en plus est mesurée
(`bench/rendu-1m-instances`, scénario « vitesse »).

### 3.16 La lumière simple (`shade_plain`), du premier lot à toujours

Pour que le premier lot donne une image vraie avant `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, la section `Lighting` reçoit une
passe de calcul, `shade_plain` : elle lit le tampon de visibilité, reconstruit la normale
du triangle (par la bibliothèque de §3.14), et calcule une lumière **simple et physiquement sage** :
un soleil (direction, éclairement, couleur) et une lumière d'ambiance hémisphérique (ciel, sol), sur
une matière diffuse de la couleur `RenderedMesh.tint` (diffus de Lambert, albédo divisé par π : une face
blanche face au soleil par défaut vaut environ 0,95), en lumière linéaire, en demi-flottants ; la
tonalité et la fonction de transfert de l'écran sont dans la passe finale de `present` (§3.20). Ses
valeurs sont des réglages (`render.plain_light.*`), que l'éditeur écrit depuis le soleil de sa scène.
Elle n'a ni ombre, ni reflet, ni matière.

**Ce n'est pas un rendu jetable** (une règle de ce design pour la première image, §14.1) : la passe garde trois
rôles après l'arrivée de `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, chacun une ligne de la table des sections, sans second
chemin :

| Quand | Ce que fait `shade_plain` |
|-------|---------------------------|
| le module de lumière (`015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`) n'est pas pris (DEC-101 : un outil, une vignette d'asset en P4, un projet qui ne veut pas de matières) | elle remplit la section `Lighting`, comme au premier lot |
| le module de lumière est pris | elle n'est pas déclarée ; `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` prend la section (aucun coût, aucune recette demandée) |
| `render.debug.view plain_light` (module `render_diag`) | elle remplace la section `Lighting` de la vue, pour regarder la géométrie sans matière ni lumière complexe (la vue « lumière seule » des outils 3D) |

La matière neutre de son pipeline est un gris uniforme (§3.13). L'essai
`plain_light_is_declared_only_without_the_lighting_module` garde la règle.

**Précisions de réalisation (`rendu-L1`).** Les couleurs du soleil, du ciel et du sol sont des
éclairements. Un pixel vide (profondeur 0) montre le ciel ou le sol dans la direction de son rayon, sous
la même exposition. Le soleil par défaut a la direction de la vue provisoire de l'éditeur. Une instance
en miroir (échelle négative) échange deux sommets par triangle : sa face avant reste dehors. `view_setup`
met aussi à zéro les comptes de la vue.

### 3.17 Ce qui ne coûte rien quand rien ne change (D16, EX-1, C-5)

**Quel lot.** Les faits et les interrupteurs de cette section arrivent au **second lot**
(`rendu-L2`), pas au premier (DEC-316 demande qu'un premier lot donne tôt une image ; ce design le garde court). D'ici là, une vue refait ses
passes **à chaque image que sa sortie demande** : juste, plus coûteux, compté (`render.stats.read`,
`passes_recorded`) ; une sortie qui ne demande pas d'image (une fenêtre au repos, `002-boucle-d-image/001-frame-sommaire-et-validation.md`) ne coûte
toujours rien. L'écart est au §13.1, et `rendu-L2` est sur le chemin de la vue 3D de l'éditeur (§14.1),
dont le banc exige zéro passe quand seul un panneau change.

**Le principe.** Une passe ne peut être sautée que si le graphe a le droit de la sauter et si le
processeur **sait**, avant l'image, qu'elle n'a rien à faire. Deux règles en découlent :

1. **Aucune passe d'une vue n'écrit une importation.** Tout ce qu'une vue garde d'une image à l'autre
   est un **historique possédé par le graphe** (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.6, `history`, décision DEC-314) :
   les **bits de visibilité** de l'image d'avant (instance et paquets), le **niveau de détail retenu**
   par instance, et le **τ et les matrices** de l'image d'avant de la vue (pour la vitesse). Ce sont des
   tampons à deux couches : la passe lit `previous`, écrit `current`. Un historique de tampon et la règle
   « une couche n'avance pas quand ses écrivains sont tous sautés » sont demandés à `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`
   (R-R1, §13.6). Ainsi le second passage de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.13 (« une passe qui n'écrit ni
   importation ni exportation et dont tous les consommateurs sont sautés est sautée ») s'applique à
   toute la chaîne de la vue.
2. **Les passes sont facultatives (`optional`), et chacune a un interrupteur** calculé par le processeur
   à partir de **faits qu'il connaît** (l'extinction par l'auteur pour l'image, `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.13 ;
   sa forme d'API demandée en R-R1 si `graphe-L1` ne la donne pas) ; leur **repli déclaré** est la
   **sortie gardée** de la vue (`keeps_output`). **Aucune empreinte ni aucun interrupteur ne repose sur
   un compte que seule la carte connaît** (un nombre de mobiles actifs, de blocs marqués, un verdict de
   l'élimination) : ces comptes ne sont jamais lus à temps par le processeur, et la leçon D-12 de
   Trillion3D (une image fixe jamais « tenue » parce que des verdicts variaient avec la gigue) l'interdit.

**Les faits du processeur**, tous connus de `SceneIntake` ou du module avant `PlanImageTask` :

| Fait | D'où il vient |
|------|---------------|
| `scene_version` | montée par `SceneIntake` à tout changement pris (`DrawDelta`) et à tout pas dont l'en-tête dit qu'une ligne de rendu a bougé (§3.4) |
| `last_render_move_step` | le dernier pas où une ligne de rendu a bougé |
| la vue a-t-elle déjà montré ce pas ? | la vue a rendu une image dont le τ **et** le τ d'avant dépassent l'instant de `last_render_move_step` (§3.6 : avant, des mobiles s'interpolent encore ou ont une vitesse) ; tenu dans l'état processeur de la vue |
| `camera_version` | la version du bloc de caméra de la vue, **et** le fait de `present` « aucune entrée de l'ensemble de verrou depuis la frontière » (demande P-R2) |
| `late_version` | le contenu du bloc `late_placements` comparé à celui de l'image d'avant (quelques entrées) |
| `settings_version` | les réglages du rendu et ceux des sections de la vue |
| `mesh_arrivals` | un maillage arrivé au point de service depuis la dernière image de la vue |
| `jitter_frozen` | le fait de `032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` : la gigue de la vue est figée (T-RND-50) |

**Les interrupteurs** :

| Passe | Éteinte quand |
|-------|---------------|
| `scene_upload` | `SceneIntake` n'a pris aucun changement ni aucune zone à envoyer |
| `scene_apply` | aucun pas neuf n'a été pris pour cet appareil (idempotente par le numéro de pas, §3.5) |
| `blocks_refit` | aucun pas pris n'a fait bouger une ligne de rendu |
| **toutes les passes d'une vue** (`view_setup`, la chaîne d'élimination, le tramage, la pyramide, la vitesse, les sections des autres modules, les aides, l'export) | la vue a montré `scene_version`, `last_render_move_step` est dépassé par son τ, et `camera_version`, `late_version`, `settings_version` n'ont pas bougé, aucun maillage n'est arrivé, et la gigue est figée (ou la vue n'a pas d'agrandisseur temporel) |

**L'élimination commune à plusieurs vues.** Elle tourne dès qu'une de ses vues dessine. Le processeur dit alors
à la carte quelles vues sont immobiles. La carte ne teste aucune instance ni aucun paquet pour elles. Leurs
derniers comptes restent ceux de leur dernière image.

**Ce que cela donne.** Scène et caméra immobiles, gigue figée : **aucune passe de la vue n'est
soumise** ; l'image gardée est relue par la composition ; la carte ne fait rien pour la vue. Seul un
panneau de l'éditeur change : idem. La caméra seule bouge : aucun octet n'est envoyé à la carte,
aucune recompilation ; les passes de la vue tournent (elles doivent : la vue change) ; celles qui lisent
le bloc de caméra se réenregistrent tant que la **racine d'image** de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (G1 de
`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`) n'est pas écrite, puis se gardent elles aussi. **Le cas de bord** : une entrée de
l'ensemble de verrou arrive entre le plan et la soumission alors que la vue a été éteinte ; l'image part
avec la vue gardée et une image est aussitôt redemandée : une image de retard, comptée
(`render.view_latched_after_off`), jamais une image fausse.

**L'essai** `still_view_submits_none_of_its_passes` tient pour de vrai : une scène de `scale-render`
chargée, rien ne bouge, gigue figée ; il compte les passes soumises de la vue par `render_graph.stats`
(zéro) et les octets envoyés (zéro), sur le backend de référence et sur Metal ; puis il fait bouger une
instance, vérifie que la vue tourne à nouveau, et qu'elle s'éteint dès qu'une image a montré le dernier
mouvement avec un τ d'avant au-delà de lui.

**Demander une image.** Une image n'est demandée (`frame.output.redraw`) que si un des faits ci-dessus
change pour une vue montrée. Sinon `002-boucle-d-image/001-frame-sommaire-et-validation.md` ne demande rien, et le rendu ne contredit jamais son
redessin à la demande.

#### Précision de réalisation des empreintes et des interrupteurs (`rendu-L1`, puis `rendu-L2`)

**Une vue qui a une image à montrer.** Trois de ses passes s'enregistrent alors toujours :
`render_view_setup`, `render_shade_plain` et `render_read_counts`. Les deux premières lisent la caméra ou
la lumière ; la troisième copie les comptes. Chaque autre passe donne une empreinte de ce qu'elle
enregistre. Quand seule la caméra bouge, ces empreintes ne changent pas.

**Une vue immobile.** Chaque vue a un interrupteur (`view/switches.rs`). La tête de chaque image compare
les faits de la vue à ceux de l'image d'avant. Ces faits sont des mots du processeur :

| Fait de cette section | Ce que la tête compare |
|---|---|
| `camera_version`, `late_version` | les 16 mots du bloc de caméra, l'entrée tardive comprise |
| `settings_version` | les 16 mots de la lumière ; la taille de la vue ; tout autre réglage donne une nouvelle forme du graphe |
| `scene_version`, `last_render_move_step`, `mesh_arrivals` | un compteur de la scène, levé par chaque image qui porte un pas, un placement ou un maillage |
| les aides de la vue | la version de leurs lots, et les octets qui restent à envoyer |

- Une vue est éteinte quand la dernière image partie montre déjà ces faits, dans la même forme du graphe.
- Une image perdue ne compte pas : l'image suivante dessine à nouveau.
- Aucun compte de la carte n'entre dans cette décision.
- Les instances sont dessinées à la place du dernier pas. Il n'y a donc encore aucun τ à attendre.
- La gigue n'existe pas encore. Son fait viendra avec la passe qui la lit.
- Une scène montrée par deux sorties : la sortie qui n'a pas porté le changement dessine aussi une image
  quand l'image de l'autre est partie.
- Deux vues d'une sortie ont chacune leur interrupteur. L'élimination, commune, passe si l'une des deux dessine.
- La dernière passe de la vue dit quelle texture porte son image. Elle s'éteint avec la vue : une passe commune
  qui nommerait l'image d'une vue éteinte partirait d'une disposition fausse, sous une API qui la garde.
- La section de la scène a son interrupteur : sans rien à porter, ni envoi ni application.
- Un crochet d'un autre module peut lire ce que le rendu ignore. Il garde donc sa vue allumée, sauf s'il
  dit le contraire (`SectionHook::rests`).

`render.status` nomme les passes qu'un tel crochet enregistre à chaque image (`always_recorded`). La liste
est vide sans lui. Le cas de bord `render.view_latched_after_off` attend l'ensemble de verrou (`P-R2`).

### 3.18 Les dessins d'aide, hors de la scène, et l'interface (brief de P3)

Le brief demande comment « un dessin en peu de lots, hors de la scène 3D, passe par le renderer ».
Deux cas, deux réponses :

- **L'interface** (`016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`) a ses propres passes (instances et courbes de
  `t3dd_ui_draw`), après l'agrandissement, à la définition de l'écran (T-UI-5) ; elle **lit** l'image
  de la vue (§3.20) et ne passe pas par le renderer. Ce design ne dessine pas l'interface.
- **Les dessins d'aide** de la vue 3D (lignes, croix, boîtes, sphères en fil, flèches, poignées de
  déplacement, la **grille du sol** de l'éditeur) passent par le renderer, section `Helpers`, en **peu de lots** : le demandeur dépose des **lots d'aide**
  (`HelperBatch` : une sorte, une liste d'instances de 32 octets dans un tampon à plages, une
  règle de profondeur : testée contre la vue, ou par-dessus) ; une passe par sorte, une instance par
  aide, un dessin par lot. La **grille du sol** est une passe analytique (un plan infini calculé dans
  le fragment, lignes lissées à plusieurs échelles qui s'effacent en se serrant et vers l'horizon,
  `009-editeur/009-editeur-sommaire-et-validation.md` écart voulu 8, DEC-284) ; ses paramètres sont les réglages de l'éditeur qu'il lui
  donne. Les dessins d'aide sont tracés **après l'agrandissement**, à la définition de la vue
  exportée, pour qu'une ligne reste fine ; ils lisent la profondeur agrandie pour le test.

Un lot d'aide inchangé garde sa bande ; aucun lot : aucune passe.

**Précision de réalisation** (`rendu-aides`) :

- **Une passe pour tous les lots d'une vue**, un dessin par lot, dans l'ordre où le demandeur les donne.
  L'ordre du mélange suit ainsi cet ordre. Une passe par sorte romprait l'ordre entre deux sortes.
- **Chaque vue garde ses lots sur la carte** dans un tampon à plages. Un lot porte son origine en deux
  parties, puis ses instances de 32 octets. Une grille prend trois fois 32 octets de plus.
  La tête de l'image y écrit seulement les octets changés. Une image perdue les fait renvoyer.
- **L'anticrénelage est calculé dans le fragment.** La vue a un échantillon par pixel. Chaque segment est
  une bande de l'écran dont le fragment trouve la part du pixel couverte.
- **La grille trouve l'empreinte du pixel par son rayon**, jamais par les pixels voisins : aucun
  scintillement au bord d'un objet ni au loin. Techniques relues le 2026-12-23 : filtre par boîte et
  largeur tirée des dérivées
  (https://developer.nvidia.com/gpugems/gpugems/part-iv-image-processing/chapter-25-fast-filter-width-estimates-texture-maps),
  lignes en largeur d'écran (https://madebyevan.com/shaders/grid), fondu des tailles par l'espacement.
- **Les encres se mélangent en lumière linéaire**, dans la couleur de la vue, avant la tonalité finale.
  La vue provisoire les mélange telles qu'elles sont écrites : la géométrie des lignes est égale, un
  bord à demi couvert et une encre passée par la tonalité diffèrent un peu.
- **Profondeur.** Le fragment lit la profondeur de la vue ; aucun lot ne l'écrit. Un lot testé gagne à
  égalité, à cinq dix-millièmes de sa distance près ; sans perspective, à un pixel près.
- **Place.** Les lots du module passent avant ceux des commandes. Un lot de commande sans place attend.
- **Loin de l'origine.** La grille compte ses lignes depuis le croisement de ses plus grandes cellules le
  plus proche de la caméra. Avec cinq tailles de cellules, ses lignes restent à leur place à des milliers
  de kilomètres.
- **Shader absent.** Une vue sans les pipelines des aides est dessinée sans elles, jamais retenue.
- **Avant l'agrandissement.** L'agrandissement n'existe pas encore : la vue est dessinée à sa définition
  finale. La section `Helpers` suit déjà la section `Resolve`.
- **Essais.** `R/src/module/helper_tests.rs` porte les essais du processeur et
  `R/src/module/sealed_tests/helpers.rs` ceux de la carte : leur banc est privé à la crate.

**Le texte posé dans le monde** (une étiquette au-dessus d'un objet, un texte de diagnostic) n'est
**pas** une sorte d'aide : il est dessiné par l'interface, par son chemin de courbes exactes (T-UI-4,
`016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`), ancré sur le placement que l'interpolateur du processeur donne pour l'entité
(`CpuInterpolated`, `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9), qui tombe au pixel sur l'objet que la carte dessine (§3.4). Une
seule écriture du texte dans le moteur.

### 3.19 Passes d'identifiants, mode de référence, déterminisme (film, configurateurs, production virtuelle)

**Le moteur ne sert pas qu'au jeu.** Ce design sert de la même façon la vidéo, le film, les
configurateurs et la production virtuelle ; ce qui change :

| Usage | Ce que le renderer y fait |
|-------|---------------------------|
| **Film et vidéo** (rendu image par image vers des fichiers, P6e) | module `render_ids` : passes de composition écrites **depuis le tampon de visibilité** (T-FILM-9) : identifiant d'objet et de matière (hachage stable, pour la composition par identifiants de type Cryptomatte), profondeur, normales, vitesse ; l'albédo et l'éclairage viennent des sections de `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` ; **élimination ordonnée** (`render.cull.ordered = true` : les listes compactées par somme préfixe au lieu d'atomiques, même ordre à chaque exécution sur un même appareil) ; pipelines attendus avant une image (`wait_offline`, `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.17) |
| **Mode de référence** (demande de `011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`) | `render.reference.render` : une vue rendue à l'échelle 1, N fois avec une gigue décalée, accumulée en flottants 32 bits, sans historique, sans sortie gardée, sans bits de visibilité de l'image d'avant (phase 1 vide), élimination ordonnée : déterministe sur l'appareil ; jamais promis identique à l'octet entre deux familles de cartes (T-NON-41) |
| **Configurateur** (voiture, meuble, bâtiment) | changer une couleur, une jante, une finition = un enregistrement `Materials` ou `Mesh` de 32 octets ; toutes les variantes de pipelines sont dans l'inventaire (`013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.17) ; aucune recompilation, aucune image qui attend |
| **Production virtuelle** (murs de LED, caméra suivie) | vues `Wall` en projection hors axe, une par portion de mur, plusieurs par machine ; le tronc intérieur à pleine qualité, l'extérieur à seuil de détail et définition réglables par vue (T-PV-1) ; une saccade se voit sur le plateau : mêmes exigences que le jeu |

### 3.20 La vue exportée : l'éditeur et l'interface (`ViewOutputId`)

**Ouvrir une vue** (`RenderViews::open_view(ViewDesc) -> ViewOutputId`) : le renderer ajoute à la
contribution de la sortie de la fenêtre (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.17) les sections de la vue ; sa **couleur de sortie**
est une texture du graphe **exportée**, à la taille du trou (`Extent::Explicit`, sous la capacité de
la sortie : un trou qui change de taille ne recompile rien, `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §3.9), marquée
`keeps_output`, dans l'usage « lue par les fragments ». L'export est **linéaire, en demi-flottants**
(T-LAT-12 : linéaire et flottant jusqu'à la passe de sortie) ; la passe de sortie de `present`
(`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.13) applique le profil de l'écran à ce qu'elle compose (demande P-R1, §13.6).

**La vue principale d'une sortie, jusqu'à l'écran** (le cas du premier lot : la fenêtre de
`examples/p3-premiere-scene`, et demain l'écran d'un jeu). La vue `Main` n'écrit jamais l'image de la
couche : sa couleur reste **linéaire, en demi-flottants** (T-LAT-12). Entre cette couleur et l'écran, il
faut la **passe finale** dont `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.13 écrit le contrat (« elle lit l'image de sortie en
lumière linéaire, en flottants ; elle reçoit le profil, le pic lu de l'écran et le blanc de papier ; elle
applique la tonalité, le passage de gamut et la fonction de transfert du profil, puis compose
l'interface au blanc de papier »), et que `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` renvoie à `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (P3c). Une
image linéaire envoyée telle quelle à l'écran **saturerait** : avec la lumière simple, une face blanche
face au soleil vaut environ 0,95, le ciel s'ajoute, et tout ce qui dépasse 1 serait coupé net, avec un
virage des teintes. Ce design demande donc à `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (**P-R3**, §13.6) un **premier contenu
définitif** de cette passe, au lot **`present-passe-finale`**.

**Deux temps, selon le chemin de la surface** (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `018-l-accord-a-la-forme-de-la-surface-de-gpu` (archive), ligne 7 : « `compose`
vaut dès qu'une passe finale existe et que le chemin `compose` est écrit sous la réalisation de la
surface » ; sous Metal, ce chemin vient avec `metal-L2`, et « la première fenêtre est donc en `copy` ») :

1. **D'abord, sous Metal, la surface reste en `copy`.** La passe finale **se joue dans l'image** : c'est
   une passe du graphe de la sortie (`graphe-sortie`), après les sections des vues ; elle lit la couleur
   linéaire de la vue, applique la tonalité, le passage de gamut et la fonction de transfert, et écrit
   **l'image de sortie au format de la couche** ; `present` la **copie** ensuite dans l'image de la couche
   par le chemin `copy` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation` (archive)), comme il copie la mire aujourd'hui. **Le profil est
   alors `sdr` (sRGB)** : avant `presentation-L4`, aucun profil d'écran n'est lu (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14),
   et l'image est en SDR. C'est ce que livre `present-passe-finale`, sur le chemin de la première image
   (§14.1). **Cette part, « la passe jouée dans l'image et copiée », et son essai
   `final_pass_on_copy_writes_the_final_image` passent de `presentation-L4` à `present-passe-finale`**
   (P-R3) : un découpage en lots, rien de retiré (DEC-264).
2. **Ensuite, la même passe passe en `compose`** : quand la part `compose` de `metal-L2` (après `gpu-L4b` ;
   `metal-pont-image-cible` est fusionné) et `presentation-L4` (la lecture des profils, du pic et du blanc de
   papier) sont fusionnés, la surface prend `compose` (`SurfaceDesc::wants = Compose`), la passe finale
   écrit directement l'image acquise de la couche, et le **prolongement EDR** (ci-dessous) s'allume sur
   un écran qui le porte. Rien n'est réécrit : la passe est la même, seule sa cible change, ce que
   `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.13 prévoit. Ces lots sont au §14.1, après la première image, avec leur état.

**Ce que la passe finale contient dès `present-passe-finale`** (P-R3) :

- **la tonalité neutre de Khronos** (*PBR Neutral*) par défaut : elle rend **à l'identique** les
  couleurs de base jusqu'à un seuil, puis comprime les hautes lumières en désaturant, pour que les
  couleurs d'un objet physiquement décrit restent celles de son asset (sources premières et moteurs qui
  l'emploient, chacun sourcé, au §8). Ses trois paramètres sont **les constantes publiées** par Khronos
  (réflectance de Fresnel à incidence normale F90 = 0,04 ; début de la compression Ks = 0,8 − F90 =
  0,76 ; vitesse de désaturation Kd = 0,15) : ils définissent la courbe nommée `neutral` ; un autre
  aspect se choisit par une autre courbe ou par la table de T-RND-47, jamais en déformant celle-ci (une
  constante par courbe publiée, comme la matrice d'un espace de couleur) ;
- **T-RND-47 (DEC-163, IMG R8)** demande à P3c une « tonalité par table 3D portable avec une base neutre
  à nous et deux courbes prêtes (dont une adaptée à la crête de l'écran) » : cette **base neutre à nous,
  c'est `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` qui l'écrit** ; la courbe de Khronos est **proposée comme son point de
  départ**, rien de plus. `neutral` reste **la courbe du module `present`** : celle de la passe finale
  quand le module d'image finale n'est pas pris, et un choix parmi d'autres quand il l'est ; rien n'est
  jeté quand P3c suit T-RND-47 (sa base neutre et sa table s'ajoutent sous leurs propres noms) ;
- **le réglage `present.final.tone_curve`** (`neutral`, `none` pour le diagnostic ; liste ouverte)
  **appartient au module `present`**, que le module d'image finale soit pris ou non : `present` porte la
  passe finale et la déclare ; le module d'image finale, quand il est pris, **ajoute** ses choix à la
  liste (les courbes « film », la table 3D) ; la forme « une liste de choix qu'un module qui en requiert
  un autre complète » n'existe pas dans `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (un choix y est une énumération fermée qui dérive
  `SettingChoice`) : elle lui est demandée
  (**S-R1**, §13.6), et d'ici là `present` déclare la liste entière, les choix d'un module absent bloqués
  et dits ; le module d'image finale place avant la passe finale l'exposition, le bloom et
  l'étalonnage ; non pris, la liste reste `neutral` et `none` ;
- **l'espace de couleur de travail n'est pas choisi ici** : la passe le lit dans un **fait de type
  `ColorSpace`** (l'étiquette de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13), `render.working_color_space`, dont le **fournisseur est
  le module `render`** et la **valeur de départ `LinearSrgb`** (le seul espace que produisent la lumière
  simple et les teintes de `RenderedMesh`) ; sa ligne de `KNOWN_FACTS` (`crates/t3dd_settings/src/fact.rs`)
  est écrite par `rendu-L1`, par exception de fichier nommée à sa ligne du §14 ; `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` ou
  `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` le changent **par un amendement de ce design**, jamais en écrivant le fait
  eux-mêmes ; le passage de gamut va de cet espace à celui du profil (sRGB, Display P3, Rec.2020) ;
- **les fonctions de transfert de tous les profils de T-LAT-12 sont écrites** dans la passe : sRGB
  (`sdr`), linéaire étendu (EDR d'Apple, scRGB), **PQ (HDR10) et HLG** ; chacune est une variante
  compilée au chargement (C-3) ; une fonction dont l'écran, la surface ou le système manque est
  **bloquée et dite** (`gpu.path_blocked` avec la raison, `present.path.list`), jamais absente
  (DEC-142, DEC-148) : sous Apple, PQ et HLG restent bloqués tant que la lecture de P191 n'est pas codée
  (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.13) ; avant `presentation-L4`, seul `sdr` est choisi ;
- **le prolongement EDR et HDR** : la courbe neutre est étirée jusqu'au rapport du pic lu de l'écran au
  blanc de papier (le seuil de compression monte avec lui) ; ce prolongement n'est pas dans la
  publication de Khronos (écrite pour le SDR) : il est dit comme nôtre, s'allume au second temps
  ci-dessus, et sa forme est confirmée par `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` sur la mire de calibration de T-LAT-12 ;
  son coût se mesure par le banc B7 de T-LAT-12, `bench/hdr-sortie` (coût de la passe de sortie FP16 et
  PQ).

**P-R3 est validée par le mainteneur** : elle fixe l'aspect par défaut de **toute** image du moteur avant
P3c ; elle lui est posée comme question 12 du §13.4, dans le même questionnaire que la question 10.

La même passe sert la **vue de l'éditeur** : l'image de la vue est posée dans le trou par la passe
finale, avec la même tonalité ; P-R1 est ainsi tenue par P-R3 (une seule passe, aucun second chemin).
Une tonalité de type « film » déplace les couleurs (§8) ; ici la tonalité neutre garde la couleur de l'asset, dans l'éditeur comme dans
la première image, et le choix « film » est un réglage du projet.

**Ce que reçoit la composition** (`016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` demande 14) : `ViewImage { bind: BindIndex,
timeline: u64 }`, l'indice de liaison de l'image et le numéro de l'image qui l'a écrite, lus par le
genre `View` de `t3dd_ui` ; la composition sur la carte, **sans copie** (DEC-039, T-GPU-4), reste sur
le chemin `compose` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20. Une image neuve de la vue demande une image de la sortie qui la
montre (`frame.output.redraw`) **sans salir l'interface** : seul le rectangle de la vue change.

**La vue 3D de l'éditeur** (`009-editeur/009-editeur-sommaire-et-validation.md` §3.10, pas 10) est une vue `Editor` : le lot
`editeur-vue-rendu` (de `009-editeur/009-editeur-sommaire-et-validation.md`) ouvre la vue, lui donne la caméra de l'éditeur (bloc de caméra
verrouillé par `present` au dernier instant, `009-editeur/009-editeur-sommaire-et-validation.md` §3.10 point 3), dépose la grille et les
poignées en lots d'aide (§3.18), et retire la vue provisoire. Quand seul un panneau change, la vue
ne coûte rien (§3.17).

**Désigner un objet** (T-EDI-7 : « sélection par lecture de l'identifiant d'objet au pixel dans le
tampon de visibilité, par rectangle sur le GPU » ; aucun rayon lancé sur la scène) :

- `render.view.pick {view, x, y}` : une petite passe de calcul de la section `AfterGeometry` lit, au
  pixel, la charge du tampon de visibilité, en tire l'identifiant d'objet stable (§3.5) et la
  profondeur, et l'écrit dans un tampon de lecture ; le processeur le lit **en différé**
  (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.13), au point de service d'une image suivante, **jamais attendu** ; la réponse part en
  événement (`render.picked`, avec l'entité, la profondeur et le numéro de l'image) ;
- `render.view.pick_rect {view, rect}` : la même passe marque, sur la carte, les identifiants
  d'objet présents dans le rectangle (un bit par instance, compacté en une liste), lue de même ;
- une demande de désignation **allume** la vue pour une image (elle ne réveille rien d'autre) ; la
  passe n'existe dans la contribution que si le module `render_diag` ou l'hôte éditeur l'a demandée
  (le jeu livré ne la porte pas sans raison).

#### Précision de réalisation de la vue d'un panneau (`editeur-vue-rendu`)

`present` ne donne pas encore de bloc de caméra verrouillé au dernier instant. D'ici là, la caméra d'une
vue peut être tenue à la main (`RenderViews::hold_camera`, `CameraSource::Held`). Celui qui a demandé la
vue écrit la place ; la tête de chaque image lit la dernière place écrite. Une place neuve demande une
image ; la même place n'en demande pas. L'écriture ne prend ni verrou ni mémoire. Cette caméra n'est pas
une entité : le monde montré ne contient rien d'elle, et elle n'attend aucun pas.

`PaneView` tient la vue d'un panneau. Elle ouvre la vue quand le panneau se montre et la ferme quand il se
cache. Elle suit sa taille sans rien recompiler. L'image se lit depuis le premier coin de sa texture, sur
la taille donnée par `PaneImage`. La vue est refusée tant que la sortie est plus petite que le panneau :
l'appel suivant redemande.

Sous une interface peinte, la tête de chaque image dessine la vue de la fenêtre à la taille que donne
`OutputShared::view_area`. La vue et sa place ont donc la même taille dans la même image, même pendant un
changement de taille. Sans place, la vue garde la taille demandée. Sous une interface peinte, la fenêtre
montre la vue de genre `Editor`, avant une vue `Main` ouverte par une commande. La copie ne dépasse jamais
l'image dessinée : une fenêtre très agrandie garde ses textures jusqu'à son nouveau graphe.

`RenderViews::follow_images` réveille celui qui montre les vues dans quatre cas : une vue a sa première image,
les objets ou les maillages d'une scène changent sur la carte, le rendu ne peut plus dessiner, le rendu
s'arrête. `RenderModule::holds_scene` dit si la scène a tous ses objets sur la carte. `RenderModule::undrawn`
dit quelle étape manque ou est refusée. Le rendu suit les paquets de `shader` et la fin du chargement : un
paquet chargé plus tard est pris, et une étape que rien ne donne devient absente.

Dans une fenêtre dont l'interface est peinte par le processeur (`OutputShared::is_painted`), la passe
finale n'écrit pas la sortie. Elle écrit une texture du graphe, au format de la sortie
(`ScreenPassPlan::declare_under_interface`). `declare_painted` la copie sous l'interface. Le rendu retire
alors la contribution de l'interface seule (`PAINTED_CONTRIBUTION`) et dépose les deux ensemble. Quand la
dernière vue se ferme, il la redépose : une seule passe remplit la fenêtre, et jamais aucune.

### 3.21 Réserves pour la suite (DEC-065 : ce que P3 prépare)

| Pour | Ce qui est réservé ici | Ce que le chantier ajoutera |
|------|------------------------|-----------------------------|
| **Ombres** (P3c ; T-RND-29) | **le journal des changements de scène** de l'image (`SceneChangeLog` : boîtes des instances ajoutées, retirées ou déplacées, compactées par la carte, et un **compteur de version** de la scène par région) ; la sorte de vue `Shadow` dans la table des vues (T-RND-29 exige dès P3 « une interface de visibilité » des ombres : la voici), avec son propre état de visibilité : une vue d'ombre **réutilise la scène et l'élimination** (même blocs, mêmes paquets, sans pyramide de la vue principale) | `025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md` : quand le compteur ne bouge pas, aucune passe d'ombre n'est enregistrée |
| **Seconde vue d'éditeur** | rien de plus : une vue `Editor` de plus, éliminée dans le même lancement | — |
| **Ciel et brouillard** | la section `Atmosphere`, vide : nuages et brouillard lisent la profondeur après les opaques et se composent avant le translucide ; la perspective aérienne s'applique aux opaques en une lecture ; deux historiques (nuages, brouillard) seront des historiques du graphe ; la carte d'ombre légère des nuages et la carte « dessus » (abri sous un toit) seront des ressources de cette section | `ciel-et-atmosphere.md` (P3c) |
| **Translucide** | la section `Translucent`, vide ; le groupe de tramage translucide viendra **après** les découpés (§3.13) | `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, P3c |
| **Cheveux, eau, verre** | rien en P3 : leurs groupes et leurs passes s'ajouteront par leurs designs, sans place vide ici | P3c, P3d |
| **Déformation** (P6b, T-ANI-11) | drapeau « déformé après coup » et borne de déplacement du paquet ; un drapeau de la fiche fixe dit qu'une table creuse donne, pour l'instance, sa plage de sommets déformés (actuels et précédents) | `019-animation/009-animation-sommaire-et-validation.md` : une passe de skinning déclarée au graphe, avant `Geometry` |
| **Géométrie virtualisée** (P10) | erreurs propre et parent, groupe et page dans l'en-tête ; table des vues commune ; journal des changements ; forme empaquetée du tampon de visibilité ; la hiérarchie, son format, sa résidence, son disque compressé, la coupe et le tramage logiciel avancés par la géométrie dense | `021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` |
| **Rayons** (P3c, P10) | le même format de paquet sert à construire les structures d'accélération | `370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` |
| **Acoustique** (T-AUD-8) | la scène de rayons partagée vient du même format de paquet et des mêmes instances | P6b |

