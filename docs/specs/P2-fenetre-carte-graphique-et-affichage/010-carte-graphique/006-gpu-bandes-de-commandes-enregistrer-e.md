# gpu — 3.10 Bandes de commandes : enregistrer, encoder, garder (EX-2, Q-1, Q-2, RHI-R1, RHI-R3, RHI-R7)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.10 Bandes de commandes : enregistrer, encoder, garder (EX-2, Q-1, Q-2, RHI-R1, RHI-R3, RHI-R7)

**Le format.** Une bande est une suite de **morceaux** de `gpu.tape.chunk_bytes` octets (règle
sur le cache de second niveau lu, §9 ; l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 205, accordé en place le 2026-12-01, validé par DEC-233 : cette part devient un plafond, et la règle prend la plus petite d'elle et de la bande moyenne de la pire image), pris dans un réservoir de l'appareil (`BoundedQueue` de
morceaux libres, sans verrou, rempli à l'ouverture ; l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 209, accordé en place le 2026-12-01, validé par DEC-233 : il grandit au point de service par segments posés une fois, jusqu'à `gpu.tape.max_growth_factor` fois, sans qu'aucun morceau vivant bouge, la file des libres réservée à sa borne de croissance). Une commande est un mot d'en-tête (code
d'opération et longueur), puis des mots : poignées (rang et génération), décalages, nombres,
coupures, données poussées. Aucun pointeur, aucun objet natif, aucun destructeur ; une bande
se jette en rendant ses morceaux. Le dernier mot d'un morceau enchaîne le suivant. La bande
compte ses mots en s'écrivant : à sa fermeture, son coût d'encodage est connu sans estimation.

**Réservoir vide.** Quand un enregistreur ne trouve plus de morceau
libre, la bande passe à l'état **refusé** ; seule exception, `PassRecorder::send_ranges`, qui prend la place de chaque copie avant sa zone : sans morceau libre, il rend `gpu.tape_full` sans refuser la bande, et ses copies déjà écrites restent ; après ce refus, l'appelant n'enregistre plus rien dans la passe et la ferme (`finish`), sinon une commande qui demande un morceau refuse la bande et les zones déjà parties sont perdues (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 222 (4)) : les commandes suivantes ne s'écrivent plus (les
méthodes d'enregistrement restent sans `Result`, pour que le chemin chaud ne paie pas un test
par appel côté appelant), elles sont comptées, et `finish` rend
`Err(GpuError::TapeFull { dropped, chunks })` au lieu d'une bande : **une passe n'est jamais
soumise à moitié**. L'erreur `gpu.tape_full` dit le nombre de commandes perdues et le réglage
qui fixe le réservoir (`gpu.tape.chunks`) ; le render graph saute la passe et le dit ; le
réservoir n'est jamais agrandi pendant une image (il l'est au point de service suivant, compté,
hors de la fenêtre de C-2, comme l'anneau d'envoi). Essai `tape_pool_exhausted_refuses_the_pass`.

**Enregistrer.** Un `PassRecorder` (de rendu, de calcul ou de copie) appartient à une tâche ;
il ne touche que sa bande et ses morceaux de l'anneau d'envoi. Aucune liste n'est « immédiate
», aucune n'est « non parallélisable » : rien de ce qu'on enregistre ne modifie un état
partagé (les descripteurs s'écrivent hors des bandes, §3.7 ; les ressources se créent hors
des bandes). Contrôles faits à l'enregistrement, toujours actifs : un nombre d'arguments dans
ses bornes, des données poussées qui tiennent dans le bloc ; ce sont quelques comparaisons
d'entiers par commande, dont le coût entre dans le chiffre de `bench/gpu-enregistrement`.

**Encoder en commandes natives, par blocs équilibrés.** À la soumission, le nœud parallèle
`NativeEncodeTask` (un `FrameTask` de l'ordonnanceur, sur les workers de frame) encode les
bandes de l'image. Le partage en blocs est fait pour nos bandes :

1. chaque bande fermée connaît son **nombre de mots**, coût réel de son encodage (coupures et
   données poussées comprises) ; une bande dont l'encodage est gardé (ci-dessous) compte pour
   zéro et n'entre dans aucun bloc ;
2. la **cible d'un bloc** est la somme des mots de l'image divisée par le nombre de workers de
   frame **réellement appliqué** à cet instant (`Scheduler::worker_counts()`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
   §4 ; jamais le réglage `task.frame_workers`, qui peut valoir 0 et différer du nombre
   appliqué), compté au moins 1, sans descendre sous `gpu.encode.min_block_words` ;
3. les bandes sont prises **dans l'ordre de soumission** et ajoutées au bloc courant tant qu'il
   reste sous la cible ; une bande n'est jamais coupée (une passe longue est déjà découpée en
   plusieurs bandes par le render graph, et se recoud par la suspension et la reprise
   ci-dessous) ;
4. un bloc donne **un command buffer natif** : regrouper des bandes voisines retire aussi des
   ouvertures, fermetures et entrées de soumission.

Ce partage fait mieux qu'un regroupement à nombre fixe de commandes par tâche : il suit le
nombre de workers réellement appliqué (un seul worker : un seul bloc, en série, sans fil de
plus ; cent workers : cent blocs si le travail les remplit), il compte ce que coûte une bande
et non un nombre de commandes de tailles inégales, il garde l'ordre des files sans
réordonner, et il ne repaie rien pour une bande gardée. Le plancher
`gpu.encode.min_block_words` n'a **aucun nombre écrit** : son défaut est zéro (aucun plancher)
tant que `bench/gpu-enregistrement` n'a pas mesuré, par API, le coût fixe d'un command buffer
natif contre le coût d'un mot ; le banc en tire alors la valeur (le nombre de mots dont
l'encodage coûte autant qu'un command buffer), qui devient le défaut avec son origine.

Dans un bloc, l'encodage est une boucle sur les mots. Chaque poignée se **résout** par la table
des poignées de `t3dd_gpu` (`HandleTable`, un type concret : une lecture et une comparaison de
génération, en ligne, **sans appel virtuel**) ; une poignée périmée ou en retrait saute la
commande, la compte et le dit (`gpu.stale_handle`, `gpu.use_after_destroy`), jamais un accès
invalide. Le seul appel virtuel est celui de la réalisation, **un par bloc**. Chaque worker a
ses réservoirs natifs par image en vol (Vulkan : réserve de command buffers ; Direct3D 12 :
allocateur de listes ; Metal 4 : allocateur de commandes) dans un `WorkerLocal` de
l'ordonnanceur : aucun verrou. *(Précisé le 2026-12-02, l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 218 ; écrit par
l'architecte, validé par DEC-233 après sa conformité : pour les
réserves d'image, le « worker » se lit « la part j du nœud » ; la réserve d'un bloc est la case
(r, j) de sa file, r la région de l'image, j le rang de la part qu'`encode` reçoit (la façon dont
la réalisation connaît r se tranche avec la question laissée à `metal-L1` ; retouché le 2026-12-02
après la troisième conformité de ces retouches, m1, écrit par l'architecte en brouillon, sa
validation revient à l'agent qui conduit, DEC-233), sans `WorkerLocal` ni accès à l'ordonnanceur ; la cellule d'une case et
l'appel par lequel le nœud de l'image fait prendre ses réserves se tranchent avant le code de
`metal-L1`.)*

**Une panique d'un nœud de la carte** (précision du 2026-12-22, demande 111, écrite avec le code ; la
conformité la relit). Le prêt, l'encodage, la soumission et la reprise arrêtent leur panique dans le
nœud (`t3dd_tasks::NodeCatch`). Le tour de l'image échoue par `gpu.node_panicked` ; son étage compte
la perte. L'encodage est parallèle : le nœud de la soumission dit sa faute, une fois tous les workers
finis. La région de l'anneau d'envoi est rendue aussitôt, sauf si un dépôt de l'image la tient encore ou si la carte la lit peut-être (ci-dessous) :
tenue par une image perdue, elle empêcherait l'anneau de changer. L'image
suivante retrouve tout : la liste prêtée, les lots dans leurs cases, les listes remplies, que le nœud
jette. Les formes gardées déjà mises dans une liste ne sont jamais jetées deux fois.

