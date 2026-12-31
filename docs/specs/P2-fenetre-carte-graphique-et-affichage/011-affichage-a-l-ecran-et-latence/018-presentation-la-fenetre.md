# presentation — 3.7 La fenêtre … 3.8 Les écrans
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### 3.7 La fenêtre

**Une fenêtre se demande, le fil principal la crée.** `window.create` (une commande, sur le fil
qui sert la commande) écrit une demande dans la file des demandes (`window.request_capacity`
places, la file bornée sans verrou à plusieurs écrivains de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `BoundedQueue`) et réveille
la boucle (le réveil de winit, `EventLoopProxy`, une fois par lot de demandes, hors de
l'image). Le fil principal la crée au tour suivant, avec l'`ActiveEventLoop` de winit, réserve
sa case dans la table des fenêtres (`window.max` cases, réservées au démarrage), et répond.

**Ce qui garde la fenêtre native en vie.** La fenêtre de winit est tenue par **deux** porteurs
au plus : le fil principal, qui seul l'appelle, et la surface de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, qui ne fait qu'en
lire les poignées pendant ses appels (`raw-window-handle` 0.6). Le porteur partagé
(`WindowKeepAlive`, qui réalise `SurfaceWindow` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §4) est une **possession partagée
d'infrastructure**, hors des données de jeu (`07-conventions-rust.md` vise les données de jeu ;
une par fenêtre, prise hors d'une image, visible par `window.list`). La destruction native
arrive quand le dernier porteur lâche : la règle ci-dessous fait que c'est **toujours le fil
principal**, qui n'appelle la destruction qu'après avoir reçu la confirmation que la surface est
détruite. Sous macOS, une destruction lancée d'un autre fil bloquerait ce fil (W4) : elle
n'arrive donc jamais ailleurs.

**Le cycle de vie d'une fenêtre.** Une table, chaque état avec sa sortie et ce qui la fait :

| État | On y entre par | Porteurs de la fenêtre native | On en sort par, et ce qui la fait |
|------|----------------|:-----------------------------:|-----------------------------------|
| demandée | `window.create` (anneau des demandes) | 0 | créée par le fil principal → ouverte ; refus (table pleine `window.table_full`, écran absent, système) → la commande rend l'erreur, la case n'est pas prise |
| ouverte | création réussie : case prise, génération posée, événement `window.created` ; ou surface rendue par une fin qui garde la fenêtre (ligne suivante) | 1 (fil principal) | `present` allumé pour elle (premier allumage, rallumage après une perte de la carte, rechargement, `module.enable present`) → demande de surface au fil de présentation → avec surface ; `window.destroy` → fermée directement (aucune surface à rendre) |
| avec surface | `GpuSurface` créée et remise au fil de présentation | 2 | retrait par le système (Android en arrière-plan) → surface retirée ; **`present` arrêté pour elle, la fenêtre gardée** (perte de la carte et `gpu.lost.policy = reopen`, arrêt ou rechargement du module `present`, fin du fil de présentation sur une erreur ou une panique) → surface détruite par le chemin du §3.6 (sous Apple, prêtée sans retour et détruite sur le fil principal), porteur de la surface lâché → ouverte ; `window.destroy`, `CloseRequested` avec la politique `stop`, arrêt du module **`window`** ou du moteur → en fermeture |
| surface retirée | `suspended` de winit (Android) : la poignée de main ci-dessous | 1 | `resumed` → demande de surface → avec surface ; `window.destroy` → fermée |
| en fermeture | demande de destruction de la surface envoyée au fil de présentation (sous Apple : le fil de présentation prête la surface au fil principal sans la reprendre, et le fil principal la détruit lui-même, §3.6) | 2 puis 1 | confirmation reçue (surface détruite, son porteur lâché) → fermée |
| fermée | le fil principal lâche son porteur : la fenêtre native est détruite **sur le fil principal** | 0 | la case est rendue, génération augmentée ; événement `window.destroyed` ; une poignée ancienne est refusée (`window.stale_handle`) |

Les états « cachée », « réduite », « agrandie », « occultée », « sans focus » sont des
**drapeaux** d'une fenêtre ouverte ou avec surface, pas des états : ils changent le rythme
(§3.12) et les entrées (§3.9), jamais la vie de la fenêtre. Ceux qui se demandent se demandent
par `window.set` (§9) : `visible` (montrer, cacher), `minimized` (réduire, rendre), `maximized`
(agrandir, rendre), `focus` (demander le premier plan ; le système peut le refuser, et le résultat
le dit), `attention` (demander l'attention du joueur sans prendre le focus). Chacun passe par la
file des demandes et s'applique sur le fil principal (winit : `set_visible`, `set_minimized`,
`set_maximized`, `focus_window`, `request_user_attention`, sûrs) ; ce que le système a fait
réellement revient par les avis de la fenêtre et se lit par `window.get`. Une fenêtre cachée ou
réduite n'a aucune image due (`present.occluded_policy`).

**Hors de vue** (`occluded` de `window.get`) a une seule règle : le système le dit, ou la fenêtre est
réduite, ou elle n'est pas montrée. Une commande qui cache ou réduit la fenêtre l'écrit donc tout de
suite, sans attendre un avis du système ; une commande qui la rend le lève et demande une image. Un
avis du système qui dit la fenêtre rendue de sa réduction lève aussi la réduction. Wayland ne dit ni
la réduction ni sa fin, et X11 peut dire la fin en retard : une fenêtre qui prend le focus n'est donc
plus réduite, sauf si le système la dit encore réduite. Une fenêtre que le système dit de nouveau en
vue n'est pas réduite, même s'il la dit encore réduite pendant son retour. Wayland ne cache aucune fenêtre montrée : celle qu'une commande cache reste à l'écran, `window.get` la dit montrée, et elle
continue de dessiner.

**Une fenêtre déjà couverte peut être réduite.** macOS dit seulement un
changement de vue. Le 2026-12-29, sur la machine de GitHub et sur un Mac, l'animation de la réduction a remis un instant la
fenêtre en vue, et macOS l'a dit. Rien ne le garantit : si la fenêtre reste hors de vue, aucun avis ne vient. À
chaque passage de la boucle, le moteur lit donc l'état réduit de chaque fenêtre ; cette lecture ne coûte aucune
attente. Il demande aussi si la fenêtre est hors de vue avant de la dire réduite, car une fenêtre qui s'ouvre peut
encore se dire réduite. Sous X11, le gestionnaire écrit l'état (`_NET_WM_STATE_HIDDEN`), et le moteur l'attend sans
le demander. Dans les deux cas, la boucle le dit par `PlatformEvent::Minimized`, à l'éditeur comme au jeu
(demande 256 et demande 368).

**Agrandie** (`maximized` de `window.get`) suit le système, pas la dernière commande. La personne, le
gestionnaire de fenêtres ou une commande peut agrandir la fenêtre : le moteur lit l'état à chaque
changement de taille, et à la fin d'un déplacement qui la rend. Sous X11, le gestionnaire écrit cet état
après la taille : le moteur attend donc son avis (`_NET_WM_STATE`). Une fenêtre en plein écran garde l'état
qu'elle avait. Sous macOS, une fenêtre sans cadre ou de taille fixe garde le dernier état demandé.

**Une image redemandée par le système.** Le système peut demander de redessiner une fenêtre qui n'a pas
changé (X11 sans compositeur, une fenêtre découverte). La boucle le dit au fil de présentation
(`WindowNotice::Exposed`), qui demande une image, même au repos.

**L'état de départ est lu, pas attendu.** Le système ne dit que les changements. Une fenêtre faite alors
que l'écran est verrouillé, ou derrière une autre, peut donc rester sans avis. La boucle lit l'état du
système (`NativeWindows::occluded`) quand une fenêtre se montre. macOS dit chaque fenêtre couverte
pendant un instant (0,14 s mesuré sous macOS 26) : la boucle relit donc l'état une seconde après
(`window.sight_settle_ms`), et la première image n'attend pas. Chaque fenêtre a son propre délai : une
fenêtre montrée ensuite ne retarde pas la lecture des autres. La même relecture suit une réduction demandée : un
gestionnaire de fenêtres de Linux peut l'ignorer sans le dire. La fenêtre reste dite réduite seulement si le système
le confirme (`NativeWindows::minimized`) ; sinon elle dessine de nouveau (demande 261).
**L'éditeur suit la même règle** pour ses propres fenêtres, qu'un moteur tourne ou non. Il emploie le
même code (`SettlingSight`), avec le réglage du projet ouvert, ou sa valeur par défaut sans moteur. Sa
fenêtre principale, ouverte derrière un écran verrouillé, montre donc une première image, puis ne dessine
plus tant que le système ne la dit pas visible.

macOS seul le dit (`NSWindow.occlusionState`) ; ailleurs, rien n'est dit, et l'avis suffit. **Pendant un
menu du système**, les avis attendent sa fermeture : l'état « couverte » n'est alors plus cru, et chaque
fenêtre montrée dessine. La boucle le relit à la fermeture du menu. L'éditeur dessine sur le
fil principal, que le menu tient : les images de ses propres fenêtres attendent la fermeture (spec 358,
point 4). Il garde la réponse que la boucle du moteur lit alors du système : sa fenêtre découverte pendant
le menu dessine au tour même de la fermeture.

**Une fenêtre de taille nulle.** Une fenêtre réduite peut annoncer une taille nulle (sous Windows,
d'après la conduite de winit : non vérifié, lot `fenetre-L1`). Une surface de taille nulle n'est
**jamais** demandée à `010-carte-graphique/001-gpu-sommaire-et-validation.md` (une chaîne d'images de taille nulle n'est pas une demande valide) :
la sortie passe en pause, aucune image n'est due, et la surface se recrée à la première taille non
nulle. Le même chemin vaut pour une taille plus grande que ce que la surface admet : elle est
ramenée à la borne lue sur la surface, et le dit (`window.get`).

**La fenêtre retirée par le système** (Android en arrière-plan ; demande de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §13.6).
winit appelle `suspended` sur le fil principal ; après le retour, le système peut libérer la
fenêtre native. Le fil principal envoie donc au fil de présentation « détruis la surface » et
**attend sa confirmation avant de rendre la main** : une attente sur le fil principal, qui n'est
pas un fil de l'image. Sa durée est bornée par construction : toute attente du fil de
présentation est bornée (§3.13), et il lit sa demande entre deux attentes. Si la confirmation
tarde au-delà de `window.surface_release_warn_ms`, l'attente **continue** (rendre la main
laisserait le système libérer une fenêtre que la surface lit encore) et le retard se dit
(`window.surface_release_slow`, journal et événement) : c'est un défaut à corriger, jamais une
course permise. Au retour (`resumed`), la surface se recrée par le chemin ordinaire. Sous iOS,
`Occluded(true)` arrive à l'entrée en arrière-plan (W5) : la présentation s'arrête et aucune
soumission ne part tant que la fenêtre est occultée (le système n'admet pas de travail de la
carte graphique en arrière-plan, à relire par le lot
`fenetre-L2`).

**Modes, taille, écran.** `window.set` change le titre, la taille, la position, le mode
(`windowed`, `borderless` sur l'écran nommé, `exclusive` avec un mode vidéo de l'écran), les
décorations, le curseur (visible, caché, confiné, verrouillé) et la méthode de saisie. Le
changement se fait sur le fil principal ; le **redimensionnement ne vide jamais la carte
graphique** : la surface se recrée au tour suivant du fil de présentation, l'ancienne chaîne
part à la file de retrait de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, et l'image en cours se présente dans l'ancienne
taille ou est sautée et comptée (`010-carte-graphique/001-gpu-sommaire-et-validation.md`). Ce que voit le joueur pendant un redimensionnement
à la souris : la dernière image, agrandie par le système, jusqu'à la première image à la
nouvelle taille. Le plein écran exclusif change le mode de l'écran, donc sa cadence : c'est un
changement d'écran (§3.8).

**Fermer.** `CloseRequested` émet `window.close_requested` ; la politique `window.close_policy`
dit ce qui suit : `stop` arrête le moteur proprement (défaut de l'hôte « jeu »), `notify` ne
fait que l'émettre (défaut de l'hôte « éditeur », qui demande si un document doit être gardé).

**L'arrêt, et iOS, où la boucle ne rend jamais la main.** Partout, l'arrêt du moteur ferme
d'abord les surfaces (chacune par le chemin de la table ci-dessus), puis les fenêtres, puis sort
de la boucle ; `WindowPump::run` rend alors la main à la façade. Sous iOS (et le Web), la boucle
de winit ne revient jamais : l'arrêt se fait dans le rappel de sortie de winit (`exiting`), sur
le fil principal, dans le **même ordre** (les surfaces, détruites sur le fil principal puisque la
couche l'exige, puis les fenêtres) ; le processus est ensuite fini par le système, et
`WindowPump::run` ne rend pas la main. L'essai `shutdown_releases_surfaces_before_windows` le
vérifie sur le backend de référence, la sortie de la boucle simulée des deux façons.
**L'arrêt du module `gpu` vient après** (il est requis par `present`, qui s'arrête d'abord) : il
peut être retenu **une fois**, au plus `gpu.device.close_wait_ms`, le temps que chaque file atteigne
sa dernière valeur soumise (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 1). Cette attente ne demande rien aux
fenêtres et **n'attend pas les surfaces** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 6, P194) : sous iOS, elle
tombe dans le rappel de sortie, sur le fil principal, après que ce fil a détruit les surfaces, et y
reste bornée ; ailleurs, une surface peut vivre encore, sa destruction finissant sur le fil
principal (Apple) ou sur son fil de présentation (§3.7, ci-dessous) : le cœur natif de l'appareil,
possédé ensemble par l'appareil et ses surfaces vivantes, ne se rend qu'avec la dernière.
La destruction d'une **surface** n'attend jamais (sa chaîne part à la file de retrait de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; si l'appareil est déjà fermé, la fin de la surface la rend directement quand l'attente de F3 a été atteinte, et la garde jusqu'à la fin du processus sinon (`010-carte-graphique/001-gpu-sommaire-et-validation.md` P194)) :
la poignée de main d'Android et la fermeture d'une fenêtre restent sans attente sur le travail de
la carte.

**Les fins de la surface qui gardent la fenêtre** (aucun plantage et aucune fenêtre perdue à la
perte d'une carte : `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21 et DEC-241, qui rouvrent la carte et continuent). Quatre causes
finissent la surface d'une fenêtre sans fermer la fenêtre ; le module `window` ne requiert pas
`gpu` (§3.3) et reste allumé dans les quatre.

**Où tourne l'arrêt, et pourquoi il n'attend personne.** `stop` et `install` d'un module tournent
au nœud exclusif S3 du **lot de service**, sur un worker de frame, jamais sur le fil du conducteur
(`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, « Le lot de service : où et quand tourne l'entretien des modules », l. 1100-1116, et sa
table des fils, l. 2572), avec un budget : une part du budget du lot, lui-même une fraction du pas,
« donc une piste n'attend jamais plus qu'une fraction de pas par étape de module » (l. 1133-1136 ;
environ 0,52 ms à 120 pas par seconde avec les défauts, l. 3320-3330). L'arrêt de `present`
**n'attend donc ni le fil principal ni un fil de présentation** : pour chaque sortie, il lève le
jeton d'arrêt de son fil de présentation et le réveille, puis rend la main. La destruction se fait
ensuite, hors du lot de service :
- **sous Apple** (macOS ; iOS et iPadOS hors de l'arrêt du moteur), le fil de présentation, à son
  tour de boucle suivant (borné), met la surface dans la case de prêt de sa fenêtre si elle est chez
  lui (prêtée ou rendue : les échanges de « Une fin du fil de présentation pendant un prêt »,
  ci-dessous), marquée « à détruire », sans la reprendre, réveille la boucle (`EventLoopProxy`) et finit ; il ne passe pas
  par la file des demandes, qui pourrait être pleine. Le fil principal lit l'état de chaque case de
  prêt **au début de chaque lot de demandes** (une lecture atomique par fenêtre, rien d'autre quand
  rien ne se passe) ; à ce tour, il détruit dans l'ordre du §3.6 : le lien invalidé, son délégué
  lâché, la vue fille (ou la sous-couche) retirée, l'entrée de la table de la frontière rendue,
  puis le porteur de la fenêtre que tenait la surface ; la fenêtre garde celui du fil principal
  (état « ouverte », §3.7), et la case passe à « aucune surface » ;
- **sous Windows, Linux et Android**, le fil de présentation détruit lui-même sa surface à ce tour,
  pose « aucune surface » dans la case, et finit ; la fenêtre est gardée de même. Que deux chaînes
  sur une même fenêtre soient refusées est écrit pour Vulkan (« si la fenêtre native est déjà
  associée à une chaîne d'images de Vulkan, `VK_ERROR_NATIVE_WINDOW_IN_USE_KHR` doit être rendu »,
  page `vkCreateSwapchainKHR`, https://docs.vulkan.org/refpages/latest/refpages/source/vkCreateSwapchainKHR.html,
  lue le 2026-11-28) ; pour DXGI : non vérifié (lot `d3d12-L4`) ; la règle d'ordre ci-dessous
  tient quelle que soit l'API ;
- **sous iOS et iPadOS, à l'arrêt du moteur**, les arrêts des modules tournent dans le rappel de
  sortie de winit, sur le fil principal lui-même (ci-dessus, « L'arrêt, et iOS ») : ce fil **détruit
  directement** chaque surface (il lève le jeton du fil de présentation, reprend la surface dans la
  case de prêt, que ce fil y met à son tour de boucle suivant, puis la détruit dans le même ordre),
  sans remise à un tour suivant. Il attend ces dépôts **par un sommeil réveillé, jamais par une
  boucle active** : `park_timeout` sur le fil principal, chaque fil de présentation faisant `unpark`
  du fil principal après son dépôt, et le fil principal relisant les cases à chaque retour (U1) ;
  l'attente reste bornée par les tours bornés des fils de présentation, avec l'avertissement de
  `window.surface_release_warn_ms` ;
- **si le fil principal ne tourne plus** (le processus finit), rien n'est détruit : c'est la limite
  déjà écrite au §3.6 (le système reprend tout à la fin du processus).

**La fermeture de la carte, après des surfaces qui peuvent vivre encore.** L'arrêt de `gpu` vient
après celui de `present` (ordre inverse du tri), peut-être au même nœud S3, alors que des surfaces
attendent encore leur destruction sur le fil principal ou sur leur fil de présentation. Deux cas :
après une **perte** de la carte, la frontière n'attend pas et garde les objets de l'appareil perdu
jusqu'à la fin du processus (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, F3, « Après une perte de l'appareil ») : une surface détruite
plus tard ne libère donc rien sous la carte ; après un **arrêt ordinaire** (`module.disable gpu`, en
cascade, ou l'arrêt du moteur), l'attente unique de F3, au plus `gpu.device.close_wait_ms`, est la
seule attente permise dans un arrêt de module ; elle ne couvre pas les surfaces : le cœur de l'appareil est possédé ensemble par l'appareil et ses surfaces vivantes, et la dernière surface le rend sans rien attendre, ou le garde si la carte n'a pas fini (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 6, P194).

**Jamais deux surfaces sur une fenêtre : l'ordre.** Un rallumage (`module.enable present`, le
rechargement, la réouverture après une perte, la reprise d'une sortie ci-dessous) peut arriver
avant que la destruction précédente soit finie, et même avant que l'ancien fil de présentation ait
remis sa surface (il peut être encore dans un appel `present`, non borné, ou dans une acquisition,
une seconde au plus sous Metal, §3.13). Une surface ne se crée sur une fenêtre **que quand sa case
de prêt dit « aucune surface »**, et le fil neuf **prend** la case avant de créer :
1. sous Apple, le fil neuf ne pose sa demande de création que par l'échange « aucune surface »
   → « prêtée » sur la case de sa fenêtre ; tant que l'échange échoue (l'ancien fil n'a pas encore
   remis sa surface, ou elle attend sa destruction sur le fil principal), il ne pose rien. Le fil
   principal lit d'abord les cases de prêt et détruit les surfaces marquées, puis prend les demandes
   dans leur ordre, et ne crée que sur une case « prêtée » par une création. Une création ne passe
   donc jamais devant la destruction de la même fenêtre, même si l'ancien fil est encore dans un
   appel du système ;
2. ailleurs, le fil neuf prend la case par l'échange « aucune surface » → « chez le fil de
   présentation », puis crée lui-même ; tant que l'échange échoue (l'ancien fil n'a pas encore
   détruit sa surface), il ne crée rien ;
3. **partout, le fil neuf est réveillé par le fait, pas par une relecture périodique.** Avant son
   échange, il écrit sa poignée `std::thread::Thread` dans la case d'attente de la case de prêt (une
   place) ; celui qui rend la case « aucune surface » (sous Apple, le fil principal qui détruit ;
   ailleurs, l'ancien fil de présentation) lit ensuite cette place et fait `unpark` du fil qui
   attend. Ces deux écritures et ces deux lectures sont en ordre `SeqCst` : ou bien le fil neuf voit
   « aucune surface » à son échange, ou bien celui qui libère voit sa poignée ; un `unpark` fait
   avant le `park` n'est pas perdu (U1). L'attente bornée n'est qu'un filet : `park_timeout`
   jusqu'à `window.surface_release_warn_ms`, puis l'avertissement (`window.surface_release_slow`)
   et l'attente reprend, sans coupure ; le jeton d'arrêt du fil neuf le sort de cette attente ;
4. **attendre l'ancienne surface n'est pas un départ raté** : cette attente ne consomme aucune
   reprise (`present.output.max_restarts`), et la sortie n'est pas `failed`.
Entre les deux, `present.status` et `present.output.list` disent la sortie `releasing` (« ancienne
surface pas encore remise », ou remise et pas encore détruite), puis `creating`, puis `running`.
Essai `restart_never_makes_two_surfaces_on_one_window` (§12).

**Une fin du fil de présentation pendant un prêt.** Le fil tourne pendant un prêt (création, taille,
échelle : la surface est alors sur le fil principal, §3.6) et peut finir à ce moment, à l'arrêt, sur
une erreur ou sur une panique. C'est alors **le fil principal, qui tient la surface, qui la détruit**. La case de
prêt porte un mot d'état, changé seulement par échange atomique (comparaison-échange en `AcqRel`,
lecture en `Acquire` : la surface déposée est vue de celui qui lit le mot ; un échange qui échoue
relit le mot et applique la règle de l'état lu : le fil qui trouve « rendue » au lieu de « prêtée »
la marque « à détruire ») (« chez le fil de présentation », « prêtée », « rendue », « à détruire »,
« orpheline », « aucune surface ») :
- en finissant, quelle qu'en soit la cause (le jeton d'arrêt levé par l'arrêt de `present`, le
  chemin d'erreur, ou le garde qui tient la surface, lâché pendant le déroulement d'une panique),
  le fil de présentation fait : surface chez lui → la mettre dans la case, « à
  détruire », réveiller la boucle ; surface **prêtée** (création comprise, la surface n'existant
  pas encore) → « orpheline », sans rien d'autre ; surface **rendue** mais pas encore reprise → la
  marquer « à détruire » et réveiller la boucle ;
- le fil principal, en finissant l'appel prêté, fait l'échange « prêtée » → « rendue » : s'il
  échoue parce que le mot dit « orpheline », il **détruit** la surface au lieu de la rendre (une
  surface tout juste créée comprise), dans l'ordre du §3.6, et pose « aucune surface ».
Il l'apprend donc **sans attendre ni scruter** : un échange atomique à la fin de chaque prêt, ce
qu'il fait de toute façon ; rien quand aucun prêt ne finit. Aucun chemin ne laisse un lien, une vue
fille ou une surface sans propriétaire. Essai : `failed_present_thread_hands_its_surface_to_the_main_thread`,
qui joue aussi une panique pendant un prêt de création et pendant un prêt de taille (§12).

| Cause | Qui rend la surface au fil principal (Apple) | Ce qui suit | Lot, essai |
|-------|----------------------------------------------|-------------|------------|
| **la perte de la carte**, avec le défaut `gpu.lost.policy = reopen` (DEC-241) | chaque fil de présentation, au jeton d'arrêt que l'arrêt de `present` lève (`present` requiert `gpu` et s'arrête avant lui, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21) | l'arrêt rend la main sans attendre ; `gpu` ferme l'appareil perdu sans attendre et le rouvre (la réouverture en cascade, demandée à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13.6) ; au rallumage, l'`install` de `present` relance un fil par fenêtre ouverte qui veut une surface ; la surface neuve suit la règle d'ordre ci-dessus, puis demande son image (`request(stage)`, §3.12) | le chemin : `presentation-L1` (`module.rs`, `thread.rs`, `loan.rs`) ; l'essai `device_loss_keeps_windows_and_recreates_surfaces` : `presentation-L2`, après `gpu-L8` (la réouverture) |
| **l'arrêt du module `present` seul** (`module.disable present`) | de même | les fenêtres restent ouvertes, sans surface, leurs entrées toujours lues ; aucune image due, aucun fil de présentation, aucun réveil ; `module.enable present` les rend comme au rallumage | `presentation-L1` ; `present_stop_keeps_windows` |
| **le rechargement de `present`** (un réglage appliqué par « rechargement (module) », comme `present.path.force` ou `present.wait.method`, §9) | de même | un arrêt puis un allumage : les deux lignes ci-dessus, dans cet ordre ; les fenêtres, leurs identifiants et leurs générations ne changent pas | `presentation-L1` ; `present_reload_recreates_surfaces_in_kept_windows` |
| **un fil de présentation qui finit sur une erreur ou une panique** | sur une **erreur** (sa boucle rend une erreur, par exemple une recréation refusée) : le fil lui-même, avant de rendre l'erreur ; sur une **panique** (le jeu livré déroule les paniques, `07-conventions-rust.md`) : le **garde** qui tient la surface dans le fil, lâché pendant le déroulement ; dans les deux cas par le mot d'état de la case, prêt en cours compris (ci-dessus) | la sortie est **relancée toute seule**, un nombre borné de fois (ci-dessous) ; au-delà, elle reste `failed`. Limite : un processus qui s'arrête net (profil `panic = "abort"`, ou une panique pendant une panique) ne détruit rien, le système reprend tout à la fin du processus | `presentation-L1` (`thread.rs`, `loan.rs`, `restart.rs`) ; `failed_present_thread_hands_its_surface_to_the_main_thread`, `failed_output_restarts_a_bounded_number_of_times` |

**Après l'échec d'une sortie, la reprise** (le choix du mainteneur pour la perte de la carte,
appliqué à la sortie : DEC-241, « rouvrir et continuer », borné). `present.output.failure_policy`
(`restart` par défaut, ou `stay_failed`) et `present.output.max_restarts` (3 par défaut, de 0 à 100,
par sortie et par session) suivent **le modèle et les défauts de `gpu.lost.policy` et
`gpu.lost.max_reopens`** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §9 : `reopen`, 3, de 0 à 100, global, immédiat). Avec `restart`,
le fil qui finit sur une erreur ou une panique (son chemin d'erreur ou son garde ; jamais à
l'arrêt), après avoir rendu sa surface, pose la commande interne `present.output.restart` pour sa
sortie, avec `reason = failure` (comme le module `gpu` pose sa réouverture depuis son fil de
veille, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §13.6), appliquée à la frontière de commandes suivante : un fil neuf, une surface
neuve par la règle d'ordre, une image. **Le compte de reprises** : posée en interne
(`reason = failure`), la commande avance ce compte d'un, et n'est posée que tant qu'il est sous
`present.output.max_restarts` ; lancée de dehors (sans `reason`), elle le remet à zéro. **Il revient
aussi à zéro de lui-même** après une marche sans échec de `present.output.healthy_run_ms` (§9) :
au moment d'un échec, si la sortie a marché au moins cette durée depuis sa dernière reprise, le
compte repart de zéro avant d'avancer ; une sortie saine qui échoue une fois par jour n'atteint donc
jamais la borne, et une sortie qui échoue à chaque départ l'atteint en `present.output.max_restarts`
reprises. Coût : une lecture d'horloge et une comparaison par échec, rien pendant la marche.
Chaque reprise est comptée (`restarts`, dans `present.status`), écrite au journal au niveau `warn`
avec la cause de l'échec, et émet `present.output_restarted` (la sortie, la cause, le compte) ;
chaque échec émet `present.output_failed` (la sortie, la cause, les reprises faites, la borne, et
si une reprise suit). Une commande qui ne peut pas être posée (file de commandes pleine) se compte
et laisse la sortie `failed`, dite. Au-delà de la borne, ou avec `stay_failed`, la sortie reste
`failed` : `present.status` dit la cause, le nombre de reprises faites, et la commande qui la
relance (`present.output.restart <output>`, lancée de dehors, qui remet son compte à zéro) ; un
outil, l'éditeur ou un agent la lance (règle n°3) ; **un jeu livré ne demande jamais au joueur de taper une commande** : la reprise y est
automatique, et la borne ne fait qu'empêcher une boucle d'échecs. Coût : rien tant qu'aucune sortie
n'échoue. Essai `failed_output_restarts_a_bounded_number_of_times` (§12).

**Ce que l'écran montre pendant ce temps.** Aucune image de nous : sous AppKit, la vue fille étant
retirée, la zone montre la vue de contenu de winit, adossée à une couche sans contenu à nous (ce
que le système y peint : non vérifié, relevé à l'écran de la machine de mesure par le lot
`presentation-L1` et dit au rapport de P2) ; sous UIKit, la couche de la vue sans sa sous-couche
(même chose) ; sous Windows, Linux et Android, ce que le système garde d'une fenêtre dont la chaîne
d'images est détruite : non vérifié ; il sera relevé à l'écran, sur la première machine de chaque
plateforme qui a un écran, par le contrôle complet d'avant fusion du lot qui y porte la première
fenêtre (`vulkan-L1` avec `presentation-L1` sous Linux et Android, `d3d12-L1` avec
`presentation-L1` sous Windows, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §14) et dit au rapport du chantier où cela arrive ; d'ici
là, le risque est au §13.2. Pendant une perte de la carte, la durée est celle de la réouverture, que
mesure `device_lost_reopens_modules` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; aucune image n'aurait pu être montrée,
l'appareil étant perdu.

**Plusieurs fenêtres** (T-EDI-6) : chacune a sa surface, son fil de présentation et son étage de
sortie de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.16) ; la table est bornée par `window.max`.

### 3.8 Les écrans

**Ce qui se lit sur chaque écran** (`DisplayInfo`, §4) : sa clé native (l'identifiant que le
système donne), son nom, sa position et sa taille en pixels, son échelle, sa **cadence
nominale** en cadence rationnelle (`Rate` de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) tirée des millihertz que donne winit, et
plus exacte là où la plateforme la donne en fraction (Windows : configuration des écrans, par la
frontière) ; sa **plage de cadence variable** (macOS : intervalles minimal et maximal de l'écran,
A1 ; Vulkan : genre et durée de rafraîchissement par `present_timing`, K1, lus par la surface ;
ailleurs absente, dite) ; ses **capacités HDR** (macOS : les trois marges EDR, A1 ; Windows :
luminances de la sortie, par `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; Vulkan : espaces de la chaîne) ; la carte graphique qui
le pilote (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.6, `GpuAdapterInfo::displays`, dont la clé est la même : demande à
`010-carte-graphique/001-gpu-sommaire-et-validation.md` et à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` d'un type commun, §13.6). **Sous macOS, quel `NSScreen` est l'écran de
winit**, par une voie sûre : l'identifiant d'écran que winit donne (`MonitorHandleExtMacOS::native_id`,
sûr, docs.rs de winit 0.30.13) est comparé à celui de chaque `NSScreen` de `NSScreen::screens`
(sûre avec le marqueur du fil principal) par `NSScreen::CGDirectDisplayID` (non marquée `unsafe`
dans `objc2-app-kit`, fiche docs.rs lue le 2026-11-28 ; la version du système qui l'offre n'est pas
lue, lot `fenetre-L2` ; à défaut, la clé `NSScreenNumber` de `deviceDescription`, sûreté non relue) ;
le pointeur brut que winit offre aussi (`ns_screen`) n'est **jamais** employé, ce qui demanderait un
`unsafe` hors frontière ; si aucune voie sûre ne tient au lot, la correspondance devient une
fonction de la frontière d'Apple, avec ses lignes d'audit, avant d'être écrite.

**Quel écran porte une fenêtre.** Celui que le système attribue à la fenêtre, lu par winit
(`current_monitor`) ; sous Windows, c'est celui qui a la plus grande intersection avec la
fenêtre (règle du système, non relue aujourd'hui, lot `fenetre-L1`). Quand cet écran change, la
fenêtre reçoit la cadence, la plage et le profil HDR du nouvel écran : la surface se recrée si le
format ou la carte graphique change (hors de l'image), le pilote de rythme repart sur la
nouvelle cadence, et le conducteur fond le changement en `frame.interpolation.blend_ticks` pas
(`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9) ; l'événement `frame.cadence_changed` part du conducteur.

**Suivre les changements à chaud** (EX-13), **sans rien réveiller au repos** (C-5, DEC-241).
winit 0.30 ne signale ni l'ajout ni le retrait d'un écran (aucun événement de ce genre dans W5 et
W6). Le fil principal relit donc la liste des écrans, dans cet ordre de préférence :

1. **sur avis du système**, là où il en donne un : sous Windows, `WM_DISPLAYCHANGE` reçu par la
   fenêtre cachée de niveau supérieur de la frontière, sur `t3dd-input-raw` (une fenêtre de
   messages seulement ne le reçoit pas, M7), qui pousse une demande de relecture ; sous macOS, la
   notification de l'application (A5), observée par la frontière d'Apple sur le fil principal ;
2. **à chaque événement de fenêtre qui peut la changer** (déplacement, changement d'échelle,
   redimensionnement, sortie d'occultation, plein écran), partout ;
3. **au réveil après un repos** : quand une sortie recommence à présenter, elle demande une
   relecture ; la première image après le repos part avec la liste gardée, et un changement vu
   s'applique à l'image suivante, comme tout changement d'écran ;
4. **tant qu'une sortie présente, et seulement là où aucun avis n'est lu** (Linux, Android, iOS),
   une relecture toutes les `window.display.poll_ms` millisecondes, faite par un réveil de la
   boucle que le fil de présentation demande au rythme de ses images : **aucun minuteur au
   repos**.

Une relecture compare avec la liste gardée et n'écrit rien quand rien ne change (D16) ; un
changement émet `window.display.added`, `window.display.removed` ou `window.display.changed` et
pousse les faits au registre (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6). **Ce que coûte le repos** : rien de ce
chemin ; un écran branché pendant un repos sous Linux, Android ou iOS est vu à la première image
qui suit (le prix écrit de l'absence d'avis). La lecture de la liste par un autre fil se fait
sous un numéro de séquence ; une lecture qui croise une écriture recommence au plus
`window.display.read_retries` fois, puis rend la liste précédente, gardée à côté, et le compte
(`window.display_read_stale`).

**Les faits publiés** (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6, famille `display.*`) : `display.count`,
`display.max_refresh_hz` (la plus haute cadence lue, nominale ou haut de plage, que lit
`gpu.timing.history_images`, demande de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §13.6), `display.any_hdr`,
`display.any_variable_refresh`. Ce qu'un écran donne en propre se lit par
`window.display.list`. Sous Windows, la cadence exacte de chaque écran se lit par la frontière
(FW5), qui relit la configuration des écrans quand elle a changé entre la requête de tailles et
la requête elle-même, au plus `window.display.config_retries` fois, puis rend la cadence de winit
et le dit.

