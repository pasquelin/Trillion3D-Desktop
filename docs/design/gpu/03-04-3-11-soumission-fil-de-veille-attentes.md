# gpu — 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20) … 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14)
Index : [gpu.md](../gpu.md)

### 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20)

**Soumettre.** Le nœud `SubmitTask` (exclusif, à la fin du graphe de l'image, posé par qui
construit ce graphe) prend les lots natifs encodés dans l'ordre et appelle la réalisation : un envoi
par file native, avec ses attentes et son signal ; un lot encodé qu'il ne soumet pas (passe
annulée) est jeté dans la même image, pour ne jamais retenir la clôture d'une époque (§3.12).
Il ne bloque jamais. Sans bande à
soumettre, il ne fait rien : **ni charge de fin d'image, ni réveil, ni horodatage** (contre
RHI-F9). Hors d'une image (chargement), une soumission passe par un **jeton de soumission** de
la file native (une boîte d'une place qui tient aussi le tableau de l'appel natif, amendement 8, ligne 5 ; tenue par la crate-frontière, §10 invariant 6) : si le nœud de l'image le tient, la soumission entre
dans une file sans verrou que le nœud suivant vide ; aucun verrou, deux soumissions ne se
croisent jamais sur une même file native (Vulkan l'exige).

**Un appel natif par envoi, pas un par lot** (amendement 8, ligne 5). Sous Metal 4, les lots d'un
envoi partent ensemble par **un seul** `commit(_:count:options:)` de la file (amendement 10, lignes 56 et 68 ; avant elles, `commit(_:count:)`) ; Apple ne fixe aucun nombre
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
une fois, à l'ouverture, et ne change plus** (amendement 8, ligne 36, qui remplace la croissance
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
(amendement 2, ligne 3). Les lots d'une image s'encodent en parallèle, puis `SubmitTask` les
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

**L'événement qu'une attente ou un signal nomme vit jusqu'à la fin de l'attente** (amendement 3,
ligne 4 ; P184). Sous Metal 3, les command buffers de la frontière, lots et command buffer
d'attente, sont **à références retenues** depuis l'amendement 6 (`commandBuffer()`, au lieu de
`commandBufferWithUnretainedReferences`) : l'en-tête du kit dit qu'un tel command buffer « tient
des références fortes aux objets dont il a besoin pour s'exécuter » (commentaire de
`retainedReferences`, repris par `objc2-metal` 0.3.2, lu le 2026-11-29), la fiche, aux
« ressources qu'il emploie » ; que l'événement soit de ces objets est **interprété**, pas écrit.
Avant l'amendement 6, la fiche de la méthode sans références disait qu'un tel command buffer « ne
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
atteinte précède la fin du command buffer** (amendement 6) : l'attente de F3 voit la valeur, et
Metal tient encore le command buffer pour non fini un peu plus tard. Ce qui couvre l'écart pour
l'événement et la fence de la file, rendus par F3 : le command buffer à références retenues, qui
tient les objets dont il a besoin jusqu'à sa fin (en-tête lu, interprété pour l'événement et la
fence : non vérifié, §13.3) ; ce qui le garde : les essais lancés sous la validation de Metal
(§12 : `surface_outlives_its_device_without_waiting` pour la fence, et
`metal3_release_at_value_passes_validation`). Sous Metal 4, aucune fin de command buffer
n'existe hors du signal de la file, qui part « une fois fini tout le travail de la carte d'avant
ce point » (fiche `signalEvent(_:value:)` de `MTL4CommandQueue`, lue le 2026-11-29).

**Les objets que Metal rend « à libérer plus tard »** (objets *autoreleased* ; amendement 2,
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
tard (guide, lu), et la reprise rapide n'est pas un contrat (amendement 2, ligne 22).

**Où poser la réserve : deux formes étudiées** (amendement 2, ligne 4). Une réserve se vide sur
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
`ordonnanceur.md`) deviendrait la forme retenue. Essai
`autoreleased_objects_end_with_their_call` : une référence faible (`objc2::rc::Weak`) vers
chaque encodeur et command buffer créé est morte dès que la fonction de la frontière a rendu,
sur un grand nombre de lots.