**La région que la carte lit peut-être.** Une panique pendant l'envoi ne dit pas si la carte a reçu la
liste, ni à quelle valeur. La région n'est donc pas rendue : elle passe **en doute**. Le point de service
envoie alors une liste vide sur chaque file native, la file principale en dernier, après les autres. Il
scelle la région à la valeur de cet envoi : la carte l'atteint seulement une fois tout le reste fini. Une
file occupée, ou une liste de l'image encore à envoyer, laisse la région en doute jusqu'au point suivant.
L'anneau ne change pas pendant ce temps. La même règle vaut pour la région d'un envoi de fond qui panique,
et pour une image dont une file refuse la liste alors qu'une autre file a déjà reçu la sienne. Sans
panique, une image ne paie rien. Écarté : tenir la carte pour perdue, qui fermerait tout pour une seule
image. Sous Metal, la panique rend aussi la place de sa file : perdue, la file resterait occupée pour
toujours. Essais `a_region_the_card_may_read_waits_for_the_proof_of_its_end`,
`a_panic_of_a_submission_gives_its_queue_back`.

**La région d'une image n'a qu'une file lectrice** *(précision du 2026-12-22, demande 144)*. Seule la liste
de la file principale lit la région de son image. Une passe d'une autre file native ne peut ni y prendre une
tranche, ni la nommer dans une commande, ni obtenir son `UploadSpan`, ni pousser de données aux shaders
(`push_data`, dont l'encodage prend une tranche ; précision du 2026-12-28, demande 149) : chaque voie est refusée par
`gpu.usage_mismatch`, dès l'enregistrement. Écarté : une région par file native, qui multiplie la mémoire de l'anneau
pour une file que l'image n'emploie pas encore ; ces données passent par un tampon de la carte. Une bande dont l'en-tête ne dit aucune région (`PassRegion::without`) est refusée de même,
sur toute file, dès qu'elle nomme l'anneau : rien ne retiendrait la région qu'elle lit. Avant, elle passait, et une
autre file lisait par elle une région déjà rouverte. Un `UploadSpan` donné à la main à une passe d'une autre file est hors contrat : il vaut
pour la file de la passe qui l'a pris. La région s'ouvre donc quand la file principale a fini, même si une file qui
la suit travaille encore : cette file lit un tampon de la carte. Attendre toutes les files retiendrait l'anneau pour une
lecture que personne ne fait. Une file nouvelle qui lirait la région devrait d'abord entrer dans le sceau. Essais
`an_image_pass_off_the_main_queue_reads_no_region`, `a_region_waits_for_no_queue_that_cannot_read_it`.

La panique de la soumission d'un **dépôt** refuse ce dépôt : sa case, ses comptes et sa région sont
rendus, le drapeau du drainage aussi. Puis elle remonte à celui qui draine. Sans cela, chaque image
suivante serait refusée avant son enregistrement, sans faute de personne. Essais
`a_panic_of_a_node_of_the_card_fails_its_image_alone`, `a_panic_of_a_deposit_gives_its_queue_back`.

**La règle des réserves natives, une seule pour tous les lots.** Une réserve (réserve de
command buffers, allocateur de listes, allocateur de commandes de Metal 4) **n'est remise à
zéro que si aucun lot pris chez elle n'est ouvert, gardé ou en vol**. La frontière tient, pour
chaque réserve, un **compte de lots vivants** et, par file native, la plus haute valeur soumise
par ses lots. **Un lot vit tant que ses pièces ne sont pas revenues à sa réserve** (retouches de
l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 20) : un ajout atomique à l'ouverture d'un lot (`open_batch`, qui lui donne
un jeu de pièces de la réserve), un retrait seulement quand ses pièces lui reviennent (`recycle`
pour un lot soumis, `discard` pour un lot jeté ; sans eux, à la poussée de ses pièces dans la
boîte de retour de sa réserve, ou à la mort d'un lot ouvert, ci-dessous), **jamais à la seule fin de sa soumission sur le
GPU** : une réserve dont les pièces sont dehors, dans un lot soumis pas encore rendu, est
**occupée**, même quand sa valeur est atteinte. La fin sur le GPU est l'autre condition, celle des
valeurs. Ainsi `open_batch` n'ouvre jamais un lot dans une réserve sans pièces rentrées : il ne
crée jamais de pièces sur le chemin de l'image (après l'amorçage, et hors de la faute d'un lot
ouvert lâché, ci-dessous ; essai d'allocation d'`open_batch`, §12), et un jeu rendu ne prend jamais la place d'un autre (chaque `recycle` ou `discard` rend le
jeu de son lot, rien n'est écrasé ni lâché). Le cas que cela ferme : un lot soumis par un autre fil
dont les pièces reviennent au worker après le début de l'image suivante ; la réserve est alors
occupée, `reserve_frame_pools` l'échange, et rien ne s'alloue. Coût : le même ajout et le même
retrait qu'avant, déplacés du retour du GPU au retour des pièces ; rien par image. Essai
`pool_with_parts_out_is_swapped_without_allocating` (un lot soumis, rendu après le début de
l'image suivante : sa réserve est échangée à `reserve_frame_pools`, aucune allocation, aucune
pièce lâchée).

**Les pièces qu'on ne rend pas rentrent seules** (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 32). Une réserve n'a
qu'**un** jeu de pièces (fait à sa création, ou à sa première ouverture si elle est née vide),
toujours à l'un de trois endroits : chez elle (rendu par `recycle` ou `discard`), dehors (dans un
lot ouvert ou soumis), ou dans **sa boîte de retour**, une `ArrayQueue` d'une place de
`crossbeam-queue`, réservée à la création de la réserve, dans ce qu'elle partage avec ses pièces.
Un lot soumis (`SpentBatch`) qui meurt ailleurs que dans un `recycle` vers sa réserve (lâché par
le worker dont la réserve a été échangée, lâché par une faute, ou refusé par `recycle` vers une
autre réserve) **pousse ses pièces dans la boîte de leur réserve**, puis baisse le drapeau
« pièces dehors » (`Release`, après la poussée) ; la réserve les reprend de la boîte, par une
prise, **seulement quand elle n'a pas de pièces chez elle**, quand on la regarde (`is_free`, au
point de service pour une réserve sur la voie de retour, à `reserve_frame_pools` pour celle d'un
worker) ou à l'ouverture, puis attend leur valeur comme après un `recycle`. Ainsi une réserve
échangée revient à son réservoir **avec ses pièces**, et la voie de retour ne garde une réserve
que tant que ses pièces sont dehors ou leur valeur non atteinte. Les pièces tiennent leur réserve
par une **référence faible** (`std::sync::Weak`), et un compte de l'événement de leur file pour
lire leur valeur ; la réserve tient sa boîte : aucun cycle. **La réserve morte avant ses
pièces** : la référence faible ne se relève plus, et les pièces meurent seules, comme avant
(rendues si elles sont libres de se rouvrir, sous Metal 3 leur valeur atteinte, sous Metal 4 le retour de leur envoi reçu ; sinon confiées à la garde des pièces en attente de retour, que le point de service rend, P4 ; l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive), ligne 134) ; une
réserve qui meurt pendant que ses pièces rentrent (référence relevée juste avant) est lâchée par
le fil qui les rentrait, avec sa boîte et ce qu'elle tient, par la même règle. **Deux pièces qui
meurent ensemble** sont celles de deux réserves (un seul jeu par réserve) : deux boîtes, aucune
contention ; une boîte n'est donc jamais pleine, et si elle l'était, les pièces mourraient
seules, sans plantage. **Un lot ouvert lâché** sans `submit` ni `discard` (faute de l'appelant,
ou panique qui déroule la pile) n'a rien donné à la carte : ses pièces sont fermées et rendues
sur place, et sa réserve en refait à sa prochaine ouverture, la seule ouverture qui alloue après
l'amorçage, et seulement après une faute ; le ramener par la boîte demanderait une case vide dans
le lot ouvert, donc un test de plus à chaque commande encodée, pour un chemin de faute (§11).
**Ce que paie chaque chemin** : `submit`, rien de plus ; `recycle` vers sa réserve, rien de
plus ; le retour d'un lot soumis lâché ou refusé, sur le fil qui le lâche, **huit opérations
atomiques, dont trois qui lisent et écrivent** (recompte de l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 37, d'après le
source de `crossbeam-queue` et de la bibliothèque standard) : la relève de la référence faible
(une lecture, une comparaison-échange), la poussée dans la boîte (deux lectures, une
comparaison-échange, une écriture), la baisse du drapeau (une écriture), le rendu de la
référence relevée (une décrémentation), sans allocation ni verrou, sur une ligne de cache que
seule la réserve touche aussi ; la reprise, une prise dans la boîte (deux lectures, une
comparaison-échange, une écriture), seulement quand la réserve n'a pas de pièces chez elle (jamais dans le cas ordinaire, où `recycle` les lui a rendues) ; par
image, rien. Mémoire, hors image : une boîte d'une place par réserve (une allocation à sa
création ; quelques centaines d'octets, ses deux index étant alignés sur la ligne de cache), un
compte de l'événement de plus par jeu de pièces. Aucune marque ni `unsafe` neufs : les pièces
entrent dans la boîte par possession (P173), et la file sans verrou est `Sync` pour des éléments
`Send` (sa documentation, lue). Essais `pool_with_parts_out_is_swapped_without_allocating`
(étendu), `parts_outliving_their_pool_die_alone`, `parts_coming_home_race_their_pool` (§12).

