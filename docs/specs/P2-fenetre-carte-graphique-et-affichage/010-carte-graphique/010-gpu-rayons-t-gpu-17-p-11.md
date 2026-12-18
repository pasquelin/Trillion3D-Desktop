# gpu — 3.13 Lectures GPU vers processeur (EX-8, T-GPU-6, RHI-F4, CL-13) … 3.19 Plusieurs GPU, allocations exportables, surfaces partagées entre processus (T-GPU-15, T-EDI-1, R8) (partie 2/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.18 Rayons (T-GPU-17, P-11)

Les **structures d'accélération** sont des ressources de la couche (création, construction,
mise à jour, compaction, copie), placées dans les tas comme les autres, avec leurs coupures.
La compaction lit sa taille par l'anneau de lecture, **sans jamais attendre** : le cycle
s'étale sur des images (la structure non compactée sert jusque-là).

**Ce que chaque étape demande à la carte, et ce qui le tient** (lignes P124 à P131 de l'annexe
du §10) :

1. **construire** (F16m) avec, dans la description, « compaction permise » ou « mise à jour
   permise » ; la frontière note sur la structure ses drapeaux de construction, l'empreinte de
   sa géométrie (nombre et genre des géométries, nombre de primitives) et son numéro de
   construction. Une **mise à jour** n'est encodée que sur une structure construite avec
   « mise à jour permise » et de même empreinte de géométrie : une comparaison ;
2. **demander la taille compactée** (F16s) : la frontière encode la requête juste après la
   construction, dans le même lot, avec la barrière entre les deux qu'elle pose elle-même (la
   construction doit être finie quand la requête s'exécute) ; la requête écrit dans un tas de
   requêtes ou un petit tampon **à la frontière** (indice choisi et remis à zéro par elle, comme
   les portées de temps), copié vers une région de l'anneau de lecture qui est à elle. Refusée
   sur une structure construite sans « compaction permise » ;
3. **relever la taille** : au point de service où la valeur du lot est atteinte, la frontière
   lit sa région et note la taille compactée avec le numéro de construction ; jamais
   d'attente ;
4. **créer la destination** : `create_compacted_accel(source)` (F9) prend la taille **notée
   par la frontière** pour la construction courante de la source, jamais une taille donnée par
   l'appelant ; refus `gpu.accel_size_not_ready` si elle n'est pas encore relevée ou si la
   source a été reconstruite depuis ;
5. **copier en compactant ou en clonant** (F16r) : la frontière vérifie que la destination a
   été créée pour cette source et ce numéro de construction (clonage : à la taille de la
   source, connue à sa création, P24), que les deux objets sont vivants, de cet appareil et
   distincts (placés dans un même tas : intervalles disjoints) ; la construction de la source
   est finie, puisque sa taille n'a été relevée qu'une fois son lot atteint ;
6. **remplacer** : la case de la table des structures de bas niveau reçoit l'adresse de la
   structure compactée, écrite par la frontière seule, et la structure d'origine est retirée par
   le rendu en deux temps ci-dessous.

Sous Vulkan, ce sont les règles de la spécification : la source d'une copie compacte « doit
avoir été construite avec » la compaction permise, la destination « doit être au moins aussi
grande que la taille compactée » rapportée par la requête (clonage : que la taille de la
source), les deux mémoires ne se recouvrent pas et sont adossées à de la mémoire
(VUID-VkCopyAccelerationStructureInfoKHR-src-03411, -mode-12419, -mode-12418, -dst-07791,
-buffer-03718, -buffer-03719) ; la requête vise un tas du bon genre, des requêtes non
disponibles et dans le tas, une structure construite avec la compaction permise et construite
avant l'exécution de la requête (fiche `vkCmdWriteAccelerationStructuresPropertiesKHR`, règles
02493, 02494, 04880, 03431, 11684, 03736) : fiches lues le 2026-11-27. Direct3D 12
(informations après construction, copie en mode compaction) et Metal (écriture de la taille
compactée, copie compactante) : règles non relues aujourd'hui, lots `d3d12-L4` et `metal-L4` ;
la même forme les tient, puisque la frontière ne prend aucune taille de l'appelant. Capacités séparées, lues
et forçables : requête de rayons dans un shader, pipeline de rayons (Direct3D 12, Vulkan),
réordonnancement, micro-cartes d'opacité, fonctions d'intersection, profondeur d'instances
(§3.2 P-11), unité dédiée. Le fait « rayons et mesh dans un même pipeline de rendu » est faux
sous Metal (A1, note 6) : le render graph le lit et sépare les passes. Usage : P3c et P10.

