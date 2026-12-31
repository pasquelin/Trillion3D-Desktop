# Graphe de rendu — 3. Architecture … 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, GRF-R12) (partie 1/2)
Index : [Sommaire et validation](001-render-graph-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```
   hors de l'image                                         dans l'image (lot d'image, workers de frame)
   ───────────────                                         ─────────────────────────────────────────────
 contributeurs  ──PassSet──▶ registre de la sortie          tête de present (racine, apply_settings)
 (present, renderer,          │  (module render_graph,               │
  vues de l'éditeur)          │   point de service)        PlanImageTask   (exclusif : cases, réserves,
                              ▼                                       │      empreintes, sauts, blocs d'image)
                       compilation en tâche de fond         RecordPassesTask (parallèle : une bande par
                       (DAG, élimination, ordre, files,              │      unité à réenregistrer)
                        fusion, vies, placement, coupures,  GatherTapesTask (exclusif : la liste dans
                        plan d'enregistrement)                       │      l'ordre de soumission)
                              │                             LendTapesTask ─▶ NativeEncodeTask
                              ▼                                       │
                       forme compilée + graphe de           [nœud du verrou de present]
                       l'ordonnanceur lié                             │
                              │                             SubmitTask ─▶ TakeBackTapesTask
                              ▼                                       │
                 present le dépose ou le remplace           [nœud de l'avis de present]
                 au tableau des sorties (002-boucle-d-image/001-frame-sommaire-et-validation.md)
```

Trois idées portent tout le design :

1. **Une forme compilée par sortie**, faite hors de l'image et gardée (§3.7). Elle contient tout ce
   qu'une image demande, rangé dans des tables réservées : l'ordre des passes, leur file, leurs
   chaînes fusionnées, leurs coupures, l'en-tête de leurs bandes, la place de chaque transitoire dans
   la mémoire, le plan d'enregistrement. Elle **devient un graphe de l'ordonnanceur** (`GraphSpec`
   compilé, lié), que `present` dépose au tableau des sorties de `002-boucle-d-image/001-frame-sommaire-et-validation.md`.
2. **Une image ne fait que le nécessaire** (§3.13) : chaque passe rend une empreinte ; les passes
   inchangées réemploient leur bande gardée ; celles dont la sortie est gardée et les entrées
   inchangées ne partent pas du tout.
3. **Rien n'est fait deux fois ni à deux endroits** : les primitives sont celles de `010-carte-graphique/001-gpu-sommaire-et-validation.md`
   (bandes, coupures, tas, nœuds de la carte, porte de l'image) ; le graphe des tâches est celui de
   l'ordonnanceur ; l'étage et son bail sont ceux de `002-boucle-d-image/001-frame-sommaire-et-validation.md` et de `present`. Ce design ne refait
   ni un allocateur, ni une file, ni un ordonnanceur.

Ce découpage n'a **pas** de constructeur recréé à chaque image, pas de
fil de rendu, pas de tuyau de commandes, pas de structure de paramètres de shader créée par image,
pas de pool de cibles à verrou global, pas de mode immédiat.

### 3.2 Module au choix ou socle (DEC-101)

`render_graph` est un **module au choix**, dans la crate `t3dd_render_graph` (couche 2), qui requiert
`gpu` (`requires = ["gpu"]`).

- **Pris par défaut** dans un nouveau projet des hôtes « jeu » et « éditeur » : `present` le requiert
  dès le lot `graphe-sortie` (§14), et `renderer` le requiert. Un hôte sans carte graphique (serveur
  de simulation, outil) ne le prend pas.
- **Non pris** : ses commandes, ses réglages et ses événements n'existent pas ; aucune scène ne le
  nomme (il ne porte aucun composant du monde) ; `present` ne peut pas être pris sans lui (le
  contrôle des modules le refuse par `requires`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6).
- **Pris mais sans sortie** (aucune fenêtre, aucun rendu hors écran) : aucune tâche, aucun nœud,
  aucune mémoire de la carte ; son point de service lit un mot de résumé et rend la main. Essai
  `render_graph_without_outputs_costs_nothing`.
- **Éteint en marche** (`module.disable`) : ses sorties lâchent leur forme compilée ; `present`,
  qui le requiert, s'arrête avant lui (ordre des modules, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
- **Son manifeste** porte `kind = "module"` dans `[package.metadata.t3dd]` et le bloc
  `[package.metadata.t3dd.module]` (`requires = ["gpu"]`, hôtes, plateformes, `active-by-default`),
  écrits par `graphe-L1`.

**Son nom, à côté du domaine `render`.** Le domaine `render` est réservé au module du rendu
(`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3, `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`). Le graphe ne peut pas en être un sous-domaine : `present` le
requiert sans le renderer (la mire de `examples/p2-fenetre`), si bien que ce sont deux modules. Il
prend donc son propre domaine, `render_graph`, de même nom que le module (la règle de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`),
en un segment : ses commandes se lisent `render_graph.pass.list`, jamais `render.*`.

### 3.3 Fils, données et découplage (Q-3, EX-7)

Il n'y a **ni fil de rendu, ni file de commandes de rendu**. Ce qui passerait
d'un fil à l'autre passe ici par trois voies, chacune sans verrou :

| Ce qui passe | Par où | Quand |
|--------------|--------|-------|
| la forme du rendu (passes, ressources, importations) | une **contribution** (`PassSet`), déposée par son auteur dans une file bornée du module (`BoundedQueue` de `t3dd_collections`, places réservées à l'ouverture) | hors image, n'importe quel fil ; appliquée au point de service du module |
| les données d'une image (caméra, objets, réglages de vue) | la **publication par pas** de `002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9, lue par les passes à leur enregistrement ; les données de la carte par les tampons à plages (`RangeBuffer`) et l'anneau d'envoi | dans le lot d'image |
| les petites mises à jour de la carte demandées par le jeu | les modules qui les possèdent, à leur point de service (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8, `submit_background`) | hors image |
| les données à téléverser pour une image (rôle 9 de la spec) | une passe de copie déclarée (`copy_to`), qui écrit ses octets par `PassContext::upload` directement dans l'anneau d'envoi, au moment de son enregistrement : aucune copie de plus, aucune règle de vie à tenir (contre CL-9) ; plusieurs écritures d'un même tampon dans une image sont permises, ordonnées par le graphe comme toute écriture (aucune règle d'écriture unique n'est nécessaire) ; les grosses données durables passent par un tampon à plages importé avec sa version | dans le lot d'image |

L'ordre est celui de chaque voie : la file bornée garde l'ordre de dépôt, la publication est par pas.
Le coût d'un dépôt : une comparaison-échange sur la file, un mot de résumé levé, un réveil du point de
service s'il dort. Une file pleine rend la contribution à son auteur, qui la redépose au point de
service suivant : jamais de perte, jamais d'attente (`render_graph.contribution_queue_full`).

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ce qui dépend du matériel | Très petite machine | Très grosse machine | Comment le système monte |
|---------------------------|---------------------|---------------------|--------------------------|
| Cœurs du processeur | un worker de frame : l'enregistrement tient en un bloc, en série, sans fil de plus ; sans worker de service, la compilation est prise par le participant attaché (le fil du conducteur) hors de toute exécution ouverte seulement (R3.7 (d)) ; sinon par les workers de service ou attendus, en parallèle des images | cent workers : autant de blocs d'enregistrement que le travail en remplit ; une passe longue se coupe en unités (§3.13) | le nombre de blocs suit `PlanInput::participants` de l'ordonnanceur à chaque image, jamais un nombre écrit |
| Mémoire de la carte | carte intégrée de 2 Gio : le partage de mémoire des transitoires et la mémoire commune à toutes les sorties d'un appareil (§3.10) baissent le pic ; à la pression `critical` de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, les variantes gardées lâchent leurs tas (§3.9) | carte séparée de 48 Gio : rien ne change dans la règle ; la marge d'étendue peut être plus grande (réglage) | le budget se lit (`gpu.memory.budget_bytes`) ; un pic au-delà de `render_graph.memory.warn_permille` du budget est dit à la compilation |
| GPU à tuiles ou à mémoire immédiate | capacité `tile_based` lue : fusion, cibles sans mémoire | mémoire immédiate : pas de fusion, partage de tas seul | une capacité lue au démarrage, jamais un nom de machine (§3.18) |
| Files de la carte | une seule file : tout se replie sur `Main`, rien ne change pour l'appelant | file de calcul distincte et table mesurée gagnante : passes en asynchrone | `gpu.queue.compute` et la table de politique (§3.12) |
| Plusieurs GPU | un appareil, un graphe par sortie | un graphe par sortie **et par appareil** ; une sortie vit sur l'appareil de sa fenêtre ; aucune passe ne franchit deux appareils dans ce chantier (T-GPU-15, module éteint) : une contribution qui nomme une ressource d'un autre appareil est refusée par son nom (`render_graph.wrong_device`) | la mémoire commune et les tables sont par appareil |
| Écran à haute cadence | 60 Hz : coût par image négligeable | 480 Hz (période de 2 083 µs) : le coût par image du graphe immobile, 3 µs plus 30 ns par passe, vaut 9 µs pour 200 passes, soit 0,43 % de la période | aucun travail par image ne dépend de la cadence |

Aucun trait d'une machine n'est supposé : tout se lit au démarrage ou à l'ouverture de l'appareil.

### 3.5 Le graphe de l'image d'une sortie

Une **sortie** est ce que `present` dessine dans une fenêtre (ou hors écran) ; elle a un étage de
`002-boucle-d-image/001-frame-sommaire-et-validation.md` et un graphe de l'ordonnanceur. Ce design **fabrique ce graphe** à partir de la forme
compilée et des **crochets** que `present` lui donne (`OutputHooks`). Ordre, de la racine à la fin,
chaque nœud après le précédent sauf le nœud d'enregistrement, qui est parallèle :

| Rang | Nœud | Sorte | Écrit par | Ce qu'il fait |
|:---:|------|-------|-----------|---------------|
| 1 | tête de `present` (`OutputHooks::head`) | exclusif | `present` | `ImageInput::apply_settings()` d'abord (`002-boucle-d-image/007-temps-du-film-et-horloges.md` A7.4), ce que `present` fait aujourd'hui à sa racine |
| 2 | `PlanImageTask` | exclusif | ce design | entre par la porte de l'image ; `claim_image_cases(region)` puis `reserve_frame_pools` (refus : `EndRun`, l'image est perdue, comptée, `gpu.pool_exhausted` dit) ; lit l'état des importations d'allocation propre ; calcule les empreintes et les versions (§3.13) ; décide, passe par passe, **enregistrer**, **reprendre la bande gardée** ou **sauter** ; ouvre la **bande de tête** de l'image (`begin_copy`, aucun accès déclaré), y prend par `upload` la tranche des **blocs de l'image** et y écrit ceux qui sont dus (§3.16) ; cette bande part la première ; remplit le plan du nœud suivant |
| 3 | `RecordPassesTask` | parallèle (`FrameTask`) | ce design | un bloc par unité à enregistrer (§3.13) ; chaque bloc ouvre un `PassRecorder` avec l'en-tête compilé de sa passe, pose les coupures compilées de sa frontière, appelle `PassRecord::record`, ferme, garde si la passe se garde ; écrit sa bande dans sa case d'un `BlockOutput` réservé |
| 4 | `GatherTapesTask` | exclusif | ce design | prend la liste de la case des bandes par `ImageTapesSlot::take_for_new_image` (premier nœud de l'image qui la touche, `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `047-ce-que-le-code-de-gpu-porte-image-a-appris-de-15-46` (archive) ligne 2 (a)) ; y range, **dans l'ordre de soumission compilé**, les bandes enregistrées et les bandes gardées (`take_kept`, `push_kept` par rang) ; pose les attentes entre files (`ImageTapes::wait`) ; remet la liste dans sa case |
| 5 | `LendTapesTask` | exclusif | `010-carte-graphique/001-gpu-sommaire-et-validation.md` | prête la liste à l'appareil |
| 6 | `NativeEncodeTask` | parallèle | `010-carte-graphique/001-gpu-sommaire-et-validation.md` | encode par blocs équilibrés |
| 7 | nœud du verrou (`OutputHooks::before_submit`) | exclusif | `present` | relit l'entrée, réécrit le bloc de la caméra par `rewrite_before_submit` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, P166) à l'adresse que lui donne `ImageBlocks` (§3.16) ; **juste avant** la soumission |
| 8 | `SubmitTask` | exclusif | `010-carte-graphique/001-gpu-sommaire-et-validation.md` | soumet |
| 9 | `TakeBackTapesTask` | exclusif | `010-carte-graphique/001-gpu-sommaire-et-validation.md` | reprend la liste, la vide, rend les bandes gardées à leurs rangs |
| 10 | nœud de l'avis (`OutputHooks::after_submit`) | exclusif | `present` | `ImageSubmitted` poussé au fil de présentation ; **juste après** la soumission et la reprise |

Les quatre nœuds de la carte (5, 6, 8, 9) sont **ceux de `010-carte-graphique/001-gpu-sommaire-et-validation.md`**, construits par la porte de
l'image (`ImageAccess`) que `present` obtient à son point de service ; ce design les place, il n'en
écrit aucun. L'ordre 5 → 6 → 8 → 9 est celui de `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive) ligne 4 (b) ; le verrou entre
6 et 8 et l'avis après 9 sont ceux de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11 et §13.6. **Une seule image à la fois
par appareil** : la règle est tenue en amont par le groupe d'images de l'étage (`002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.7, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `023-comment-present-pose-ses-etages-et-atteint-l-appareil` (archive) ligne 4) ; ce graphe n'y ajoute rien.

**Pourquoi un seul nœud d'enregistrement parallèle et non un nœud par passe.** Le graphe de
l'ordonnanceur se compile hors de l'image ; un nœud par passe ferait un graphe de centaines de nœuds,
dont la plupart n'ont rien à faire à une image donnée (bande gardée, passe sautée), et chaque nœud
coûte une prise de compteur et un plan. Un seul nœud parallèle dont **le plan est le nombre d'unités
à réenregistrer à cette image** donne exactement le travail utile, découpé par l'ordonnanceur en
plages volées (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.7 point 3), avec un plan nul quand rien n'est à enregistrer (le
nœud finit sur place, sans file ni réveil). Les unités sont rangées par coût décroissant mesuré à
leur dernier enregistrement (le nombre de mots de leur bande), si bien que les plus longues partent
d'abord et que les blocs s'équilibrent sans indice écrit par l'auteur (contre un nombre figé d'unités de
charge).

**Une passe en faute.** Une bande refusée (`gpu.tape_full`) ou un enregistrement qui rend une faute
(`RecordFault`) : la passe est **sautée avec sa fermeture** (§3.13 : les passes qui lisent ses
transitoires, de proche en proche) et comptée (`render_graph.pass_skipped`, raison `tape_full` ou
`record_fault`) ; une passe dont l'enregistrement est en faute n'est plus gardée et se réenregistre à
l'image suivante ; si la fermeture atteint l'image de sortie, l'image est perdue
(`ExclusiveOutcome::EndRun` au nœud 4, `present` garde l'image d'avant à l'écran) et comptée ;
jamais un plantage, jamais une image à moitié faite présentée.

**Une faute passagère** (2026-12-22). Une passe peut dire qu'une de ses fautes n'accuse pas la forme
(`PassRecord::blames`), dans deux cas. Dans le premier, ce qu'elle lit n'est pas encore là : une image suivante
le trouvera. Dans le second, la forme est plus ancienne que ce qu'elle lit, et sa suite, déjà déposée,
compile ou attend (spec `014-rendu-de-la-scene`, partie 003, précision 24). Le graphe dit une suite refusée
par `OutputOutcome::next_form_refused`. L'image se perd seule, comme pour une texture
remplacée. Sans mot de la passe, toute faute accuse la forme, sauf celle qui suit.

**Une passe qui attend la place de l'anneau d'envoi** (2026-12-25, demande 381). L'anneau d'envoi grandit au point de
service, jamais pendant une image. Une machine chargée perd donc plusieurs images avant qu'il ait grandi.

1. Le graphe lit, au rassemblement, si l'anneau a refusé des octets à cette image (`UploadRing::has_refused`).
   Il demande alors lui-même le point de service. Aucune passe n'a à le faire, même celle qui continue sans ses octets.
2. Une faute `gpu.upload_full` n'accuse pas la forme tant que l'anneau peut grandir (`UploadRing::makes_room`).
   L'image se perd par `NoReserve`. La règle est la même pour toutes les passes, sans mot de leur part.
3. L'anneau ne peut plus grandir dans trois cas : le budget retient sa croissance, la carte refuse son tampon,
   ou une région a sa taille la plus grande. La faute accuse alors la forme, comme toute autre. Le journal (canal
   `gpu`) en dit la raison et, s'il y en a un, le réglage à monter.
   Seul un point de service passé depuis le premier refus de la suite accuse (`UploadRing::look`). Un constat plus
   ancien ne dit rien de la mémoire libre d'aujourd'hui. Une croissance qui attend un envoi de fond n'accuse pas non plus.
   Exception : une passe de la forme envoie par parties, garde ce qui attend et le dit (`PassRecord::blames`). Celles
   de la scène le font (spec 014, précision 25). L'image suivante laisse plus de place aux autres, si la passe avait
   quelque chose à envoyer et n'envoyait pas déjà son minimum. L'exception dépend de la forme :
   - **Forme prouvée, ou forme à l'essai sans forme d'avant** : le refus n'accuse aucune passe, même au minimum.
     L'image se perd par `NoReserve`, et la dernière image reste affichée. Abandonner la forme ne donnerait rien de mieux.
   - **Forme à l'essai qui a une forme d'avant** : le refus accuse toute passe, dès que celle qui envoie par parties
     ne peut plus envoyer moins (elle ne dit plus `OutputOutcome::note_can_send_less`). La forme d'avant revient alors après
     `render_graph.trial.lost_images` images. Avant cela, le refus n'accuse aucune passe.

   Une forme rejetée pour ce seul manque est juste : elle est compilée de nouveau, d'elle-même. Il faut deux conditions :
   une attente est finie, et la dernière image a eu sa place dans l'anneau. L'attente commence à
   `render_graph.compile.retry_after_ms`. Elle double à chaque rejet, et à chaque attente finie sans place, neuf fois au plus. Une
   forme prouvée la remet au début. Essai `a_form_rejected_for_want_of_room_is_tried_again`.

   Une sortie arrêtée faute de place le dit. `render_graph.status` donne `images_without_room`, les images perdues de
   suite, et `pass_without_room`, la première passe refusée. Le journal, canal `render_graph`, nomme la passe et la
   sortie, une fois par suite, après `render_graph.trial.lost_images` images. Une image qui part, même sans toutes ses commandes, finit la suite.
4. Les données poussées d'une bande prennent leur place dans l'anneau à l'encodage, après les envois. Le graphe
   compare donc, au rassemblement, leurs octets (`CommandTape::pushed_bytes`) à la place qui reste
   (`GpuDevice::upload_room`). Une bande sans place est refusée avant de partir, par `gpu.upload_full`, et l'anneau
   grandit pour elle et pour les bandes comptées avant elle. Encodée, la carte sauterait ses commandes : une image fausse s'afficherait, et la forme serait accusée.
5. Une passe qui dit `gpu.upload_full` sans que l'anneau lui ait rien refusé reste en faute.

Essais `a_pass_that_waits_for_a_larger_ring_blames_no_form`,
`an_image_without_room_for_its_pushed_data_never_leaves`, `the_ring_grows_for_the_pushed_data_of_every_pass`,
`only_a_look_since_the_first_refusal_blames_the_form`, `a_ring_said_full_that_refused_nothing_blames_the_form`,
`a_refusal_waits_until_no_larger_ring_comes`, `a_larger_ring_the_card_refuses_is_waited_for_by_no_one`.

**Ce que la passe en faute dit** (2026-12-20). L'enregistrement rend le code de ce qui l'arrête : la
faute du code de la passe, le refus de la carte à l'ouverture ou à la fin de la bande, ou
`render_graph.pass_unbound` pour une passe que la forme ne tient pas. Une liste de bandes pleine est
aussi une faute (`gpu.tape_full`). Une bande que la carte refuse de garder en est une, par le code du
refus, en plus de son compte (`keep_refused`). Une bande gardée que le rassemblement ne trouve plus en
est une aussi (`render_graph.kept_tape_missing`), comme une passe dont le code panique
(`render_graph.pass_panicked`, R5.12 (u) de l'API publique). Chaque faute a donc un nom et un code. Le nœud 4
compte chaque faute et garde la première depuis le dernier point de service, son nom et son code, dans une file d'une place : ni verrou, ni allocation,
et rien de plus quand aucune passe n'est en faute. Le point de service la prend. Une image remplacée
tourne encore jusqu'à ce que son propriétaire prenne le nouveau graphe. Chaque point de service la
relève donc aussi, jusqu'à ce que plus rien ne la tienne : ses passes sautées, ses fautes et sa
dernière faute sont dites, une seule fois.
`render_graph.stats.read` la dit (`last_fault_pass`, `last_fault_code`) tant qu'une autre ne la
remplace pas. Les mots de `render_graph.pass_skipped` disent les passes sautées, puis les passes en
faute ; la raison se lit par son nom, dans la commande.

**Une passe qui déclare trop est refusée avec sa forme.** Quand l'appareil contrôle les accès déclarés,
une liste a une place pour eux (`gpu.tape.tapes_per_image` × `gpu.validate.declared_per_pass`). Une
passe seule qui déclare plus que cette place serait sautée à chaque image. La liaison de la forme la
refuse donc (`render_graph.pass_over_declared`, la passe nommée, avec sa déclaration, la place et le
réglage à monter) ; la forme en place reste. Le total des passes d'une image se juge toujours à la
soumission : il dépend des passes enregistrées à cette image.

### 3.6 Déclarer : une passe, ses usages, ses jetons (EX-1, EX-11, EX-14, Q-6, Q-7, Q-11, Q-12)

Une contribution (`PassSet`) est faite **hors de l'image** par son auteur, avec un constructeur :

- **Ressources du graphe** : `texture(desc, name)`, `buffer(desc, name)` rendent la poignée d'une
  ressource **déclarée** dans le graphe (`DeclaredTexture`, `DeclaredBuffer`) ; leur taille peut être
  **relative à l'étendue de la sortie** (`Extent::OutputScaled { permille }`) : c'est ce qui permet de
  changer d'étendue sans recompiler (§3.9).
- **Historiques** : `history(name, desc, layers)` déclare une ressource **à plusieurs couches** que le
  graphe possède et fait tourner d'une image à l'autre (l'historique d'un anticrénelage temporel :
  `layers = 2`) ; la passe lit la couche d'avant par `previous(history)` et écrit la couche courante
  par `current(history)`. C'est le graphe, non l'auteur, qui la possède : c'est ce qui permet de
  placer d'autres transitoires dans ses trous (§3.10). Cette forme est tranchée **dès `graphe-L1`**,
  avant que le renderer ne s'écrive (§13.4, question 7) ; le partage des trous vient au lot
  `graphe-historiques`.
- **Importations** : une ressource de la carte qui vit hors du graphe (l'image de sortie de `present`,
  la scène de la carte, un tampon à plages, un ensemble de textures liées par indice, l'image d'un
  autre processus) entre par `import_texture`, `import_buffer` ou `import_set`, avec **l'usage avec
  lequel elle entre et celui avec lequel elle sort** (`Use`), et une **cellule de version**
  (`VersionCell`) que son possesseur publie ; une importation qui change d'une image en vol à l'autre
  (les images de sortie de `present`, une par image en vol) est une **importation variable**
  (`ImageVarying`) : une poignée par case d'image en vol, choisie par `PlanImageTask`.
  - **L'image de l'interface de l'éditeur**, quand `t3dd_ui` dessinera par la carte et que ses passes
    entreront dans le graphe : ses rectangles copiés (`009-editeur/009-editeur-sommaire-et-validation.md`, pas 1) arrivent par une importation
    versionnée ; l'éditeur monte sa version à chaque rectangle changé ; sans changement, les passes de
    l'interface sont sautées comme celles de la vue (§3.13). Aujourd'hui l'interface ne passe pas par
    le graphe : elle entre dans la composition du chemin `compose` (§3.17).
  - **Une importation dont le producteur disparaît** (l'image du processus du jeu lancé par « Jouer »,
    une surface partagée entre processus, T-EDI-1, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.19) : son possesseur passe la cellule de
    version à l'état **perdu** ; `PlanImageTask` lie alors la **texture neutre** de la couche à sa place
    (une poignée lue, aucune commande sautée), compte `import_lost` et émet
    `render_graph.import_lost` une fois ; l'image de l'éditeur continue, le panneau du jeu montre la
    texture neutre jusqu'à ce que la contribution soit retirée ou l'importation remplacée. Une panne du
    jeu ne touche donc jamais le graphe de l'éditeur (D11).
- **Exportations** : `export_texture(resource, use)` et `export_buffer(resource, use)` marquent une
  ressource du graphe qui sort vers un autre graphe ou vers le chemin `compose` de `present` (l'image
  de la vue de l'éditeur) ; une ressource exportée devient **gardée** (§3.10).
- **Passes** : `pass(name)` ouvre une déclaration ; chaque usage est une méthode **typée** qui rend un
  **jeton** :

| Méthode | Usage | Jeton |
|---------|-------|-------|
| `sample(tex, stage, range?)` | lecture filtrée par un shader, **à l'étage qui lit** (`ReadStage::Vertex`, `Fragment`, `Compute`) | `TextureRead` |
| `storage_read(res, stage)`, `storage_write(res, stage)`, `storage_rw(res, stage)` | lecture, écriture, ou les deux, non ordonnées, à l'étage qui y touche | `TextureRead`, `TextureWrite`, `TextureReadWrite`, `BufferRead`, `BufferWrite`, `BufferReadWrite` |
| `color(tex, load, store)`, `depth(tex, load, store, writes)` | cible de rendu | `TargetSlot` |
| `local_read(tex)` | lecture **au même pixel** d'une cible d'une passe d'avant (ce qui rend la fusion possible, §3.11) | `LocalRead` |
| `tile_dispatch(groups)` | une phase de **calcul dans la tuile** sur les cibles de la passe (§3.11) | `TilePhase` |
| `previous(history)`, `current(history)` | les deux couches d'un historique | `TextureRead`, `TextureWrite` |
| `indirect_args(buf)`, `vertex_or_index(buf)`, `copy_from(res)`, `copy_to(res)` | accès sans liaison | `BufferRead`, `CopySource`, `CopyDest` |
| `reads_set(set)` | lecture des textures d'un ensemble importé, nommées par indice depuis la scène de la carte | `SetRead` |
| `accel_read(accel)`, `accel_build(accel)` | structure d'accélération (T-GPU-17) | `AccelRead`, `AccelWrite` |

  La **nature** de la passe se déduit : rendu si elle a une cible, copie si elle n'a que des usages de
  copie, calcul sinon ; elle n'est jamais déclarée à part (contre CL-1). **L'étage de lecture** est dit
  par l'usage, si bien que la coupure n'attend que l'étage qui lit (une image lue par les seuls
  fragments n'arrête pas les sommets : 13 % de temps d'image en moins dans l'exemple de Khronos
  *Using pipeline barriers efficiently*, matériel non dit), ou l'étage large si la table des coupures
  de la carte le préfère (§3.11). Les **drapeaux** que l'auteur peut poser sont des propriétés, pas des
  corrections du graphe : `optional` (la passe peut être sautée à une image, §3.13), `async_candidate`
  (§3.12), `splittable(items)` (§3.13), `keeps_output` (la sortie gardée, §3.13), `anchor_after(name)`
  (une **ancre** d'ordre : la passe reste après celle nommée, sans arête de données, §3.8), et
  `full_write(token)` (l'écriture couvre toute la ressource, ce qui l'initialise après un alias,
  §3.14).

**Le jeton est la seule voie vers un indice.** Chaque jeton typé se convertit en un `UseToken` (un
type concret, aucun générique public, D14). À l'enregistrement, `PassContext::bind(token)` rend
le `BindIndex` (ou l'emplacement de cible, ou la plage de tampon) de la ressource **pour cette passe
et cette image** ; un jeton porte le rang de sa passe et ne résout que dans elle (une comparaison
d'entiers, en essai et en production). Il n'existe **aucune** autre fonction qui donne l'indice d'une
ressource du graphe : nommer une ressource non déclarée **ne s'écrit pas** en Rust sûr (EX-11,
GRF-R13). Ce qui échappe aux types — un indice lu par le shader dans un tampon de la carte — passe
par un **ensemble importé** déclaré en lecture (`reads_set`) ; et le contrôle des accès de `010-carte-graphique/001-gpu-sommaire-et-validation.md`
§3.9, actif en production et après l'enregistrement parallèle, refuse toute commande qui nomme une
ressource non déclarée dans l'en-tête de sa bande (`undeclared_direct_access_is_skipped`). Le jeton
**est** la déclaration de liaison : liaison et information du graphe ne peuvent pas diverger (Q-11).

**Une déclaration non employée** (EX-14, GRF-R17). Deux voies, de force différente :

- **La preuve de la réflexion.** Quand `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` donne la réflexion des pipelines
  qu'une passe déclare poser (§3.6, `PassDecl::pipeline`), la compilation compare : un usage lié au
  shader que **tous** ces pipelines disent inutilisé est **dit** (`render_graph.declared_unused`) et
  **retiré des vies et des dépendances**, sauf `keep_declared` (geste volontaire). Seule cette preuve
  retire.
- **L'observation.** Un jeton jamais résolu par l'enregistrement de la passe pendant
  `render_graph.unused.window_ms` est **dit seulement** : il peut servir dans un cas rare (un réglage,
  une branche). Avant la réflexion, c'est la seule voie, et rien n'est retiré.

**Un jeton retiré qu'on lie quand même** (la réflexion s'est trompée, ou le code de la passe a changé
sans que son pipeline change) : `bind` rend l'indice de la **texture neutre** (ou du tampon neutre) de
la couche, jamais un indice faux ; le refus est compté (`bind_of_removed`), dit une fois par
`render_graph.declared_unused` avec `removed_but_bound`, et la sortie est **recompilée** avec l'usage
rétabli et marqué conservé pour la vie du processus. L'image en cours est juste pour tout le reste ;
la passe a lu la ressource neutre une fois.

**Le code d'une passe** est un objet que l'auteur fournit avec la déclaration :

```rust
pub trait PassRecord: Send + Sync + 'static {
    /// The stamp of what the recording depends on besides the graph: equal stamps, same commands.
    /// Not written by the author: Stamp::ALWAYS, the pass records every image (§3.13).
    fn stamp(&self, image: &ImageFacts) -> Stamp { let _ = image; Stamp::ALWAYS }
    /// Records the commands of one unit (one item range of a splittable pass, or the whole pass).
    fn record(&self, ctx: &mut PassContext<'_>, items: core::ops::Range<u32>) -> Result<(), RecordFault>;
}
```

Fait hors de l'image (une boîte par passe, à la contribution), possédé par la forme compilée, il ne
capture rien d'emprunté : ce qu'il lit à l'image, il l'atteint par une poignée (une donnée publiée,
un tampon à plages, un `WorkerLocal`) qu'il tient depuis sa création, comme un nœud de l'ordonnanceur
(`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §4, `FrameTask`). Aucune borne de taille n'est nécessaire, aucun pointeur ne peut
pendre (Q-12) : c'est le compilateur Rust qui le garantit, non une règle d'auteur.

**Les pipelines d'une passe** (D6, C-3). Une passe déclare les pipelines qu'elle peut poser
(`PassDecl::pipeline(id)`). La forme compilée en tient la liste ; elle est donnée à
`013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` **au chargement** pour qu'ils soient préparés avant la fin du chargement
(demande S1, §13.6). Une recompilation du graphe ne crée **aucun** pipeline : elle ne fait que lire
leur état ; une passe dont un pipeline n'est pas prêt est sautée avec son groupe et comptée
(`gpu.pipeline_not_ready`), jamais une compilation en marche. Poser à l'enregistrement un pipeline non
déclaré est refusé par `PassContext` et compté (`undeclared_pipeline`).

**Les importations et les vies hors graphe** (Q-7). L'usage d'entrée d'une importation est l'usage
de son dernier utilisateur hors du graphe ; l'usage de sortie, celui de son prochain. Le graphe émet
les coupures entre eux et ses passes comme entre deux passes. **La première écriture d'une image attend
aussi les dernières lectures de l'image d'avant** (précision du 2026-12-22, trouvée par la première
image) : les passes qui ont lu la ressource après sa dernière écriture entière, en plus de l'usage de
sortie. Les deux couches d'un historique échangent leur place : chacune attend les lectures des deux.
Elle attend toujours aussi cette dernière écriture, avec ses accès : la passe qui lit peut être sautée à
une image, ou lire un autre niveau de la texture que le niveau écrit.
**Chaque ressource sort juste, quelles que soient les passes sautées** (précision du 2026-12-28, demande 153).
Une image peut sauter une passe (§3.13). Aucune image ne suit une disposition : la forme le garantit dès sa compilation.

1. Les passes qu'une image joue ou saute ensemble forment une suite, pour chaque ressource qu'elles touchent.
2. Une suite qui peut être sautée rend chaque plage dans la disposition où elle l'a trouvée. La passe d'avant, toujours
   jouée, pose d'avance la disposition que la suite lit : aucun changement n'est fait deux fois.
3. La dernière passe toujours jouée pose la sortie de la ressource. Chaque suite après elle la pose de nouveau.
4. Une attente remonte au-delà des écritures d'une passe qui peut être sautée, jusqu'à la dernière écriture sûre.
5. Le premier usage d'un transitoire porte sa coupure de partage, même quand les passes d'avant sont sautées.
6. Une importation qui entre sans contenu ne reçoit pas un dessin partiel après une passe qui peut être sautée. Celle qui
   sort dans une autre disposition que son entrée a au moins une passe toujours jouée, ou une seule suite. Sinon la
   compilation est refusée (`render_graph.optional_reaches_output`).

Coût : aucun par image. Une passe posée par-dessus la sortie, si elle peut être sautée, coûte un changement de disposition
de plus sous Direct3D 12 et Vulkan, aucun sous Metal. Écarté : suivre la disposition à chaque image, qui coûte à chaque image.
Le rejeu strict joue la forme entière, puis sans les passes de chaque raison de sauter, puis sans toutes, chaque fois après
une image entière et après une image pareille.

**Le mode d'accès externe n'existe
pas** : un travail qui touche une ressource hors du graphe est une soumission de fond de `010-carte-graphique/001-gpu-sommaire-et-validation.md`
(`submit_background`), avec son en-tête d'accès, vérifiée par le même contrôle.

### 3.7 Compiler hors de l'image, garder, remplacer en place (EX-2, Q-1, GRF-R1)

**Quand.** Le module tient, par sortie, l'**ensemble des contributions** et sa **clé de forme** :
l'empreinte (`t3dd_collections`, hachage de contenu) des déclarations, des capacités lues de
l'appareil, des réglages qui changent la forme (ordre, fusion, asynchrone, partage de mémoire,
débogage) et de la **capacité d'étendue** (§3.9). À son point de service, si une contribution est
arrivée ou si un réglage de forme a changé, il calcule la clé :

- clé égale à la forme en place : rien ;
- clé égale à une **variante gardée** (§3.9) : la variante est reprise sans compiler ;
- sinon : **un travail de fond du module** (`ModuleOpener::spawn_background`) part à la priorité
  que la partie « la compilation en travail de fond » dit (R3.5) : `Interactive` va aux workers
  attendus d'abord, puis à l'étagère des pas indivisibles ; `Normal` va à l'étagère des pas
  indivisibles de la bande `Deferred`. Il alloue librement, il ne touche ni le monde ni la carte ;
  **sa sortie est la forme compilée seule** (`CompiledRenderGraph` : étapes 1 à 11 du §3.8). Le
  `GraphSpec` de l'ordonnanceur (étape 12) est compilé au point de service, à la reprise du travail
  (R3.2), par le compilateur que le tableau des sorties prête (`OutputBoard::graph_compiler`).

**Pendant ce temps**, l'image continue avec la forme en place : une compilation n'arrête jamais
l'image (D15). À la reprise du travail de fond (`background_done`, point de service), le module :

1. crée les objets de la carte que la forme demande (tas des transitoires s'ils doivent grandir,
   ressources placées, gardées par empreinte de description et de décalage par `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8 : une
   forme qui recompile la même chose ne recrée rien) ;
2. lie le graphe (`CompiledGraph::bind`), hors pas ;
3. le donne à `present`, qui le **remplace en place** dans son étage par une troisième sorte de
   demande au tableau des sorties (`OutputBoard::replace_graph`, demande F1 à `002-boucle-d-image/001-frame-sommaire-et-validation.md`, §13.6) :
   le conducteur échange le graphe au retour du lot de service, quand l'image de l'étage est rentrée,
   comme il fait ses ajouts (un échange de pointeur, `install_graph`) ;
4. garde l'ancienne forme comme variante (§3.9), sans ses tas si la mémoire est sous pression.

**Les bandes gardées ne survivent pas à un changement de forme** (F7). Une bande porte les poignées
des ressources placées, les coupures et l'en-tête de **sa** forme : à l'échange, les bandes gardées de
l'ancienne forme sont rendues par sa case des bandes (`ImageTapesSlot` de l'ancienne forme, lâchée avec
elle au retour de son dernier graphe ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `047-ce-que-le-code-de-gpu-porte-image-a-appris-de-15-46` (archive) ligne 1) et la première image de la
nouvelle forme enregistre tout. Une variante reprise (§3.9) repart elle aussi sans bandes gardées. Le
coût, une image d'enregistrement complet par changement de forme, est mesuré par `bench/graphe-rendu`
(scénario « recompilation »). Essai `kept_tapes_do_not_survive_a_new_form`.

Une compilation qui échoue (cycle, lecture avant production, importation incompatible, mémoire
au-delà du budget de l'appareil) laisse la forme en place, émet `render_graph.compile_failed` avec la
passe et la ressource en cause, et le statut le garde ; elle ne plante jamais et ne recommence pas à
chaque point de service (D16) : seule une contribution nouvelle ou un réglage changé la relance.

**Le coût d'une compilation** est un coût de chargement, hors de l'image, borné par la taille du
graphe ; son seuil proposé sur la machine de mesure est **1 ms pour 300 passes et 1 000 ressources**
(à mesurer, `bench/graphe-rendu`). Un graphe de rendu ordinaire change de forme quelques fois par
session (un niveau de rendu changé, une vue ouverte, une fenêtre qui grandit au-delà de sa marge).

### 3.8 Les étapes de la compilation

Chaque étape est une fonction pure de ce qu'elle reçoit, essayée seule.

1. **Rassembler.** Les contributions de la sortie, dans l'ordre de leur rang de contribution (fixé
   par le contributeur : le renderer avant, `present` en dernier pour sa copie), puis l'ordre de
   déclaration dans chacune. Les noms sont obligatoires et uniques dans la sortie
   (`render_graph.name_taken`).
2. **Dépendances.** Pour chaque ressource, la suite de ses usages dans l'ordre de déclaration donne
   les arêtes : lecture après écriture, écriture après lecture, écriture après écriture. Les usages
   se comparent par **plages de sous-ressources** (niveaux de détail, tranches, plans) tenues comme
   des intervalles, jamais comme des tableaux de la taille de la texture (contre GRF-R16) : une passe
   qui touche un niveau d'une texture de douze niveaux coûte un intervalle. Deux écritures non
   ordonnées marquées `concurrent` par l'auteur (deux passes qui écrivent des cases disjointes)
   n'ont pas d'arête entre elles et pas de coupure (CL-6), seulement s'il l'a dit.
3. **Élimination.** Les racines sont les passes qui écrivent une importation ou une exportation. Une
   passe dont aucun résultat n'atteint une racine est retirée ; **elle est dite**
   (`render_graph.pass_culled`, avec la ressource jamais lue) : jamais de retrait muet
   (CL-16) ; une ressource lue sans avoir été produite **refuse la compilation**
   (`render_graph.read_before_write`) au lieu d'un avertissement.
4. **Groupes de saut.** Pour chaque passe `optional`, la fermeture des passes qui lisent ses
   transitoires (de proche en proche) : sauter la passe saute son groupe (§3.13). Une passe
   facultative dont le groupe atteint une racine sans repli déclaré est refusée
   (`render_graph.optional_reaches_output`) : l'auteur déclare son repli (une passe qui efface, ou
   une sortie gardée).
5. **Files** (§3.12). Chaque passe `async_candidate` reçoit sa file par la table de politique ;
   sinon `Main`. Les copies déclarées en lot de transfert peuvent aller sur `Copy` par la même table.
6. **Ordre** (Q-8, Q-13). Un **ordonnancement par liste** : à chaque pas, parmi les passes prêtes
   (toutes leurs dépendances placées), on choisit par la règle du réglage `render_graph.order` :
   - `memory` (défaut) : la passe qui **baisse le plus la mémoire vivante** (libère le plus, alloue
     le moins), puis celle qui **prolonge la chaîne fusionnable ouverte** quand la fusion est active,
     puis celle qui demande **le moins de coupures** à sa frontière, puis l'ordre de déclaration ;
     les passes de la file de calcul asynchrone sont avancées au plus tôt, leurs consommatrices
     reculées au plus tard (le recouvrement, §3.12) ;
   - `declared` : l'ordre de déclaration, respecté tel quel (gardé
     comme repli et pour le débogage).
   **Les ancres** (`anchor_after`) fixent une passe après une autre sans arête de données, dans les
   deux ordres : c'est un « squelette d'ordre explicite »
   (REAC 2025), sans passer tout le graphe en `declared`. **L'ordre de
   référence** : `declared` est celui contre lequel les essais comparent les images ; une image qui
   change avec l'ordre est une faute de déclaration (essai `memory_and_declared_orders_give_the_same_image`,
   au pixel près sur le backend de référence).
   L'ordonnancement est **déterministe** : la même entrée donne toujours le même ordre. Il est sûr :
   les dépendances sont complètes, puisque tout accès est déclaré (§3.6) et que tout accès non
   déclaré est refusé à la soumission par `010-carte-graphique/001-gpu-sommaire-et-validation.md`. Coût : O(P log P + A) pour P passes et A usages,
   à la compilation seulement. Le banc compare en plus un troisième critère, le regroupement par sorte
   de commande (copie, dessin, calcul), retenu seulement s'il gagne.
7. **Chaînes fusionnées** (§3.11), sur l'ordre trouvé.
8. **Vies.** Pour chaque transitoire : première et dernière passe dans l'ordre, par file ; pour une
   ressource qui touche la file asynchrone, la vie s'étend **jusqu'au point de synchronisation de la
   file principale qui suit son dernier usage** (§3.12), et non sur toute la région entre la
   bifurcation et la jonction.
9. **Placement** (§3.10).
10. **Coupures** (§3.11), par frontière de passe, pour la seule API de l'appareil.
11. **Plan d'enregistrement** : les unités (une passe, ou les tranches d'une passe `splittable`), leur
    rang dans l'ordre de soumission, leur rang de bande gardée, l'en-tête de chaque bande (passe,
    ressources déclarées et accès, étiquette de temps), et les tables réservées de l'image (§6).
12. **Graphe de l'ordonnanceur** : les nœuds du §3.5, compilés par `GraphCompiler`.

### 3.9 Étendue, marge, variantes (EX-2, et la marge de reprojection)

**L'étendue d'une sortie** se lit à chaque image (la taille de la fenêtre, du trou de la vue, ou la
fraction de résolution d'un contrôleur de charge). La forme compilée ne dépend que de sa
**capacité** : la plus grande étendue qu'elle accepte. Une ressource `OutputScaled` est créée à sa
taille à la capacité ; à l'image, ses passes reçoivent l'étendue réelle (zone de rendu et ciseau
posés par `PassContext`, les lancements de calcul comptés sur l'étendue réelle). Ainsi :

- **une étendue qui baisse ou remonte sous la capacité ne recompile rien** : un panneau de l'éditeur
  qu'on glisse, un contrôleur de résolution qui avance par seizièmes (la notion de Trillion3D, §8) ;
- **une étendue qui dépasse la capacité** lance une compilation, avec une capacité neuve égale à
  l'étendue agrandie de `render_graph.extent.headroom_permille` ; d'ici là, l'image rend à la capacité
  en place et la composition du chemin `compose` de `present` l'étire (une image ou deux au plus,
  comptées) ;
- **une capacité trop grande** pour l'étendue lue depuis `render_graph.extent.shrink_after_ms`
  recompile plus petit, pour rendre la mémoire.

**La marge de bord de la reprojection.** Quand `present.reprojection.mode` n'est pas `off`, l'étendue
rendue d'une sortie est l'étendue de la surface **agrandie de `present.reprojection.guard_band_permille`
de la largeur (et de la hauteur) de chaque côté** ; `present` la donne dans la description de sa
sortie (`OutputDesc::guard_band_permille`), ce design l'applique au calcul de l'étendue, et la passe
finale composée de `present` en recadre et tourne l'image. Allumer ou éteindre la reprojection change
l'étendue, donc au plus la capacité.

**Les variantes gardées.** Les formes compilées précédentes d'une sortie (au plus
`render_graph.cache.variants`) sont gardées par leur clé de forme, sans leurs objets de la carte si la
mémoire est sous pression : revenir à un niveau de rendu, rouvrir une vue, rallumer une passe de
débogage reprend la variante sans compiler. Le nombre de variantes se mesure (`bench/graphe-rendu`,
scénario « allers et retours de niveaux » : compilations évitées contre mémoire du processeur tenue).


#### Règles de réalisation

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.4** **Une passe qui emploie une même plage d'une texture dans deux dispositions** (une cible lue dans
   sa propre passe) est refusée à la compilation (`render_graph.conflicting_uses`) : aucune disposition
   ne sert les deux, et le rejeu strict la verrait fausse.

**R1.6** **Les usages d'une texture du graphe se déduisent** (`TextureUsage` : lecture, écriture, cible,
   copie), au lieu d'être déclarés dans sa description : une déclaration de moins, et la description
   ne peut pas contredire les passes.

**R1.34** **Retirer une contribution, c'est la déposer vide** (`ContributionSink::withdraw` inchangé) ; une
    sortie sans contribution reçoit une forme vide, qui arrête la précédente et rend son réservoir.

**R1.44** **`keep_declared`** est tenu par chaque usage et montré par `render_graph.pass.get`
    (`ressource:disposition:kept`) ; son lecteur, le retrait sur preuve de la réflexion, attend la
    réflexion des shaders (R1.42).

**R1.48** **La clé de forme** (§3.7) : son premier mot est le **contenu des déclarations** des
    contributions (`content_word`, le hachage de contenu de leurs ressources, importations et cellules
    de version, passes, usages, drapeaux, pipelines, ancres, blocs de l'image), et non un numéro de
    dépôt : **une contribution identique déposée de nouveau ne recompile rien** et garde la forme, ses
    objets et son placement (D16) ; une variante se retrouvera par sa clé (`graphe-variantes`). **Le
    code des passes, lui, est toujours pris du nouveau dépôt** (décision de l'agent qui conduit,
    2026-12-14) : au point de service, hors de l'image, le module fait une nouvelle image de la même
    forme, où chaque passe reçoit le code de son rang (sa contribution, son rang dans elle, son nom),
    sur les mêmes objets et les mêmes tables liées ; son propriétaire la prend comme tout graphe neuf
    (`ServeReport::codes_taken`). **Les bandes gardées de l'ancien code ne sont jamais rejouées** : le
    §3.13 fait de l'empreinte ce dont l'enregistrement dépend *hors du graphe* et ne dit pas qu'elle
    couvre un changement du code lui-même ; le plus sûr est retenu — la nouvelle image part sans bande
    gardée, chaque passe s'enregistre une fois avec son nouveau code, puis garde sa bande comme avant.
    Un dépôt prend la place de la contribution d'avant, à son rang : l'ordre, donc le contenu, ne bouge
    pas (`the_same_contribution_deposited_again_keeps_its_form_and_takes_its_code`). **Le code n'est
    pris que si le contenu du dépôt est celui dont la forme en place a été compilée** (le mot de
    contenu de l'image en place, gardé avec elle) : jamais greffé sur une forme d'autres déclarations
    (`a_refused_contribution_deposited_again_is_never_grafted_onto_the_form_in_place`). **Une sortie en
    refus qui reçoit de nouveau les mêmes déclarations est réessayée** : son essai est oublié, un refus
    passager (la carte, l'ordonnanceur) ne reste pas. Les cellules de version sont nommées dans le
    contenu par un numéro tiré d'un compteur à leur création, jamais par leur adresse, qu'une cellule
    neuve pourrait reprendre. L'essai d'une sortie
    (`tried`) garde ses onze mots tels quels, comparés exactement à chaque point de service ; la clé
    (le hachage des onze mots) n'est calculée que quand ils changent, et `render_graph.output.list` la
    montre (`shape_key`, en hexadécimal). Rien n'est refait quand rien ne change
    (`the_shape_key_is_hashed_only_when_its_words_change`).

**R1.50** **Le mélangeur unique du socle** reste la seule écriture de SplitMix64 dans le moteur (Steele, Lea
    et Flood, *Fast splittable pseudorandom number generators*, OOPSLA 2014,
    doi:10.1145/2660193.2660195). **`t3dd_base` gagne le module `mix`** : `finalize` (la finalisation
    seule), `split_mix` (un pas depuis une valeur), `mix_into` (une valeur mêlée à un état) et `next`
    (le pas suivant d'une suite : l'état avancé de son incrément, puis finalisé). Le format de scène y
    mélange ses identités en éclats, **avec les mêmes bits** (mêmes constantes, mêmes décalages :
    vérifié par `shards_keep_the_bits_of_the_format`) ; les tirages d'essai de l'horloge et des
    graphes tirés de ce lot passent par `next` (la même suite qu'avant, aux mêmes valeurs) ; les
    scripts du monde de l'ECS par `split_mix`. **Exceptions de fichiers hors du lot**, pour cette seule
    raison : `crates/t3dd_base/src/mix.rs` (neuf), `crates/t3dd_base/src/lib.rs` (sa ligne `pub mod
    mix`), `crates/t3dd_tasks/src/graph/run.rs` (le brassage de l'ordre des nœuds prend `split_mix`, sa
    copie retirée), `crates/t3dd_scene/src/format/syntax/write.rs`, `crates/t3dd_frame/src/clock/real.rs`,
    `crates/t3dd_ecs/tests/common/mix.rs` et `crates/t3dd_ecs/tests/l5_architectures/reference.txt`
    (les empreintes de référence, remises une fois : le monde de l'essai tire ses corps par
    `split_mix`, et non plus par son mélangeur à lui ; `next` ne les touche pas, vérifié). **Note
    jumelle** : `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `085-t3dd-base-gagne-le-melangeur-unique-du-moteur-mix` (archive), précisé par l'ancien texte `095-le-pas-de-xorshift-et-la-constante-du-nombre-d-or-ecrits` (archive) (`xorshift` et `GAMMA`). Pour les autres designs, une phrase chacun :
    **`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`** — le brassage d'essai de l'ordre des nœuds (`task.shuffle`) tire par
    `t3dd_base::mix::split_mix`, mêmes bits ; **`006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`** — l'éclat d'une identité se calcule par
    `t3dd_base::mix::finalize`, bits du format inchangés ; **`002-boucle-d-image/001-frame-sommaire-et-validation.md`** — rien de son comportement, un
    tirage d'essai de l'horloge seulement ; **`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`** — rien de son comportement, le mélangeur des
    essais de `l5_world` et `l5_architectures` seulement. Reste hors du moteur
    `bench/shared/src/split_mix.rs`, le générateur des bancs, qui ne dépend d'aucune crate du moteur
    (deux constructions comparées). Le module `mix` de `t3dd_base` tient aussi `xorshift(state: &mut u64) -> u64`, le seul pas de xorshift de 64 bits du moteur (décalages 13, 7, 17), et `GAMMA`, public, la seule écriture de la partie fractionnaire du nombre d'or sur 64 bits (`0x9E37_79B9_7F4A_7C15`), l'incrément de SplitMix64 ; toute copie de l'un ou de l'autre dans le graphe de rendu se retire à leur profit (le graphe n'en écrit aucune).