La remise à zéro, tentée par la frontière au moment
où l'on reprend la réserve, exige un compte nul et ces valeurs atteintes ; sinon la réserve
n'est pas touchée, et une réserve du **réservoir de secours** (`gpu.pools.spare`, comptée,
sans attente) la remplace pour l'image, prise au début de l'image (ci-dessous). Trois sortes de réserves, trois types de la frontière : `FramePool`
(celles des workers, par image en vol), `BackgroundPool` (un lot de chargement ou de fond,
soumis hors d'une image et souvent sur une autre file, prend toujours une réserve de fond, à
lui seul, prise au réservoir `gpu.pools.background` et rendue quand les pièces de son lot lui sont
revenues et sa soumission finie sur le GPU, même règle) et `KeptPool` (§ « Garder » ci-dessous). Un lot gardé **ne naît que dans une
`KeptPool`** : `encode_kept(tape, pool: KeptPool) -> KeptBatch` est la seule façon d'en faire
un, et un lot ordinaire ne se convertit pas. **Tenu par** : les types (aucune fonction ne fait
d'un `NativeBatch` un `KeptBatch`) et le compte de chaque réserve. **Coût** : par lot, un ajout
et un retrait atomiques sur un compteur de sa réserve (celui du worker, sans contention), une
écriture de valeur à la soumission ; rien par commande. Essais
`background_batch_survives_frame_pool_reset`, `busy_pool_is_never_reset`,
`kept_batch_survives_worker_pool_resets`. Une passe de rendu découpée sur plusieurs bandes de blocs
différents se recoud par la **suspension et la reprise** d'une passe d'un command buffer au
suivant (Metal 4, A2 ; Vulkan, rendu dynamique suspendu et repris ; Direct3D 12, passes
suspendues et reprises dans un même envoi, M6) ; sous Metal 3, par l'encodeur parallèle natif.
**Fait le 2026-12-30** (demande 106) : les bandes d'une même passe restent dans un seul bloc, donc
dans un seul tampon, et une seule passe de la carte les tient toutes : ni rangement ni relecture
des cibles. Partager une même passe entre plusieurs fils, par les deux voies ci-dessus, reste dû
(spec 331, point 20 (f)).

Sous Metal 3, l'encodeur parallèle natif est ouvert et fermé par la frontière seule, chaque
sous-encodeur fini avant lui (P141 de l'annexe du §10).

**Un lot connaît sa réserve, et une réserve n'est jamais lâchée sous la carte** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive),
lignes 1, 2 et 10) :
- **un lot porte l'identité de sa réserve** (appareil, genre, rang) jusqu'à son retour : la
  frontière refuse de le rendre à une autre réserve (`gpu.pool_mismatch`), et la plus haute
  valeur soumise de la réserve se note **à la soumission** de chacun de ses lots, jamais à son
  retour. Une réserve ne se remet donc à zéro qu'une fois finis, pour Metal, les derniers envois de **ses**
  lots (P38). Essai `batch_returned_to_another_pool_is_refused` : deux réserves sur la même file,
  le lot de l'une rendu à l'autre, refusé ; la seconde ne se remet pas à zéro sous son lot ouvert ;
- **un lot ou une réserve lâchés pendant que la carte travaille** (code appelant fautif, ou arrêt) :
  rien n'attend, puisque cela peut arriver sur un worker de frame, et rien ne s'alloue. Leurs
  objets natifs reviennent à la place que leur origine leur réserve depuis leur prise (un lot à
  sa réserve, par la boîte de retour de celle-ci, l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 32 ; une réserve à son
  réservoir) ; la réserve ne se remet à zéro, et le réservoir ne la
  redonne, qu'une fois son dernier envoi fini pour Metal (P38 : sous Metal 3, sa valeur atteinte ; sous Metal 4, le retour de l'envoi, l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive), ligne 55), et la destruction de l'appareil les rend avec
  le reste. Apple le demande pour Metal 4 : un command buffer se rend « pendant l'encodage ou
  après que le GPU a fini de l'exécuter » (*Understanding the Metal 4 core API*, lu le
  2026-11-27), et un allocateur ne se remet à zéro que si « tous les command buffers dont la
  mémoire vient de lui sont finis » (fiche `MTL4CommandAllocator.reset()`, lue). Ce chemin est
  celui d'une faute : il est compté, le compte publié par `gpu.status`, et dit
  (`gpu.pool_dropped_in_flight`). **Cette garde reste, même là où la machine de mesure ne la
  montre pas utile** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 22) : sous Metal 4, Apple n'autorise le rendu d'un
  command buffer que pendant l'encodage ou une fois fini, et ne dit rien d'un allocateur rendu en
  vol ; sous Metal 3, la fiche `MTLCommandBuffer` (lue le 2026-11-27) ne dit pas que la file
  retient un command buffer validé. Qu'une machine retienne ces objets elle-même n'est pas un
  contrat (non vérifié, §13.3) ; la garde ne coûte rien sur le chemin d'une image (elle ne joue
  que sur un lot ou une réserve lâchés en vol) ;