**Ce qu'une structure de haut niveau nomme, et ce qui le tient.** Sur les trois API, une
instance d'une structure de haut niveau désigne une structure de bas niveau par une adresse GPU
(Direct3D 12, Vulkan) ou un identifiant GPU (Metal 4), écrits dans un tampon que le processeur
ou un noyau remplit ; la frontière ne peut pas lire ce tampon à chaque image. Le moteur ne
donne donc **jamais** ces adresses aux appelants : une instance porte un **indice** dans la
**table des structures de bas niveau**, tenue par la frontière comme les autres tables, et un
noyau commun (`t3dd_gpu_kernels`) remplace chaque indice par l'adresse juste avant la
construction (par instance : une lecture de 4 octets, une lecture de 8 octets dans la table,
une écriture de 8 octets, sur le GPU). Retirer une structure de bas niveau écrit dans sa case
l'adresse d'une **structure vide** de l'appareil (rendu en deux temps, §3.12 point 6) ; elle
n'est détruite qu'une fois (a) le GPU a atteint le relevé fait après cette écriture, et (b)
**chaque structure de haut niveau vivante a été reconstruite depuis**, ou rendue : la frontière
tient un numéro de construction croissant, la structure de bas niveau note celui de l'écriture
de la case vide, et `release` compare avec la dernière construction de chaque structure de haut
niveau vivante (quelques-unes par appareil : une lecture chacune, hors image). Sous Metal 3, où
la structure de haut niveau reçoit la liste de ses structures de bas niveau à la construction,
le lien est connu : compteur de dépendants de chacune. Essai `blas_kept_until_tlas_rebuilt`.

### 3.19 Plusieurs GPU, allocations exportables, surfaces partagées entre processus (T-GPU-15, T-EDI-1, R8)

