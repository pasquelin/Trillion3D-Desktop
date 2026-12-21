# gpu — 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20) … 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14) (partie 1/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20)

**Soumettre.** Le nœud `SubmitTask` (exclusif, à la fin du graphe de l'image, posé par qui
construit ce graphe) prend les lots natifs encodés dans l'ordre et appelle la réalisation : un envoi
par file native, avec ses attentes et son signal ; un lot encodé qu'il ne soumet pas (passe
annulée) est jeté dans la même image, pour ne jamais retenir la clôture d'une époque (§3.12).
Il ne bloque jamais. Sans bande à
soumettre, il ne fait rien : **ni charge de fin d'image, ni réveil, ni horodatage** (contre
RHI-F9). Hors d'une image (chargement), une soumission passe par un **jeton de soumission** de
la file native (une boîte d'une place qui tient aussi le tableau de l'appel natif, amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 5 ; tenue par la crate-frontière, §10 invariant 6) : si le nœud de l'image le tient, la soumission entre
dans une file sans verrou que le nœud suivant vide ; aucun verrou, deux soumissions ne se
croisent jamais sur une même file native (Vulkan l'exige).

**Un appel natif par envoi, pas un par lot** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 5). Sous Metal 4, les lots d'un
envoi partent ensemble par **un seul** `commit(_:count:options:)` de la file (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), lignes 56 et 68 ; avant elles, `commit(_:count:)`) ; Apple ne fixe aucun nombre
maximal de command buffers par appel (fiche `commit:count:`, lue le 2026-11-29), et l'exige même
pour une passe de rendu suspendue dans un command buffer et reprise dans le suivant : « Commit all
command encoders together in an array you provide to `commit:count:` » (fiche
`MTL4RenderEncoderOptions`, lue le 2026-11-29 ; c'est la voie du §3.10 pour recoudre une passe
enregistrée par plusieurs workers). Un lot qui présente une image coupe l'envoi : les lots
d'avant partent par un appel ; puis l'attente de l'image (`waitForDrawable`), un appel pour le lot
qui présente, le signal de l'image (`signalDrawable`) et sa présentation ; puis les lots d'après
par un appel ; le signal de la valeur de l'envoi vient après le dernier appel. Une suite de passes
recousues ne contient jamais le lot qui présente : sa copie dans l'image est une passe de copie,
qu'Apple interdit au milieu d'une telle suite (même fiche). Le cas ordinaire, la présentation
dans sa petite soumission à part (§3.20), fait un appel pour l'envoi de l'image et un pour celui
de la présentation. **Le tableau de l'appel** vit dans **la boîte du jeton de soumission** de la
file : le jeton (§10, invariant 6) devient une `ArrayQueue` d'une place, de `crossbeam-queue`,
qui tient le tableau ; prendre le jeton, c'est le sortir (`gpu.queue_busy` s'il est déjà sorti),
le rendre, c'est l'y remettre ; deux opérations atomiques, comme l'échange d'aujourd'hui. Le
tableau tient les **adresses** des command buffers (`usize`, par l'exposition de provenance de la
bibliothèque standard, sûre), vidé après chaque appel, que les lots tiennent en vie pendant
l'appel (P72) : il est `Send` et `Sync` par ses champs, sans marque. **Sa capacité est réservée
une fois, à l'ouverture, et ne change plus** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 36, qui remplace la croissance
des lignes 5 et 22) : `gpu.pools.max_per_queue` places (§9), le nombre de réserves qu'une file peut
avoir vivantes en même temps. **Aucune création de réserve ne touche la boîte du jeton.** Chaque
file tient un compte de ses réserves vivantes : une création (F15, et la croissance d'un
réservoir au point de service, toutes deux hors image) y prend sa place par une
**comparaison-échange bornée** (lire le compte ; à la borne, refuser ; sinon le passer de n à
n + 1, et recommencer si un autre fil l'a changé entre-temps), jamais « ajouter, puis retirer » :
deux créations simultanées à la borne n'en refusent pas deux quand une place reste (ligne 39).
À la borne, la création est refusée (`gpu.table_full`, qui nomme la taille et le réglage) : une
création demandée par l'appelant (`create_pool`, `create_frame_pool`) lui rend ce refus, que
`t3dd_gpu` dit ; la croissance d'un réservoir s'arrête, et les refus du réservoir qui la
demandaient restent dans son compte cumulé, publié par `gpu.status` (`gpu.pools.*`), tandis que
ceux qui attendaient le point de service suivant sont oubliés : une croissance ne peut plus
aboutir tant que la file est à sa borne (ligne 39) ; la fin d'une réserve (la
fin de ce qu'elle partage avec ses pièces, une seule fois par réserve) le diminue d'une
soustraction. Un lot ouvert au plus vit par réserve (§3.10) : un envoi n'a donc jamais plus de
lots que le tableau n'a de places, et **un envoi d'image n'est jamais refusé à cause d'une
création faite en même temps**, ni par `gpu.queue_busy` (la création ne sort plus le jeton) ni par
`gpu.invalid_description` (la place de la réserve neuve est toujours là). Le contrôle de capacité
de `submit` reste, avant tout appel natif (`gpu.invalid_description`) : seule une faute de
l'appelant l'atteint, des lots ouverts dont la réserve a été lâchée, puis remplacée au-delà de la
borne. Le tableau ne grandit jamais, ni pendant une image, ni ailleurs. **Coût** : une addition
atomique par création, une soustraction par fin de réserve, hors image ; 8 octets par place et par
file, réservés à l'ouverture (moins d'un kilo-octet par file au défaut sur une machine de douze
fils matériels, estimé) ; par image, rien ; le point de service ne lit plus de dette. Écartés
(§11) : agrandir le tableau à chaque création en sortant le jeton (l'état d'avant : un envoi
refusé à tort pendant la création) ; un tableau neuf préparé par la création et pris par l'envoi
suivant ; un tableau fourni par l'appelant. Sous Metal 3, aucun tableau : ni compte ni refus.
Coût par
envoi : par lot, une fin et une écriture du tableau ; un appel à la file par suite de lots sans
image, au lieu d'un par lot (**N − 1 appels de moins** pour N lots) ; aucune allocation. Sous Metal
3, aucune forme groupée n'existe (`commit` est un message du command buffer) : un appel par lot,
comme aujourd'hui ; la passe recousue y passe par l'encodeur parallèle. Vulkan (`vkQueueSubmit2`)
et Direct3D 12 (`ExecuteCommandLists`) prennent aussi un tableau par appel : **même règle**, un
appel par envoi, le tableau dans la boîte du jeton de la file, sa forme à leur lot.