- **un tas lâché par son créateur pendant que la carte lit une ressource placée dans ce tas**
  (P182) : le créateur (`HeapCreator`) ne rend jamais le tas à sa mort ; le tas revient au point
  de service, comme à son retrait, et n'est rendu qu'en deux temps, une fois ses dépendants nuls
  (chaque ressource placée le retient, §3.12 point 5) et l'époque notée atteinte, après sa sortie
  de l'ensemble de résidence (P82). Qu'une ressource placée retienne elle-même son tas sous
  Metal n'est écrit dans aucune page lue : rien n'en dépend. Coût : nul sur le chemin d'une
  image (le tas passe de main en main, P172). Essai `heap_creator_dropped_in_flight_keeps_its_heap` ;
- **le point de service lâché pendant que la carte travaille** (P183) : il possède l'ensemble de
  résidence, attaché aux files. À sa mort, l'ensemble et ses listes reviennent à l'appareil, qui
  en redonne la garde au prochain point de service demandé, et ne le rend qu'à la destruction de
  l'appareil (F3, après l'attente unique). Que les files retiennent un ensemble attaché n'est
  écrit dans aucune page lue (non vérifié) : rien n'en dépend. Coût : nul sur le chemin d'une
  image. Essai `service_point_dropped_in_flight_keeps_the_set`. **l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 3** : le
  point de service se prend par `take_service_point()` ; **une seule règle à sa mort** : tout ce
  qu'il tient revient à l'appareil par une `ArrayQueue` d'une place, l'ensemble, ses listes, la
  réception du retour des tas avec les tas encore dans le canal, et les tas en cours de rendu en
  deux temps ; le point de service suivant les reprend et finit leur rendu ; à F3, tout est vidé,
  puis rendu après l'attente unique, ou gardé et compté (l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 2 ; P182, P183) ;