**Le fil de veille** (un par appareil : `t3dd-gpu-watch-<n>`, créé par
`Scheduler::spawn_dedicated`, rôle `Service`, occupation `Sleeping`, classe
`gpu.watch.thread_class`). Il attend, en dormant dans le système, que l'une des valeurs
**armées** soit atteinte, avec un délai égal à l'échéance de panne la plus proche :
Direct3D 12, un événement posé sur plusieurs fences (« l'une d'elles ») ; Vulkan, l'attente
de plusieurs sémaphores à compteur (« l'un d'eux ») ; Metal, voir ci-dessous. Au réveil : il publie les valeurs atteintes (un atomique par file), met en file
la lecture des horodatages, et réveille le conducteur de `frame.md` par son `WakeHandle` (sans
verrou ni allocation) **seulement** si quelqu'un l'a demandé (une place d'image en vol
libérée, une lecture prête). **Rien d'armé, il dort sans délai** : zéro réveil quand rien
n'est en vol (D16). *(porté en place le 2026-12-03 depuis l'amendement 10 ligne 228, validée ; le report écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)* Une attache ou une attente d'outil plus basse que la valeur qu'il attend, ou d'échéance plus proche, le réveille par `wake_wait`, non final ; son échéance de panne ne recule pas (amendement 10 ligne 228). **« Délai passé » veut dire l'échéance atteinte** (retouches de l'amendement 8,
ligne 23) : l'attente du veilleur (F19 `wait_any`) calcule son échéance une fois, sur l'horloge
monotone, et ne rend « délai passé » que l'échéance atteinte ; un réveil sans cause (permis par
toute attente de fil de la bibliothèque standard), ou un jeton de réveil gardé d'un réveil d'avant
qu'un drapeau déjà lu a servi, la fait relire ses drapeaux puis se rendormir pour le reste du
délai. Sans cette règle, une attente rendrait « délai passé » après zéro milliseconde, et une panne
de la carte serait déclarée à tort (§3.21). Coût : au plus une lecture de l'horloge et une des
drapeaux par réveil sans cause ; rien par image. Essai `watch_wait_times_out_only_at_its_deadline`
(un réveil posé d'avance : l'attente ne rend « délai passé » qu'à son échéance).
*(Précisé le 2026-12-02, amendement 10 ligne 221 : l'arrêt du module et la chute de la part de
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
timeoutMS:)`, macOS 12, iOS 15, A13), par tranches de `gpu.watch.metal_slice_us` dès qu'une file est armée (amendement 10 ligne 221, 2026-12-02 : la coupure de l'arrêt y est lue entre deux tranches)
 ; le retard d'une autre file est alors borné par une tranche, et rien
d'armé, le fil dort toujours sans délai. Versions minimales : celles de ces deux fiches, toutes
deux sous le plancher des systèmes d'Apple décidé (macOS 15, iOS 18, DEC-241, §3.6).

**Le bloc et l'écouteur vivent plus longtemps que la dernière notification armée** (amendement
2, ligne 6 ; P81). La fiche `notify(_:atValue:block:)` d'Apple (lue le 2026-11-27) ne dit ni que
Metal copie le bloc, ni qu'il retient l'écouteur : la frontière ne s'appuie sur aucune des deux
conventions. Le veilleur note la plus haute valeur armée par file ; à la destruction de
l'appareil (F3, §3.10), il n'arme plus rien, et c'est **l'attente unique de F3** qui couvre ses
notifications : les valeurs armées ne dépassent pas les valeurs soumises. Atteinte, il rend bloc
et écouteur ; sinon, ou après une perte, bloc et écouteur sont gardés jusqu'à la fin du processus (la fermeture qu'ils
portent ne tient que des valeurs `Send + Sync + 'static`). Essai
`watcher_outlives_its_armed_notifications`.

**Qui attend quoi à la destruction, et comment** (amendement 8, ligne 34). Une valeur atteinte ne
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
que le compte en vol coûtait déjà (le code le tenait avant que le design l'écrive, amendement 8,
ligne 37) : à chaque notification armée, donc à chaque image, une addition et une lecture
(`SeqCst`) sur le fil de veille quand il arme, et une soustraction dans le bloc, sur le fil de
l'écouteur de Metal, jamais sur un worker. **Un pas nul** est refusé à l'ouverture
(`gpu.invalid_description`, comme toute taille nulle des options d'ouverture) : avec lui, « le
plus court du pas et du temps qui reste » vaudrait zéro, et le fil tournerait ; la frontière ne
revérifie pas les autres bornes du réglage, que `t3dd_gpu` tient. Sous Metal 4, le même fil attend ensuite, de la même façon, que chaque marque de retour soit rendue jusqu'à sa valeur armée : une valeur atteinte ne dit pas non plus que Metal a rendu le retour de l'envoi (amendement 10, ligne 55). Vulkan et Direct3D 12 n'ont pas de bloc de notification : rien à attendre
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

### 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14)

**Un seul mécanisme pour tout ce qui a une vie sur le GPU** : ressources, vues et leurs cases
de table, échantillonneurs, pipelines, structures d'accélération, tas, morceaux de bandes,
régions de l'anneau d'envoi, cases des anneaux de lecture, images de surface. Les poignées
sont générationnelles (`Pool` de `core.md`), jamais comptées. Le mécanisme a deux moitiés, qui
ne vérifient pas la même chose : **`t3dd_gpu` tient l'ordre** (qui demander, quand), **la
crate-frontière tient la preuve** (l'objet natif ne peut plus être vu par le GPU). Une
poignée en retrait est refusée deux fois, à deux fins différentes : par `t3dd_gpu` à
l'enregistrement et par la `HandleTable`, **pour le diagnostic** (la commande est sautée et
nommée avec sa passe, `gpu.use_after_destroy`) ; par la frontière à l'encodage, **pour la
preuve** (aucune fonction sûre ne nomme un objet natif en retrait, même si `t3dd_gpu` se
trompait). Le premier contrôle peut manquer sans danger ; le second, jamais.

1. `destroy(handle)`, depuis n'importe quel fil, dans l'ordre de l'amendement 10, ligne 152 (la place, puis la marque, puis `retire`, puis la file) : la poignée est marquée « en retrait
   commande enregistrée ensuite qui la nomme est sautée et dite, `gpu.use_after_destroy`), la
   place est prise dans `gpu.retire.capacity` avant tout, puis `t3dd_gpu` appelle
   `DeviceBackend::retire(slot)` : la frontière marque l'objet natif « en retrait » dans sa
   table et note l'**époque** courante (point 3) ; **seulement après** le retour de `retire`, la demande entre dans la file de retrait (sans verrou, dans la place déjà prise), si bien qu'aucun point de service ne demande le rendu d'un objet que la réalisation n'a pas encore marqué ; `retire` refusé, la marque est défaite et la place rendue, rien n'est en file (amendement 10, ligne 152).
2. Le point de service appelle `DeviceBackend::release(slot)` sur les demandes de tête, dans
   l'ordre, jusqu'au premier refus : le coût est celui des objets rendus, plus un refus. Rendu
   accepté (la frontière a déjà écrit le descripteur nul et attendu le GPU, point 5),
   `t3dd_gpu` avance la génération de sa poignée et rend la case à la file des cases libres.
3. **La preuve, dans la frontière : le protocole des époques.** Tout ce qui suit est tenu
   par la crate-frontière, avec les atomiques de la bibliothèque standard ; aucune autre crate
   n'y prend part. **Toutes les
   opérations atomiques nommées ici sont séquentiellement cohérentes** (`SeqCst`) : il y en a
   quelques-unes par lot et par retrait, jamais par commande, et ce choix évite toute preuve qui
   reposerait sur un ordre plus faible.
   - **L'état.** Un numéro d'époque `E` (entier de 64 bits qui ne fait que croître) ; deux
     compteurs de **lots ouverts**, `C[0]` et `C[1]` (les lots de l'époque `e` comptent dans
     `C[e mod 2]`) ; un **compteur de retraits** `R` de l'appareil (64 bits, ne fait que
     croître) ; dans la table des objets natifs, pour chaque case, sa **génération** (change au
     rendu) et sa **marque de retrait** avec l'époque notée `r` ; un **anneau de relevés**
     réservé à l'ouverture (`gpu.epoch.snapshots` entrées) : pour chaque époque close dont le GPU
     n'a pas encore atteint les valeurs, ces valeurs soumises, une par file native ; et `K`, la
     plus haute époque close dont le GPU a atteint les valeurs.
   - **Ouvrir un lot** (ce que font `encode`, pour le lot natif qu'il produit, et
     `resubmit_kept`, pour toute sa durée) : lire `E`, ajouter 1 à `C[E mod 2]`, relire `E` ;
     s'il a changé entre-temps, retirer le 1 et recommencer (un faux compte pendant ce court
     moment ne fait que retarder une avance). Le lot garde son époque `e`. Il est porté par un
     **jeton de lot** (`EpochGuard`), un type de la frontière que possède le lot natif, sans
     copie possible. **Fermer** le jeton (retirer 1 de `C[e mod 2]`) se fait quand le lot est
     **soumis** (après l'appel natif **et** après que la valeur soumise de sa file a été
     écrite) ou **jeté** (sa destruction le referme). **Tenu par** : le type.
   - **Qui avance l'époque, et quand.** Une seule fonction l'avance,
     `DeviceBackend::service(&self)`, que `t3dd_gpu` appelle **une fois par point de service**,
     avant les `release` ; un drapeau atomique de la frontière garantit un seul appelant à la
     fois (un second appel concurrent rend tout de suite). Elle fait, dans cet ordre : (1) lire
     `C[(E + 1) mod 2]` ; s'il vaut zéro, l'époque `E − 1` est close (c'est le compteur que
     l'époque `E + 1` va reprendre) ; (2) **lire alors** les valeurs soumises de chaque file et
     les écrire dans l'anneau de relevés pour l'époque `E − 1` ; (3) passer `E` à `E + 1`. Si
     l'anneau de relevés est plein (le GPU très en retard), elle n'avance pas : c'est sûr, ça ne
     fait que retarder les rendus, et c'est compté (`gpu.epoch.snapshots_full`). (4) Elle avance
     `K` jusqu'à la plus haute époque close dont le GPU a atteint les valeurs, et libère les
     relevés en deçà (le GPU avance dans l'ordre de chaque file : un relevé atteint vaut pour
     ceux d'avant). Comme la fermeture d'un jeton suit l'écriture de la valeur soumise de son
     lot, et que (1) précède (2) dans l'ordre total, un compteur lu à zéro garantit que le relevé
     contient la soumission de chaque lot de cette époque. Ainsi deux époques au plus sont
     ouvertes, et un compteur n'est jamais repris tant que ses lots vivent. **Tenu par** : les
     compteurs, le drapeau et l'anneau de relevés, dans la frontière.
   - **Retirer, dans cet ordre.** `retire(slot)` (1) pose la **marque de retrait** dans la case,
     (2) **augmente `R`**, (3) **lit `E`** et le note dans la case (`r`). À l'encodage,
     l'ouverture du lot précède la lecture de la marque et de la génération. Dans l'ordre total
     de ces opérations : un lot qui n'a pas vu la marque l'a lue avant (1), donc a été ouvert
     avant (3) ; il est donc de l'époque `r` ou `r − 1` (les époques plus anciennes étaient
     closes quand `E` est devenu `r`). **Tenu par** : l'ordre des opérations, dans la frontière.
   - **Rendre.** `release(slot)` accepte quand `K ≥ r` : l'époque `r` est close (donc `r − 1`
     aussi, l'avance à `r + 1` l'exigeait) et le GPU a atteint les valeurs soumises relevées à sa
     clôture. Tout lot qui a pu nommer l'objet est alors soumis et fini sur le GPU, ou jeté.
     Sinon `Err(NotYet)`, rien n'est libéré. Au rendu, la génération de la case change et la
     marque est effacée. **Tenu par** : `K`, tenu par la frontière à partir des compteurs natifs.
   - **Vérifier une forme native gardée, toujours dans un jeton.** Une bande gardée a une forme
     native réexécutée : un command buffer ou une liste resoumis (Vulkan, Direct3D 12), un
     tampon de commandes indirectes exécuté dans un lot neuf (Metal). Sa liste d'objets nommés
     en direct (case et génération de chacun) et la valeur de `R` lue à sa dernière
     vérification sont gardées avec elle. **Une seule fonction la vérifie**,
     `KeptObjects::verify(&self, guard: &EpochGuard)` : elle demande une référence au jeton
     ouvert, donc ne peut être appelée **que dans une époque ouverte** (le type le tient). Elle
     lit `R` ; s'il n'a pas changé depuis la dernière vérification, aucun retrait n'a eu lieu
     depuis, rien à faire ; sinon, pour chaque objet, elle lit la **génération** (l'objet a-t-il
     été rendu et la case reprise ?) **et la marque de retrait** (est-il en retrait ?) ; un seul
     objet rendu ou en retrait, et la forme gardée est **jetée** (elle passe elle-même par le
     retrait) et la bande réencodée dans ce lot. Puis elle note la valeur de `R` lue. Qui
     l'appelle : `resubmit_kept`, entre l'ouverture de son jeton et la soumission (Vulkan,
     Direct3D 12) ; **l'encodage de l'exécution d'un tampon indirect gardé**, dans le jeton du
     lot qui l'exécute (Metal) ; le tampon indirect lui-même est un objet nommé en direct par ce
     lot, contrôlé comme les autres.
   - **Pourquoi cette vérification suffit**, dans les deux ordres possibles avec un retrait
     concurrent dont l'époque notée est `r`, le jeton étant de l'époque `e` :
     - si le retrait a augmenté `R` **avant** que la vérification le lise, il avait posé sa
       marque avant (ordre (1) puis (2)) : la vérification voit `R` changé, lit la marque et
       jette la forme gardée ;
     - s'il augmente `R` **après**, il lit `E` (étape 3) après l'ouverture du jeton, donc
       `r ≥ e` ; comme `E` ne peut pas atteindre `e + 2` tant que le jeton vit, `r` vaut `e` ou
       `e + 1`, et le rendu exige la clôture de `r`, donc de `e` : il attend la fin GPU de cette
       soumission-là ;
     - un objet retiré bien avant le jeton (`r ≤ e − 1`) a augmenté `R` avant la dernière
       vérification ou après : s'il est après, la vérification voit `R` changé et lit marque et
       génération (la marque s'il n'est pas encore rendu, la génération s'il l'est) ; s'il est
       avant, la vérification précédente l'a déjà vu.
     Un retrait suspendu entre la lecture de `E` et la hausse de `R` n'existe plus : `R` monte
     avant la lecture de `E`.
   - **Ce qui borne le temps avant le rendu.** Un objet retiré dans l'époque `r` est rendu au
     plus tard au point de service qui suit **la fermeture de tous les lots ouverts dans les
     époques `r − 1` et `r`**, plus le temps que le GPU finisse ce qu'ils ont soumis. Ce que
     ferme un lot : `SubmitTask` soumet ou jette tous les lots de son image (§3.11) ;
     `resubmit_kept` referme son jeton avant de rendre ; un lot de chargement, soumis hors d'une
     image par le jeton de soumission (§3.11), se referme à sa soumission, qui suit son encodage
     sans attente. Le lot d'image et le lot de service étant lancés séparément (`frame.md`
     §3.1), une image peut enjamber un point de service : l'avance attend alors le point de
     service suivant, rien de plus. Sous une charge continue, chaque image finit et chaque
     époque se clôt ; rien ne s'accumule. Le seul blocage possible est un jeton gardé hors de
     son lot (un `mem::forget` est permis en Rust sûr) : il retient les rendus, ce qui est sûr,
     et il est **dit** : une époque ouverte depuis plus de `gpu.epoch.stall_ms` émet
     `gpu.epoch_stalled` avec l'époque et le nombre de lots ouverts.
   - **Les essais qui gardent ces invariants** : `release_refused_while_batch_open` (un objet
     n'est pas rendu tant qu'un lot de l'époque `r` ou `r − 1` est ouvert, puis tant que le GPU
     n'a pas atteint les valeurs relevées) ; `epoch_advances_every_service_point_under_load`
     (encodage continu sur de vrais fils, un retrait par image, images qui enjambent des points
     de service : chaque objet est rendu dans la borne ci-dessus) ;
     `resubmit_crossing_release_never_frees_early` (à fils réels, une resoumission gardée croise
     un retrait, une clôture et un rendu, avec des points d'arrêt forcés dans le build d'essai
     **entre chacune des trois étapes du retrait** et entre chaque étape de la vérification :
     l'objet n'est jamais libéré avant la fin GPU de la resoumission) ;
     `kept_indirect_buffer_after_destroy_is_not_executed` (le même croisement avec l'exécution
     d'un tampon indirect gardé, `metal-L2`) ; `leaked_guard_stalls_and_is_reported` ;
     `snapshot_ring_full_delays_but_never_frees_early`.

   Un lot encodé après le retrait ne peut pas nommer l'objet : l'encodage le refuse (point 1,
   contrôle de preuve), et une forme native gardée est vérifiée dans un jeton avant toute
   réexécution. Refusé, rien n'est libéré et la demande reste en tête ; une fonction sûre de la
   frontière ne peut donc pas rendre un objet que le GPU peut encore voir, quoi que fasse
   l'appelant. Les entrelacements essayés sont au §10, après les invariants.
4. **Hors des images.** Rien ne dépend d'une image : une destruction dans un éditeur au repos
   arme le fil de veille sur les valeurs déjà soumises (`arm_wake`) ; quand elles sont
   atteintes, il demande un point de service au conducteur par son `WakeHandle`, et le rendu se
   fait là. Une création de son allocation propre sous Metal demande de même le point de service
   qui la rend prête (§3.8, amendement 2). Tant que des demandes restent en file, chaque point de service en redemande un
   autre : sans image, aucun lot n'est ouvert, les deux avances d'époque se font sur deux points
   de service de suite, et le rendu suit.

5. **Un objet que le GPU voit à travers un autre objet.** Les époques protègent ce qu'une bande
   nomme ; un objet peut aussi être nommé **par un autre objet natif vivant**. La frontière tient
   ces liens elle-même : **un objet retient ceux qu'il nomme**. Chaque case de sa table porte un
   compteur de **dépendants** ; créer un objet qui en nomme d'autres (la liste ci-dessous)
   ajoute 1 au compteur de chacun, et le rendu de cet objet, une fois accepté, retire ces 1.
   `release` refuse un objet dont le compteur n'est pas nul, en plus des époques. Pourquoi cette
   voie et pas « retirer une ressource retire tout ce qui la nomme » : elle ne coûte **rien sur
   le chemin d'une image** (les compteurs ne bougent qu'aux créations et aux rendus, hors image,
   une addition atomique par lien), elle ne casse pas un indice qu'un appelant croit valide, et
   elle ne demande à la frontière aucune liste inverse. **Aucun cycle** n'est possible : un
   objet ne peut nommer, à sa création, que des objets qui existent déjà, et un lien ne se
   pose jamais après coup sur un objet plus ancien (une correspondance éparse posée plus tard
   lie la ressource éparse, plus jeune ou non, au tas, qui ne nomme jamais rien). `t3dd_gpu`, de son côté, ne retire jamais les vues
   d'une ressource qu'on détruit : leur propriétaire les détruit, et la ressource attend sans rien coûter (amendement 10, lignes 97 et 111) ; c'est la politique, pas la
   preuve. Un objet retenu reste « en retrait » et se lit tel (`gpu.resource.list` : « retenu
   par N objets »).

   **Les liens « un objet en nomme un autre », sur les trois API.**

   | Objet qui nomme | Objet nommé | Direct3D 12 | Vulkan | Metal | Comment la frontière le tient |
   |-----------------|-------------|-------------|--------|-------|-------------------------------|
   | vue (lecture, stockage, cible, profondeur) | ressource | descripteur écrit dans un tas | vue d'image ou de tampon ; descripteur écrit dans un tas ou un tampon de descripteurs | vue de texture, pool de vues de textures (Metal 4) | compteur de la ressource, pris à la création de la vue |
   | case de table | vue, échantillonneur, structure d'accélération | tas visible des shaders | tas ou tampon de descripteurs, jeu unique | tampon d'identifiants (identifiant GPU, adresse GPU) | la case appartient à sa vue ; nul écrit par la frontière avant la destruction (rendu en deux temps, point 6) |
   | ressource placée | tas | ressource placée | mémoire liée à un décalage | ressource d'un tas, tas de placement | compteur du tas |
   | ressource à allocation propre | sa mémoire | ressource « engagée » : un seul objet | objet mémoire lié | un seul objet | rendus ensemble, dans l'ordre (la ressource d'abord) |
   | ressource éparse ou réservée | tas de ses pages | correspondances de tuiles | liaison éparse | éparse à placement (Metal 4) | compteur du tas, pris à chaque correspondance posée, rendu à chaque correspondance retirée (hors image) |
   | structure d'accélération | tampon qui la porte | tampon | tampon | objet propre (pas de tampon) | compteur du tampon |
   | structure de haut niveau | structures de bas niveau de ses instances | adresse GPU dans les instances | adresse GPU dans les instances | liste d'objets (Metal 3), identifiant GPU dans les instances (Metal 4) | §3.18 : les instances ne portent qu'un indice ; la frontière tient la **table des structures de bas niveau** et la règle de reconstruction |
   | forme native gardée (command buffer ou liste réexécutés) | sa réserve de command buffers ou son allocateur | allocateur de liste | réserve de command buffers | — (le tampon indirect n'a pas de réserve) | la forme gardée prend une réserve à elle, retenue par le compteur de dépendants, jamais remise à zéro tant qu'elle vit (§3.10) |
   | tampon de commandes indirectes (gardé ou encodé par le GPU) | pipelines, tampons qu'il contient | — | — | tampon indirect | encodé par le processeur : compteur de chaque objet écrit ; encodé par le GPU : il ne peut nommer que ce qu'offre une **liste de pipelines** ou une case de table (ci-dessous) |
   | liste de pipelines du niveau 2 | pipelines | signature de commandes → signature racine | ensemble d'exécution indirecte → pipelines ; disposition de commandes → disposition de pipeline | tampon d'arguments de pipelines lu par le noyau d'encodage | la liste est un objet de la frontière ; compteur de chaque pipeline |
   | pipeline | ce qu'il exige vivant après sa création | signature racine (non vérifié : si elle doit survivre au pipeline) ; bibliothèque de pipelines (non vérifié) | disposition de pipeline (non vérifié) | aucun lien trouvé | compteur pris **par prudence** sur chaque objet de création, rendu avec le pipeline ; à confirmer par le lot de chaque réalisation |
   | ensemble de résidence | tas et allocations | liste de résidence | — | ensemble de résidence (A13) | le tas, ou la ressource propre, sort de l'ensemble au point de service : tous les retraits, une seule validation, puis le rendu en deux temps (P82, amendement 2 ; essai `released_object_leaves_the_committed_set_first`) ; une ressource éparse n'y entre jamais (« les ensembles de résidence ne portent ni tas ni textures éparses », A13) |
   | table d'arguments (Metal 4) | tampon d'identifiants, échantillonneurs | — | — | table d'arguments | objets de l'appareil, vivent autant que lui |
   | chaîne d'images | surface, fenêtre | chaîne d'échange → fenêtre | chaîne d'images → surface → fenêtre | couche → vue | la surface possède sa fenêtre (§3.20) et ses images ; une image acquise porte la génération de sa surface |
   | tas de requêtes, tas de compteurs | tampon de résolution | tas de requêtes | réserve de requêtes | tas de compteurs (Metal 4) | compteur du tampon |
   | allocation exportée | sa mémoire, vue d'un autre appareil ou processus | ressource partagée | mémoire externe | surface partagée | l'autre côté tient sa propre référence du système (non vérifié pour chaque API) ; de notre côté, l'export retient l'allocation jusqu'à sa fermeture |

   Une ligne dite « non vérifié » est tenue par la règle la plus prudente (le compteur est
   pris) : un lien de trop retarde un rendu, il ne casse rien.
6. **Le rendu en deux temps des objets qui ont une case.** Quand les époques et les dépendants
   le permettent, `release` d'une vue (ou d'un échantillonneur, d'une structure d'accélération
   en table) : (a) **la frontière écrit le descripteur nul** (ou la vue neutre) dans sa case,
   puis note l'époque `n` qu'elle lit juste après ; rend `NotYet` ; (b) à un appel suivant, si
   `K ≥ n` (la carte a atteint le relevé fait à la clôture de `n`), elle détruit l'objet natif
   et rend `Ok`. Un lot soumis avant l'écriture du nul, et qui lirait encore la case (un indice
   périmé), a ouvert son jeton dans une époque `e ≤ n` : il est dans le relevé, et l'objet ne
   disparaît qu'après lui (preuve au §10, « les `unsafe` de structure »). Coût : une écriture de
   descripteur et un mot par vue rendue, hors image ; aucune valeur par file gardée dans la
   case ; le rendu peut attendre jusqu'à deux points de service de plus. **Ce qui permet d'écrire la
   case pendant que du travail est en vol** : sous Vulkan, la table est créée avec la
   permission de mettre à jour une case « pendant qu'un command buffer qui l'emploie est en
   attente, tant que les descripteurs mis à jour ne sont pas employés » (dynamiquement, avec la
   liaison partielle), `VK_DESCRIPTOR_BINDING_UPDATE_UNUSED_WHILE_PENDING_BIT` et
   `VK_DESCRIPTOR_BINDING_PARTIALLY_BOUND_BIT`, que la frontière demande à la création de la
   table (chapitre des jeux de descripteurs, lu le 2026-11-27 ; la règle équivalente du tas de
   descripteurs EXT : non vérifiée, lue par `vulkan-L3`) ; sous Direct3D 12, « les descripteurs
   ne peuvent pas être changés pendant qu'une liste soumise pourrait référencer cet
   emplacement » (*Descriptor Heaps Overview*, lu le 2026-11-27) ; sous Metal, écrire le tampon
   d'identifiants pendant que le GPU le lit : règle non vérifiée, lue par `metal-L1`. Aucun
   travail **correct** ne lit la case d'une vue retirée ; un shader qui la lit encore (un
   indice périmé) sort des règles de l'API, et c'est la classe « ce que fait la carte » du §10,
   dite non fermée.