- Un `GpuDevice` par GPU ouvert ; plusieurs peuvent vivre ensemble.
- **Allocation exportable** (`ExportableAllocation`) et **compteur partagé** : une mémoire et
  un compteur qu'un autre appareil, ou un autre processus, ouvre de son côté. Direct3D 12 :
  tas partagé (entre adaptateurs si les deux le permettent) et fence partagée par poignée ;
  Vulkan : mémoire et sémaphore externes (descripteur de fichier, poignée) ; Metal : surface
  partagée du système et événement partagé (A3 : un événement partagé synchronise d'autres
  appareils et d'autres processus).
- **Le même mécanisme sert l'éditeur** : l'image du jeu, rendue dans le processus enfant,
  revient à l'éditeur par une surface partagée et un compteur partagé (DEC-207, T-EDI-1).
- **Chaque côté n'avance que son propre compteur**, celui d'une de ses files, qu'il exporte
  (`export_event`, F23) et qu'il signale par ses soumissions (P73). Il **ouvre** le compteur de
  l'autre côté (`import_event`, F23) et ne fait que le lire et l'attendre : un compteur importé
  (`SharedCounter`) n'a aucune fonction de signal, et aucune attente du GPU ne peut le nommer
  (`NativeWait` ne se fait que d'une file de l'appareil). **L'attente d'une valeur étrangère se
  fait par le processeur, jamais par le GPU** : le fil de veille l'arme comme une valeur de ses
  files (`arm_shared`, F19 ; Vulkan : attente de sémaphores à compteur par l'hôte ; Direct3D 12 :
  événement posé sur la fence ouverte ; Metal : notification de l'événement partagé), et la
  passe qui lit la surface partagée n'est soumise qu'une fois la valeur atteinte. Pourquoi : la
  frontière ne connaît pas les valeurs que l'autre processus a signalées ou signalera ; une
  attente du GPU vers une valeur qui ne viendra pas (l'autre processus arrêté) bloquerait la file
  de l'éditeur, et sous Vulkan la valeur attendue par une soumission doit rester dans l'écart
  permis des valeurs du sémaphore (VUID-VkSubmitInfo2-semaphore-03884, lu), que l'autre côté fait
  bouger sans nous. Les règles de l'attente par l'hôte d'un sémaphore importé : non relues mot à
  mot aujourd'hui, lot `gpu-L9`. **Coût** : au plus un réveil du fil de veille entre la fin de
  l'image du jeu et la soumission de la passe de l'éditeur qui la lit, non mesuré ; la ligne
  « surfaces partagées » de la table des chemins le mesure en P3b.
- **Un anneau de surfaces partagées, pas une seule.** Le côté qui crée et exporte les surfaces
  (le jeu) fixe la taille de l'anneau par son réglage `gpu.shared.images`, et l'envoie à l'autre
  côté avec les poignées : l'éditeur prend cette taille, jamais la sienne, après l'avoir
  comparée aux bornes du réglage (hors bornes : refus `gpu.shared.bad_message`), et le réglage
  n'a d'effet que du côté qui exporte. Le jeu rend dans l'une des surfaces de l'anneau ; sa soumission rend une valeur de son compteur
  (jamais choisie par l'appelant, P73), et il envoie à l'éditeur, par le canal de l'éditeur
  (DEC-207), le numéro de la surface et cette valeur. L'éditeur montre la surface une fois la
  valeur atteinte ; quand il n'en a plus besoin, il renvoie au jeu la valeur que **sa** dernière
  soumission qui la lit a rendue, ce qui la rend au jeu. Le jeu ne récrit une surface qu'après
  avoir vu, par son fil de veille, le compteur de l'éditeur atteindre cette valeur ; sinon il
  prend une autre surface libre de l'anneau. **La décision se prend au début de l'image**, avec
  la prise des réserves (§3.10) : une lecture des valeurs publiées par le fil de veille par
  surface de l'anneau (compte d'opérations, non mesuré ; `bench/gpu-enregistrement` le chiffre). Si aucune n'est libre, le jeu **ne rend pas** l'image pour l'éditeur (rien
  n'est enregistré ni soumis, aucun travail perdu, aucune image de plus en mémoire), garde sa
  dernière surface envoyée telle qu'elle est, et le compte (`gpu.shared.skipped`) : il n'attend
  jamais l'éditeur, et ne récrit jamais une surface que l'éditeur montre.
  **Ce que chaque côté vérifie de l'autre**, à chaque message reçu par le canal : un numéro de
  surface dans l'anneau ; une valeur qui ne recule pas par rapport à la dernière reçue de ce
  côté ; une surface rendue qui était bien prêtée (le jeu tient l'état de chaque surface :
  libre, écrite, prêtée). Un message faux est refusé par son nom (`gpu.shared.bad_message`),
  compté, et ignoré : la surface reste prêtée, donc jamais récrite. Ce qu'aucun côté ne peut
  vérifier : que la valeur reçue soit bien celle de la dernière soumission de l'autre côté qui
  lit la surface. Une valeur trop haute ne fait que garder la surface prêtée ; une valeur trop
  basse ferait récrire une surface encore montrée. Cela repose sur la confiance entre deux
  processus du même moteur, dont l'un a lancé l'autre (DEC-207), et c'est dit dans P148.
  **Fin de l'anneau** : quand le canal de l'éditeur se ferme, les surfaces prêtées ne sont plus
  récrites ; l'anneau entier passe à la file de retrait du jeu, et un nouvel éditeur reçoit un
  anneau neuf. Un compteur importé abandonné (`SharedCounter` détruit) est retiré par le fil de
  veille lui-même, à son réveil suivant, par sa génération, et c'est ce fil qui ferme sa poignée,
  une fois le compteur sorti de son attente : aucune attente en cours ne vise une poignée fermée.
  Ainsi **la surface que l'éditeur montre n'est jamais récrite pendant qu'il la montre**, sans
  copie. L'autre processus arrêté : la valeur n'arrive pas, l'éditeur continue de montrer la
  dernière surface reçue, que le jeu ne peut plus récrire puisque l'éditeur ne l'a pas rendue,
  et le dit (`gpu.shared.stalled`, après `gpu.watch.hang_ms`). Mémoire : une image par surface
  de l'anneau.
- **Le passage de la surface partagée d'un processus à l'autre** est posé par la frontière à
  chaque passage, à partir du protocole des deux compteurs : sous Vulkan, transfert de propriété
  vers et depuis la famille de files « externe » ; sous Direct3D 12, l'état commun ; sous Metal,
  rien de plus que l'attente (règles non relues aujourd'hui, lots `gpu-L9` et `vulkan-L4` ;
  P148).
- **Un seul usage écrit pour un second GPU** (DEC-158) : un module éteint par défaut décharge
  une tâche de calcul peu couplée (par le répartiteur, §3.22) sur le second appareil, résultat
  copié par une allocation exportable. **Jamais d'images alternées** (T-NON-8).
- Bloqué et visible sans second GPU (B-GPU-10).

