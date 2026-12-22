# gpu — 3.8 Mémoire GPU : genres, tas, sous-allocation, alias, mémoire séparée … 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15) (partie 2/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15)

**Quatre files logiques** (`QueueRole`) : `Main` (graphique, calcul, copie), `Compute`
(calcul asynchrone), `Copy` (transferts), `Background` (calcul de fond à basse priorité,
DEC-173). À l'ouverture, une table (`QueueMap`) dit pour chacune la file native qui la sert,
ou la file logique où elle est **repliée**. Chaque file logique a son **compteur** de 64 bits,
qui ne fait que croître.

- **Une soumission** porte des bandes et des attentes (`TimelinePoint { role, value }`) ; elle
  **reçoit** son signal : c'est la crate-frontière qui tient la valeur suivante de chaque file
  native et la rend à `submit`, jamais l'appelant qui la fournit (Vulkan exige qu'une valeur
  signalée sur un sémaphore à compteur soit plus grande que sa valeur courante et ne s'en
  écarte pas de plus que `maxTimelineSemaphoreValueDifference`, règles VUID-VkSubmitInfo2-semaphore-03882
  et -03883, chapitre des command buffers de la spécification, lu le 2026-11-27). Une attente
  n'est acceptée que vers une valeur **déjà soumise** de sa file, et à moins de la limite de
  l'appareil de la valeur atteinte (VUID-VkSubmitInfo2-semaphore-03884) : deux comparaisons par
  attente. Une file repliée garde son compteur à elle : la
  couche tient la correspondance entre ses valeurs et celles de la file qui la porte ; une
  attente entre deux files repliées sur la même file native disparaît, mais **l'ordre de la file
  ne suffit pas seul** à ordonner deux passes (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](001-gpu-sommaire-et-validation.md), ligne 1) : **la couche** change
  elle-même l'attente disparue en une coupure au début du lot qui attendait, posée par la frontière
  à l'encodage de sa première passe (Metal 3 : l'attente de la fence de la file ; Metal 4 : une
  barrière de file ; Vulkan : une barrière dont la première portée couvre les commandes plus tôt
  dans l'ordre de soumission, non relue mot à mot ici, lot `vulkan-L1` ; Direct3D 12 : une
  barrière, non relue, lot `d3d12-L1`), aux étages les plus larges ; l'appelant n'en pose aucune
  et ne voit aucune différence. Coût : un message par attente disparue. Essai
  `folded_queue_wait_becomes_a_cut`. Le contrôle des accès
  déclarés compte alors cette coupure comme celle de la frontière de la passe qui attend. **Aucun code appelant ne change** selon que les files sont réelles ou repliées
  (EX-5, Q-9).
- **Par API** : Direct3D 12, une fence à valeur par file native ; Vulkan, un sémaphore à
  compteur par file native ; Metal, un événement partagé par file native (lisible par le
  processeur). L'attente d'une autre file devient l'attente native de sa valeur.
- **Priorité de la file de fond** : Vulkan, priorité globale basse si l'extension est lue ;
  Direct3D 12, la priorité globale « au repos » d'une file créée avec la priorité dynamique,
  si le système l'accepte (M7 ; la spécification dit qu'elle vaut pour tout le groupe
  d'ordonnancement de la file : la file de fond en a un à elle) ; Direct3D 12 n'a **pas** de
  priorité basse à la création (normale, haute, temps réel seulement, M7) : sans la priorité
  dynamique, la file de fond y tourne à la même priorité que la file principale, et les
  **tranches bornées** (`offload.background.slice_us`) s'y appliquent comme sous Metal ;
  Metal : aucune priorité de file trouvée (§3.5) : la file de fond y est **repliée en tranches
  bornées** soumises après l'image, jamais avant (DEC-173). La règle est la même partout :
  priorité basse lue et acceptée, sinon tranches.
- **L'asynchrone n'est jamais présumé** (B-GPU-3) : `gpu.queue.compute` vaut `auto`, dont la
  règle est « réelle si l'appareil a une file de calcul distincte et que la table de
  politique mesurée de `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` a au moins une paire gagnante ; repliée sinon » ;
  sur Metal, repliée tant que B-GPU-3 n'a pas montré de gain (§3.2 P-7).

**Les coupures de synchronisation** (`SyncCut`), émises par le render graph, groupées par
frontière de passe, une seule écriture par lot de coupures :