- **la destruction de l'appareil** (F3, P4), hors image (arrêt du module), dans cet ordre :
  (1) le veilleur cesse d'armer des notifications ; (2) **une seule** attente, au plus
  `gpu.device.close_wait_ms`, que chaque file atteigne sa dernière valeur soumise (elle couvre
  aussi les valeurs armées, qui n'en dépassent aucune), puis, sous Metal, que chaque bloc de
  notification armé ait fini, dans la même échéance (une valeur atteinte ne dit pas que le bloc a
  tourné : le fil qui détruit lit le compte des notifications en vol et, non nul, dort par pas de
  `gpu.device.metal_close_step_us` ; §3.11, l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 34), puis, sous Metal 4, que Metal ait rendu le retour de chaque envoi (chaque marque de retour rendue jusqu'à sa valeur armée, relue au même pas, dans la même échéance) ; (3) atteinte : tout est rendu, lots et
  réserves revenus en vol compris, bloc et écouteur du veilleur en dernier. Délai dépassé (carte
  bloquée) : les objets natifs, bloc et écouteur compris, sont **gardés jusqu'à la fin du
  processus**, jamais rendus sous la carte ; leur nombre est dit par `gpu.device.closed`.
  **L'arrêt du module est donc retenu une fois, au plus `gpu.device.close_wait_ms`** (2 s par
  défaut). **Après une perte de l'appareil**, la frontière n'attend pas (les valeurs peuvent ne
  jamais venir, et ce que la carte fait encore n'est pas vérifié, P4) : les objets de l'appareil
  perdu sont gardés jusqu'à la fin du processus ; avec `gpu.lost.policy = reopen`, cela fait au
  plus les objets de `gpu.lost.max_reopens` + 1 appareils, dits par `gpu.device.closed`. Essai
  `device_dropped_with_work_in_flight_frees_nothing_early`. **Une surface encore vivante**
  (l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 6 ; demandé par `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, dont l'arrêt n'attend plus la fin de ses
  surfaces) : F3 **n'attend pas** la surface. Le cœur natif de l'appareil (l'appareil, ses files,
  et ce qu'une surface emploie à sa fin) est possédé ensemble par l'appareil et ses surfaces
  vivantes (une possession partagée, comptée) ; F3 fait son attente unique, refuse toute soumission
  ensuite, rend ce que rien ne tient, et la fin de la dernière surface rend le cœur **sans rien
  attendre** (la carte a fini, ou les objets sont gardés). **Comment finit une surface après F3**
  (il n'y a plus ni point de service ni file de retrait) : si l'attente unique de F3 a été
  atteinte, la fin de la surface retire et rend directement, sans attente, ce que la file de
  retrait aurait rendu (l'ensemble de résidence de la couche hors des files sous Metal 4, la chaîne
  et ses images, ses sémaphores sous Vulkan, sa chaîne d'échange sous Direct3D 12), puisque la
  carte a fini tout ce qui a été soumis ; si le délai de F3 a été dépassé, ou après une perte,
  tout est gardé jusqu'à la fin du processus et compté. Sous Vulkan, le cœur partagé comprend
  aussi **l'instance et le chargeur** : la surface native est une enfant de l'instance, et ne se
  détruit qu'avant elle (règle de `vkDestroyInstance` non relue mot à mot ici, lot
  `vulkan-pont-L1`). Rien ne bloque, rien n'est perdu ;
  coût : un incrément et un décrément atomiques par surface, rien par image ; après une perte,
  inchangé. Écartée : étendre l'attente de F3 à la dernière surface, qui retiendrait l'arrêt jusqu'à
  `gpu.device.close_wait_ms` à chaque fermeture, pendant que la surface attend le fil principal.
  P194 ; essai `surface_outlives_its_device_without_waiting` ;
- **les réservoirs restent dans la frontière.** `FramePool`, `BackgroundPool`, `KeptPool`, le
  réservoir de secours, l'emprunt au réservoir de fond et la croissance au point de service
  (P114 à P116, P152) sont écrits par la frontière, comme le dit F15. Les déplacer dans la
  réalisation obligerait la frontière à rendre public le compte et les valeurs de chaque
  réserve, une surface de plus, pour aucun gain : la prise d'une réserve coûte la même
  comparaison des deux côtés. Lots : `FramePool`, `BackgroundPool`, secours et emprunt dans la
  seconde partie de `metal-pont-L1` ; `KeptPool` et `encode_kept` avec `metal-pont-L2`.
  **Rendre un lot à sa réserve** (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 2) : deux fonctions de F15, un seul code de
  refus, `gpu.pool_mismatch` (le seul nom ; le code ne garde pas d'autre nom). `recycle` rend un
  lot soumis : ses pièces reviennent à sa réserve, qui ne les rouvre qu'une fois la valeur de ce
  lot atteinte ; refusé vers une autre réserve (`gpu.pool_mismatch` : une faute, ou le worker
  dont la réserve a été échangée), le lot rentre seul chez la sienne par sa boîte de retour, et
  rien n'est lâché (l'ancien texte `008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1` (archive), ligne 32). `discard` rend un lot encodé qu'on ne soumet pas (la passe annulée du §3.11) : il
  ferme l'encodeur ouvert et le command buffer, suit la chaîne de ses cases de lecture (lien lu
  avant `Writing → Free`, §3.13), ferme son jeton d'époque et rend ses pièces, sans attente ni
  allocation ; rien n'a été soumis, la carte n'en a rien. Essais
  `batch_returned_to_another_pool_is_refused` (les deux fonctions),
  `discarded_batch_frees_its_readback_slots`. `gpu.pool_busy` reste le refus de la frontière quand on lui tend une réserve encore occupée
  (une faute de l'appelant, que `reserve_frame_pools` n'a pas) ; `gpu.pool_exhausted` dit qu'il
  n'y a plus rien de libre.

**Les réserves d'une image se prennent au début de l'image, avant tout enregistrement et toute
acquisition d'une image de surface.** La règle ci-dessus s'applique une fois par image, par
`reserve_frame_pools` (F15), que le nœud qui ouvre la part GPU de l'image appelle en premier
(posé par le render graph au début de son graphe, §13.6). Pour chaque worker de frame appliqué
à cet instant (le nombre de blocs de l'image est ce nombre-là, point 2 ci-dessus), la frontière
lit le compte de lots vivants de sa réserve d'image et les valeurs soumises par ses lots, sans
la toucher : une lecture atomique et une comparaison par worker (compte d'opérations, non
mesuré ; `bench/gpu-enregistrement` le chiffre). Entre cette lecture et
l'ouverture du lot, rien ne peut occuper la réserve : seul ce worker y ouvre des lots, et une
valeur atteinte ne recule pas. Une réserve occupée est remplacée, pour cette image, dans cet
ordre, de l'issue la moins chère pour le joueur à la plus chère :

1. par une réserve du **réservoir de secours** (`gpu.pools.spare`) ;
2. à défaut, par une réserve libre du **réservoir de fond** (`gpu.pools.background`) créée pour
   la même famille de files que la file du lot. Vulkan : un command buffer « doit avoir été
   alloué d'une réserve créée pour la même famille de files » que la file qui le reçoit
   (VUID-vkQueueSubmit2-commandBuffer-03878, fiche lue le 2026-11-27) ; Direct3D 12 : un
   allocateur et sa liste ont le genre de la file (règle non relue aujourd'hui, lot
   `d3d12-L1`) ; Metal 4 : qu'un allocateur de commandes ne soit lié à aucune file n'est pas
   vérifié (lot `metal-L1`), et d'ici là la même règle de famille s'y applique. **Sous Metal, la
   famille d'une réserve est le rang de sa file native** (Metal 3 : un command buffer naît de sa
   file ; Metal 4 : la règle la plus stricte, tant que ce n'est pas vérifié ; l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive),
   ligne 3). Chaque réserve
   porte la famille et le genre pour lesquels elle a été créée : une comparaison (P152). La
   règle des réserves n'en change pas : la réserve empruntée compte ses lots comme les autres,
   n'est remise à zéro qu'à compte nul et valeurs atteintes, et revient à son réservoir
   d'origine au point de service où c'est le cas. L'emprunt se fait **sans attente ni
   allocation** (une prise atomique sur la file sans verrou du réservoir). **Cette file**
   (l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 3) : une `ArrayQueue` de `crossbeam-queue` 0.3.14 (la clé du workspace que
   `t3dd_collections` prend déjà), réservée à sa création à **la borne de croissance du
   réservoir** (sa taille de départ fois `gpu.pools.max_growth_factor`, une allocation, hors image ;
   ce réglage prend donc effet au rechargement du module, §9), pour qu'une croissance au point de
   service n'ait jamais à changer de file, `Sync` pour des éléments `Send`
   seulement (son source, `src/array_queue.rs`, lu le 2026-11-28 : `unsafe impl<T: Send> Sync`),
   ce qu'est une réserve (P173, P174) : plusieurs fils prennent (le nœud qui réserve les réserves
   d'une image, les workers de fond), et une réserve n'est jamais partagée, elle passe de main en
   main. Une prise ou un rendu : une comparaison-échange sur la tête ou la queue (`SeqCst`), une
   lecture `Acquire` et une écriture `Release` du tampon de la case, d'après ce source ; sous
   concurrence, la boucle recommence tant qu'une autre prise est en cours, sans borne écrite, et
   cède le cœur par `std::thread::yield_now` (`Backoff::snooze`, `crossbeam-utils` 0.8.23,
   `src/backoff.rs`, lu) : court, sans verrou ni sommeil ; aucune allocation. Les voies sans dépendance de plus sont écartées : `std::sync::mpsc` n'a
   qu'un receveur ; `arc-swap` veut des éléments `Sync` ; une case de la table des objets qui
   tiendrait une réserve demanderait un verrou par case ou une `UnsafeCell` (écartée par
   l'ancien texte `001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4` (archive), ligne 25). **Un fil qui meurt avec des réserves en main** : elles sont lâchées
   en déroulant sa pile, donc reviennent à leur réservoir comme une réserve lâchée en vol
   (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 1), la file ayant toujours la place de toutes les siennes ; un arrêt du
   processus sans déroulement n'a plus rien à rendre. **La réservation des réserves d'une
   image** se fait par `reserve_frame_pools(&self, pools: &mut [FramePool]) -> Result<(),
   PoolExhausted>` : l'appelant tient un tableau réservé, une case par worker de frame appliqué,
   chaque case tenant la `FramePool` de son worker ; pour chaque réserve occupée, la frontière
   l'échange contre une réserve libre du secours, puis du fond, et la réserve occupée part dans la
   file d'attente de retour de l'appareil (une `ArrayQueue` dont la capacité est la somme des bornes
   des réservoirs de secours et de fond), d'où elle revient à
   son réservoir au point de service où son compte est nul et ses valeurs atteintes ; sans
   allocation. Une prise qui échoue en chemin défait les échanges déjà faits, dans l'ordre inverse,
   puis rend `gpu.pool_exhausted` : le tableau est rendu tel qu'il était. Le sens inverse est
   écarté, par écrit : un lot de fond ne prend **jamais** une réserve de secours, parce qu'il peut
   attendre un point de service sans que le joueur le voie, et l'image non. L'emprunt ne sert
   que là où des lots de fond tournent sur la famille de la file de l'image (file de fond
   repliée sur la file principale, calcul asynchrone sur la famille de la file de fond) ; ailleurs
   il ne trouve rien, et c'est dit par le compte du refus ;
3. **à défaut, l'image est sautée** : c'est le seul cas, quand tout ce qui pouvait la servir est
   vide. `reserve_frame_pools` rend le refus nommé `gpu.pool_exhausted { reservoir: spare, size }`,
   qui nomme les réglages qui fixent les deux réservoirs. L'unité sautée est **l'image**, pas la
   passe : une passe retirée d'un graphe fixé laisserait les suivantes sans leurs entrées et la
   chaîne des dispositions fausse (§3.9). La décision tombe **avant l'enregistrement et avant
   toute acquisition**, sur les trois chemins de présentation (`compose`, `copy` et `direct`,
   §3.20) : rien n'est enregistré ni soumis, et **aucune image de la chaîne n'est prise**. **Ce que
   voit le joueur** : l'image précédente reste à l'écran une période de plus, comme une image en
   retard, sur les trois chemins, puisque l'écran garde la dernière image présentée. Le travail
   du processeur de cette image (enregistrement, encodage) n'est pas fait du tout, donc pas
   perdu.

- **réservoir de fond vide**, pour un lot de chargement ou de fond (worker de service, hors de
  l'image) : même refus, `reservoir: background`. Le travail de fond n'est pas lancé : il reste
  dans sa file et repart au point de service suivant, après la croissance. **Ce que voit le
  joueur** : rien dans l'image ; le chargement ou le travail de fond finit un peu plus tard ;
- **dans les deux cas** (image sautée, lot de fond refusé) : le compte de refus du réservoir monte (publié par `gpu.status`), et
  l'événement de journal `gpu.pool_exhausted` part une fois par point de service où il y a eu
  des refus, avec leur nombre. Au **point de service suivant**, hors de l'image, la frontière
  agrandit le réservoir d'autant de réserves qu'il y a eu de refus depuis le dernier point (au
  moins une), sans dépasser `gpu.pools.max_growth_factor` fois sa taille de départ ; chaque
  croissance est comptée et dite (`gpu.pools.grown`). À la borne, le réservoir ne grandit plus
  et le refus reste dit : le manque ne vient plus d'un pic mais d'une carte qui n'avance plus,
  que le délai de garde voit (`gpu.watch.hang_ms`). Une réserve de secours revient au
  réservoir au point de service où son compte est nul et ses valeurs atteintes.

**Pourquoi cela n'arrive pas en régime établi.** La réserve d'un worker pour l'image i est
reprise à l'image i + `gpu.images_in_flight_capacity`, et la borne des images en vol (au plus
`gpu.images_in_flight_capacity` − 1 images en vol, plus celle qui s'enregistre, §9) ne laisse
commencer cette image qu'une fois les valeurs de l'image i atteintes : la réserve est alors
libre, et le secours ne sert pas. Il ne sert que dans un cas de bord : un lot jeté ou une
soumission finie dont la frontière n'a pas encore vu le décompte quand le worker reprend sa
réserve. Le réservoir de secours en tient une par worker de frame, soit une image entière de
cas de bord : il faut deux images de suite pour le vider, et un réservoir de fond sans réserve
libre de la même famille, pour sauter une image. Le réservoir de fond en tient une par
worker de service et par image en vol, soit autant de lots de fond en vol que la file de fond
peut en porter pendant que les images avancent. Les deux tailles sont des règles sur des faits
lus (nombre de workers appliqué, capacité d'images en vol), pas des nombres. **Essais**
`empty_spare_reservoir_skips_one_image_and_grows`, `empty_background_reservoir_defers_the_job_and_grows`,
`steady_state_never_takes_a_spare`, `spare_empty_borrows_a_background_pool_of_the_same_family`,
`background_lot_never_takes_a_spare`.

**Garder** (D16, EX-9). Une bande fermée peut être **gardée** : le render graph la reprend
telle quelle pour une passe inchangée. Une bande qui écrit une case de lecture ne se garde pas
(`gpu.kept_tape_writes_readback`, §3.13). Ses données poussées sont alors copiées une fois dans
une plage durable (`RangeBuffer`), pour ne plus dépendre de l'anneau d'envoi d'une image. *(Précisé le 2026-12-02, l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 220 : les données poussées sont des mots de la bande, durables par construction, rien n'est copié ; une bande qui nomme l'anneau d'envoi ne se garde pas, `gpu.kept_tape_names_upload_ring` ; la forme native d'une bande gardée est faite au point de service du module, dans `gpu.kept.service_budget_us` ; elle part dans l'envoi unique de sa file, vérifiée au plan.)* *(Précisé le 2026-12-29, demande 214 :
chaque réalisation garde les données poussées avec sa forme native. L'encodeur demande à la couche où
elles vont (`HandleTable::pushed_home`) : la région de l'anneau de l'image, ou la forme (`PushedHome`).
La réalisation les écrit une fois, au point de service, dans une place de la case de la forme : un tampon
durable, ou les commandes elles-mêmes quand elles portent des constantes. Elle rend cette place avec la
case, une fois la dernière soumission passée. Une image qui reprend la forme ne copie rien et ne prend
rien dans l'anneau. La carte simulée le fait. Metal ne porte pas encore de forme native : sa bande gardée
s'encode à chaque image, jusqu'au lot `metal-pont-L2`, qui passe par cette porte.)* L'attente entre deux essais faute de résidence double à chaque refus, jusqu'à `gpu.kept.residence_retry_max_points` points de service. La
réalisation garde aussi son **encodage natif** :

- **Vulkan et Direct3D 12** : le command buffer (ou la liste) déjà enregistré se soumet de
  nouveau (Vulkan : sans le drapeau d'usage unique ; Direct3D 12 : liste fermée réexécutée),
  un par image en vol. **Une forme gardée a sa propre réserve** : sa réserve de command buffers
  (Vulkan) ou son allocateur de liste (Direct3D 12), jamais celle du worker, que l'on remet à
  zéro à chaque image (remettre à zéro une réserve remet tous ses command buffers à l'état
  initial, `vkResetCommandPool` ; remettre à zéro un allocateur dont une liste est encore en
  vol est « un comportement indéfini », fiche `ID3D12CommandAllocator::Reset`, lues le
  2026-11-27). Ces réserves (`KeptPool`) viennent d'un **réservoir réservé à l'ouverture**
  (`gpu.kept.pools` réserves, prises par une opération atomique sur une file sans verrou quand
  une bande devient gardée, rendues au réservoir par le rendu en deux temps de la forme gardée,
  après la fin du GPU, et remises à zéro seulement là) ; la forme gardée nomme sa réserve, qui
  est donc retenue par le compteur de dépendants tant qu'elle vit. Réservoir vide : la bande
  n'a pas de forme native gardée et se réencode à chaque image, ce qui est compté
  (`gpu.kept.pools_empty`). Mémoire : une réserve et la mémoire de commandes de sa liste par
  copie gardée et par image en vol, prises au pilote à l'ouverture (taille non mesurée) ; rien
  sur le chemin d'une image, sinon la prise atomique. Essai
  `kept_batch_survives_worker_pool_resets` ;
- **Metal 4 et Metal 3** : un command buffer Metal est à usage unique, mais un **tampon de
  commandes indirectes se réexécute** d'une soumission à l'autre (A8). Une bande gardée dont
  les commandes tiennent dans un tel tampon (poser un pipeline et des tampons, dessiner ;
  l'état qu'il ne porte pas vient de l'encodeur, A8) est encodée **une fois** par le processeur
  dans un tampon indirect à elle, créé et encodé sur une tâche de fond (d'ici là, elle est
  réencodée à chaque image) ; chaque image n'encode plus que l'ouverture de la passe, ses
  coupures et **une** exécution de ce tampon, précédée de la vérification de ses objets dans
  le jeton du lot de l'image (ci-dessous). Une bande qui contient ce qu'un tampon indirect
  ne porte pas (copies, coupures au milieu, phases de tuile) est réencodée à chaque image
  (c'est une boucle sur des mots). La frontière crée le tampon indirect pour les genres de
  commandes et le nombre de liaisons de la bande qu'elle y encode (P142). Les pipelines de rendu sont créés avec la permission d'un
  tampon indirect, que le niveau 1 demande déjà (§3.15). Réglage `gpu.metal.kept_tape_icb`
  (`auto`, `off`) ; `auto` le prend pour toute bande qui s'y prête ; `to_measure` :
  `bench/gpu-enregistrement` (coût d'une image dont toutes les bandes sont gardées) et
  `bench/scene-immobile-gpu` ; si le réencodage gagne au-delà du bruit (DEC-130), le défaut
  devient `off`.

Une scène immobile soumet donc des encodages gardés, ou rien.

**Une forme native gardée n'est jamais réexécutée si elle nomme un objet en retrait ou rendu**
(EX-3, CL-14), sur chaque API où une bande gardée prend une forme native réexécutée : le
command buffer ou la liste resoumis (Vulkan, Direct3D 12), le tampon de commandes indirectes
exécuté à chaque image (Metal). L'en-tête d'une bande déclare ses ressources ; la réalisation
note en plus, à l'encodage de la forme gardée, la liste des **objets natifs nommés en direct**
(cibles, tampons de sommets et d'indices, tampons d'arguments, pipelines, tampon indirect ; les
ressources lues par indice passent par la table, §3.7), avec la génération de chacun et la
valeur du **compteur de retraits** de l'appareil, lue au début de cet encodage, dans son
jeton, avant les marques. Sous Metal, cet encodage se fait sur une tâche de fond et n'est jamais soumis :
son jeton est ouvert puis jeté autour de lui (§3.12 point 8). Avant **chaque** réexécution — dans `resubmit_kept` (Vulkan,
Direct3D 12), ou à l'encodage de l'exécution du tampon indirect gardé dans le lot de l'image
(Metal) — la frontière appelle `KeptObjects::verify`, qui demande le jeton ouvert du lot : si
le compteur n'a pas bougé, rien à faire (une lecture atomique) ; sinon, la génération **et** la
marque de retrait de chaque objet sont lues, et une forme qui en nomme un rendu ou en retrait
est **jetée et refaite** à partir de la bande, ce qui saute la commande fautive et la dit
(`gpu.use_after_destroy`). Le protocole, l'ordre des opérations et la preuve sont au §3.12
point 3 ; la vérification est faite **dans la crate-frontière** (§10, invariant 1) : aucune
fonction sûre ne réexécute un objet natif rendu. Essais
`kept_tape_after_destroy_is_not_resubmitted` (Vulkan, Direct3D 12, référence) et
`kept_indirect_buffer_after_destroy_is_not_executed` (Metal).

**Pourquoi une bande et pas l'encodage direct** (Q-2) : elle permet d'encoder en parallèle
sans objet natif dans les tâches de rendu, de garder le travail d'une image à l'autre, de
rejouer le modèle strict sur Metal (le vérificateur lit les bandes), de nommer la passe et
les ressources d'une panne (le rapport lit la bande fautive), et de donner à un backend de
console **une seule fonction à écrire** (encoder un bloc de bandes). Son coût est l'écriture
puis la lecture de quelques mots par commande ; avec un rendu piloté par le GPU, une image
**typique** compte des centaines de commandes processeur, pas des centaines de milliers. Le
réservoir, lui, est réservé pour le **pire cas** que l'on accepte sans refus *(porté en place le 2026-12-03 depuis l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 224, validée ; le report écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)*, tant que `gpu.tape.chunk_bytes`, `gpu.tape.chunks` et `gpu.tape.reservoir_max_bytes` suivent leurs règles ; un de ces réglages posé à la main peut la faire refuser, ce que la préparation dit (l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) ligne 224)
(`gpu.tape.commands_per_image`, 65 536 par défaut : la chaîne de repli du pilotage par le GPU,
qui peut finir en boucle de dessins indirects, l'interface et les dessins de débogage d'un
éditeur) ; les deux chiffres ne se contredisent pas, le premier est l'usage attendu, le second
la réserve. `bench/gpu-enregistrement` compare la bande à un encodage direct sur Metal ; si
l'encodage direct gagne au-delà du bruit (DEC-130), la bande devient optionnelle par passe
(passes « directes »), sans changer `PassRecorder` (§11).