7. **Deux retraits du même objet.** `retire` reçoit un `NativeSlot` qui porte rang, génération
   et appareil : un rang d'un autre appareil, une génération périmée (l'objet est rendu, la case
   reprise) ou un objet déjà en retrait sont **refusés**, dans cet ordre (`gpu.wrong_device`, `gpu.stale_handle`, `gpu.already_retiring`) ; `release`, dont le contrat ne rend que `Released` ou `NotYet`, ne touche à rien pour un rang d'un autre appareil et le dit parti (`Released::Gone`) (amendement 10 ligne 222 (2)), rien n'est marqué. Un `destroy` doublé côté `t3dd_gpu` est sauté et
   dit de même. Essai `double_retire_is_refused`.
8. **Un lot ouvert hors d'une image.** Deux cas, nommés : l'encodage d'une forme gardée sur une
   tâche de fond (le tampon indirect de Metal) **ouvre un jeton et le jette** à la fin de
   l'encodage, puisque ce lot n'est jamais soumis : seule la valeur du compteur de retraits lue
   dans ce jeton est gardée (§3.10) ; un lot de chargement encodé hors d'une image se referme à sa
   soumission. Un lot de fond (chargement, travail de fond de `commandes.md`) est marqué comme
   tel à son ouverture : `gpu.epoch.stall_ms` ne compte que les lots d'image, et les lots de
   fond ont leur propre délai, `gpu.epoch.background_stall_ms` ; aucun des deux n'est une
   alerte de sûreté, seulement un signal.