| Coupure | Sens | Direct3D 12 | Vulkan | Metal 4 | Metal 3 |
|---------|------|-------------|--------|---------|---------|
| `Stages { before, after, before_access, after_access }` | les écritures des étages `before` sont visibles des étages `after` | barrière globale renforcée | barrière mémoire de `synchronization2` | barrière de file consommatrice entre passes ; **dans une passe : barrière de file, puis barrière d'encodeur** (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](001-gpu-sommaire-et-validation.md), ligne 1) | fence de la file, mise à jour par chaque passe en se fermant, attendue par la passe qui suit la coupure (une coupure au milieu d'une passe de rendu ou de copie la ferme) ; **dans un encodeur de calcul : l'attente de cette fence posée à la coupure, puis la barrière mémoire** (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](001-gpu-sommaire-et-validation.md), ligne 1) |
| `Layout { texture, range, from, to }` | changement de disposition d'une image | barrière de texture renforcée | barrière d'image | ignorée (Metal n'a pas de disposition) | ignorée |
| `Alias { before, after }` | une plage passe d'une ressource placée à une autre | barrière d'alias | barrière d'image ou de mémoire à disposition indéfinie | barrière de file (ressources non suivies) | fence |
| `Handoff { resource, from, to }` | une ressource change de file | disposition commune, attente du compteur | transfert de propriété de famille (mode exclusif) ou rien (mode concurrent) | rien de plus que l'attente du compteur | idem |
| `Discard { texture }` | le contenu n'importe plus | rejet du contenu | disposition indéfinie | action de chargement « ne rien garder » | idem |

Nos étages et nos accès sont **les nôtres** (`StageMask`, `AccessMask`, `Layout`), du modèle
le plus fin des trois API ; chaque réalisation n'en garde que ce que son API connaît (Metal
ignore les dispositions et regroupe les lectures : Q-3). Contre la limite d'Apple sur les
barrières dont l'« après » est l'étage fragment (§3.2 P-8), Metal 3 passe par une fence entre
passes de rendu. Une fence attendue est toujours une fence mise à jour plus tôt dans l'ordre de
soumission, et la paire d'un transfert de propriété de Vulkan (libération, acquisition) est
émise des deux côtés à partir d'une même coupure : la frontière écrit les deux (P139, P140).