**Les attentes d'un envoi se donnent à la soumission, jamais à l'ouverture d'un lot**
(amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 3). Les lots d'une image s'encodent en parallèle, puis `SubmitTask` les
soumet file par file : un lot de la file B peut donc attendre le lot de la file A **de la même
image**, dont la valeur n'existe qu'à la soumission de A (la valeur signalée est rendue par la
frontière, P73). Prendre les attentes à l'ouverture l'interdirait, ou sérialiserait l'encodage.
La valeur attendue est comparée à la valeur soumise de sa file **au moment de `submit`** (P74,
refus `gpu.wait_not_submitted`). Par API :
- **Metal 4** : `waitForEvent(_:value:)` de la file, posé avant l'envoi de ses command buffers ;
  Apple : « attendre un événement … avant de poursuivre tout travail GPU futur » (fiche
  `MTL4CommandQueue`, lue le 2026-11-27) ;
- **Metal 3** : l'attente s'écrit dans un command buffer, avant les passes qu'elle retient. La
  frontière valide donc, sous le jeton de soumission et **juste avant** les command buffers de
  l'envoi, un petit command buffer qui ne contient que les attentes
  (`encodeWaitForEvent(_:value:)`, une par file attendue, la plus haute valeur seulement). Il est
  rangé dans le premier lot de l'envoi, qui le garde jusqu'à sa valeur comme son propre command
  buffer : rien ne s'alloue de notre côté, et il a une fin.
  Pourquoi cela retient les lots qui suivent : « les commandes qui sont après cet événement **sur
  la file** ne s'exécutent pas tant que la valeur de l'événement n'est pas au moins celle
  donnée » (*About synchronization events*, Apple, lu le 2026-11-27) ; la fiche de la méthode
  dit « les passes suivantes du buffer » (`encodeWaitForEvent(_:value:)`, lue) ; et « tous les
  command buffers envoyés à une même file s'exécutent dans l'ordre où ils ont été mis en file »
  (guide de programmation de Metal, archive, lu). **Coût** : seulement pour un envoi qui attend
  une autre file, un command buffer de plus (une création, une attente par file attendue, une
  validation), pas par lot ; zéro pour un envoi sans attente. Compte d'opérations, non mesuré :
  `bench/gpu-soumission` le chiffre. Essai `metal3_wait_buffer_holds_the_next_batch` : la file
  attend une valeur que le processeur signale après avoir écrit un tampon ; le lot qui suit le
  command buffer d'attente copie ce tampon et lit les octets écrits, et sa valeur n'est pas
  atteinte avant le signal ;
