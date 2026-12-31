# Graphe de rendu — 3.13 Ce qu'une image fait vraiment : empreintes, versions, bandes gardées, sorties gardées (EX-2, EX-15, Q-2, GRF-R15, D16) … 3.18 Table des chemins (DEC-142, DEC-148)
Index : [Sommaire et validation](001-render-graph-sommaire-et-validation.md)

### 3.13 Ce qu'une image fait vraiment : empreintes, versions, bandes gardées, sorties gardées (EX-2, EX-15, Q-2, GRF-R15, D16)

`PlanImageTask` parcourt les passes dans l'ordre compilé (une boucle sur des tables plates, aucune
allocation) :

1. **L'empreinte** de chaque passe : `PassRecord::stamp(&ImageFacts)`, un `u64` que la passe calcule
   de ce dont son enregistrement dépend hors du graphe (par exemple le compteur de changement d'un
   magasin de l'ECS, le numéro d'un réglage). **Une passe sans empreinte déclarée rend
   `Stamp::ALWAYS`** : elle s'enregistre à chaque image (le défaut sûr) et le statut la compte
   (`passes_without_stamp`), pour que l'auteur l'en dote (§13.4 question 3).
2. **La version** de chaque ressource : pour une importation, la version que son possesseur publie
   (un `u64` lu ; une importation sans version vaut « change à chaque image ») ; pour une ressource du
   graphe, le mélange (un hachage de 64 bits) de l'empreinte de sa passe productrice et des versions
   des ressources que cette passe lit. L'ordre compilé garantit que chaque version est calculée avant
   d'être lue. Coût : une passe sur P passes et A usages, quelques nanosecondes par usage.