**Les coupures sous Metal, règles lues** (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 7 ; pages d'Apple lues le
2026-11-27 : *Resource synchronization*, *Synchronizing passes with a fence*, *Synchronizing
passes with consumer barriers*, fiches `MTLFence` et
`MTL4CommandEncoder.barrier(afterQueueStages:beforeStages:visibilityOptions:)`) :
- **Metal 4** : une coupure `Stages` entre passes devient **une** barrière de file consommatrice
  posée dans la passe qui consomme, avec les étages attendus et les étages qui attendent dans le
  même appel : Apple dit qu'une barrière « ordonne le travail, pas les autres barrières », et que
  deux barrières ne se composent pas par un étage commun sans travail entre elles ; la frontière
  n'enchaîne donc jamais deux barrières pour en faire une. Les étages peuvent nommer des étages
  sans rapport avec l'encodeur courant (fiche lue). **Dans une passe** (une coupure entre deux
  commandes d'une même passe ; amendement 5, ligne 1, après son contrôle) : **deux messages, la
  passe restant ouverte**. D'abord la barrière de file, `barrierAfterQueueStages:beforeStages:` :
  « Encode a barrier that guarantees that any subsequent work you encode in the current command
  encoder that corresponds to the `beforeStages` stages doesn't proceed until Metal completes all
  work prior to the current command encoder corresponding to the `afterQueueStages` stages » ; elle
  attend donc les passes d'avant (un effacement fait dans une passe de rendu d'avant, sans coupure
  entre elles). Puis la barrière d'encodeur, `barrierAfterEncoderStages:beforeEncoderStages:` :
  « Encode a barrier that guarantees that any subsequent work you encode in the *current command
  encoder*, corresponding to `beforeEncoderStages`, doesn't begin until all prior commands in this
  command encoder, corresponding to `afterEncoderStages`, completes » ; elle attend les commandes de
  la même passe. La barrière d'encodeur seule ne suffit pas : elle n'attend rien des passes d'avant.
  (Documentation des deux méthodes dans `objc2-metal` 0.3.2, `MTL4CommandEncoder.rs`, reprise des
  en-têtes d'Apple, lue le 2026-11-28.) La page *Synchronizing passes with consumer barriers* (lue le
  2026-11-28) pose dans son exemple la barrière de file « just before the dispatch command stage in
  the second pass », et dit qu'elle « temporarily blocks the GPU from running the specific stage types
  you pass to the `beforeStages` parameter in the current pass, and all subsequent passes in the same
  queue » : posée au milieu d'une passe, elle retient les étages nommés **de toute la passe**. La même
  documentation dit que « Metal can reorder the exact point where it applies the barrier » : **seul
  le sens de ce déplacement n'est pas écrit** ; d'après la page des barrières consommatrices, il est
  plus tôt (toute la passe), ce qui reste juste et ne coûte que du recouvrement : non vérifié sur ce
  seul point. Voie prudente si cette lecture tombe : fermer la passe, puis la barrière de file au
  début de la suivante (la voie que le code suit aujourd'hui). Coût : deux messages par coupure dans
  une passe, contre une fin, une création d'encodeur et une barrière pour la voie prudente ; non
  mesuré, `bench/gpu-enregistrement` ;
- **Metal 3** (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](001-gpu-sommaire-et-validation.md), ligne 1, qui remplace la règle d'une fence par lot) : **une fence par
  file native**, possédée par l'appareil, que **chaque passe met à jour en se fermant**, à l'étage
  le plus large de la passe (P139) ; une coupure fait attendre cette fence à la passe qui la suit,
  qu'elle soit dans le même lot ou au début du lot suivant de la file. Apple, mot à mot : « The
  GPU pauses before running the commands you encode in the consuming pass after the wait command
  until the GPU runs all update commands you encode for the same fence in the other **relevant**,
  producing passes » ; « A fence resolves access conflicts between commands in different passes
  that you submit to the same command queue, including the passes you commit in other command
  buffers » ; « the GPU can run multiple commands at the same time, including those from: Multiple
  passes » (*Synchronizing passes with a fence*, lue le 2026-11-28). **Lu, interprété** : une
  attente attend les mises à jour de la fence encodées dans les passes d'avant de la file, chaque
  passe étant « pertinente » parce qu'elle la met à jour ; la page ne décrit que le réemploi d'une
  fence « après une attente », rien d'une fence mise à jour N fois avant une attente : **non
  vérifié**. **Voie prudente si cette lecture tombe** : chaque passe attend aussi, à son ouverture,
  la fence qu'elle met à jour à sa fermeture ; les passes d'une file forment alors une chaîne, au
  prix du recouvrement des passes sur la carte (un message de plus par passe, et le parallélisme
  entre passes perdu). Sans coupure, deux passes, même d'un même command buffer, ne sont ordonnées
  par rien. Une passe qui produit est encodée, ou son command buffer validé, **avant** celle qui
  consomme (fiche `MTLFence` : « commit the command buffers with the producing passes before those
  with the consuming passes »), ce que l'ordre de `SubmitTask` donne ; une fence reprise dans une
  même passe s'attend d'abord, puis se met à jour. **Une coupure au milieu d'une passe de rendu ou
  de copie la ferme** : la passe fermée met à jour la fence, la suivante l'attend (un encodeur de
  copie de Metal 3 n'a pas de barrière dans la passe). **Dans un encodeur de calcul**, la frontière
  pose l'attente de la fence **à la coupure**, puis la barrière mémoire : « the commands you encode in
  the consuming pass after the wait command » attendent (même page), et les commandes d'avant la
  coupure gardent leur recouvrement ; lot `metal-pont-L2`, essai
  `compute_cut_orders_every_pass_before_it`. **Deux encodeurs de deux fils** mettent à jour
  la même fence de file en même temps (encodage parallèle, §3.10) : la fence est déclarée
  `Sendable` par Apple, la règle d'un encodage concurrent qui la nomme n'est pas écrite : non
  vérifié ; voie prudente : une fence par worker et par file, attendue toutes par une coupure (un
  message par worker de plus par coupure), prise si l'essai ou le vérificateur de Metal la
  contredit, lot `metal-pont-L1`. Coût : sur le processeur, un message par passe (la mise à jour)
  et un par coupure (l'attente) ; sur la carte, une attente attend toutes les passes d'avant de la
  file, aux étages nommés, ni plus ni moins qu'une barrière de file de Metal 4 ; aucune fence par
  lot. Essais `cut_orders_every_pass_before_it` et `cut_at_batch_start_orders_the_previous_batch`,
  sur les deux chemins ; un essai qui réussit ne prouve pas l'absence d'une course : le
  vérificateur de Metal (validation de l'API) les rejoue au lot ;
- **quelle commande prend une coupure en attente** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 10 ; une coupure posée
  entre deux passes attend la passe qui consomme). « La passe qui consomme » est **la première
  commande dont la sorte (copie, calcul, rendu) a ses étages dans `after`** ; une commande d'une
  autre sorte passe sans la prendre, et la coupure reste en attente. Sous Metal 4, cette passe
  porte la barrière de file, qui nomme **tous** les étages de `after` : elle retient aussi les
  passes suivantes de la file à ces étages (page des barrières consommatrices, ci-dessus), et la
  coupure est alors servie. Sous Metal 3, une attente de fence ne retient que sa passe : la coupure
  garde la liste des sortes de `after` encore à servir (trois bits), chaque passe d'une sorte de la
  liste attend la fence à son ouverture et retire sa sorte, et la coupure est servie quand la liste
  est vide ; une coupure neuve s'ajoute à la liste en cours (une attente de la fence attend toutes
  les mises à jour d'avant, celles de la coupure d'avant comprises). Coût : sous Metal 4, rien de
  plus (une comparaison de bits par commande, sur un mot déjà lu) ; sous Metal 3, un message
  d'attente par sorte de `after` servie, au plus trois par coupure, contre un aujourd'hui, et
  seulement quand des passes de plusieurs sortes suivent la coupure. Une coupure dont aucune
  commande ne vient avant la fin du lot n'est pas écrite : la voie écrite est la coupure de tête du
  lot suivant, que la couche du dessus pose (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](001-gpu-sommaire-et-validation.md), ligne 18 (a)). **Le contrat, le même sur
  les deux chemins, est le plus étroit** (retouches du amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 27) : une coupure
  ordonne, après tout ce qui la précède, **la première commande de chaque sorte de `after`** qui la
  suit dans le lot ; que la barrière de Metal 4 retienne aussi les passes suivantes est un effet de
  ce chemin, sur lequel la couche du dessus ne compte pas, et le contrôle des accès déclarés
  (§3.9, lot `metal-pont-L2`) juge selon ce contrat sur les deux chemins. Coût : aucun. Que Metal 4 admette une barrière de file qui nomme des étages d'une autre
  sorte que celle de son encodeur n'est pas relu contre sa validation (§13.3). Vulkan et Direct3D 12
  n'ont pas ce cas : leur barrière s'écrit à sa place dans la liste et vaut pour tout ce qui suit.
  Essais `pending_cut_waits_for_a_command_of_its_stages` (Metal 4 et Metal 3) ;