- Vulkan, Direct3D 12 : inchangés (attentes de l'envoi, fence attendue par la file).

**Sous Metal 3, la voie qui garde l'attente dans le lot, écartée** : réserver dès l'ouverture la
valeur que le lot de l'autre file signalera, pour encoder l'attente avant les commandes. Il
faudrait alors qu'un lot jeté signale quand même sa valeur réservée (sinon la file qui l'attend
ne repart jamais) : une soumission vide par lot jeté, et un ordre des valeurs fixé à l'ouverture
plutôt qu'à la soumission, contre P73 (la valeur vient de la soumission). Le command buffer
d'attente coûte moins, et seulement aux envois qui attendent.

Une file n'attend que des valeurs déjà soumises : aucune attente ne peut se boucler.

**L'événement qu'une attente ou un signal nomme vit jusqu'à la fin de l'attente** (amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md),
ligne 4 ; P184). Sous Metal 3, les command buffers de la frontière, lots et command buffer
d'attente, sont **à références retenues** depuis le amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md) (`commandBuffer()`, au lieu de
`commandBufferWithUnretainedReferences`) : l'en-tête du kit dit qu'un tel command buffer « tient
des références fortes aux objets dont il a besoin pour s'exécuter » (commentaire de
`retainedReferences`, repris par `objc2-metal` 0.3.2, lu le 2026-11-29), la fiche, aux
« ressources qu'il emploie » ; que l'événement soit de ces objets est **interprété**, pas écrit.
Avant le amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md), la fiche de la méthode sans références disait qu'un tel command buffer « ne
retient ni ne relâche aucune des ressources » qu'il emploie, et que c'est à l'application de
garder une référence forte « jusqu'à ce qu'il ait fini sur la carte » ; elle parle de ressources,
et la fiche d'`encodeWaitForEvent(_:value:)` ne dit rien de la garde de l'événement (fiches lues
le 2026-11-28). Sous Metal 4, un command buffer « ne crée pas de
référence forte aux ressources », comme le précédent (*Understanding the Metal 4 core API*,
lu), et la fiche de `waitForEvent(_:value:)` de la file ne dit rien de la garde de l'événement
(lue). Qu'un événement soit retenu par l'une ou l'autre voie est donc **non écrit** : la voie
prudente vaut sous les deux API. Elle ne coûte rien : **les seuls événements qu'une attente ou
un signal peut nommer sont ceux des files de l'appareil**. Une attente (`NativeWait`) ne porte
qu'un rang de file, comparé au nombre des files de cet appareil (§4) ; le signal de chaque lot
est celui de sa file (P73) ; un compteur importé n'est jamais attendu par la carte (P145) ; un
compteur exporté est celui d'une file (P147). Ces événements sont possédés par l'appareil, rendus
seulement après l'attente unique de F3 (chaque file a atteint sa dernière valeur soumise, donc
toute attente et tout signal soumis sont finis), sinon gardés jusqu'à la fin du processus (après
une perte, ou l'attente expirée) ; un lot lâché en vol ne lâche aucun événement. Coût : aucun.
Essai : `device_dropped_with_work_in_flight_frees_nothing_early`. **Sous Metal 3, la valeur
atteinte précède la fin du command buffer** (amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md)) : l'attente de F3 voit la valeur, et
Metal tient encore le command buffer pour non fini un peu plus tard. Ce qui couvre l'écart pour
l'événement et la fence de la file, rendus par F3 : le command buffer à références retenues, qui
tient les objets dont il a besoin jusqu'à sa fin (en-tête lu, interprété pour l'événement et la
fence : non vérifié, §13.3) ; ce qui le garde : les essais lancés sous la validation de Metal
(§12 : `surface_outlives_its_device_without_waiting` pour la fence, et
`metal3_release_at_value_passes_validation`). Sous Metal 4, aucune fin de command buffer
n'existe hors du signal de la file, qui part « une fois fini tout le travail de la carte d'avant
ce point » (fiche `signalEvent(_:value:)` de `MTL4CommandQueue`, lue le 2026-11-29).