3. **La décision**, passe par passe :
   - **sauter** (premier passage, dans l'ordre) : une passe `keeps_output` dont l'empreinte et les
     versions lues n'ont pas changé depuis sa dernière exécution, et dont la sortie gardée est
     toujours valide ; ou une passe `optional` que son auteur éteint pour cette image (`ImageFacts`),
     avec son groupe ;
   - **sauter** (second passage, **en arrière**, de la dernière passe à la première) : une passe qui
     n'écrit ni importation ni exportation et dont **tous les consommateurs sont sautés** est sautée à
     son tour. Ainsi une vue gardée et inchangée ne soumet **aucune** de ses passes : ni la passe qui
     écrit son image, ni la profondeur, l'éclairage ou le culling qui ne servent qu'à elle. Coût : une
     seconde boucle sur les passes et leurs consommateurs, sans allocation (les listes de
     consommateurs sont des tables de la forme). Essai `unchanged_view_submits_none_of_its_passes` ;
   - **reprendre la bande gardée** : **clé d'encodage** inchangée (ci-dessous) et bande gardée présente (pour une passe qui
     nomme une importation variable ou une couche d'historique, la bande gardée **de cette case** :
     une bande par case d'image en vol ou par rang de couche, §6) ;
   - **enregistrer** : tout le reste ; l'unité entre au plan de `RecordPassesTask`.
   **Une importation qui attend sa résidence** (`AwaitingResidency`, ressource d'allocation propre,
   `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8 et §13.6) ne fait sauter aucune passe : une **texture** est lue par la texture neutre
   de la couche, que la vue tient jusqu'au point de service qui la rend prête ; un **tampon** ne peut
   pas avoir de vue en attente, et les seules commandes qui le nomment sont sautées par la couche et
   comptées (`gpu.not_resident_yet`) ; le reste de la passe s'exécute. L'image est présentée ; une
   image est redemandée au point de service où la ressource est prête (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, `request_all`).
   Compté par `render_graph.status` (`not_resident_yet`). Essai
   `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image`.
4. **Rien n'est dû** : si aucune passe n'est à soumettre (tout est sauté), la liste de l'image ne
   porte que la bande de tête des blocs de l'image ; la composition, elle, est jouée par le fil de
   présentation sur le chemin `compose` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 (§3.17), qui relit les sorties gardées.
   Et quand rien du tout ne change, **aucune image n'est demandée** : c'est la règle de `002-boucle-d-image/001-frame-sommaire-et-validation.md`
   (redessin à la demande), que le graphe ne contredit jamais (il ne demande une image que quand une
   contribution change).

**La clé d'encodage** (précision du 2026-12-22, écrite avec le code ; la conformité la relit). Une
passe a deux mots à chaque image, et chacun répond à une seule question.

| Mot | Ce qu'il mélange | La question |
|-----|------------------|-------------|
| la clé d'encodage | l'empreinte ; l'étendue réelle de l'image ; pour chaque importation courante touchée, sa texture, sa taille et son format ; pour chaque importation fixe, le compte de ses pertes et de ses retours | les commandes gardées sont-elles encore justes ? |
| l'entrée | la clé d'encodage, puis les versions des ressources lues, puis le compte de publications des importations courantes écrites | la sortie gardée est-elle encore juste ? |

- L'entrée décide de **sauter** une passe `keeps_output`, et donne la version de ce que la passe écrit.
- La clé d'encodage décide seule entre **reprendre** et **enregistrer**. Un contenu neuf ne change
  pas les commandes : la bande gardée lit le contenu neuf par le même objet. Une caméra qui bouge
  n'enregistre donc que les passes dont l'empreinte la suit.
- Ce qu'une bande nomme et qui n'est pas dans la clé est fixe pour sa case. Les objets du graphe,
  une importation variable et une couche d'historique tournent avec la case, et chaque case a sa
  bande. Une forme neuve n'a aucune bande gardée.
- Une bande qui lit un bloc de l'image ne se garde pas : son adresse change à chaque image.
- La passe qui porte la première entrée d'une texture (R5.1 (f)) s'enregistre toujours : sa bande
  gardée part d'une autre disposition.
- Une passe qui s'enregistre vide les places de sa case au rassemblement, une fois la liste de
  l'image prise : la liste d'une image perdue vient d'y rendre ses bandes. Sans cela, l'ancienne bande garderait la place, la neuve serait lâchée, et l'image suivante reprendrait l'ancienne.
- Le contrat d'une empreinte ne change pas : elle suit tout ce que le code de la passe lit hors du
  graphe. Le numéro de l'image, sa case et sa région n'entrent pas dans la clé.

Essais : `a_moved_camera_records_its_own_pass_alone`, `what_the_commands_name_records_the_pass_again`,
`a_first_entry_is_never_a_kept_tape`, `a_tape_taken_back_is_the_last_recorded`.

**Les techniques connues** (lues sur internet le 2026-12-22). La règle commune : la clé d'une commande
gardée est ce que la commande nomme, jamais le contenu de ce qu'elle nomme.

- Les commandes de dessin se gardent entre les images. Ce que l'enregistrement
  lit est une dépendance de la commande gardée ; quand elle change, la commande est à refaire. Une vue
  qui bouge n'en est pas une.
- WebGPU a les paquets de rendu : leurs commandes sont fixes, mais tout tampon et toute texture qu'ils
  lisent peut changer de contenu sans réencodage. Une texture d'un autre objet oblige à refaire le paquet
  (<https://toji.dev/webgpu-best-practices/render-bundles.html>).
- Direct3D 12 permet d'exécuter une liste de commandes plusieurs fois, une fois l'exécution d'avant
  finie (<https://learn.microsoft.com/en-us/windows/win32/direct3d12/recording-command-lists-and-bundles>).

Nous faisons plus qu'un cache par objet dessiné : la clé couvre une passe entière, elle se calcule
sans allocation dans la boucle du plan, et l'auteur n'a aucune invalidation à appeler.

**La bande gardée** est celle de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10 (`CommandTape::keep`, rendue par `TakeBackTapesTask`
à son rang de l'`ImageTapesSlot`, reprise par `take_kept`). Une bande qui nomme l'anneau d'envoi ne se
garde pas (`gpu.kept_tape_names_upload_ring`) : c'est pourquoi les blocs de l'image passent par une
racine d'image (§3.16, demande G1). Sous Metal, la forme native d'une bande gardée est un tampon de
commandes indirectes réexécuté, sous Vulkan et Direct3D 12 un tampon de commandes resoumis (`010-carte-graphique/001-gpu-sommaire-et-validation.md`).

**Une passe longue** (`splittable(items)`) est coupée en unités de `items` contiguës, pour que
l'enregistrement se partage entre workers et que l'encodage reçoive des bandes de taille comparable :
le nombre d'unités d'une passe suit la cible d'un bloc (le nombre de mots de l'image divisé par les
participants, la règle de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10), mesurée au dernier enregistrement de la passe ; aucun
nombre n'est écrit par l'auteur ; sur une carte à tuiles, le nombre d'unités d'une passe de rendu est
borné par ce que B-GPU-4 montre sans perte (§3.11). Une unité inchangée garde sa bande comme une
passe. Les coupures d'entrée de la passe sont dans la bande de sa première unité ; les autres unités
disent qu'elles la continuent, et la carte juge la passe une fois *(précision du 2026-12-22)*. Les unités
d'une passe écrivent donc des parties séparées.

**Ce que coûte une image immobile mais demandée** (un panneau de l'éditeur a changé, la vue non) :
`PlanImageTask` (P empreintes, A versions, le passage en arrière), aucun enregistrement, le
rassemblement des bandes gardées, l'encodage de la seule bande de tête, la soumission ; et côté carte,
**aucune passe de la vue** : elle est sautée avec tout ce qui ne sert qu'à elle, son image gardée est
relue par la composition du chemin `compose`.

### 3.14 Validation (EX-6, EX-10, EX-11, GRF-R7, GRF-R8, GRF-R13, GRF-R18)

**À la compilation, toujours** (elle ne coûte rien à l'image) : cycle ; lecture avant production
(refus) ; sortie jamais lue (dite, passe retirée) ; importation dont l'usage d'entrée contredit la
première passe (refus, `render_graph.import_mismatch`) ; exportation jamais écrite (refus) ; jeton
d'une autre passe (refus) ; passe facultative sans repli (refus) ; ressource trop grande pour le budget
lu (refus, `render_graph.memory_over_budget`) ; première utilisation d'une ressource aliasée qui lit
son contenu (refus, `render_graph.aliased_read_uninitialized`, §3.10) ; forme qui ne commence pas et
ne finit pas sur la file principale (refus, §3.10) ; premier occupant d'une plage sans coupure
`Alias` (refus : une faute du compilateur lui-même, vue en essai) ; et, en essai, **le rejeu de la forme compilée contre
le modèle le plus strict** (Direct3D 12 et Vulkan) même sur Metal, pour qu'un graphe juste sur Metal
ne soit jamais faux ailleurs.

**À la soumission** : le contrôle des accès déclarés de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9, en production, après
l'enregistrement parallèle (`verifier_runs_with_parallel_recording`). **À l'enregistrement** : les
types (§3.6). Il n'existe **aucune passe sans paramètres** (GRF-R8) ni accès externe (GRF-R18) : il
n'y a donc pas de faille à combler.

**Les portes de débogage** sont des réglages, pris à la recompilation qu'ils lancent aussitôt
(EX-10), et **aucune n'ajoute un second chemin d'exécution** (contre le mode immédiat, §12 de la
spec) : `render_graph.debug.serial` (une passe par bande, une coupure « tout avant tout » à chaque
frontière, ni alias, ni fusion, ni asynchrone : c'est la même exécution, compilée sans optimisation, et
les marqueurs de passe de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21 localisent une panne de la carte) ; `render_graph.debug.no_alias`
(un filtre de noms) ; `render_graph.debug.extend` (vies étendues à toute l'image, filtre) ;
`render_graph.debug.fill` (les transitoires remplis d'une valeur reconnaissable à leur première passe).
Une panne de la carte se retrouve par le rapport de plantage de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (dernière passe par file).

### 3.15 Mesures, événements, statistiques (EX-8, Q-9)

- **Par passe** : une portée de temps de la carte et un marqueur (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21, `begin_timing`,
  `PassMarkers`), posés par l'enregistreur autour de chaque unité, dans la bande (donc gardés avec
  elle) ; lus au point de service par le module, dans un anneau réservé qui couvre
  `render_graph.stats.history_ms` ; le nombre de places de l'anneau est cette durée divisée par la
  période de la plus rapide des sorties (la cadence de l'écran, lue), relu quand elle change ; c'est
  l'horodatage par effet que demande T-EFX-24.
- **Par image** : les compteurs (passes enregistrées, gardées, sautées par raison, unités, mots
  enregistrés, temps processeur des trois nœuds du graphe) écrits dans une table réservée par
  `PlanImageTask` et `GatherTapesTask`, sans allocation, lus par commande.
- **Par compilation** : la durée, les passes, les ressources, le pic et sa borne basse, les chaînes,
  les coupures par sorte, les éliminations, les déclarations non employées.
- **Événements** (`render_graph.compiled`, `render_graph.compile_failed`, `render_graph.pass_skipped`,
  `render_graph.variant_reused`, `render_graph.declared_unused`, `render_graph.import_lost`) : émis seulement quand un abonné
  existe (un atomique lu) ; `pass_skipped` est regroupé par point de service (un événement qui compte,
  jamais un par image).
- **Zones du profileur** (`t3dd_profiling`) : une zone par nœud du graphe de l'image, et les zones de
  la carte par passe (P2 branche les zones GPU de Tracy, brief de P2).

### 3.16 Les blocs de l'image : la caméra par son adresse (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §13.6)

Un contributeur déclare, à sa contribution, des **blocs de l'image** (`image_block(name, bytes)`) :
de petites données que la carte lit et qui changent à chaque image (la caméra d'une vue, l'heure).
La compilation leur donne un décalage dans **une seule tranche** de l'anneau d'envoi, prise par
`PlanImageTask` en tête de chaque image dans la bande de tête de l'image (`PassRecorder::upload`, une
prise, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8) ; chaque
bloc a donc, à chaque image, **une adresse dans l'anneau** (`ImageBlockAddress` : région, décalage).
`PlanImageTask` écrit les blocs dont l'auteur a donné la valeur pour cette image (la caméra publiée).

- **Les passes nomment le bloc par son adresse**, résolue à l'enregistrement par
  `PassContext::image_block(id)` et poussée au shader ; **aucune passe ne copie la caméra** dans ses
  propres données.
- **Le nœud du verrou** de `present` (rang 7 du §3.5) reçoit, par `ImageBlocks::address(id)`, l'adresse
  du bloc de la caméra de l'image en cours, et le réécrit par `rewrite_before_submit` après l'encodage
  et avant la soumission (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, P166) : toutes les passes qui le lisent voient la caméra
  verrouillée, sans rien réenregistrer.
- **Une bande qui pousse cette adresse nomme l'anneau** et ne se garde pas (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10). C'est
  pourquoi ce design demande à `010-carte-graphique/001-gpu-sommaire-et-validation.md` une **racine d'image** (demande G1, §13.6) : une adresse que la
  frontière pose elle-même au début de chaque liste ou encodeur (comme elle pose déjà les liaisons de
  la table, P138), et que le shader lit au lieu d'un octet poussé ; la bande ne porte alors que le
  décalage du bloc **dans** la tranche, identique d'une image à l'autre, et se garde. Une caméra qui
  bouge sur une scène immobile ne réenregistre plus rien : seul le bloc s'écrit. D'ici G1, les passes
  qui lisent un bloc de l'image s'enregistrent à chaque image (correct, compté, mesuré par
  `bench/graphe-rendu` scénario « caméra seule »).

### 3.17 La sortie de `present` et la vue 3D de l'éditeur

**La sortie de `present`** (précisée par [R5.1 à R5.11](005-api-publique.md) et par P1 de la spec de la présentation, qui font foi). `present` reste le possesseur de l'étage et de son bail (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A39). Au lot `graphe-sortie` (§14), au lieu de construire lui-même sa chaîne (`build_graph`,
`image_nodes` de `crates/t3dd_present/src/stage.rs`), il :

1. ouvre une sortie du graphe (`RenderGraphs::open_output(OutputDesc)`) avec sa porte de l'image et
   sa case des bandes, l'appareil, l'étendue, la marge de reprojection, le nombre d'images en vol ;
2. y contribue sa part : l'importation variable de ses images de sortie, et sa passe de copie de la
   mire (l'exemple `p2-fenetre`) ; **la composition n'est pas une passe du graphe** : elle reste sur le
   chemin `compose` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, jouée par le fil de présentation au moment de présenter, avec
   la rotation tardive de la reprojection (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11 point 4, `009-editeur/009-editeur-sommaire-et-validation.md` §3.10 point 3),
   et lit les exportations du graphe ;
3. donne ses crochets (`OutputHooks` : sa tête, son nœud du verrou, son nœud de l'avis) ;
4. reçoit la forme liée à son point de service et la dépose (`add_stage`), ou la remplace
   (`replace_graph`, demande F1).

La reprise d'une faute de la liste des bandes reste celle de `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `047-ce-que-le-code-de-gpu-porte-image-a-appris-de-15-46` (archive) et de
`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `023-comment-present-pose-ses-etages-et-atteint-l-appareil` (archive) ligne 5 : le premier nœud de l'image qui touche la case est ici
`GatherTapesTask`, qui la prend par `take_for_new_image`.

**La vue 3D de l'éditeur** (`009-editeur/009-editeur-sommaire-et-validation.md` §3.10, pas 10). Le renderer contribue, à la sortie de la
fenêtre de l'éditeur, les passes d'une vue dont la cible est une texture du graphe **exportée** à la
taille du trou (`Extent::Explicit`, sous la capacité de la sortie : un trou qui change de taille ne
recompile rien, §3.9) et marquée `keeps_output`. **Le graphe exporte la vue, rien de plus** : son
exportation dit l'usage dans lequel elle sort (lue par les fragments) ; la composition du chemin
`compose` de `present`, sur le fil de présentation, la pose dans le trou, **sur la carte, sans copie**
(DEC-039, T-GPU-4), avec les rectangles de l'interface (`009-editeur/009-editeur-sommaire-et-validation.md` §3.10 points 2 et 3) ; l'ordre
entre l'écriture de la vue et sa lecture par la composition est celui de la file principale (la
composition est soumise après l'image), et le contrôle des accès de `010-carte-graphique/001-gpu-sommaire-et-validation.md` le vérifie. Quand seule
l'interface change, les passes de la vue sont **sautées**, avec tout ce qui ne sert qu'à elle
(§3.13) : aucun travail de la carte pour la vue. Le contributeur de la vue et sa forme sont à `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` ; ce design donne tout ce qu'elle
demande dès `graphe-L1`.

### 3.18 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (WebGPU, chemin 2 de l'export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| partage de mémoire des transitoires (tas de placement) | ressources placées, barrière d'alias ; palier 1 : trois classes de tas | liaison de mémoire à un décalage, barrière à disposition indéfinie | tas de placement, ressources non suivies, barrière de file (Metal 4) ou fence (Metal 3) | réalisation de console (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.23) | aucun tas : réemploi d'objets entiers de même description | une ressource placée par transitoire, sans recouvrement (`render_graph.alias.mode = off`) | Metal : mesuré ici (B-GPU-5) ; autres : conçus sans être mesurés |
| fusion à phases, cibles sans mémoire, dans le budget de tuile, sous la table mesurée | passes de rendu séparées (pas de relecture locale), contenu rejeté ; GPU à tuiles sous Windows ARM lu par l'architecture | `VK_EXT_shader_tile_image` (tuile garantie) si offert, sinon lecture locale du rendu dynamique (Vulkan 1.4 ; profondeur et multiéchantillon selon deux propriétés lues), mémoire allouée paresseusement | mélange programmable, blocs d'image, cibles sans mémoire | réalisation de console | aucune : passes séparées | passes séparées, cibles en mémoire | Metal : mesuré ici (B-GPU-4) ; Vulkan à tuiles : conçu sans être mesuré ; D3D12 : sans gain attendu, passes séparées |
| phase de calcul dans la tuile (`tile_dispatch`) | passe de calcul après la chaîne | passe de calcul après la chaîne | shader de tuile dans la passe de rendu (demande G4) | réalisation de console | passe de calcul séparée | passe de calcul séparée | Metal : à mesurer ici ; autres : repli, conçu |
| coupures au plus juste ou larges (`cuts.mode`, table mesurée) | barrières renforcées, étages lus ou globales | `synchronization2`, étages lus ou barrière globale | barrière de file aux étages lus ou à tous | réalisation de console | ordre implicite de l'API | `precise` sans mesure | Metal : à mesurer ici ; autres : conçus sans être mesurés |
| passes de calcul et de copie voisines dans un encodeur | listes inchangées | inchangé | un encodeur de calcul de Metal 4 pour le groupe, barrières internes (demande G5) | réalisation de console | sans objet | un encodeur par passe | Metal 4 : à mesurer ici (`bench/gpu-enregistrement`) |
| réservoir de transitoires par appareil ou par image en vol (`arena.scope`) | les deux | les deux | les deux | réalisation de console | sans objet (pas de tas) | `device` | à mesurer ici (`bench/graphe-rendu`) ; autres : conçus |
| calcul asynchrone | file de calcul distincte, fences | famille de calcul distincte, sémaphores à compteur | seconde file, repliée par défaut (B-GPU-3) | réalisation de console | une seule file : repliée | file principale | Metal : à mesurer (B-GPU-3) ; autres : conçus sans être mesurés |
| coupures de disposition | barrières de texture renforcées | barrières d'image `synchronization2` | aucune (non produites) | réalisation de console | aucune | — | conçu ; Metal : mesuré ici (aucune coupure produite) |
| bande gardée réexécutée | liste fermée réexécutée | tampon de commandes resoumis | tampon de commandes indirectes | réalisation de console | réencodée à chaque image | réencodage à chaque image | Metal : mesuré ici (`bench/scene-immobile-gpu`) ; autres : conçus |
| racine d'image (demande G1) | constante de racine | adresse poussée par la frontière | adresse posée dans la table d'arguments de l'encodeur | réalisation de console | tampon uniforme par image | adresse poussée dans la bande, bande non gardée | à écrire dans `010-carte-graphique/001-gpu-sommaire-et-validation.md` (G1) ; conçu sans être mesuré |
| horodatage par passe | requêtes d'horodatage | requêtes d'horodatage | compteurs d'échantillons aux bornes d'encodeur (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21) | réalisation de console | requêtes d'horodatage si offertes | temps de l'image seul | Metal : mesuré ici ; autres : conçus |

Une fonction que l'appareil ne porte pas est **bloquée et dite** (`render_graph.status`, la capacité
et la raison, lues de `010-carte-graphique/001-gpu-sommaire-et-validation.md` `PathState`), jamais absente.


#### Règles de réalisation

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.9** **Les crochets d'une sortie sont un objet qui fabrique ses nœuds** (`OutputHooks`, un trait aux
   trois méthodes `head`, `before_submit`, `after_submit`), et non trois listes de `NodeSpec` : un
   nœud appartient au graphe qui le reçoit, si bien qu'une recompilation, qui fait un nouveau graphe,
   doit en refaire.

**R1.10** **`OutputDesc` ne porte pas la case des bandes** (`tapes`) : le graphe la fait lui-même pour chaque
    forme (`ImageTapesSlot::new(access, form.kept_places())`), parce que le nombre de places gardées
    n'est connu qu'après la compilation (la réponse à G2) et que les bandes gardées d'une forme
    tombent avec elle (§3.7).

**R1.12** **Les régions de l'anneau d'envoi des images** sont ouvertes par le point de service du module
    (`GpuDevice::begin_upload_region`, « au point de service seulement ») pour chaque appareil dont
    une forme porte des blocs de l'image ; la tranche des blocs est prise par le plan de chaque image
    dans la bande de tête. `reserve_frame_pools`, que nomme le §3.5, n'existe pas dans `t3dd_gpu` :
    seul `claim_image_cases` est appelé. Toutes les régions libres sont ouvertes d'avance. Une région
    ouverte et inutilisée ne retient pas la taille de l'anneau (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, G-R3.19). Une image dont la
    tranche de blocs est refusée, ou qu'une passe en faute perd avant sa soumission, rend sa région
    (`GpuDevice::abandon_upload_region`) et demande le service : l'anneau grandit pour ce qu'elle a
    demandé, et une image suivante passe.
    **L'image ouvre aussi sa région elle-même** (précision du 2026-12-22, issue 162). Le point de service
    ouvre d'avance ; il ne suffit pas. S'il passe avant que la carte ait fini l'image d'avant, la région
    reste fermée, puis l'image suivante s'enregistre. Le plan de chaque image tient donc sa région après
    `claim_image_cases` (`GpuDevice::hold_image_region`, `010-carte-graphique/001-gpu-sommaire-et-validation.md` G-R3.20), que sa forme porte des blocs
    ou non. La carte lit encore la région : l'image est perdue avant tout enregistrement, sans attente.
    Elle est comptée (`images_lost`, `ImageLoss::NoReserve`), sa prise est rendue, et la fenêtre garde la
    dernière bonne image. Si la fin de l'image d'avant n'est pas prouvée (la soumission a paniqué), la
    perte est `ImageLoss::Interrupted` : elle compte contre la borne. Une carte qui échoue à chaque
    soumission fait donc échouer la sortie, et le dit. Le rythme des images en vol attend déjà la fin de l'image d'avant : cette perte
    n'arrive pas en régime établi avec une fenêtre. Ce rythme est par fenêtre et les régions sont à l'appareil : des
    fenêtres qui ont ensemble plus d'images en vol que de régions perdent des images, comptées de même.

**R1.17** **Le nombre d'unités au plus d'une passe longue** est le plus petit de ses éléments et des
    participants de la machine, lus à l'ouverture des sorties (`available_parallelism`) : il fixe
    ses places de bandes gardées, réservées à la compilation. À chaque image, ses unités suivent les
    mots qu'elle a enregistrés la dernière fois contre les mots de l'image divisés par ces
    participants ; une passe coupée autrement que la fois d'avant s'enregistre (ses bandes gardées
    ne vont plus). La borne de B-GPU-4 sur une carte à tuiles reste au lot `graphe-tuiles`.

**R1.30** **Les objets neutres sont ceux de l'appareil, faits par le module** (`NeutralObjects`) : une texture
    1 × 1, lue et destination de copie, et un **tampon neutre**, chacun avec sa vue. **La taille du tampon
    est un réglage déclaré**, `render_graph.neutral.buffer_bytes` (256 octets par défaut, un bloc de
    constantes tel qu'un shader en lit d'un coup ; de 16 à 65 536 ; arrondie au mot de son
    remplissage ; prise au rechargement du module) : la couche ne publie ni l'alignement des vues de
    constantes ni la plus grande plage liée, auxquels la rattacher ; quand `010-carte-graphique/001-gpu-sommaire-et-validation.md` publiera l'une ou
    l'autre, le défaut s'y rattache. Leur valeur (zéro) y est mise une fois **à la tête d'une image**
    *(précisé le 2026-12-26, demande 257)* : la copie d'un texel, le remplissage du tampon, puis la
    disposition d'une lecture. Le moteur sert ses modules sur un fil de l'image, où une soumission hors
    image est refusée (`gpu.background_in_frame`, comme pour R1.55). La tête attend les images d'avant.
    Une image perdue laisse le remplissage à la suivante. Dès qu'une image est partie, aucune sortie de
    l'appareil ne le refait. Une place qui manque dans l'anneau perd l'image, dite et comptée comme pour
    les blocs (`the_first_image_fills_the_neutral_objects_of_its_device`,
    `the_neutral_objects_are_filled_and_laid_out_for_a_read`). La couche n'en publie pas. Demande à
    `010-carte-graphique/001-gpu-sommaire-et-validation.md` (G8, faible) : une texture et un tampon neutres publics de la couche rendraient ceux-ci
    inutiles.

**R1.31** **Les régions de l'anneau d'envoi des images** s'ouvrent d'avance au point de service (`010-carte-graphique/001-gpu-sommaire-et-validation.md`
    §3.8), et par l'image qui s'enregistre quand ce point est passé trop tôt (R1.12) ; chaque image
    d'une forme qui porte des blocs demande encore le service du module, qui les rouvre. **Demande à `010-carte-graphique/001-gpu-sommaire-et-validation.md` (G9)** : que la couche rouvre elle-même la région d'une image une fois
    la carte passée (à la reprise des bandes, ou au service de `gpu`), ce qui retirerait cette demande
    par image. Une image perdue après la prise de ses cases rend sa prise (`claims`) : l'image suivante
    reprend la même région, dans l'ordre ; les réserves prises restent à la région, libres pour son
    image suivante (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10, vérifié dans `t3dd_gpu`). Cette demande de service par image
    relève de l'écart du §13.1 « La garde des bandes qui lisent un bloc de l'image attend la racine
    d'image (G1) » : **à porter au mainteneur avec G9**.

**R1.33** **Les bascules des passes facultatives** sont des atomiques de l'image, gardées par la sortie d'une
    forme à la suivante ; `pass.enable` et `pass.disable` ne sont jamais « occupées » et ne disent rien
    pour une bascule sans effet ; les décisions de la dernière image se lisent à tout moment.

**R1.37** **Le bloc de l'image pour le nœud du verrou** se résout une fois, hors de l'image
    (`OutputImage::block_slot(name)`), puis se lit à chaque image (`block_address(slot)`, deux lectures
    atomiques) ; la tranche des blocs n'est plus remise à zéro à chaque image : chaque bloc est écrit par
    son auteur ou par le verrou (§3.16). Une passe qui lit un bloc de l'image s'enregistre à chaque image (sa bande nomme la tranche de l'image) jusqu'à G1.

**R1.41** **Une image perdue rend sa prise** seulement si aucune autre prise n'est venue entre-temps
    (`compare_exchange`) ; sinon rien n'est défait, le tour avance.

**R1.46** **Les empreintes de l'image** prennent le mélangeur unique du socle (`t3dd_base::mix`, la
    finalisation de SplitMix64 : Steele, Lea et Flood, *Fast splittable pseudorandom number
    generators*, OOPSLA 2014, doi:10.1145/2660193.2660195 ; aussi pris par `t3dd_tasks`) ; la clé de forme, le hachage de contenu
    de `t3dd_collections` (§3.7). Un jeton d'une autre sorte donné à `texture`, `buffer` ou `range`
    est compté comme un refus. Une unité et un compte d'unités tiennent seize bits : le nombre
    d'unités d'une passe y est borné à la compilation.

**R1.47** **Une importation perdue** (son producteur parti) : une passe qui la **lit** par un shader reçoit
    l'objet neutre de sa sorte (R1.30) par `bind` et `range` — la texture neutre pour une texture, le
    tampon neutre et sa plage entière pour un tampon (la taille que dit le réglage
    `render_graph.neutral.buffer_bytes`, 256 octets par défaut), jamais l'indice d'une texture pour un tampon ;
    aucune image n'est perdue pour elle. **Une copie n'en reçoit jamais** : `texture` et `buffer`
    refusent une importation perdue, comptée (`tokens_refused`), l'étendue de l'objet neutre n'étant pas
    celle de l'importation. Une passe qui l'**écrit** ou **copie depuis elle** est sautée
    (`SkipReason::ImportLost`, dite `skipped_import_lost`) et ses bandes gardées sont oubliées dès que la
    perte est vue, même si la passe, facultative, est éteinte à la même image
    (`a_switched_off_writer_of_a_lost_import_forgets_its_tapes`) : elle s'enregistre de nouveau à son
    retour. La perte entre dans les entrées de toute passe qui touche l'importation, lue ou écrite :
    aucune bande gardée n'est reprise de part et d'autre de la perte
    (`a_lost_import_from_another_process_is_counted_and_skips_its_writer`).
    **Une passe qui lit un transitoire que la passe sautée aurait écrit est sautée aussi** (`skipped_import_absent`,
    précision du 2026-12-28) : avant, elle lisait un contenu jamais écrit
    (`a_transient_a_lost_import_left_unwritten_is_read_by_no_pass`).
    **La lecture d'un tampon perdu est bornée** : la vue que `bind` donne est celle du tampon neutre
    lui-même, de 256 octets, et `range` en rend la plage entière ; un shader qui lit par la plage qu'on
    lui donne n'en sort jamais. Un shader qui lirait au-delà, d'après la taille qu'il suppose à
    l'importation, sort de la vue liée : l'accès robuste de Vulkan et de Direct3D 12 y lit zéro ; sous
    Metal, qui ne le garantit pas, la règle est de lire par la plage donnée.
    **Notés, sans correction, faute d'appelant aujourd'hui** (relecture du 2026-12-14, tour 5) :
    (a) un échec d'envoi d'une bande (`push` refusé) marque sa passe cassée, pas encore ses lecteurs,
    qui liraient ce qu'elle n'a pas écrit — la règle à tenir : les marquer comme pour une faute ;
    (b) les coupures et l'en-tête d'une passe qui lit une importation perdue nomment encore l'objet de
    l'importation, et non l'objet neutre — la règle à tenir : des coupures et un en-tête de repli, liés
    à l'objet neutre, choisis comme `taking_over` ; (c) une passe sautée parce qu'elle écrit une
    importation perdue, qui écrit aussi une transitoire, laisse ses lecteurs lire des octets jamais
    écrits — **la règle à tenir quand le premier appelant arrivera : sauter aussi le groupe de la
    passe** (elle et ce qui lit ses transitoires, comme une passe facultative éteinte).