- **la coupure de tête qui remplace l'attente de sa propre file** (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](001-gpu-sommaire-et-validation.md), ligne 18 (a),
  précisé par le amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 10) : le lot « a commencé par une coupure » seulement si la
  coupure de tête a été **prise par sa première commande**, donc écrite avant elle ; un lot vide,
  ou dont la première commande n'est pas d'une sorte de `after`, ou dont le seul encodeur a été
  refusé, ne l'a pas : son attente vers sa propre file est gardée et comptée. Coût : aucun (un
  booléen posé à la prise). Essai `empty_batch_with_a_head_cut_keeps_its_wait` ;
- sous Metal 4, une fence ne vaut que dans une file ; entre files, l'événement de la file (§3.11).

Les ressources sont créées sans suivi (§3.2 P-8) : sans ces coupures, deux commandes d'un même
lot qui touchent la même ressource ne sont ordonnées par rien. **Lot** : l'écriture native des
coupures (F16j, P139) va à la **seconde partie de `metal-pont-L1`** ; le premier aperçu en a
besoin (effacer puis copier la même texture dans un lot). **Non vérifié** : l'étage auquel compte
l'écriture des attaches d'une passe de rendu pour une barrière ou une fence qui suit n'est écrit
dans aucune page lue (P139, §13.3) ; la frontière prend d'ici là l'étage le plus large de la
passe. L'essai `clear_then_copy_is_ordered_by_its_cut` le rejoue sur les deux chemins, mais un
essai qui réussit ne prouve pas l'absence d'une course : il ne remplace pas la règle.
**La coupure due (amendement [`029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse`](001-gpu-sommaire-et-validation.md) ligne 1, reporté ici par le amendement [`032-transcription-ce-que-les-sections-15-25-a-15-31-ont-arrete`](001-gpu-sommaire-et-validation.md)).** Une coupure qu'aucune
commande d'une sorte de son `after` ne suit dans son lot est **due** à sa file native : la couche plie
la dette de chaque file native, bande par bande, d'un bloc à l'autre, d'une image à l'autre et vers le
chemin de fond, la publie quand une liste prend sa place dans sa file (soumise ou déposée), et marque
la tête du lot suivant de la file qui la doit, vers les seules sortes dues ; une coupure de trop n'est
jamais fausse, une coupure perdue l'est (`HeadCuts` et `PassKinds` au §4). Une commande qui ne touche
rien ne sert aucune sorte (amendement [`029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse`](001-gpu-sommaire-et-validation.md) ligne 1 (a)).

**Pas d'état déduit par ressource en production** (T-GPU-9, EX-12 du graphe) : la couche ne
déduit aucune coupure ; elle exécute celles qu'elle reçoit. Elle ne garde que deux choses, pour
les vérifier : la disposition des images qui en changent, et le dernier accès déclaré de chaque
ressource (contrôle des accès déclarés, ci-dessous, DEC-241). **Aucune ressource n'est
suivie par le pilote** : toutes viennent de tas (non suivies sous Metal 3, et Metal 4 ne suit
jamais, §3.2 P-8). L'ordre d'un encodeur à l'autre sur Metal est donc donné par **nos**
coupures (EX-15) ; leur coût et celui du suivi du pilote se comparent par B-GPU-2.

