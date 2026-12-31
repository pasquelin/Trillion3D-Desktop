# gpu — Frontières non Rust … Les `unsafe` de structure (l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), lignes 25 à 27) (partie 3/3)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### Les `unsafe` de structure (l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), lignes 25 à 27)

L'audit des appels natifs ne couvre pas tout l'`unsafe` d'une crate-frontière. Il en reste deux
sortes, que l'auteur de `metal-pont-L1` a relevées : **ranger les objets natifs dans une table lue
par plusieurs fils**, et **les marques `Send` et `Sync`** de types que leurs liaisons ne marquent
pas. Chacune a été cherchée sans `unsafe` d'abord (DEC-083).

**La table : la recherche, le 2026-11-27** (fiches docs.rs et crates.io ; requêtes sans nom de
projet).

| Piste | Ce qu'elle garantit | Ce qu'une lecture coûte | Pourquoi elle est retenue ou écartée |
|-------|---------------------|-------------------------|--------------------------------------|
| `arc-swap` 1.9.5 (MIT OR Apache-2.0), https://docs.rs/arc-swap/latest/arc_swap/ et sa page des performances | une case qui tient un `Arc`, remplaçable sans verrou ; lectures « toujours sans verrou, le plus souvent sans attente » | dans le cas courant, un emprunt sans toucher au compteur de références partagé ; au-delà d'un nombre d'emprunts simultanés par fil, une copie de l'`Arc` (le compteur) | **retenue** pour Metal et Direct3D 12 : ranger, lire, retirer, reprendre la case, tout par une API sûre ; la génération et l'époque restent les nôtres |
| `sharded-slab` 0.1.7 (MIT), https://docs.rs/sharded-slab/latest/sharded_slab/ | une table concurrente à générations dans les clés | une entrée tenue pendant la lecture (le mécanisme n'est pas décrit sur la page lue) | écartée : elle refait ce que nos générations et nos époques font déjà ; le coût d'une lecture et la règle de retrait ne sont pas établis par la page lue |
| `boxcar` (fiche non ouverte aujourd'hui : ce qui suit est sa description courante, non vérifiée) | un vecteur concurrent où l'on ajoute | une lecture | écartée : on n'y retire rien ; une case ne serait jamais reprise |
| `crossbeam-epoch` (MIT OR Apache-2.0), https://docs.rs/crossbeam-epoch/latest/crossbeam_epoch/struct.Shared.html | des pointeurs atomiques à récupération par époques | une entrée dans l'époque, puis la lecture | écartée : lire l'objet (`Shared::deref`, `Shared::as_ref`) est `unsafe fn` (fiche lue) ; l'`unsafe` resterait chez nous |
| `once_cell` et `std::sync::OnceLock` (documentation de la bibliothèque standard : vider la case demande `&mut`) | une case écrite une fois | une lecture « acquire » | écartée : une case ne se vide qu'avec un accès exclusif ; on ne peut pas la reprendre sous des lecteurs |
| `papaya`, table de hachage concurrente (fiche non ouverte aujourd'hui : licence et coût non vérifiés) | lectures sans verrou, avec garde | un hachage et une garde par lecture | écartée : plus coûteuse qu'une case d'un tableau, pour rien de plus |
| `std::sync::RwLock`, `Mutex` | sûrs | un verrou | écartés : aucun verrou sur le chemin d'une image (règle du projet) |

Pour Vulkan, rien n'est à chercher : une poignée est une valeur, rangée dans un `AtomicU64`.

**Les marques `Send` et `Sync` : ce que disent les sources.**
- **Le guide de programmation de Metal** (archive d'Apple, « Command Organization and Execution
  Model », lu le 2026-11-27) :
  - « en général, les files de commandes sont sûres entre fils » ;
  - « un seul fil du processeur peut accéder à un command buffer à la fois » ;
  - « un seul encodeur peut être actif » sur un command buffer, sauf l'encodeur parallèle.
- **Les ensembles de résidence** : « leurs méthodes ne sont pas sûres entre fils » (A13).
- **Les ressources, les tas, les allocateurs de commandes de Metal 4, la couche d'affichage** :
  aucune page lue ne dit leur règle. C'est **non vérifié**, et chaque ligne ci-dessous dit son
  lot.
- **Relu le 2026-11-27 (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 17)**, fiches d'Apple : `MTLResource`, `MTLBuffer`,
  `MTLHeap`, `MTL4CommandAllocator` et `MTL4ArgumentTable` ne disent rien des fils, et aucun
  n'est déclaré `Sendable` dans l'interface Swift d'Apple ; `MTLCommandQueue`,
  `MTL4CommandQueue` et `MTLFence` le sont, et `CAMetalLayer` aussi ; `NSView` et `UIView` sont
  déclarés `@MainActor` (le fil principal), `CAMetalLayer` ne l'est pas ; `CAMetalDrawable` ne
  dit rien. Une recherche (forums des développeurs d'Apple compris) ne trouve aucune table des
  règles de fils par classe. L'allocateur de Metal 4 ne se remet à zéro que quand ses command
  buffers sont finis (fiche `reset()`), et Metal 4 permet d'encoder chaque command buffer sur
  son propre fil et de valider depuis n'importe quel fil (*Understanding the Metal 4 core
  API*). Ce qui reste non vérifié est dit ligne par ligne (P171, P174, P177, P179).
- **`block2` 0.6.2** : « les blocs sûrs entre fils ne sont pas encore représentables », et
  `RcBlock` n'est ni `Send` ni `Sync` (docs.rs, lu).
- **Les types que `objc2-metal` 0.3.2 marque déjà**, d'après le relevé de l'auteur de
  `metal-pont-L1` : l'appareil, les files, les événements partagés et l'écouteur. À revérifier
  dans la fiche de chaque type par ce lot.

**Les marques posées, une ligne d'audit chacune** (P171 à P179). Chaque `unsafe impl` est sur un
type enveloppe à nous, le plus petit possible, avec son `// SAFETY:`. Essais : ceux de la table
(`native_table_concurrent_create_encode_release`) sous le sanitiseur de fils de la plateforme
quand l'outil le permet, et un modèle d'entrelacements (`loom`, ou l'équivalent que le lot
choisit) des époques et des cases.

| Type enveloppé | Marque | Ce qui tient la règle dans notre code |
|----------------|--------|---------------------------------------|
| ressources et objets de création rangés dans la table (tampons, textures, échantillonneurs, pipelines, états de profondeur et de gabarit, fences de Metal 3, structures d'accélération, tampons de commandes indirectes, bibliothèques ; pour `metal-pont-L2` : tas de compteurs, compilateur de Metal 4, archives), **et les tampons et textures que la frontière tient hors de la table** sous la même enveloppe (le tampon de la table de liaison, l'anneau des cases de lecture, la texture neutre, les vues de texture, depuis l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive), le tampon que tient un anneau d'envoi, et, depuis les retouches de l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive) (ligne 19), le tampon neutre) : par lot, la liste de P171 | `Send` et `Sync` (P171) | depuis les workers, rien que des messages qui ne changent pas l'objet (le passer en argument, lire son adresse ou sa longueur). **Un message qui le change part seulement quand l'objet n'est pas partagé**, et le type le prouve : avant sa publication, par `Arc::get_mut` sur l'`Arc` neuf (l'étiquette se pose dans la description de création) ; après son retrait, par `Arc::try_unwrap`. Après la publication, un tel message est refusé par son nom (`gpu.object_shared`) tant que la règle d'Apple n'est pas lue |
| tas (`HeapCreator`) | `Send` seul (P172) | **un seul fil à la fois, par passage de main**. Le tas n'est pas dans la table : aucun worker ne le nomme en encodant, puisque la résidence se pose par ensemble (plancher d'Apple, DEC-241). Créé sur un worker de service, il passe au point de service, qui l'ajoute à l'ensemble de résidence ; il passe ensuite à son seul `HeapCreator`, qui y crée les ressources placées (`&mut`) ; il revient au point de service pour son retrait. Chaque passage est un déplacement (`Send`) : deux fils ne le tiennent jamais en même temps |
| lot natif (command buffer de Metal 4 et de Metal 3, ses encodeurs, ses descripteurs de passe et d'attache, et le command buffer d'attente de Metal 3) | `Send` seul (P173) | possession : un lot appartient à un worker, puis passe à `SubmitTask`, puis, lâché sans être rendu, à la boîte de retour de sa réserve (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 32) (règle du guide : un fil à la fois) |
| allocateur de commandes de Metal 4 | `Send` seul (P174) | `WorkerLocal` et réservoirs : un fil à la fois, par possession |
| ensemble de résidence | `Send` seul (P175) | changé seulement par `service`, à appelant unique (A13 : non sûr entre fils) |
| bloc de notification (`RcBlock`) | `Send` seul (P176) | **le fil de veille le possède seul** : il le reçoit à l'ouverture, arme lui-même les notifications (`SubmitTask` lui passe les valeurs par `arm_wake`, §3.11), et le détruit après l'arrêt de l'écouteur et la dernière notification. Rien ne le partage par référence entre fils, donc `Sync` n'est pas demandé ; la fermeture est bornée `Send + Sync + 'static` à sa construction, parce que Metal l'appelle sur la file de distribution de l'écouteur |
| couche d'affichage et images de la couche | `Send` seul (P177) | la surface n'est pas `Sync` ; les appels de la couche sur le fil principal par le marqueur (P154), le reste sur le fil de présentation ; la couche est déclarée `Sendable` par Apple (lu), l'image à présenter n'a pas de règle écrite |
| tables d'arguments de Metal 4 | `Send` seul (P179) | une table par genre d'encodeur et par worker, dans `WorkerLocal` : un fil à la fois, par possession ; règle d'Apple non écrite dans la fiche (lue) ; lot `metal-pont-L2`, qui crée les tables *(précisé le 2026-12-02, l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 218 ; écrit par l'architecte, validé par DEC-233 après sa conformité : une réalisation n'a pas d'accès à l'ordonnanceur ; ces tables suivent la règle des réserves d'image, par part, et se reprennent à l'amendement qui tranche la question laissée à `metal-L1`)* |
| Direct3D 12 : interfaces de `windows` que la crate ne marquerait pas | selon la même règle : ressources et pipelines `Send` et `Sync` ; listes et allocateurs `Send` seul (P178) | même discipline ; les marques de `windows` : non vérifiées, lot `d3d12-pont-L1` |