**Les objets que Metal rend « à libérer plus tard »** (objets *autoreleased* ; amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md),
ligne 4 ; P181). Selon la règle de mémoire d'Objective-C, l'appelant ne possède que les objets
rendus par une méthode dont le nom commence par `alloc`, `new`, `copy` ou `mutableCopy`
(*Basic Memory Management Rules*, Apple, lu le 2026-11-27) ; les autres peuvent être posés dans
la réserve de libération du fil. Le guide de Metal le dit des command buffers et des encodeurs :
« leurs méthodes de création rendent des objets à libérer plus tard » (archive, lu) ; la fiche
de `CAMetalLayer` demande la même réserve autour du rendu, pour rendre les images à présenter
tôt et « éviter des interblocages » (lue). Sur un fil qui n'est pas créé par Cocoa, sans réserve,
« les objets s'accumulent et l'empreinte mémoire grossit » (*Using Autorelease Pool Blocks*,
lu). La reprise rapide de la valeur de retour par `objc2` n'est pas garantie. **La frontière le
règle elle-même** : tout appel qui rend un objet et n'est pas de la famille
`alloc`, `new`, `copy`, `mutableCopy`, `init`, et tout appel qui rend une erreur par pointeur
(`NSError`), s'exécute dans `objc2::rc::autoreleasepool` (forme sûre), et l'objet gardé est
repris en `Retained` avant la sortie de la réserve. Sur le chemin d'une image, ce sont :
- la création de chaque encodeur (Metal 4 et Metal 3 : rendu, calcul, copie, parallèle) ;
- la création d'un command buffer de Metal 3 (lots et command buffer d'attente) ;
- `nextDrawable` et la texture de l'image à présenter (surface) ;
- les lectures d'objets d'un descripteur (attaches d'une passe).

Les command buffers de Metal 4 n'en ont pas besoin : ils naissent par `newCommandBuffer`, de la
famille `new`, et la frontière les possède. **Chaque création d'encodeur, celle de copie de
Metal 3 comprise, reste dans la réserve de l'appel de la frontière qui la fait**, même là où la machine de mesure montre que la
reprise rapide d'`objc2` a tenu : Apple dit que ces créations rendent des objets à libérer plus
tard (guide, lu), et la reprise rapide n'est pas un contrat (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 22).

**Où poser la réserve : deux formes étudiées** (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 4). Une réserve se vide sur
le fil qui l'a ouverte, dans l'ordre : elle ne peut pas couvrir un lot, qui change de fil entre
deux appels. Restent :
- **une réserve par appel natif** (une par encodeur ouvert, par command buffer de Metal 3, par
  image acquise) : juste, mais une ouverture et une fermeture par encodeur ;
- **une réserve par appel d'une fonction de la frontière** : un encodage de bloc (F16), une
  ouverture de lot (F15), une soumission (F18), une acquisition (F21) se font chacun sur un seul
  fil, du début à la fin ; une réserve autour de l'appel couvre tous les encodeurs d'un bloc.

**Retenue : la réserve par appel de la frontière**, la moins chère qui reste juste : chaque
objet gardé est repris en `Retained` avant la sortie de la fonction, et rien de ce qui est
« à libérer plus tard » ne vit au-delà de l'appel. **Coût** : une ouverture et une fermeture
de la réserve du fil par appel de F15, F16, F18 et F21 sur le chemin d'une image, soit une par
bloc encodé (au lieu d'une par encodeur), une par ouverture de lot, une par soumission, une par
image acquise ; rien par commande. Compte d'opérations, non mesuré : `bench/gpu-enregistrement`
compare les deux formes, `bench/gpu-soumission` chiffre la soumission (§12). Hors image (F1, F2,
F8, F27 et leurs erreurs par pointeur), même forme.

**Les allocations de la réserve** : la page de la réserve du fil. Le code source ouvert de
l'environnement d'exécution d'Objective-C d'Apple (`objc4`, `runtime/NSObject.mm`, lu le
2026-11-27) dit qu'à la fermeture d'une réserve « les pages restent allouées pour être
réemployées », et que seules les pages filles vides sont rendues (avec une marge) : la première
page d'un fil est donc faite une fois, à son premier objet, et gardée. C'est du code lu, pas un
contrat documenté (non vérifié comme règle). D'où : **amorçage** par la tâche d'amorçage de
chaque worker (§10 invariant 5 (a)), qui ouvre et ferme une réserve où passe un objet ; et, pour
voir ce que l'allocateur qui compte de C-2 ne voit pas, `bench/gpu-enregistrement` et
`bench/gpu-soumission` **relèvent les allocations du système** par l'outil d'Apple sur une
fenêtre d'images en régime, comme pour les notifications : une allocation par appel y serait
vue, et la réserve englobante d'un fil (ouverte par sa boucle, demandée alors à
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) deviendrait la forme retenue. Essai
`autoreleased_objects_end_with_their_call` : une référence faible (`objc2::rc::Weak`) vers
chaque encodeur et command buffer créé est morte dès que la fonction de la frontière a rendu,
sur un grand nombre de lots.

**Le fil de veille** (un par appareil : `t3dd-gpu-watch-<n>`, créé par
`Scheduler::spawn_dedicated`, rôle `Service`, occupation `Sleeping`, classe
`gpu.watch.thread_class`). Il attend, en dormant dans le système, que l'une des valeurs
**armées** soit atteinte, avec un délai égal à l'échéance de panne la plus proche :
Direct3D 12, un événement posé sur plusieurs fences (« l'une d'elles ») ; Vulkan, l'attente
de plusieurs sémaphores à compteur (« l'un d'eux ») ; Metal, voir ci-dessous. Au réveil : il publie les valeurs atteintes (un atomique par file), met en file
la lecture des horodatages, et réveille le conducteur de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` par son `WakeHandle` (sans
verrou ni allocation) **seulement** si quelqu'un l'a demandé (une place d'image en vol
libérée, une lecture prête). **Rien d'armé, il dort sans délai** : zéro réveil quand rien
n'est en vol (D16). *(porté en place le 2026-12-03 depuis le amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 228, validée ; le report écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)* Une attache ou une attente d'outil plus basse que la valeur qu'il attend, ou d'échéance plus proche, le réveille par `wake_wait`, non final ; son échéance de panne ne recule pas (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 228). **« Délai passé » veut dire l'échéance atteinte** (retouches du amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md),
ligne 23) : l'attente du veilleur (F19 `wait_any`) calcule son échéance une fois, sur l'horloge
monotone, et ne rend « délai passé » que l'échéance atteinte ; un réveil sans cause (permis par
toute attente de fil de la bibliothèque standard), ou un jeton de réveil gardé d'un réveil d'avant
qu'un drapeau déjà lu a servi, la fait relire ses drapeaux puis se rendormir pour le reste du
délai. Sans cette règle, une attente rendrait « délai passé » après zéro milliseconde, et une panne
de la carte serait déclarée à tort (§3.21). Coût : au plus une lecture de l'horloge et une des
drapeaux par réveil sans cause ; rien par image. Essai `watch_wait_times_out_only_at_its_deadline`
(un réveil posé d'avance : l'attente ne rend « délai passé » qu'à son échéance).
*(Précisé le 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 221 : l'arrêt du module et la chute de la part de
veille coupent l'attente en cours, `cut_wait` : le veilleur revient tout de suite,
`WaitOutcome::Cut`, jamais un « délai passé », si bien que l'arrêt est retenu au plus
`gpu.device.close_wait_ms`, travail en vol compris, dans les deux modes de Metal (en repli `slices`,
chaque tranche bornée par le temps qui reste avant l'échéance de l'arrêt, l'instant de la coupure
plus `close_wait_ms`) ; une coupure est définitive et vaut pour toute attente qui suit. Vulkan : un
sémaphore à compteur de l'appareil, signalé par l'hôte, dans chaque attente « l'un d'eux » ;
Direct3D 12 : `SetEvent` sur l'événement de l'attente ; la référence : un drapeau et le réveil du
fil ; Metal : un drapeau de la frontière, lu par son attente, et, en repli `slices`, entre deux
tranches.)*

**Sous Metal, la première file qui finit réveille.** Metal n'a pas d'attente « l'une de
plusieurs valeurs ». Chaque file native a son événement partagé ; **armer** une valeur pose une
notification de cet événement à cette valeur (`notify(_:atValue:block:)`, macOS 10.14, iOS 12,
A13), avec un bloc **créé une fois par file, à l'ouverture**, et repris à chaque armement.
Seul le fil de veille arme une notification et possède les blocs : `SubmitTask` lui passe les
valeurs à armer par `arm_wake` (amendement 1, ligne 29). Le bloc s'exécute sur la file de
distribution d'un écouteur que la frontière crée (un fil du
système, pas le nôtre, listé au §5) ; il ne fait que poser un drapeau atomique, réveiller le
fil de veille et, en dernier geste, rendre le compte des notifications en vol (ci-dessous,
« Qui attend quoi à la destruction ») ; le fil de veille, lui, dort sur son propre réveil du système avec le délai de panne. La
copie qui finit sur la file de copie réveille donc tout de suite, même si la file principale
n'a pas fini. **Non établi** (A13 ne le dit pas) : si Metal alloue à chaque notification
posée ; l'essai C-2 ne voit que notre allocateur, donc `bench/gpu-soumission` relève aussi les
allocations du système par l'outil d'Apple, et si elles existent, une notification n'est posée
qu'une fois par file et par image en vol. **Repli écrit** (`gpu.watch.metal_mode = slices`) :
l'attente bornée de l'événement de la file armée la plus ancienne (`wait(untilSignaledValue:
timeoutMS:)`, macOS 12, iOS 15, A13), par tranches de `gpu.watch.metal_slice_us` dès qu'une file est armée (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 221, 2026-12-02 : la coupure de l'arrêt y est lue entre deux tranches)
 ; le retard d'une autre file est alors borné par une tranche, et rien
d'armé, le fil dort toujours sans délai. Versions minimales : celles de ces deux fiches, toutes
deux sous le plancher des systèmes d'Apple décidé (macOS 15, iOS 18, DEC-241, §3.6).

**Le bloc et l'écouteur vivent plus longtemps que la dernière notification armée** (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 6 ; P81). La fiche `notify(_:atValue:block:)` d'Apple (lue le 2026-11-27) ne dit ni que
Metal copie le bloc, ni qu'il retient l'écouteur : la frontière ne s'appuie sur aucune des deux
conventions. Le veilleur note la plus haute valeur armée par file ; à la destruction de
l'appareil (F3, §3.10), il n'arme plus rien, et c'est **l'attente unique de F3** qui couvre ses
notifications : les valeurs armées ne dépassent pas les valeurs soumises. Atteinte, il rend bloc
et écouteur ; sinon, ou après une perte, bloc et écouteur sont gardés jusqu'à la fin du processus (la fermeture qu'ils
portent ne tient que des valeurs `Send + Sync + 'static`). Essai
`watcher_outlives_its_armed_notifications`.

**Qui attend quoi à la destruction, et comment** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 34). Une valeur atteinte ne
dit pas que son bloc a tourné : Metal l'appelle après, par l'écouteur (« la notification est
appelée après que la valeur du signal égale ou dépasse la valeur donnée », fiche
`notify(_:atValue:block:)`, relue le 2026-11-29, qui ne dit pas quand). Chaque armement compte
donc une notification en vol, et le bloc la rend **en dernier geste** (une soustraction
atomique) : après elle, il ne touche plus rien de ce qu'il porte, puisque le fil qui détruit
l'appareil peut le lâcher aussitôt. **Seul ce fil attend**, et personne ne le réveille : après
les valeurs des files (l'attente bornée de Metal, qui ne tourne pas), il lit le compte ; nul,
c'est fini ; sinon il **dort** le plus court du pas `gpu.device.metal_close_step_us` (§9) et du
temps qui reste avant l'échéance de l'attente unique (`std::thread::sleep`, qui ne dort jamais
moins, documentation lue), relit, et s'arrête à cette échéance, la même que celle des valeurs.
Échéance passée, bloc et écouteur sont gardés, comme avant. Le réveil par le bloc est écarté
(§11) : avant la soustraction, il se perdrait (le fil relirait un compte encore non nul et se
rendormirait) ; après elle, il toucherait un bloc peut-être lâché. **Ce que la fermeture paie** :
rien en vol, le cas ordinaire, une lecture atomique ; des blocs en vol, au plus un pas de plus
que la fin du dernier, un réveil par pas, aucun cœur qui tourne (avant : une boucle qui cédait le
cœur sans dormir, jusqu'à l'échéance si un bloc ne venait pas) ; par image, rien de plus que ce
que le compte en vol coûtait déjà (le code le tenait avant que le design l'écrive, amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md),
ligne 37) : à chaque notification armée, donc à chaque image, une addition et une lecture
(`SeqCst`) sur le fil de veille quand il arme, et une soustraction dans le bloc, sur le fil de
l'écouteur de Metal, jamais sur un worker. **Un pas nul** est refusé à l'ouverture
(`gpu.invalid_description`, comme toute taille nulle des options d'ouverture) : avec lui, « le
plus court du pas et du temps qui reste » vaudrait zéro, et le fil tournerait ; la frontière ne
revérifie pas les autres bornes du réglage, que `t3dd_gpu` tient. Sous Metal 4, le même fil attend ensuite, de la même façon, que chaque marque de retour soit rendue jusqu'à sa valeur armée : une valeur atteinte ne dit pas non plus que Metal a rendu le retour de l'envoi (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), ligne 55). Vulkan et Direct3D 12 n'ont pas de bloc de notification : rien à attendre
après les valeurs. Essai `close_waits_for_notification_blocks_by_steps`.

Pourquoi un fil et pas l'interrogation à chaque réveil du conducteur : le conducteur dort
parfois longtemps (scène immobile), une lecture prête attendrait ; une panne (délai dépassé)
ne se verrait pas. Pourquoi pas les rappels de fin de command buffer : sous Metal, c'est un
bloc neuf, créé et copié à chaque command buffer (une allocation par soumission, hors de notre
compte), et le travail se ferait sur un fil qui n'est pas à nous ; la notification ci-dessus
reprend un bloc fait une fois et ne fait rien d'autre que réveiller notre fil ; sous Vulkan, il
n'y a pas de rappel.

**Attentes bornées.** `GpuDevice::wait_until(point, timeout)` n'existe que pour les outils,
les essais et l'arrêt : elle est **refusée** sur un worker de frame et sur le fil du
conducteur (`gpu.wait_in_frame`, test `no_gpu_wait_on_frame_threads`), et son délai est
borné par `gpu.wait.max_ms`. Une valeur jamais atteinte au-delà de `gpu.watch.hang_ms` après
sa soumission est une **panne diagnostiquée** (§3.21), pas une attente de mille secondes
(RHI-F20, CL-9).