**Une seule exception, pour la sûreté : la chaîne des dispositions d'image, vérifiée dans la
frontière.** Sous Vulkan et Direct3D 12, utiliser une image dans une disposition autre que
celle qu'elle a est un appel invalide de l'API, quelle que soit la façon dont une fonction sûre
y arrive. La frontière garde donc, **par image qui change de disposition** (cibles,
profondeurs, images de stockage, images de la chaîne d'échange ; pas les tampons, ni les
textures qui ne changent jamais), la disposition courante de chaque sous-ressource qu'une
coupure `Layout` nomme. La chaîne elle-même ne suit pas les accès : ni étage, ni dernier
écrivain, ni barrière déduite ; les accès sont l'affaire du contrôle des accès déclarés,
ci-dessous, qui vérifie sans rien déduire. **Où et quand** : la frontière note les coupures `Layout` de chaque lot dans sa case à l'encodage ; à `submit`,
appelé sous le jeton de soumission de la file, dans son ordre, elle vérifie que chaque `from` est
la disposition courante, puis la remplace par `to`, et refuse sinon la liste entière, ce qu'elle
a écrit pour elle rétabli (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](001-gpu-sommaire-et-validation.md) ligne 222 (3)) (`gpu.layout_mismatch`, avec la
passe et l'image). Une image employée sur une autre file **sans** coupure `Handoff` n'est pas un
appel invalide : la spécification de Vulkan dit qu'une ressource en partage exclusif « peut être
prise par une autre famille de files sans transfert de propriété », et que son contenu devient
alors « poison » (chapitre des ressources, « Resource Sharing Mode », et chapitre de la
synchronisation, « Queue Family Ownership Transfer », lus le 2026-11-27) ; « poison » désigne
des valeurs sans motif défini, produites par des opérations « qui n'entraînent pas
immédiatement un comportement indéfini » (chapitre « Fundamentals »). C'est une valeur fausse
dans la mémoire de la carte, de la classe « ce que fait la carte » du §10, pas une faute de
sûreté : ce cas n'est donc **pas refusé** en production, et le vérificateur strict le signale en
développement. **Coût** : par coupure `Layout` ou `Handoff`, une lecture d'entrée, une comparaison et
une écriture par sous-ressource nommée, en série dans `SubmitTask` ; rien par commande.
**Sous Vulkan avec la disposition unifiée** (`VK_KHR_unified_image_layouts` : la disposition
générale vaut partout sans perte, hors présentation, proposition de Khronos lue par son
résumé, https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_unified_image_layouts.html),
toutes les images restent en disposition générale, sauf l'image présentée : la chaîne se
réduit aux images de la chaîne d'échange. Metal n'a pas de dispositions : rien à vérifier.
Essai `wrong_layout_is_refused_in_production`.

**Le vérificateur strict** (`gpu.validate.tracking`, allumé par défaut dans un hôte de
développement, éteint dans un jeu livré). Il tient, par sous-ressource, la disposition, le
dernier écrivain (étage, accès, file) et les lecteurs ; il rejoue chaque soumission dans
l'ordre des files, en respectant les attentes de compteur, et juge chaque accès **déclaré**
par la passe (le render graph écrit dans l'en-tête de chaque bande la liste des ressources
de la passe et leurs accès) contre les coupures reçues : une disposition fausse, une coupure
manquante, une ressource lue avant d'être produite, une alias encore vivante, une ressource
retirée encore nommée. Il tourne **sur toutes les réalisations**, Metal et le backend de
référence compris : un oubli invisible sur Metal (qui n'a pas de disposition) est refusé sur
Metal. Il juge les bandes **après** l'enregistrement parallèle, à la soumission : la détection
ne s'éteint jamais parce que l'enregistrement est parallèle (contre RDG-F13). **Ce qu'il ne
voit pas** : un shader qui lit par indice une ressource que la passe n'a pas déclarée ; cela,
seule la validation des shaders par le GPU le voit (étage 2 du diagnostic, §3.21).
**La disposition qu'une passe laisse** *(précision du 2026-12-22, issue #119)*. Une passe rend une
image dans la disposition que lit son possesseur, par une coupure posée après sa dernière commande.
Le vérificateur rejoue aussi les coupures `Layout` et `Discard` posées après les commandes, une fois
les accès de la passe jugés : l'image suivante part de la disposition laissée. Une coupure `Stages`
posée là n'ordonne rien de la passe et n'est pas déclarée. L'entrée déclarée réserve deux coupures
par accès (l'entrée et la sortie), et une par passe. La bande n'est relue au-delà de sa bordure que
si elle porte une telle coupure et que le vérificateur est allumé. Essai
`the_layout_a_pass_leaves_is_the_one_the_next_finds`.
**La sortie se dit, elle ne se déduit pas** *(précision du 2026-12-22, issue #135)*. Celui qui enregistre
les coupures de sortie d'une passe les pose par `PassRecorder::exit_cuts`. La bande garde le rang de la
première. Une passe sans commande a donc une bordure et une sortie distinctes. Le vérificateur juge ses
accès avant sa sortie : un `Discard` de sortie n'oublie jamais un contenu que la passe lit. Sans ce mot,
il disait à tort `gpu.read_before_written`, et prenait une coupure de sortie pour l'ordre de l'entrée.
Le graphe de rendu pose toutes ses sorties ainsi. Coût : un mot par bande, aucune allocation. Essai
`a_pass_without_a_command_reads_what_was_written`.

**Le contrôle des accès déclarés, gardé en production** (DEC-241, question 8 (b)). Une coupure
`Stages` oubliée ou fausse entre deux accès **déclarés** de la même ressource ne mène plus l'API
hors de ses règles, dans le jeu livré compris : la soumission est refusée. **Ce n'est pas de la
logique du moteur** (`07-conventions-rust.md`) : comme la chaîne des dispositions, il ne déduit
aucune barrière et ne connaît pas le graphe ; il vérifie, sur ce qu'on lui donne, qu'un appel
natif respecte une règle de l'API.

- **Ce qu'il reçoit** *(amendement [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](001-gpu-sommaire-et-validation.md), G-R2)* : sous Metal, l'entrée passe par `submit_declared` (F18), dont `submit` est la forme sans rien de déclaré, une seule écriture de la soumission ; la table est réservée par `reserve_access_check` après l'ouverture, avant toute création (F2). `submit` (F18) prend, pour chaque passe de chaque lot, la liste de ses
  **accès déclarés** (rang de la ressource, étages, accès, lecture ou écriture), les coupures
  posées à la frontière de cette passe et les attentes de l'envoi. `t3dd_gpu` remplit cette
  liste à partir de l'en-tête des bandes (`gpu-L5`, amendement 10 ligne 222 (9)).
- **Ce qu'il garde, par ressource : un enregistrement d'accès.**
  - **Le dernier écrivain** : sa file logique, la valeur soumise de son lot, ses étages et ses
    accès. *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](001-gpu-sommaire-et-validation.md), ligne 3)* : sous Metal, les étages et accès de ses écritures, et, à
    part, les étages que sa propre passe lit, gardés dans la moitié haute du mot des étages de la
    ligne de sa file ; les 96 octets ne changent pas.
  - **Les lectrices depuis lui, file par file** : pour chaque file logique, les étages lus et la
    valeur soumise de la dernière lecture, plus un masque des files qui ont lu.
  - **La taille** : 32 octets pour l'écrivain, et 16 octets par file logique. Il y a quatre files
    logiques par construction (`QueueRole`, §3.9), donc 96 octets par enregistrement. Ce sont des
    nombres de forme (table des constantes, §9), pas des réglages.
  - **Où il vit** : dans une table de la crate-frontière réservée à l'ouverture, jamais
    agrandie. Sa capacité suit le réglage `gpu.validate.access_memory_permille` : le budget
    mémoire lu × ce millième ÷ la taille d'un enregistrement, sans dépasser le nombre de
    ressources que l'appareil peut tenir (`gpu.objects.*`). *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](001-gpu-sommaire-et-validation.md), lignes 5 et 13)* :
    sous Metal, « la taille d'un enregistrement » est tout ce qu'il tient (lui, sa copie sauvée,
    les quatre mots de l'usage d'une passe, l'index de sa copie et son lien dans le stock :
    232 octets) ; la correspondance des files logiques et natives est donnée à la réservation.
  - **Ce qui reçoit un enregistrement** : seuls les tampons et les textures en ont un, pris à
    leur création. Une table pleine refuse la création par son nom (`gpu.access_records_full`,
    avec la capacité et le réglage qui la fixe). L'enregistrement est rendu avec la ressource,
    après le compteur (§3.12).
  - **Remise à zéro** : il repart à « aucun accès » à chaque acquisition d'une image de la
    chaîne d'échange, puisque l'attente du sémaphore d'acquisition fait alors l'ordre.
    *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](001-gpu-sommaire-et-validation.md), ligne 3)* : sans objet sous Metal, les textures de couche n'ayant pas
    d'enregistrement.
  - **Granularité** : il est tenu par ressource entière, pas par sous-ressource. C'est
    conservateur : il peut demander une coupure qu'un suivi par mip jugerait inutile, jamais
    l'inverse.
