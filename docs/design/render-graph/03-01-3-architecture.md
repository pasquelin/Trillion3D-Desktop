# render-graph — 3. Architecture … 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, RDG-F12)
Index : [render-graph.md](../render-graph.md)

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
                 au tableau des sorties (frame.md)
```

Trois idées portent tout le design :

1. **Une forme compilée par sortie**, faite hors de l'image et gardée (§3.7). Elle contient tout ce
   qu'une image demande, rangé dans des tables réservées : l'ordre des passes, leur file, leurs
   chaînes fusionnées, leurs coupures, l'en-tête de leurs bandes, la place de chaque transitoire dans
   la mémoire, le plan d'enregistrement. Elle **devient un graphe de l'ordonnanceur** (`GraphSpec`
   compilé, lié), que `present` dépose au tableau des sorties de `frame.md`.
2. **Une image ne fait que le nécessaire** (§3.13) : chaque passe rend une empreinte ; les passes
   inchangées réemploient leur bande gardée ; celles dont la sortie est gardée et les entrées
   inchangées ne partent pas du tout.
3. **Rien n'est fait deux fois ni à deux endroits** : les primitives sont celles de `gpu.md`
   (bandes, coupures, tas, nœuds de la carte, porte de l'image) ; le graphe des tâches est celui de
   l'ordonnanceur ; l'étage et son bail sont ceux de `frame.md` et de `present`. Ce design ne refait
   ni un allocateur, ni une file, ni un ordonnanceur.

Ce découpage **n'est pas** celui du moteur étudié : pas de constructeur recréé à chaque image, pas de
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
  contrôle des modules le refuse par `requires`, `core.md` §3.6).
- **Pris mais sans sortie** (aucune fenêtre, aucun rendu hors écran) : aucune tâche, aucun nœud,
  aucune mémoire de la carte ; son point de service lit un mot de résumé et rend la main. Essai
  `render_graph_without_outputs_costs_nothing`.
- **Éteint en marche** (`module.disable`) : ses sorties lâchent leur forme compilée ; `present`,
  qui le requiert, s'arrête avant lui (ordre des modules, `core.md`).
- **Son manifeste** porte `kind = "module"` dans `[package.metadata.t3dd]` et le bloc
  `[package.metadata.t3dd.module]` (`requires = ["gpu"]`, hôtes, plateformes, `active-by-default`),
  écrits par `graphe-L1`.

**Son nom, à côté du domaine `render`.** Le domaine `render` est réservé au module du rendu
(`commandes.md` §9.3, `renderer.md`). Le graphe ne peut pas en être un sous-domaine : `present` le
requiert sans le renderer (la mire de `examples/p2-fenetre`), si bien que ce sont deux modules. Il
prend donc son propre domaine, `render_graph`, de même nom que le module (la règle de `commandes.md`),
en un segment : ses commandes se lisent `render_graph.pass.list`, jamais `render.*`.

### 3.3 Fils, données et découplage (Q-3, EX-7)

Il n'y a **ni fil de rendu, ni file de commandes de rendu**. Ce que le moteur étudié fait passer
d'un fil à l'autre par des fermetures sous verrou passe ici par trois voies, chacune sans verrou :

| Ce qui passe | Par où | Quand |
|--------------|--------|-------|
| la forme du rendu (passes, ressources, importations) | une **contribution** (`PassSet`), déposée par son auteur dans une file bornée du module (`BoundedQueue` de `t3dd_collections`, places réservées à l'ouverture) | hors image, n'importe quel fil ; appliquée au point de service du module |
| les données d'une image (caméra, objets, réglages de vue) | la **publication par pas** de `frame.md` §3.9, lue par les passes à leur enregistrement ; les données de la carte par les tampons à plages (`RangeBuffer`) et l'anneau d'envoi | dans le lot d'image |
| les petites mises à jour de la carte demandées par le jeu | les modules qui les possèdent, à leur point de service (`gpu.md` §3.8, `submit_background`) | hors image |
| les données à téléverser pour une image (rôle 9 de la spec) | une passe de copie déclarée (`copy_to`), qui écrit ses octets par `PassContext::upload` directement dans l'anneau d'envoi, au moment de son enregistrement : aucune copie de plus, aucune règle de vie à tenir (contre CL-9) ; plusieurs écritures d'un même tampon dans une image sont permises, ordonnées par le graphe comme toute écriture (INV-6 du moteur étudié n'a plus de raison) ; les grosses données durables passent par un tampon à plages importé avec sa version | dans le lot d'image |

L'ordre est celui de chaque voie : la file bornée garde l'ordre de dépôt, la publication est par pas.
Le coût d'un dépôt : une comparaison-échange sur la file, un mot de résumé levé, un réveil du point de
service s'il dort. Une file pleine rend la contribution à son auteur, qui la redépose au point de
service suivant : jamais de perte, jamais d'attente (`render_graph.contribution_queue_full`).

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ce qui dépend du matériel | Très petite machine | Très grosse machine | Comment le système monte |
|---------------------------|---------------------|---------------------|--------------------------|
| Cœurs du processeur | un worker de frame : l'enregistrement tient en un bloc, en série, sans fil de plus ; la compilation tourne en bande `Deferred` entre deux images | cent workers : autant de blocs d'enregistrement que le travail en remplit ; une passe longue se coupe en unités (§3.13) | le nombre de blocs suit `PlanInput::participants` de l'ordonnanceur à chaque image, jamais un nombre écrit |
| Mémoire de la carte | carte intégrée de 2 Gio : le partage de mémoire des transitoires et la mémoire commune à toutes les sorties d'un appareil (§3.10) baissent le pic ; à la pression `critical` de `gpu.md`, les variantes gardées lâchent leurs tas (§3.9) | carte séparée de 48 Gio : rien ne change dans la règle ; la marge d'étendue peut être plus grande (réglage) | le budget se lit (`gpu.memory.budget_bytes`) ; un pic au-delà de `render_graph.memory.warn_permille` du budget est dit à la compilation |
| GPU à tuiles ou à mémoire immédiate | capacité `tile_based` lue : fusion, cibles sans mémoire | mémoire immédiate : pas de fusion, partage de tas seul | une capacité lue au démarrage, jamais un nom de machine (§3.18) |
| Files de la carte | une seule file : tout se replie sur `Main`, rien ne change pour l'appelant | file de calcul distincte et table mesurée gagnante : passes en asynchrone | `gpu.queue.compute` et la table de politique (§3.12) |
| Plusieurs GPU | un appareil, un graphe par sortie | un graphe par sortie **et par appareil** ; une sortie vit sur l'appareil de sa fenêtre ; aucune passe ne franchit deux appareils dans ce chantier (T-GPU-15, module éteint) : une contribution qui nomme une ressource d'un autre appareil est refusée par son nom (`render_graph.wrong_device`) | la mémoire commune et les tables sont par appareil |
| Écran à haute cadence | 60 Hz : coût par image négligeable | 480 Hz (période de 2 083 µs) : le coût par image du graphe immobile, 3 µs plus 30 ns par passe, vaut 9 µs pour 200 passes, soit 0,43 % de la période | aucun travail par image ne dépend de la cadence |

Aucun trait d'une machine n'est supposé : tout se lit au démarrage ou à l'ouverture de l'appareil.

### 3.5 Le graphe de l'image d'une sortie

Une **sortie** est ce que `present` dessine dans une fenêtre (ou hors écran) ; elle a un étage de
`frame.md` et un graphe de l'ordonnanceur. Ce design **fabrique ce graphe** à partir de la forme
compilée et des **crochets** que `present` lui donne (`OutputHooks`). Ordre, de la racine à la fin,
chaque nœud après le précédent sauf le nœud d'enregistrement, qui est parallèle :

| Rang | Nœud | Sorte | Écrit par | Ce qu'il fait |
|:---:|------|-------|-----------|---------------|
| 1 | tête de `present` (`OutputHooks::head`) | exclusif | `present` | `ImageInput::apply_settings()` d'abord (`frame.md` amendement 7 point 4), ce que `present` fait aujourd'hui à sa racine |
| 2 | `PlanImageTask` | exclusif | ce design | entre par la porte de l'image ; `claim_image_cases(region)` puis `reserve_frame_pools` (refus : `EndRun`, l'image est perdue, comptée, `gpu.pool_exhausted` dit) ; lit l'état des importations d'allocation propre ; calcule les empreintes et les versions (§3.13) ; décide, passe par passe, **enregistrer**, **reprendre la bande gardée** ou **sauter** ; ouvre la **bande de tête** de l'image (`begin_copy`, aucun accès déclaré), y prend par `upload` la tranche des **blocs de l'image** et y écrit ceux qui sont dus (§3.16) ; cette bande part la première ; remplit le plan du nœud suivant |
| 3 | `RecordPassesTask` | parallèle (`FrameTask`) | ce design | un bloc par unité à enregistrer (§3.13) ; chaque bloc ouvre un `PassRecorder` avec l'en-tête compilé de sa passe, pose les coupures compilées de sa frontière, appelle `PassRecord::record`, ferme, garde si la passe se garde ; écrit sa bande dans sa case d'un `BlockOutput` réservé |
| 4 | `GatherTapesTask` | exclusif | ce design | prend la liste de la case des bandes par `ImageTapesSlot::take_for_new_image` (premier nœud de l'image qui la touche, `gpu.md` amendement 48 ligne 2 (a)) ; y range, **dans l'ordre de soumission compilé**, les bandes enregistrées et les bandes gardées (`take_kept`, `push_kept` par rang) ; pose les attentes entre files (`ImageTapes::wait`) ; remet la liste dans sa case |
| 5 | `LendTapesTask` | exclusif | `gpu.md` | prête la liste à l'appareil |
| 6 | `NativeEncodeTask` | parallèle | `gpu.md` | encode par blocs équilibrés |
| 7 | nœud du verrou (`OutputHooks::before_submit`) | exclusif | `present` | relit l'entrée, réécrit le bloc de la caméra par `rewrite_before_submit` (`gpu.md` §3.20, P166) à l'adresse que lui donne `ImageBlocks` (§3.16) ; **juste avant** la soumission |
| 8 | `SubmitTask` | exclusif | `gpu.md` | soumet |
| 9 | `TakeBackTapesTask` | exclusif | `gpu.md` | reprend la liste, la vide, rend les bandes gardées à leurs rangs |
| 10 | nœud de l'avis (`OutputHooks::after_submit`) | exclusif | `present` | `ImageSubmitted` poussé au fil de présentation ; **juste après** la soumission et la reprise |

Les quatre nœuds de la carte (5, 6, 8, 9) sont **ceux de `gpu.md`**, construits par la porte de
l'image (`ImageAccess`) que `present` obtient à son point de service ; ce design les place, il n'en
écrit aucun. L'ordre 5 → 6 → 8 → 9 est celui de `gpu.md` amendement 47 ligne 4 (b) ; le verrou entre
6 et 8 et l'avis après 9 sont ceux de `presentation.md` §3.11 et §13.6. **Une seule image à la fois
par appareil** : la règle est tenue en amont par le groupe d'images de l'étage (`frame.md`
amendement 39 point 7, `presentation.md` amendement 23 ligne 4) ; ce graphe n'y ajoute rien.

**Pourquoi un seul nœud d'enregistrement parallèle et non un nœud par passe.** Le graphe de
l'ordonnanceur se compile hors de l'image ; un nœud par passe ferait un graphe de centaines de nœuds,
dont la plupart n'ont rien à faire à une image donnée (bande gardée, passe sautée), et chaque nœud
coûte une prise de compteur et un plan. Un seul nœud parallèle dont **le plan est le nombre d'unités
à réenregistrer à cette image** donne exactement le travail utile, découpé par l'ordonnanceur en
plages volées (`ordonnanceur.md` §3.7 point 3), avec un plan nul quand rien n'est à enregistrer (le
nœud finit sur place, sans file ni réveil). Les unités sont rangées par coût décroissant mesuré à
leur dernier enregistrement (le nombre de mots de leur bande), si bien que les plus longues partent
d'abord et que les blocs s'équilibrent sans indice écrit par l'auteur (contre les « 32 unités de
charge » figées du moteur étudié, §12 de la spec).

**Une passe en faute.** Une bande refusée (`gpu.tape_full`) ou un enregistrement qui rend une faute
(`RecordFault`) : la passe est **sautée avec sa fermeture** (§3.13 : les passes qui lisent ses
transitoires, de proche en proche) et comptée (`render_graph.pass_skipped`, raison `tape_full` ou
`record_fault`) ; une passe dont l'enregistrement est en faute n'est plus gardée et se réenregistre à
l'image suivante ; si la fermeture atteint l'image de sortie, l'image est perdue
(`ExclusiveOutcome::EndRun` au nœud 4, `present` garde l'image d'avant à l'écran) et comptée ;
jamais un plantage, jamais une image à moitié faite présentée.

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
    entreront dans le graphe : ses rectangles copiés (`editeur.md`, pas 1) arrivent par une importation
    versionnée ; l'éditeur monte sa version à chaque rectangle changé ; sans changement, les passes de
    l'interface sont sautées comme celles de la vue (§3.13). Aujourd'hui l'interface ne passe pas par
    le graphe : elle entre dans la composition du chemin `compose` (§3.17).
  - **Une importation dont le producteur disparaît** (l'image du processus du jeu lancé par « Jouer »,
    une surface partagée entre processus, T-EDI-1, `gpu.md` §3.19) : son possesseur passe la cellule de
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
RDG-F13). Ce qui échappe aux types — un indice lu par le shader dans un tampon de la carte — passe
par un **ensemble importé** déclaré en lecture (`reads_set`) ; et le contrôle des accès de `gpu.md`
§3.9, actif en production et après l'enregistrement parallèle, refuse toute commande qui nomme une
ressource non déclarée dans l'en-tête de sa bande (`undeclared_direct_access_is_skipped`). Le jeton
**est** la déclaration de liaison : liaison et information du graphe ne peuvent pas diverger (Q-11).

**Une déclaration non employée** (EX-14, RDG-F17). Deux voies, de force différente :

- **La preuve de la réflexion.** Quand `shaders-et-pipelines.md` donne la réflexion des pipelines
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
(`ordonnanceur.md` §4, `FrameTask`). Aucune borne de taille n'est nécessaire, aucun pointeur ne peut
pendre (Q-12) : c'est le compilateur Rust qui le garantit, non une règle d'auteur.

**Les pipelines d'une passe** (D6, C-3). Une passe déclare les pipelines qu'elle peut poser
(`PassDecl::pipeline(id)`). La forme compilée en tient la liste ; elle est donnée à
`shaders-et-pipelines.md` **au chargement** pour qu'ils soient préparés avant la fin du chargement
(demande S1, §13.6). Une recompilation du graphe ne crée **aucun** pipeline : elle ne fait que lire
leur état ; une passe dont un pipeline n'est pas prêt est sautée avec son groupe et comptée
(`gpu.pipeline_not_ready`), jamais une compilation en marche. Poser à l'enregistrement un pipeline non
déclaré est refusé par `PassContext` et compté (`undeclared_pipeline`).

**Les importations et les vies hors graphe** (Q-7). L'usage d'entrée d'une importation est l'usage
de son dernier utilisateur hors du graphe ; l'usage de sortie, celui de son prochain. Le graphe émet
les coupures entre eux et ses passes comme entre deux passes. **Le mode d'accès externe n'existe
pas** : un travail qui touche une ressource hors du graphe est une soumission de fond de `gpu.md`
(`submit_background`), avec son en-tête d'accès, vérifiée par le même contrôle.

### 3.7 Compiler hors de l'image, garder, remplacer en place (EX-2, Q-1, RDG-F1)

**Quand.** Le module tient, par sortie, l'**ensemble des contributions** et sa **clé de forme** :
l'empreinte (`t3dd_collections`, hachage de contenu) des déclarations, des capacités lues de
l'appareil, des réglages qui changent la forme (ordre, fusion, asynchrone, partage de mémoire,
débogage) et de la **capacité d'étendue** (§3.9). À son point de service, si une contribution est
arrivée ou si un réglage de forme a changé, il calcule la clé :

- clé égale à la forme en place : rien ;
- clé égale à une **variante gardée** (§3.9) : la variante est reprise sans compiler ;
- sinon : **une tâche de compilation** part en bande `Deferred` (`Scheduler::spawn_boxed`, hors
  image : `ordonnanceur.md` §3.5) ; elle alloue librement, elle ne touche ni le monde ni la carte ;
  sa sortie est une **forme compilée** (`CompiledRenderGraph`) et le `GraphSpec` de l'ordonnanceur,
  compilé par le compilateur que le tableau des sorties prête (`OutputBoard::graph_compiler`).

**Pendant ce temps**, l'image continue avec la forme en place : une compilation n'arrête jamais
l'image (D15). Au point de service où la tâche a fini, le module :

1. crée les objets de la carte que la forme demande (tas des transitoires s'ils doivent grandir,
   ressources placées, gardées par empreinte de description et de décalage par `gpu.md` §3.8 : une
   forme qui recompile la même chose ne recrée rien) ;
2. lie le graphe (`CompiledGraph::bind`), hors pas ;
3. le donne à `present`, qui le **remplace en place** dans son étage par une troisième sorte de
   demande au tableau des sorties (`OutputBoard::replace_graph`, demande F1 à `frame.md`, §13.6) :
   le conducteur échange le graphe au retour du lot de service, quand l'image de l'étage est rentrée,
   comme il fait ses ajouts (un échange de pointeur, `install_graph`) ;
4. garde l'ancienne forme comme variante (§3.9), sans ses tas si la mémoire est sous pression.

**Les bandes gardées ne survivent pas à un changement de forme** (F7). Une bande porte les poignées
des ressources placées, les coupures et l'en-tête de **sa** forme : à l'échange, les bandes gardées de
l'ancienne forme sont rendues par sa case des bandes (`ImageTapesSlot` de l'ancienne forme, lâchée avec
elle au retour de son dernier graphe ; `gpu.md` amendement 48 ligne 1) et la première image de la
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
   des intervalles, jamais comme des tableaux de la taille de la texture (contre RDG-F16) : une passe
   qui touche un niveau d'une texture de douze niveaux coûte un intervalle. Deux écritures non
   ordonnées marquées `concurrent` par l'auteur (deux passes qui écrivent des cases disjointes)
   n'ont pas d'arête entre elles et pas de coupure (CL-6), seulement s'il l'a dit.
3. **Élimination.** Les racines sont les passes qui écrivent une importation ou une exportation. Une
   passe dont aucun résultat n'atteint une racine est retirée ; **elle est dite**
   (`render_graph.pass_culled`, avec la ressource jamais lue), contre le retrait muet du moteur étudié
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
   - `declared` : l'ordre de déclaration, respecté tel quel (le comportement du moteur étudié, gardé
     comme repli et pour le débogage).
   **Les ancres** (`anchor_after`) fixent une passe après une autre sans arête de données, dans les
   deux ordres : c'est le « squelette d'ordre explicite » qu'un moteur livré garde (Ubisoft, *Anvil
   Rendering Architecture*, REAC 2025), sans passer tout le graphe en `declared`. **L'ordre de
   référence** : `declared` est celui contre lequel les essais comparent les images ; une image qui
   change avec l'ordre est une faute de déclaration (essai `memory_and_declared_orders_give_the_same_image`,
   au pixel près sur le backend de référence).
   L'ordonnancement est **déterministe** : la même entrée donne toujours le même ordre. Il est sûr :
   les dépendances sont complètes, puisque tout accès est déclaré (§3.6) et que tout accès non
   déclaré est refusé à la soumission par `gpu.md`. Coût : O(P log P + A) pour P passes et A usages,
   à la compilation seulement. Le banc compare en plus un troisième critère, le regroupement par sorte
   de commande (copie, dessin, calcul), que Godot 4.3 emploie avec un gain d'images qu'il n'attribue
   pas à ce seul critère (*Rendering acyclic graph*, 16 février 2024) : retenu seulement s'il gagne.
7. **Chaînes fusionnées** (§3.11), sur l'ordre trouvé.
8. **Vies.** Pour chaque transitoire : première et dernière passe dans l'ordre, par file ; pour une
   ressource qui touche la file asynchrone, la vie s'étend **jusqu'au point de synchronisation de la
   file principale qui suit son dernier usage** (§3.12), et non sur toute la région entre la
   bifurcation et la jonction (INV-8 du moteur étudié, plus large).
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

### 3.10 La mémoire des transitoires : placement compilé, partagé par appareil (EX-4, Q-4, Q-10, RDG-F3, RDG-F4, RDG-F5)

**Le placement** se fait à la compilation, par classe de tas que l'appareil exige (Direct3D 12 au
palier 1 : tampons, cibles, autres textures ; palier 2, Vulkan et Metal : une classe ; `gpu.md` §3.8).
Chaque transitoire a une taille et un alignement (lus par `gpu.md` : l'empreinte de sa description),
et un intervalle de vie (§3.8 étape 8). L'algorithme est le **placement « du plus gros au plus
petit »** sur les intervalles (Pisarchyk et Lee, *Efficient Memory Management for Deep Neural Net
Inference*, 2020 ; leur résumé annonce jusqu'à 11 % de mémoire en moins que l'état de l'art d'alors ;
l'article n'a pas été relu en entier, et rien ici ne suppose qu'il atteigne la borne basse) : les
ressources sont prises de la plus grosse à la plus petite ; chacune prend, parmi les trous alignés que
laissent les ressources déjà placées **dont la vie recoupe la sienne**, **le plus petit trou qui la
tient**, et sinon la place au-dessus de la plus haute. La taille du tas est le plus haut décalage
atteint ; la **borne basse** (la somme des tailles vivantes à la pire passe) est publiée à côté, avec
l'écart du placement à elle ; seuil proposé : **10 % au plus** sur les graphes du banc. Le banc mesure
aussi l'écart à l'optimum exact, calculé hors du moteur par un placeur exact (MiniMalloc, Google,
ASPLOS 2023, Apache-2.0 : un outil du banc, jamais une dépendance). Coût : O(R²) au pire pour R
transitoires, à la compilation seulement (R est de quelques centaines).

**Deux transitoires aliasées sur deux files.** Leurs vies sont disjointes dans l'ordre de leur file,
mais rien ne les ordonne entre files sans une attente : la règle des vies du §3.8 (étape 8) les étend
jusqu'au point de synchronisation de la file principale ; à défaut d'un tel point entre elles, le
placement **les sépare**. Essai `aliased_transients_on_two_queues_never_overlap_in_time` (le cas exact
corrigé dans un moteur ouvert, *Muyo*, PR 107).

**L'alias des historiques dans le temps** (C-11). Un historique à `n` couches (§3.6) n'a, à chaque
image, que deux couches vivantes sur une partie de l'image : la couche d'avant jusqu'à sa dernière
lecture, la couche courante depuis sa première écriture. Dans ces trous, le placement met d'autres
transitoires, et le placement **tourne d'une image à l'autre** avec la couche courante : la forme
compile `n` placements, un par rang de couche, et l'image prend celui de son rang (ses bandes gardées
sont tenues par rang, comme une importation variable, §6). Activision rapporte « plusieurs dizaines de
mégaoctets » gagnés ainsi, surtout aux très hautes définitions (*Task Graph Renderer at Activision*,
REAC 2023, matériel non dit) ; sur l'écran du mainteneur, de l'ordre de 4 112 × 2 658 pixels, un
historique en demi-précision à quatre canaux pèse 87 Mio par couche. L'API (`history`) est dans
`graphe-L1` ; les trous viennent au lot `graphe-historiques`.

**Les coupures d'alias.** Quand une ressource prend une plage qu'une autre a occupée, sa première
passe porte une coupure `Alias { before, after }` (§3.11) : barrière d'alias sous Direct3D 12,
barrière à disposition indéfinie sous Vulkan, barrière de file sous Metal 4 (ressources non suivies),
fence sous Metal 3 (`gpu.md` §3.9). Sous Metal, ce sont des **tas de placement**, que l'application
gère elle-même : Apple réserve la fonction qui rend une ressource « recouvrable » aux tas à allocation
automatique, renvoie aux tas de placement pour qui gère sa mémoire, et demande un événement ou une
barrière pour protéger les accès aux ressources aliasées (*makeAliasable()*, documentation Apple, page
lue en entier par l'étude du 2026-12-11) ; la sûreté vient donc entièrement de nos coupures.

**Ce qui vérifie un alias, et ce qui ne le vérifie pas** (F6). Le contrôle des alias de `gpu.md`
(`gpu.validate.aliases`) le vérifie **en essai**, pas dans le jeu livré : `gpu.md` P168 le dit, son
coût en production restant à mesurer (`bench/gpu-alias-controle`). En production, la sûreté d'un
alias repose sur la compilation : (1) chaque premier occupant d'une plage porte sa coupure `Alias`,
par construction, et la compilation refuse une forme où ce n'est pas le cas ; (2) le rejeu strict de
chaque forme compilée (§3.14) contre le modèle de Direct3D 12 et de Vulkan, en essai sur des graphes
tirés au hasard ; (3) la règle de première utilisation ci-dessous.

**La première utilisation d'une ressource aliasée l'initialise** (AMD, *RDNA Performance Guide*,
22 mars 2023 : une ressource placée doit être entièrement initialisée, par un effacement, un rejet ou
une copie, avant tout usage, sinon blocage ou corruption). La compilation exige que la première passe
d'un occupant de plage **écrive toute la ressource** : une cible avec l'action de chargement
« effacer » ou « ne rien garder », une copie entière, ou une écriture non ordonnée marquée
`full_write` ; sinon elle ajoute elle-même un `Discard` d'entrée (Vulkan : disposition indéfinie ;
Direct3D 12 : rejet ; Metal : action de chargement « ne rien garder ») si la première passe n'en lit
rien, et **refuse** la forme si la première passe lit le contenu (`render_graph.aliased_read_uninitialized`).
Essai `first_use_of_an_aliased_resource_initializes_it`.

**La mémoire commune à un appareil.** Le graphe d'une sortie **commence et finit sur la file
principale** (toute bifurcation part d'un point de la file principale de la même image et toute
jonction y revient avant la fin, §3.12). La file principale exécutant les soumissions dans l'ordre,
deux images d'un même appareil — deux images en vol d'une sortie, ou les images de deux sorties —
n'emploient jamais en même temps la mémoire de leurs transitoires, quand la première passe de chaque
occupant porte sa coupure d'alias depuis « tout ce qui précède ». Ce design tient donc **un seul
réservoir de transitoires par appareil** (`TransientArena`), dimensionné au plus grand pic des formes
compilées en place sur cet appareil, et non un par sortie ni un par image en vol. Avec l'éditeur ouvert
sur cinq fenêtres, la mémoire des transitoires est celle de la plus gourmande, non la somme
(§13.4 question 2).

**Son coût en temps de la carte, chiffré.** La coupure d'entrée de chaque premier occupant d'une
image attend « tout ce qui précède » sur la file : elle empêche la carte de commencer cette passe
pendant que la fin de l'image d'avant (ou de l'autre sortie) s'exécute encore. C'est le cas que
mesure l'étude *Blade* (Malyshau, juillet 2026) : entre 16 passes de calcul **indépendantes**, retirer
15 barrières inutiles baisse la durée de la carte de 29,3 % sur une RTX 5070 et de 32,3 % sur une
RX 7900 XT ; mais sur une carte intégrée (Radeon 780M), la durée **monte de 42,4 %** à 32 passes ; et
aucun effet n'est établi sur des passes dépendantes. Une barrière de plus entre deux images n'a donc
pas un coût connu d'avance : sur une carte séparée, jusqu'à de l'ordre de 30 % de la durée des
passes qu'elle sépare quand elles auraient pu se recouvrir ; sur une carte intégrée, possiblement un
gain. **Le banc tranche** : `bench/graphe-rendu` (scénario « réservoir ») compare un réservoir par
appareil à un réservoir **par image en vol** (sans coupure d'entrée entre deux images), temps de la
carte et pic de mémoire, sur la machine de mesure ; le réglage `render_graph.arena.scope` (`device`,
`image`) prend la forme qui gagne, par appareil, par la même table de politique que les coupures
(§3.11). Défaut : `device` (la mémoire d'abord), à confirmer par le banc (§13.4 question 2).

**Quand le réservoir change, les bandes gardées qui le nomment tombent.** Le réservoir change de
taille (une forme plus gourmande, `render_graph.memory.trim`, la pression `critical`) : ses ressources
placées sont refaites à leurs nouveaux décalages, donc avec de nouvelles poignées. Règle : chaque forme
tient la **génération du réservoir** sur laquelle elle a été placée ; au point de service qui installe
un réservoir neuf, toute forme de l'appareil est replacée (sans recompiler : ses intervalles et ses
décalages relatifs ne changent pas), sa génération montée, et ses bandes gardées rendues ; la première
image qui suit les réenregistre. L'ancien réservoir est retiré par `gpu.md` §3.12 après le compteur
des images qui l'emploient encore. Essai `arena_change_drops_the_kept_tapes_of_its_forms` (faute
posée : une bande gardée d'une génération passée soumise ; le contrôle des accès la refuse par une
poignée périmée et l'essai tombe).

**Ce qui n'est pas transitoire** : les importations, les ressources exportées, et celles qu'une passe
`keeps_output` écrit (elles doivent survivre à l'image) ; elles sont **gardées**, chacune à sa place
dans le tas des ressources gardées de la sortie, jamais partagées.

**Ni pool à verrou, ni recherche linéaire** (RDG-F3, RDG-F4) : il n'y a pas de pool de cibles. Un
objet de la carte placé est retrouvé par l'empreinte de sa description et de son décalage, dans une
table de hachage du module, hors de l'image ; à l'image, la forme ne fait que lire des poignées.

### 3.11 Coupures, chaînes fusionnées, GPU à tuiles (EX-12, Q-5, RDG-F6, RDG-F14, T-GPU-8, T-GPU-9)

**Où sont les coupures.** À la frontière de la passe qui lit ou écrit, du côté de celle qui attend
(`gpu.md` §3.9 et §13.6) : c'est aussi la place qui laisse le plus de travail se recouvrir entre les
deux passes. Pour chaque frontière, la compilation fusionne en **une** coupure `Stages` l'union des
étages et des accès que la passe doit attendre (une seule écriture par lot de coupures, `gpu.md`), et
ajoute :

- `Layout` pour chaque plage de texture qui change de disposition, **seulement** sous Direct3D 12 et
  Vulkan : sous Metal, la compilation n'en produit aucune (EX-12, RDG-F14 : on ne paie pas un état que
  l'API ignore) ;
- `Alias` à la première passe d'un occupant de plage (§3.10) ;
- `Handoff` et une attente de file quand la ressource change de file (§3.12) ;
- `Discard` à la dernière passe d'un transitoire, là où l'API en tire quelque chose (cible sans
  mémoire, rejet du contenu sous Direct3D 12, disposition indéfinie sous Vulkan) ; ailleurs rien.

Tout cela est calculé **une fois**, à la compilation, pour l'API de l'appareil ; à l'image,
l'enregistreur pose la liste compilée de sa frontière (`PassRecorder::cuts`), une écriture. Aucun suivi
d'état par ressource n'existe sur le chemin de l'image (T-GPU-9, R2). L'étude *Blade* (juillet 2026)
appuie ce choix avec réserve : elle compare une couche sans suivi à une couche qui suit chaque
ressource, mais écrit elle-même que l'écart de coût « ne peut pas être attribué au suivi seul » (la
validation, la forme des barrières et la machinerie des commandes diffèrent aussi) ; elle laisse au
moteur l'alias, l'usage entre files et les arêtes arbitraires, ce que ce design fait.

**Des coupures au plus juste, ou larges : une table mesurée par carte** (DEC-148). La même étude
montre que retirer les barrières inutiles gagne près d'un tiers sur deux cartes séparées et **perd
42,4 %** sur une carte intégrée AMD (chiffres ci-dessus, §3.10). Les coupures ne sont donc pas
présumées « au plus juste » partout. Le réglage `render_graph.cuts.mode` vaut `auto` : la **table de
politique** de l'appareil (`MeasuredPolicy`, la même que l'asynchrone et la fusion) dit, pour cette
carte, `precise` (les coupures au besoin, les étages de lecture du §3.6) ou `coarse` (une coupure
« tout avant tout » à chaque frontière de passe, comme la couche de *Blade*) ; la commande
`render_graph.cuts.measure` joue les deux sur la forme en place, en travail de fond, et écrit le
résultat ; une carte jamais mesurée prend `precise` (le cas que les deux cartes séparées et l'exemple
de Khronos donnent gagnant), et le statut dit « non mesuré ». La forme `coarse` reste juste par
construction ; elle ne change que le recouvrement.

**Sous Metal, le suivi du pilote coupé** (nos tas de placement ont des ressources non suivies) : la
même étude rapporte qu'une option qui coupe le suivi du pilote sous Metal a coûté cher aux passes
**dépendantes**. C'est un risque suivi (§13.2) : `bench/prep-gpu-barrieres` (B-GPU-2, `gpu.md`)
compare nos coupures au suivi du pilote Metal 3 sur une chaîne dépendante, avant que la table de
Metal ne soit remplie.

**Les barrières fractionnées** (début et fin séparés) ne sont pas employées : le contrat de `gpu.md`
n'en a pas, Metal ne les connaît pas, et la place des coupures du côté de la passe qui attend laisse
déjà travailler tout ce qui est entre les deux passes. Elles reviennent par amendement de `gpu.md` si
`bench/graphe-rendu` montre, sous Direct3D 12 ou Vulkan, un gain au-delà du bruit (§11).

**Les chaînes fusionnées** (T-GPU-8, MUST quand `tile_based` est lu ; `render_graph.fusion.mode`).
La fusion **n'est pas toujours gagnante** : Arm écrit qu'elle retarde le début du travail des
fragments, charge davantage les caches, peut couper l'élimination des tuiles vides, et que des
fabricants la coupent dans leurs pilotes pour d'anciennes puces (*Vulkan subpasses: the good, the bad
and the ugly*, 6 novembre 2025) ; Apple documente que la carte peut commencer les sommets d'une passe
pendant que les fragments de la précédente finissent, recouvrement qu'une fusion supprime. Elle passe
donc, elle aussi, par la **table de politique** de l'appareil : `fusion.mode = auto` fusionne sur une
carte à tuiles que la table ne dit pas perdante (B-GPU-4 la remplit sur la machine de mesure ;
`render_graph.fusion.measure` ailleurs). Sur l'ordre trouvé, des passes de rendu **voisines** forment
une chaîne quand :

- elles ont les mêmes cibles (couleurs, profondeur), la même étendue, le même nombre d'échantillons et
  de vues (« vues » au pluriel : une passe multivue pour un casque, T-XR-1, fusionne avec une passe
  du même nombre de vues) ;
- la chaîne tient dans le **budget de tuile** de l'appareil : un nombre de cibles et un nombre de
  bits par pixel au plus, lus de la carte quand l'API les donne (demande G3 à `gpu.md`, §13.6) ; pour
  ordre de grandeur, Arm donne sur Mali au plus 8 cibles et 128 bits par pixel (256 sur des puces
  récentes), un format plus gros doublant le nombre de tuiles (exemple Khronos *Subpasses*,
  Mali-G76) ; sans valeur lue, la règle prudente est celle de Vulkan : une seule cible multiéchantillon
  n'est relue que si l'appareil le dit ;
- toute lecture d'une cible d'une passe d'avant de la chaîne est une `local_read` (au même pixel) ;
- aucune n'écrit hors de ses cibles une ressource qu'une autre de la chaîne lit (une écriture non
  ordonnée lue plus loin coupe la chaîne, comme dans le moteur étudié) ;
- aucune attente ni transfert de file n'est nécessaire entre elles (§3.12) ;
- la capacité de l'appareil porte ce que la chaîne mêle (une passe à rayons et une passe à mesh ne
  partagent pas une passe de rendu sous Metal, `gpu.md` §3.18) ;
- **sous Vulkan**, la lecture locale du rendu dynamique est au cœur de Vulkan 1.4, mais le cœur
  n'exige que les ressources de stockage et les cibles de couleur à un échantillon ; la lecture d'une
  profondeur ou d'une cible multiéchantillon dépend de deux propriétés de l'appareil
  (`dynamicRenderingLocalReadDepthStencilAttachments`, `dynamicRenderingLocalReadMultisampledAttachments`,
  page de référence Khronos de `VK_KHR_dynamic_rendering_local_read`, lue le 2026-12-11), que la
  compilation lit ; et la lecture locale **ne garantit pas** la mémoire de tuile (« peut être gardée
  dans la mémoire de tuile ou dans des caches », Arm, *Framebuffer fetch in Vulkan*, 30 janvier 2024) :
  là où `VK_EXT_shader_tile_image` est offert, c'est lui qui est pris, parce qu'il la garantit ; sinon
  la lecture locale, sous la table de politique.

**Une phase de calcul dans la tuile** (Apple). Une chaîne peut contenir une phase `tile_dispatch`
(§3.6) : un shader de tuile, fonction de calcul qui s'exécute dans la passe de rendu et lit et écrit la
mémoire de tuile, avec un bloc d'image qui persiste entre les dessins et les lancements (Apple,
*Tailor your apps for Apple GPUs and tile-based deferred rendering*). C'est la voie de la **résolution
multiéchantillon sur mesure** dans la tuile (un meilleur filtre que la moyenne fixe, C-11), de
l'éclairage par tuile et de la transparence sans ordre, sans aller-retour avec la mémoire. Sous Vulkan
et Direct3D 12, il n'y a pas d'équivalent garanti : la phase devient une passe de calcul séparée
après la chaîne (même résultat, bande passante payée), dit par la table des chemins. Demande G4 à
`gpu.md` (une commande de phase de tuile dans la bande, réalisée sous Metal), lot `graphe-tuiles`.

Une chaîne devient **une passe de rendu à phases** (`RenderPassDesc` à phases, `next_phase`, `gpu.md`
§3.16) : la première passe ouvre la passe de rendu et porte les coupures d'entrée de toute la chaîne,
chaque passe suivante commence par `next_phase`, la dernière ferme et porte les coupures de sortie.
Une cible qui ne vit que dans la chaîne (aucune lecture ni exportation après elle) devient une **cible
transitoire** (`TextureUsage::TRANSIENT` : sans mémoire sous Metal, allouée paresseusement sous
Vulkan, rejetée en fin de passe sous Direct3D 12) et **sort du placement** : elle ne coûte aucun
octet. C'est là que se gagne la bande passante sur Apple (lecture et écriture de la tuile vers la
mémoire évitées, documentation Apple, *Tailor your apps for Apple GPUs and tile-based deferred
rendering* ; et *MTLStorageMode.memoryless* : « les ressources sans mémoire emploient la mémoire de
tuile, n'existent que le temps d'une passe », et la plupart des passes n'ont pas à garder leur
profondeur ni leurs cibles multiéchantillon, lu le 2026-12-11) et sous Vulkan par la voie ci-dessus.

**Fusion et asynchrone ne s'excluent pas** (Q-5, CL-4, RDG-F6). Le moteur étudié éteint l'asynchrone
dès que la fusion est active parce que ses barrières seraient déplacées au bord du bloc fusionné. Ici,
une attente ou un transfert vers une autre file **coupe la chaîne à cet endroit seulement** ; la
compilation, quand l'ordre `memory` est actif, regroupe d'abord les passes fusionnables avant les
points de synchronisation ; et si une passe asynchrone casse une chaîne qui gagnerait davantage
fusionnée, la table de politique (§3.12), mesurée, tranche paire par paire. Sous Metal, l'asynchrone
est replié par défaut (`gpu.md` §3.9, B-GPU-3) : la question ne se pose pas tant que B-GPU-3 n'a pas
montré de gain.

**Bande gardée d'une chaîne.** Une chaîne est une seule passe de rendu ; ses unités restent des
bandes séparées (une par passe), que l'encodage de `gpu.md` recoud par la suspension et la reprise de
la passe (`gpu.md` §3.10, « une passe de rendu découpée sur plusieurs bandes » ; Metal 4 le prévoit,
Apple, *Understanding the Metal 4 core API*) ; une passe inchangée de la chaîne garde sa bande.
**Réserve** : Activision écrit que couper ainsi une longue passe sur plusieurs tampons de commandes
« n'était pas viable » sur une carte à tuiles (une pénalité de performance, REAC 2023, matériel non
dit). B-GPU-4 mesure donc un scénario « longue passe coupée en 1, 2, 4, 8 bandes » sur la machine de
mesure ; la règle de coupe d'une passe `splittable` (§3.13) prend sur une carte à tuiles le nombre de
bandes que le banc montre sans perte (au besoin, une seule).

**Les passes de calcul et de copie voisines dans un seul encodeur, sous Metal 4.** Metal 4 réunit
calcul, copie et construction d'accélération dans un même encodeur (Apple, *Understanding the Metal 4
core API*). La compilation marque les suites de passes voisines de calcul et de copie, sur une même
file, sans phase de rendu entre elles, comme **un groupe d'encodeur** ; leurs coupures deviennent des
barrières internes à l'encodeur. L'en-tête de chaque bande porte ce marquage ; c'est `gpu.md` qui
encode (demande G5, §13.6). L'étude *Blade* rapporte, sous Metal sur une Apple M3, un coût processeur
de 68 à 85 µs pour 16 passes avec un encodeur par passe, sans isoler la part de l'encodeur : le gain
est un candidat de banc (`bench/gpu-enregistrement`), pris s'il gagne au-delà du bruit.

### 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, RDG-F12)

**Jamais présumé** (T-GPU-3, R3, B-GPU-3). Une passe marquée `async_candidate` part sur la file
`Compute` seulement si la **table de politique** de l'appareil (`MeasuredPolicy`, la même que pour les
coupures et la fusion, §3.11) le dit pour cette paire de passes et l'appareil lu ; la table est remplie **par mesure** : la commande `render_graph.async.measure` joue une paire de
passes ensemble et séparément sur l'appareil, en tâche de fond, et y écrit le gain ou la perte (au-delà
du bruit, DEC-103) ; une paire qui perd revient sur la file principale. `gpu.queue.compute` (`gpu.md`)
reste le maître : repliée, la file de calcul est la file principale, et le graphe compile **le même
ordre et les mêmes coupures** sans une ligne d'appelant changée (EX-13).

**Bifurcation et jonction.** Une passe asynchrone attend, sur la file de calcul, le point de la file
principale qui suit le dernier producteur de ce qu'elle lit (`ImageTapes::wait`) ; la première passe
principale qui lit ce qu'elle produit attend le point de la file de calcul qui suit ce dernier
producteur. Les ressources qui changent de file portent un `Handoff` (transfert de propriété de famille
sous Vulkan en mode exclusif, disposition commune sous Direct3D 12, rien de plus sous Metal que
l'attente, `gpu.md` §3.9). **Le graphe finit joint** : la dernière passe de l'image est sur la file
principale et attend toute file qui a travaillé (§3.10).

**Vies.** Une ressource qui touche la file asynchrone vit, pour le placement, jusqu'au point de
synchronisation de la file principale qui suit son dernier usage (§3.8 étape 8) ; c'est plus serré
que l'extension à toute la région entre bifurcation et jonction, et toujours sûr : au-delà de ce point,
plus rien sur aucune file ne peut toucher sa plage sans l'avoir attendu.

**Le réordonnancement** (Q-8) fait le recouvrement : l'ordre `memory` avance au plus tôt une passe
asynchrone et recule ses consommatrices au plus tard ; l'auteur n'a pas à déplacer ses déclarations ni
à poser une dépendance artificielle (contre RDG-F12). Les passes asynchrones restent courtes devant
celles qu'elles recouvrent, pour ne jamais faire attendre la file principale (NVIDIA, *Advanced API
Performance: Async Compute and Overlap*) : la mesure d'une paire le voit.

**Pas de recouvrement d'une image à l'autre** (un écart voulu, §13.1). NVIDIA cite le recouvrement
du post-traitement de l'image N avec le début de l'image N+1 comme un gain possible fort, quand on peut
présenter depuis la file de calcul. Ce design l'écarte : le graphe finit joint, parce que la mémoire
commune d'un appareil (§3.10) et la reprise des bandes par image (`gpu.md` amendement 47) en dépendent.
Sous Metal, l'asynchrone est replié de toute façon (B-GPU-3). Le gain perdu n'est pas chiffré ; la
question se rouvre si B-GPU-3, ou une machine de mesure à file de calcul réelle, montre un gain.