**Sous Metal 3, la valeur atteinte n'est pas la fin du command buffer** (amendement 6). Le
signal d'un lot de Metal 3 est une commande du command buffer : Metal met l'événement à jour
« après que la carte a fini les commandes d'avant du command buffer » (fiche
`encodeSignalEvent(_:value:)`, lue le 2026-11-29) ; le command buffer, lui, ne passe à l'état
`completed` qu'ensuite (fiche `status`, lue), et c'est jusqu'à cet état que Metal 3 exige que
vive ce qu'il emploie : « relâcher une ressource avant que les commandes d'un command buffer
soient finies peut provoquer une erreur ou un comportement erratique » (fiches
`makeCommandBufferWithUnretainedReferences()` et `retainedReferences`, lues le 2026-11-29). Rendre
à `K ≥ r` un objet qu'un command buffer **sans** références retenues a nommé atteint donc un appel
que Metal dit invalide (constaté par sa validation, `MTL_DEBUG_LAYER=1` : 11 fois sur 80 sur le
chemin Metal 3, 0 sur 52 sur le chemin Metal 4, rapport de `metal-pont-L1`). **La règle** : sous
Metal 3, les command buffers de la frontière (lots et command buffer d'attente) sont **à références
retenues** (`commandBuffer()`, sûre) ; Metal tient lui-même chaque objet qu'il emploie jusqu'à
`completed`, et le protocole des époques reste la preuve pour ce que Metal ne voit pas (un objet
atteint par la table seulement, résident par l'ensemble de la file ; le tas d'une ressource
placée) : la carte en a fini avant le signal, d'après la fiche de `encodeSignalEvent`, et Metal ne
le tient pas pour employé par le command buffer (lecture interprétée, non vérifiée, §13.3). Le
point 3 ne change pas : `K` se lit toujours sur les valeurs atteintes. **Coût** : par objet nommé
directement par une commande (attaches, sources et destinations de copie, tampons et textures
posés, la fence de la file à chaque passe, l'événement signalé, l'image présentée), une retenue et
un relâchement atomiques payés par Metal ; rien par objet atteint par la table ; rien sous
Metal 4 ; un objet rendu par nous vit au plus jusqu'à `completed` (l'écart entre le signal et la
fin). Non mesuré : `bench/gpu-soumission` le chiffre (§12). **Voies écartées** : suivre la fin de
chaque command buffer de Metal 3 en gardant les références non retenues (lecture de `status()`,
sûre dans `objc2-metal` 0.3.2, par le point de service ou par la soumission) demande de porter
chaque command buffer validé jusqu'à son lecteur, donc une marque `Send` neuve hors de P173 (il
serait tenu à la fois par ses pièces et par la file de suivi), une file bornée de plus, et un point
de service qui la lit même au repos : un `unsafe` pour un gain non mesuré, refusé (DEC-086) ; le
rappel de fin (`addCompletedHandler`) est `unsafe` dans `objc2-metal` 0.3.2 et alloue un bloc par
command buffer ; retarder le rendu d'une époque de plus ne prouve rien (aucune fiche ne lie le
signal d'un command buffer suivant à la fin du précédent) ; écrire P27 « non tenue sous Metal 3 »
laisserait du code sûr atteindre un appel invalide. La voie du suivi ne revient que si
`bench/gpu-soumission` montre que les retenues coûtent plus que le bruit, par un amendement, la
mesure à l'appui.