- **La règle exacte, par accès déclaré A de la passe p, sur la file q.**
  - **Lecture après écriture.**
    - Écrivain sur la même file q : la coupure à la frontière de p doit couvrir ses étages
      (écrivain ⊆ `before`, A ⊆ `after`) et ses accès (écriture ⊆ `before_access`,
      A ⊆ `after_access`).
    - Écrivain sur une autre file : l'envoi doit attendre cette file à une valeur au moins égale
      à celle de l'écrivain.
  - **Écriture après des lectures.** Pour chaque file r du masque des lectrices :
    - si r = q, la coupure doit couvrir les étages lus (étages lus ⊆ `before`, A ⊆ `after` :
      l'ordre suffit, sans masque d'accès) ;
    - sinon, l'envoi doit attendre r à une valeur au moins égale à sa dernière lecture.
  - **Écriture après écriture, sans lectrice depuis.** C'est la règle de la lecture après
    écriture, masques d'accès compris.
  - *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](001-gpu-sommaire-et-validation.md), ligne 5)* **Les lectures de la passe de l'écrivain** : une écriture est
    aussi ordonnée après elles (rien ne les ordonne avant ses écritures) ; une lecture, après
    l'écrivain seul. Dans une passe, chaque accès est jugé une fois, dans son ordre, contre
    l'enregistrement d'avant la passe ; chaque enregistrement est écrit une fois, la passe jugée ;
    le refus nomme le premier accès refusé.
  - **Deux lectures** : rien n'est exigé, d'une même file ou de deux.
  - **Puis on écrit l'enregistrement.**
    - Après une lecture : la ligne de la file q prend les étages ajoutés et la valeur du lot, et
      le masque prend q.
    - Après une écriture : l'écrivain devient A, et les lectrices sont vidées.
