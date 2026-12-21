# gpu — 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20) … 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14) (partie 2/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14)

**Un seul mécanisme pour tout ce qui a une vie sur le GPU** : ressources, vues et leurs cases
de table, échantillonneurs, pipelines, structures d'accélération, tas, morceaux de bandes,
régions de l'anneau d'envoi, cases des anneaux de lecture, images de surface. Les poignées
sont générationnelles (`Pool` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), jamais comptées. Le mécanisme a deux moitiés, qui
ne vérifient pas la même chose : **`t3dd_gpu` tient l'ordre** (qui demander, quand), **la
crate-frontière tient la preuve** (l'objet natif ne peut plus être vu par le GPU). Une
poignée en retrait est refusée deux fois, à deux fins différentes : par `t3dd_gpu` à
l'enregistrement et par la `HandleTable`, **pour le diagnostic** (la commande est sautée et
nommée avec sa passe, `gpu.use_after_destroy`) ; par la frontière à l'encodage, **pour la
preuve** (aucune fonction sûre ne nomme un objet natif en retrait, même si `t3dd_gpu` se
trompait). Le premier contrôle peut manquer sans danger ; le second, jamais.

1. `destroy(handle)`, depuis n'importe quel fil, dans l'ordre du amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), ligne 152 (la place, puis la marque, puis `retire`, puis la file) : la poignée est marquée « en retrait
   commande enregistrée ensuite qui la nomme est sautée et dite, `gpu.use_after_destroy`), la
   place est prise dans `gpu.retire.capacity` avant tout, puis `t3dd_gpu` appelle
   `DeviceBackend::retire(slot)` : la frontière marque l'objet natif « en retrait » dans sa
   table et note l'**époque** courante (point 3) ; **seulement après** le retour de `retire`, la demande entre dans la file de retrait (sans verrou, dans la place déjà prise), si bien qu'aucun point de service ne demande le rendu d'un objet que la réalisation n'a pas encore marqué ; `retire` refusé, la marque est défaite et la place rendue, rien n'est en file (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), ligne 152).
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
     sans attente. Le lot d'image et le lot de service étant lancés séparément (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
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
   qui la rend prête (§3.8, amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)). Tant que des demandes restent en file, chaque point de service en redemande un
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
   d'une ressource qu'on détruit : leur propriétaire les détruit, et la ressource attend sans rien coûter (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), lignes 97 et 111) ; c'est la politique, pas la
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
   | ensemble de résidence | tas et allocations | liste de résidence | — | ensemble de résidence (A13) | le tas, ou la ressource propre, sort de l'ensemble au point de service : tous les retraits, une seule validation, puis le rendu en deux temps (P82, amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md) ; essai `released_object_leaves_the_committed_set_first`) ; une ressource éparse n'y entre jamais (« les ensembles de résidence ne portent ni tas ni textures éparses », A13) |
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
   reprise) ou un objet déjà en retrait sont **refusés**, dans cet ordre (`gpu.wrong_device`, `gpu.stale_handle`, `gpu.already_retiring`) ; `release`, dont le contrat ne rend que `Released` ou `NotYet`, ne touche à rien pour un rang d'un autre appareil et le dit parti (`Released::Gone`) (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 222 (2)), rien n'est marqué. Un `destroy` doublé côté `t3dd_gpu` est sauté et
   dit de même. Essai `double_retire_is_refused`.
8. **Un lot ouvert hors d'une image.** Deux cas, nommés : l'encodage d'une forme gardée sur une
   tâche de fond (le tampon indirect de Metal) **ouvre un jeton et le jette** à la fin de
   l'encodage, puisque ce lot n'est jamais soumis : seule la valeur du compteur de retraits lue
   dans ce jeton est gardée (§3.10) ; un lot de chargement encodé hors d'une image se referme à sa
   soumission. Un lot de fond (chargement, travail de fond de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) est marqué comme
   tel à son ouverture : `gpu.epoch.stall_ms` ne compte que les lots d'image, et les lots de
   fond ont leur propre délai, `gpu.epoch.background_stall_ms` ; aucun des deux n'est une
   alerte de sûreté, seulement un signal.

**Sous Metal 3, la valeur atteinte n'est pas la fin du command buffer** (amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md)). Le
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
qu'ils nomment directement (amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md)). Pour ce que Metal ne tient pas, la
sûreté vient de ce mécanisme, testé sur les quatre réalisations
(`retired_resource_outlives_every_queue`, `kept_tape_after_destroy_is_not_resubmitted`,
`release_refused_while_batch_open`, `epoch_advances_every_service_point_under_load`,
`resubmit_crossing_release_never_frees_early`, `view_keeps_its_resource`,
`heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `double_retire_is_refused`,
`wrong_device_is_refused`, `kept_batch_after_reopen_is_refused`) (la référence, qui exécute pendant `submit` et relit chaque objet nommé, tient la même promesse, aucun objet rendu n'est lu, par `an_object_released_after_encoding_is_skipped_at_submit`, lignes 215 (j) et 219 ; les essais des époques ne s'écrivent pas sur elle, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 222 (1)).

**Pour déboguer.** `gpu.debug.retire_delay_images` retarde le rendu de N images,
`gpu.debug.poison_retired` remplit la mémoire rendue d'un motif reconnaissable avant sa
réutilisation (marque `development`). Cette paire est celle des réglages de débogage de la
suppression différée du moteur étudié (`rhi.md` §6) : la technique est banale et reprise en le
disant. Ce qui s'y ajoute ici : un usage après destruction n'attend pas d'être vu par le motif,
il est **refusé à l'enregistrement et à l'encodage** et nommé (`gpu.use_after_destroy`, avec la
passe et la ressource), et un indice périmé lit une case nulle (§3.7).