Les command buffers de Metal 4 ne retiennent rien (par nature) ; ceux de Metal 3 retiennent ce
qu'ils nomment directement (amendement 6). Pour ce que Metal ne tient pas, la
sûreté vient de ce mécanisme, testé sur les quatre réalisations
(`retired_resource_outlives_every_queue`, `kept_tape_after_destroy_is_not_resubmitted`,
`release_refused_while_batch_open`, `epoch_advances_every_service_point_under_load`,
`resubmit_crossing_release_never_frees_early`, `view_keeps_its_resource`,
`heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `double_retire_is_refused`,
`wrong_device_is_refused`, `kept_batch_after_reopen_is_refused`) (la référence, qui exécute pendant `submit` et relit chaque objet nommé, tient la même promesse, aucun objet rendu n'est lu, par `an_object_released_after_encoding_is_skipped_at_submit`, lignes 215 (j) et 219 ; les essais des époques ne s'écrivent pas sur elle, amendement 10 ligne 222 (1)).

**Pour déboguer.** `gpu.debug.retire_delay_images` retarde le rendu de N images,
`gpu.debug.poison_retired` remplit la mémoire rendue d'un motif reconnaissable avant sa
réutilisation (marque `development`). Cette paire est celle des réglages de débogage de la
suppression différée du moteur étudié (`rhi.md` §6) : la technique est banale et reprise en le
disant. Ce qui s'y ajoute ici : un usage après destruction n'attend pas d'être vu par le motif,
il est **refusé à l'enregistrement et à l'encodage** et nommé (`gpu.use_after_destroy`, avec la
passe et la ressource), et un indice périmé lit une case nulle (§3.7).