- **Quelle coupure compte : celle de la passe qui accède.** Le design exige que la coupure soit
  posée **à la frontière de la passe qui lit ou écrit**, du côté de celle qui attend, et le
  §13.6 le demande à `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`. C'est aussi la place qui laisse le plus de travail se
  recouvrir. Le contrôle ne compare donc qu'aux coupures de la frontière de p : rien à retenir
  entre deux passes, et rien de plus par image. **Écartée, par écrit** : se souvenir de toutes
  les coupures vues depuis le dernier accès de chaque ressource. Il faudrait, à chaque coupure,
  mettre à jour tous les enregistrements qu'elle couvre, ou garder un journal des coupures par
  file et le relire à chaque accès : un coût par coupure et par ressource vivante, pour rien de
  plus.
- **Les ressources qui partagent une même mémoire (les alias) ne sont pas tenues en
  production.** Deux ressources placées sur la même plage d'un tas ont chacune leur
  enregistrement. Une écriture de l'une après un accès de l'autre, **sans coupure `Alias`**,
  n'est pas vue (P168). Une coupure `Alias` donnée, elle, est vérifiée (P60), et le vérificateur
  strict voit l'oubli en développement. La fermer demanderait de chercher, à chaque accès d'une
  ressource placée, les autres ressources de sa plage. **Le coût de cette recherche se mesure,
  puis se décide** (le mainteneur, DEC-253 ; retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md)) : le lot qui écrit le
  contrôle (`metal-pont-L2`, et ses pendants `vulkan-pont-L2`, `d3d12-pont-L2`) écrit aussi la
  recherche, derrière le réglage `gpu.validate.aliases` (§9, défaut `false` d'ici la décision),
  et la mesure par `bench/gpu-alias-controle` (§12), dans le jeu livré, avec contre sans. Si
  l'écart par image est dans le bruit de mesure (la règle des bancs du dépôt), un amendement
  ferme la limite : P168 passe à `contrôle`, le défaut à `true`. Sinon la limite reste, dite telle
  quelle avec les quatre autres de la classe « ce que fait la carte », et le chiffre est publié
  au rapport.
- **Ce que l'encodage vérifie en plus.** Chaque ressource que nomme directement une commande
  (cible, tampon de sommets, d'indices ou d'arguments, source ou destination d'une copie) doit
  être déclarée par sa passe, avec un accès compatible. C'est un test de bit dans l'ensemble des
  ressources déclarées de la passe, posé à son ouverture. Sinon la commande est sautée et dite
  (`gpu.access_undeclared`). *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](001-gpu-sommaire-et-validation.md), ligne 13 (e))* : sous Metal,
  `NativeBatch::declare_pass` arme la déclaration de la passe suivante ; deux bits par rang de la
  table des objets natifs, dans deux ensembles faits avec les pièces de chaque lot et effacés par
  la liste des mots posés ; l'usage de la ressource est vérifié avant ; la frontière refuse la
  commande, la réalisation la saute et la dit. *(précision du 2026-12-22, trouvée par la première image,
  spec `014-rendu-de-la-scene`)* : la lecture de l'**anneau d'envoi** ne se déclare pas et n'est pas
  refusée. Une passe n'y lit que ce qu'elle a écrit, dans la région que nomme son en-tête, avant le
  départ de son lot.
  *(précision du 2026-12-22)* : une passe longue peut tenir en plusieurs bandes. Chaque bande après la
  première le dit (`PassRecorder::continues_pass`). La passe est jugée une fois, contre les coupures de
  sa première bande. Rien n'ordonne deux bandes d'une même passe : elles ne dépendent pas l'une de l'autre.
  *(précision du 2026-12-22, trouvée par la première image)* : sous Metal, la barrière de file d'une
  coupure `Alias` fait attendre la passe qui prend la plage. Elle attend tout ce qui précède, car les usages d'avant
  sont inconnus. Le contrôle des accès déclarés la compte comme telle. Plusieurs coupures `Alias` d'une même
  passe donnent une seule barrière.
  *(précision du 2026-12-22, trouvée quand la caméra tourne)* : sous Metal 4, toute barrière demande
  `MTL4VisibilityOptionDevice` **et** `MTL4VisibilityOptionResourceAlias`. Apple écrit que la seconde rend
  cohérentes les adresses virtuelles qui partagent la même mémoire (documentation de `MTL4VisibilityOptions`, lue le 2026-12-22).
  Un shader écrit une texture par une vue native et la lit par une autre. Une plage d'un tas sert aussi à
  plusieurs ressources. Avec `Device` seule, des carreaux de l'image d'avant restaient dans l'image montrée.
  Le coût de cette option n'est pas mesuré.
  Sous Metal 3, la fence n'a pas d'option.