**La voie sans aucune marque, écartée par écrit** : garder tout objet Metal sur un seul fil, et
lui envoyer l'encodage par messages. L'encodage sur tous les cœurs (§3.10) disparaîtrait : une
image se traduirait en série, sur un fil, ce qui est le défaut que ce design corrige (RHI-R3). Et
il resterait de toute façon une marque `Send` pour passer les lots à la soumission.

**Le contrôle du lien d'affichage, sans marque** (l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 1 ; §3.20 demande 2).
`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` demande un contrôle `Send + Sync` qui tient le lien pendant que la surface est
sur un autre fil. Une marque posée par nous n'est pas prise : **la recherche, le 2026-11-28**
(fiches d'Apple et de docs.rs ; requêtes sans nom de projet) :

| Piste | Ce qu'elle garantit | Pourquoi elle est retenue ou écartée |
|-------|---------------------|--------------------------------------|
| le contrôle tient le lien (`Retained<CAMetalDisplayLink>`) et porte `unsafe impl Send` et `Sync` | le lien sur tout fil | écartée : `objc2-quartz-core` 0.3.2 marque `CAMetalDisplayLink` ni `Send` ni `Sync` (https://docs.rs/objc2-quartz-core/latest/objc2_quartz_core/struct.CAMetalDisplayLink.html, lue), et Apple ne déclare la classe ni `Sendable` ni `@MainActor` (fiche `CAMetalDisplayLink`, lue) : la marque ne reposerait sur aucune règle écrite |
| `MainThreadBound<T>` de `dispatch2` 0.3.1 (Zlib OR Apache-2.0 OR MIT), https://docs.rs/dispatch2/latest/dispatch2/struct.MainThreadBound.html | une enveloppe `Send + Sync` dont la valeur ne s'atteint qu'avec un `MainThreadMarker` ; l'`unsafe` est dans la bibliothèque | écartée : à sa destruction, « la valeur est envoyée à la boucle du fil principal et détruite là », ce qui « peut mener à des blocages si la boucle principale ne tourne pas » (fiche lue) : une destruction pourrait bloquer le fil qui la fait ; et une dépendance de plus (absente du `Cargo.lock` de la branche du lot, lu) |
| le contrôle n'existe que sur le fil principal et tient le lien, sans marque | le lien sur le fil principal | écartée : le lien finirait avec le contrôle, pas avec la surface, que le contrôle ne voit pas ; la surface ne pourrait pas le finir |
| **le contrôle tient le rang et la génération d'une entrée d'une table du fil principal** (`thread_local!` de la bibliothèque standard, https://doc.rust-lang.org/std/thread/struct.LocalKey.html, lue : la valeur d'un fil « ne peut pas survivre au fil courant ni sortir de la fermeture » ; `with_borrow_mut` depuis Rust 1.73) | `Send` et `Sync` par ses deux entiers ; le lien n'est atteint que sur le fil principal, après `MainThreadMarker::new()` | **retenue** : aucun `unsafe`, aucune dépendance ; la surface et le contrôle nomment la même entrée, et la destruction de la surface la finit |

Le délégué du lien est une classe à nous, réservée au fil principal : il n'a besoin d'aucune
marque `Send` ou `Sync`, puisqu'il ne quitte jamais ce fil. La vue fille d'AppKit est tenue par la
même table, sans marque (§3.20 demande 1, « qui tient la vue fille »).

**Le délégué du lien d'affichage : la recherche d'une voie sans `unsafe`, le 2026-11-28**
(l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive), ligne 6 ; fiches d'Apple et de docs.rs, `Cargo.lock` de la branche du lot ;
requêtes sans nom de projet). Déclarer une classe Objective-C en Rust par `define_class!`
d'`objc2` 0.6.5 demande des marqueurs `unsafe` (« utiliser cette macro demande d'écrire beaucoup
de marqueurs `unsafe` », https://docs.rs/objc2/0.6.5/objc2/macro.define_class.html, lue). Les
pistes pour être rappelé à chaque image sans en déclarer une :

| Piste | Ce qu'elle offre | Verdict et raison |
|-------|------------------|-------------------|
| un rappel par bloc offert par `CAMetalDisplayLink` | — | **n'existe pas** : la classe ne livre que par son délégué, `metalDisplayLink(_:needsUpdate:)`, méthode « requise » du protocole, et n'a aucune méthode à bloc (fiche `CAMetalDisplayLink` et ses sujets, lus) |
| un rappel par image offert par `CAMetalLayer` | — | **n'existe pas** dans `objc2-quartz-core` 0.3.2 (fiche docs.rs de `CAMetalLayer`, lue en partie : `nextDrawable` y est sûr, aucun rappel par image n'y est vu ; la fin de la page n'est pas lue) ; l'image s'y prend par `nextDrawable`, qui attend |
| `CADisplayLink`, cible et sélecteur (sous macOS par `NSView.displayLink(target:selector:)`, nommé par Apple comme remplaçant, fiche `CVDisplayLinkSetOutputHandler` lue) | un rappel par rafraîchissement | **prise le 2026-12-29 (demande 182)**, à la place du lien de Metal : la même déclaration de classe, sans protocole ; le lien ne donne ni l'image ni la latence, et c'est le gain : `nextDrawable` reste permis (§3.20, demande 2). Écartée avant pour cette même raison |
| `CVDisplayLink` et son rappel par bloc (`CVDisplayLinkSetOutputHandler`) | un rappel sur un fil à lui | écartée : **déprécié dans macOS 15.0**, le plancher du moteur (fiche lue : « macOS 10.4–15.0 », remplacé par `displayLink(target:selector:)`), absent d'iOS (non vérifié), et sa liaison (`objc2-core-video`) n'est pas dans le `Cargo.lock` de la branche |
| une crate déjà dans le `Cargo.lock` de la branche qui offre ce délégué de façon sûre | — | **aucune** : le fichier ne compte que `objc2`, `block2`, `objc2-encode`, `objc2-foundation`, `objc2-core-foundation`, `objc2-io-kit` et `objc2-metal` (lu) ; `objc2-quartz-core` 0.3.2 déclare le protocole `pub unsafe trait CAMetalDisplayLinkDelegate` (fiche docs.rs, lue) : le réaliser reste `unsafe` |
| se passer du lien : cadencer par `nextDrawable`, la présentation à une heure et les heures de présentation (§3.20, « sans lien ») | les mêmes images, sans délégué | écartée comme voie principale : le système ne donne plus l'heure visée de l'image ni l'heure d'affichage estimée, ni l'appel « au bon moment » selon la plage de cadences et la latence voulues (fiche `CAMetalDisplayLink` : « le système fait de son mieux pour appeler aux moments appropriés », d'après `preferredFrameRateRange` et `preferredFrameLatency`, lue) ; le moteur devrait deviner la phase de l'écran sur les heures passées, d'où plus de latence (une marge prise sur une estimation) et moins de régularité sur un écran à fréquence variable, où la couche seule n'offre aucun réglage lu de la plage de cadences ; `nextDrawable` attend jusqu'à une seconde quand les images sont prises (P177). Elle reste le **repli** déjà écrit au §3.20 |

**Aucune voie sans `unsafe` ne tient les objectifs du design** (le rythme donné par le système,
la régularité de C-6 et la latence de C-7, DEC-069) : le délégué est déclaré par
`define_class!`, avec **le plus petit `unsafe` possible**, cinq marqueurs, un `// SAFETY:` chacun,
chacun avec sa ligne d'audit (P186 à P189 ; sa durée de vie face au lien est P156) :
1. `#[unsafe(super(NSObject))]` : la classe mère (P186) ;
2. l'initialisation de la classe mère, `msg_send![super(this), init]`, seule méthode héritée qu'on
   appelle (les ivars posées avant, comme la fiche le demande quand on emploie `init`) (P186) ;
3. `unsafe impl NSObjectProtocol` (sans méthode, comme l'exemple de la fiche) et
4. `unsafe impl CAMetalDisplayLinkDelegate` : les protocoles (P187) ;
5. `#[unsafe(method(metalDisplayLink:needsUpdate:))]` : la signature de la seule méthode (P188).

**Le dossier du 2026-12-29 (demande 182).** Le lien est `CADisplayLink`, et la classe est la cible du lien.
- **Ce qui part** : le marqueur 4 (`CAMetalDisplayLinkDelegate`), avec le lien de Metal.
- **Ce qui change** : le marqueur 5 devient `#[unsafe(method(displayRefreshes:))]`, un objet reçu (P188).
- **Ce qui vient** : un appel, `displayLinkWithTarget:selector:` de la vue, ou de la classe sous iOS (P226).
- **La voie sûre cherchée** : `objc2-app-kit` et `objc2-quartz-core` 0.3.2 marquent les deux constructeurs
  `unsafe` (sources lues le 2026-12-29), car la cible doit répondre au sélecteur. Aucun rappel par bloc
  n'existe. `CVDisplayLink` est déprécié. Aucune crate du dépôt n'offre ce lien de façon sûre.
- **Le compte** : cinq marqueurs avant, quatre marqueurs et un appel après.

La classe est `MainThreadOnly`, sans `Drop` (aucune des règles de `Drop` de la fiche ne s'applique),
sans méthode de la classe mère redéfinie, sous le nom par défaut de la macro (module, type et
version de la crate : unique dans le processus, comme la fiche le demande). Ses ivars ne sont que
des valeurs `Sync` : le drapeau « fini » (atomique partagé), le puits (une `ArrayQueue` d'une
place dans un `Arc`, depuis l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 1 ; avant, l'envoi d'un canal borné), le compte
des images remplacées (`link_replaced`, atomique) et, depuis l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive), la poignée du fil de présentation
à réveiller (`std::thread::Thread`, reçue par `DisplayLinkSink`). Le corps de la méthode (§3.20, « le délégué ») n'écrit que
dans le puits, puis réveille le fil de présentation : aucune allocation, aucun verrou, aucun
accès à la table (P189).

**Le rendu en deux temps, sans relevé par case** (choix de l'auteur de `metal-pont-L1`, jugé
exact ; l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), ligne 27). Au §3.12 point 6, au lieu de garder dans chaque case les valeurs
soumises de chaque file au moment du nul (objets × files × huit octets), la frontière note
l'époque `n` lue juste après l'écriture du nul. Elle accepte le rendu quand `K ≥ n`. C'est exact :
- un lot soumis avant l'écriture du nul a ouvert son jeton avant elle, donc dans une époque
  `e ≤ n` ;
- sa valeur est dans le relevé fait à la clôture de `e` ;
- `K ≥ n ≥ e` dit que la carte l'a atteinte.

C'est la même garantie que le relevé par case. Un lot qui n'est pas ordonné avant l'écriture ne
lirait la case que par un indice périmé, ce qui est la classe « ce que fait la carte » (P16) :
inchangé. Coût : aucune mémoire par case ; le rendu peut attendre jusqu'à deux points de service
de plus, hors image.