- **Son refus** : `gpu.cut_missing { pass, resource, last, declared }`. Le lot est refusé avant
  tout appel natif, comme pour `gpu.layout_mismatch`.
- **Ce qu'il ne voit pas**, limite connue du mainteneur à la validation :
  - un accès **non déclaré** (un shader qui lit ou écrit par indice une ressource que la passe
    n'a pas déclarée), qui reste dans la classe « ce que fait la carte » (§10), avec P16, P47,
    P50 et P144 ;
  - l'alias sans coupure, ci-dessus (P168).

  Le vérificateur strict et la validation des shaders les cherchent en développement.
- **Rien n'est alloué, aucun verrou** : `SubmitTask` est le seul écrivain de la table (nœud
  exclusif ; hors d'une image, le jeton de soumission, §3.11). Le contrôle tourne dans le même
  passage que la chaîne des dispositions sous Vulkan et Direct3D 12 ; sous Metal, qui n'a pas de
  dispositions, il tourne seul.
- **Coût par image.**
  - Par accès déclaré et par passe : une lecture d'enregistrement, au plus quatre comparaisons de
    masques, au plus une comparaison de valeur par file lectrice, et une écriture.
  - Par ressource nommée par une commande : un test de bit.
  - C'est un compte d'opérations, **non mesuré** : de l'ordre de quelques milliers d'opérations
    pour cinquante passes de dix ressources. `bench/gpu-soumission` le chiffre, contrôle allumé
    et éteint.
  - Mémoire : 96 octets par ressource, dans la borne du réglage. *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](001-gpu-sommaire-et-validation.md), lignes 5 et
    13)* : sous Metal, 232 octets en tout par enregistrement, dans la borne du réglage ; et, pour le
    test de bit, 2 × ⌈rangs ÷ 32⌉ × 12 octets par jeu de pièces de lot, faits hors de l'image.
- **Est-ce un réglage ?** Oui, `gpu.validate.declared_accesses` (§9), parce que rien n'est en dur
  (règle n°4). Mais son défaut est `true` partout, et l'éteindre n'est **pas un défaut** : c'est
  une exception à la règle « aucune fonction sûre ne mène à un comportement indéfini », que le
  projet choisit en connaissance de cause.
  - Seul l'auteur peut l'écrire, jamais le joueur.
  - Éteint, il est dit au démarrage (`gpu.validate.declared_accesses_off`) et par `gpu.status`.
    La barrière manquante redevient alors la limite d'avant DEC-241, et la table des
    enregistrements n'est pas réservée.
- **Les lots.**
  - **`metal-pont-L1` n'en écrit rien** : ni table, ni entrée de `submit`, ni essai. Son `submit`
    ne prend que les lots et les attentes.
  - *(amendement [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](001-gpu-sommaire-et-validation.md), G-R2)* sous Metal, c'est **`metal-pont-dessin`** qui écrit le contrôle entier ; la recherche des alias reste à `metal-pont-L2`.
  - **`metal-pont-L2`** (et `vulkan-pont-L2`, `d3d12-pont-L2`) écrit le contrôle entier dans la
    frontière : la table des enregistrements, l'entrée des accès déclarés ajoutée à `submit`, la
    règle, les refus, et les essais `missing_cut_is_refused_in_production`,
    `cross_queue_access_without_wait_is_refused`, `write_after_reads_on_two_queues_waits_both`,
    `declared_access_check_allocates_nothing` et `access_records_full_is_named`. Ces essais
    tournent sur des listes d'accès écrites à la main, sans bande.
  - **`gpu-L3`** pose la forme : les ressources déclarées et leurs accès dans `PassHeader` et dans
    l'en-tête des bandes, vides dans ce lot ; **`gpu-L5`** remplit l'entrée depuis cet en-tête, et
    porte le test de bit de l'encodage (`undeclared_direct_access_is_skipped`), sur la référence
    d'abord (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](001-gpu-sommaire-et-validation.md) ligne 222 (9)).
  - **`gpu-L5`** : le vérificateur ne juge plus que ce que ce contrôle ne voit pas.

**Ce qui vient du moteur étudié, et ce qui est ajouté.** La forme du vérificateur (rejeu des
opérations dans l'ordre des files, état par sous-ressource, erreurs dédoublonnées par
empreinte) est celle de la couche de validation du moteur étudié (`rhi.md` §6, « Couche de
validation ») : la technique est connue et juste, elle est reprise en le disant. Ce design y
ajoute ce que cette couche n'a pas : elle tourne **sur chaque réalisation, Metal compris**, et
non en décorateur d'un backend ; elle juge le **modèle le plus exigeant** (dispositions
comprises) même là où l'API n'en a pas ; elle lit les accès **déclarés par l'en-tête de la
bande**, ce qui la garde allumée avec l'enregistrement parallèle ; elle ne rejoue rien par
appel de contexte, mais une fois par soumission, sur des bandes déjà écrites.

