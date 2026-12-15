# gpu — 3.13 Lectures GPU vers processeur (EX-8, T-GPU-6, RHI-F4, CL-13) … 3.19 Plusieurs GPU, allocations exportables, surfaces partagées entre processus (T-GPU-15, T-EDI-1, R8)
Index : [gpu.md](../gpu.md)

### 3.13 Lectures GPU vers processeur (EX-8, T-GPU-6, RHI-F4, CL-13)

`ReadbackRing` : N cases de mémoire `Readback` (en cache du processeur), réservées à la
création, par usage (horodatages, identifiant d'objet au pixel de l'éditeur, taille compactée
d'une structure d'accélération, statistiques, captures). `request` enregistre une copie dans
une bande et rend un ticket ; `try_take(ticket)` rend `Ready(&[u8])`, `NotYet` ou `Lost`,
**sans jamais attendre**. Une case n'est reprise qu'une fois lue ou abandonnée. Toutes les
cases prises : `request` rend `gpu.readback_full`, compté. **Les cases qu'un lot écrit**
(amendement 2, ligne 16) : la frontière doit, à la soumission, noter sur chacune la file et la
valeur de son écrivain. Elle ne les range pas dans une liste du lot, dont la capacité refuserait
un jour un lot légitime (un lot peut écrire dans plusieurs anneaux, et un anneau peut être plus
grand que `gpu.readback.slots` ; un anneau est un objet de la table, créé hors image par
`create_readback_ring(slots, slot_bytes)`, compté dans la limite des tampons
(`gpu.objects.max_buffers` : un anneau est un tampon), l'anneau de l'ouverture étant le premier, et
rendu par `release_readback_ring` seulement quand aucune de ses cases n'est `Writing`, `Written`
ni `Borrowed` (sinon `gpu.readback_in_use`), son rendu suivant l'époque ; amendement 5, ligne 5) : chaque case passée à `Writing` porte un champ « suivante »
qui nomme **l'anneau et la case** suivants (un rang d'anneau de l'appareil et un indice, ou la
marque de fin), et le lot ne garde que la tête de cette chaîne, de même forme. Une case jamais
servie, ou rendue libre, a ce champ à la marque de fin. Tant qu'elle est `Writing`, la case
appartient à ce seul écrivain : écrire ou lire ce champ ne partage rien, sur la ligne de mémoire
que la prise de la case vient de toucher. **L'ordre** : pour chaque case de la chaîne, la
frontière lit d'abord son champ « suivante », **puis** fait passer la case à son état de sortie
(`Written` ou `Dropped` à la soumission ; `Free` quand le lot est jeté ou lâché sans être
soumis, depuis `Writing` ou `WritingDropped`). Lire le champ après ce passage serait faux : dès
qu'elle n'est plus `Writing`, la case peut être empruntée, rendue, puis reprise par un autre lot
qui récrit son champ. **Aucune capacité, aucun refus, aucune mémoire par lot** ; une lecture de
plus par case à la soumission et au jet, non mesurée (`bench/gpu-soumission`). Essai
`readback_chain_across_two_rings_and_a_discarded_batch` : une chaîne sur deux anneaux soumise,
une autre jetée, et une case abandonnée pendant que son lot l'écrit ; chaque case finit dans
l'état attendu, aucune ne reste `Writing`.

**Les anneaux, leur rang, et ce que le point de service en lit** (amendement 8, ligne 6).
- **Le rang d'un anneau est à lui**, pas celui de son tampon dans la table des objets : une table
  des anneaux de `gpu.readback.max_rings` places (§9), réservée à l'ouverture (16 octets par
  place), l'anneau de l'ouverture au rang 0 ; un rang rendu revient avec une génération de plus.
  Table pleine : `create_readback_ring` refuse par `gpu.table_full`, qui nomme la taille et ce
  réglage, avant toute allocation native. Avant, une place par case de la table des objets
  (plus de 130 000 places, plus d'un million sur une grande table, 16 octets chacune) ; le lien
  d'une chaîne ne demandait qu'« un rang d'anneau de l'appareil ».
- **Le point de service ne parcourt rien quand rien n'est abandonné** : un compte atomique des
  cases `Dropped` de l'appareil (monté au passage à `Dropped`, descendu à leur sortie) ; nul, le
  point de service n'en lit qu'un mot ; sinon il ne visite que les anneaux vivants, et dans chacun
  que s'il a un compte non nul de cases `Dropped`. Coût par point de service, donc par image : une
  lecture atomique au repos des abandons (avant : une lecture d'`arc-swap` par place, soit, estimé et non
  mesuré, une à plusieurs millisecondes du fil de service par image sur une grande table) ; avec des abandons,
  une lecture par anneau vivant et une par case abandonnée.
- **Rendre un anneau dont une case est abandonnée et sa copie finie** : `release_readback_ring`
  fait d'abord passer chaque case `Dropped` dont l'écrivain a fini à `Free` (la même transition
  que le point de service et qu'un nouvel écrivain : la valeur notée lue sur le compteur de sa
  file, puis `Dropped → Free`), puis juge l'anneau ; seules une case `Writing`, `Written`,
  `Borrowed`, ou `Dropped` dont l'écrivain n'a pas fini, le font refuser (`gpu.readback_in_use`).
  Coût, hors image : une lecture de compteur par case abandonnée. Le retrait est pris par une
  comparaison-échange sur le drapeau « fermeture » de l'anneau : deux rendus du même anneau en même
  temps, l'un est refusé (`gpu.stale_handle`), jamais les deux acceptés.
- **Lire une case : les noms de F13.** `readback_slot(index)` donne la case `index` de l'anneau de
  l'ouverture ; `readback_slot_in(ring, index)` celle de l'anneau `ring` ; chacune refuse, dans cet
  ordre, un anneau d'un autre appareil (`gpu.wrong_device`, §10 invariant 7), un anneau rendu ou
  remplacé (`gpu.stale_handle`, la génération comparée sur **la même** lecture de la place, une
  seule lecture d'`arc-swap`), un indice hors de l'anneau (`gpu.out_of_bounds`). L'emprunt s'appelle
  `try_take(slot)` dans la frontière comme dans `t3dd_gpu` (§4) : un seul nom pour la même
  chose ; `try_borrow` n'est plus employé. Aucun appel natif : aucune ligne d'audit de plus (P33 à
  P35 tiennent l'emprunt). Essais `ring_ranks_do_not_follow_the_object_table`,
  `service_point_reads_one_word_without_dropped_slots`,
  `ring_with_a_finished_dropped_slot_is_released`, `readback_slot_of_another_device_is_refused`.

**Lire une mémoire que le GPU écrit, sans faute de mémoire du processeur.** C'est
l'invariant 2 du §10 ; tout ce qui suit est tenu **dans la crate-frontière**.

- **Aucun shader n'écrit la mémoire d'envoi ni de lecture.** La frontière **refuse de créer**
  une vue modifiable (vue d'accès non ordonné de Direct3D 12, descripteur de stockage de
  Vulkan, texture ou tampon à écriture par shader de Metal) sur une allocation de genre
  `Upload` ou `Readback`, **ou sur un tampon marqué « anneau d'envoi », quel que soit son
  genre** (amendement 2, ligne 8), et ne place jamais leur adresse GPU dans la table des ressources
  (`gpu.view_not_allowed`). Une adresse GPU d'envoi n'est donnée qu'aux données poussées et aux
  constantes, et un pipeline dont la réflexion déclare une **écriture** par ces liaisons est
  refusé à sa création (`gpu.pipeline_writes_upload`). Une case de lecture n'est jamais que la
  **destination d'une copie** (ou d'une écriture de marqueur, ci-dessous), jamais une liaison de
  shader. Reste hors de toute garantie un shader qui fabrique une adresse et y écrit : c'est une
  écriture sauvage du GPU, de la même nature qu'un accès hors bornes (§10, « ce qu'aucune
  frontière ne peut garantir ») ; la validation des shaders la cherche en essai (étage 2).
- **Une case de lecture a un état, changé par comparaison et échange** (un mot atomique par
  case) : `Free`, `Writing` (un lot encodé l'écrit), `Written` (ce lot est soumis ; sa file et sa
  valeur sont écrites **avant** le passage à cet état, en écriture « release », et relues
  **après** l'avoir lu, en lecture « acquire »), `Borrowed` (un emprunt de lecture vit),
  `WritingDropped` et `Dropped` (abandonnée par son demandeur alors qu'un lot l'écrit encore,
  avant ou après la soumission de ce lot).
  1. **Encoder une commande qui écrit la case** demande `Free → Writing` ; si la case est dans
     un autre état (empruntée, ou déjà écrite par un lot en cours), la commande est **refusée à
     l'encodage**, sautée et dite (`gpu.readback_in_use`) : la marque « écrivain en attente »
     existe dès l'encodage, avant toute soumission.
  2. **Soumettre** ce lot fait `Writing → Written` (après l'appel natif) ; le **jeter**, ou le
     lâcher sans le soumettre, fait `Writing → Free` (et `WritingDropped → Free`). Dans les deux
     cas, la frontière suit la chaîne des cases du lot et lit le champ « suivante » de chaque case
     **avant** de changer son état (ci-dessus).
  3. **Emprunter** (`try_take` qui rend `Ready`) demande `Written → Borrowed`, et seulement si
     le compteur natif de la file a atteint la valeur notée ; sinon `NotYet`. L'emprunt est un
     `MappedRead<'_>` : sa destruction fait `Borrowed → Free`. Pour que le processeur lise les
     octets écrits et non d'anciens : sous Vulkan, l'encodage fait suivre toute copie vers une
     case de lecture d'une **dépendance mémoire vers l'hôte** (étage hôte, accès « lecture de
     l'hôte », `VK_ACCESS_HOST_READ_BIT`, chapitre de la synchronisation, lu le 2026-11-27), une
     par lot qui contient de telles copies ; puis, avant de rendre l'emprunt, la frontière
     invalide la plage d'une mémoire non cohérente. Cette plage doit commencer à un multiple de
     `nonCoherentAtomSize` et avoir une taille multiple de cette valeur, ou aller jusqu'à la fin
     de la mémoire (VUID-VkMappedMemoryRange-offset-00687 et -size-01390, fiche lue le
     2026-11-27). Ce décalage se compte depuis le début de **l'objet mémoire**, pas du tampon :
     la frontière lit cette valeur à l'ouverture, place l'anneau de lecture dans son tas à un
     décalage lui-même multiple de cette valeur, et chaque case de lecture à un décalage et à une
     taille arrondis au pas `READBACK_SLOT_ALIGNMENT` (le plus grand de cette valeur, de
     l'alignement d'une copie de texture vers un tampon et de la plus grande taille de pixel des
     formats admis, P53) dans l'anneau, si bien que la plage invalidée est la case
     elle-même (au plus un atome de plus par case, en mémoire). Sous Direct3D 12, la visibilité au
     processeur après la fin du GPU sur une mémoire de lecture partagée : **non vérifiée**, lue
     par le lot `d3d12-L1` ; sous Metal, lue (P33 : il suffit que l'écriture soit finie,
     fiche `MTLStorageMode.shared`, amendement 2). Sans elle, ce serait une lecture d'anciens octets,
     pas une faute de sûreté.
  4. **Abandonner** une case (son ticket est jeté sans lecture) : `Writing → WritingDropped`
     (le lot n'est pas encore soumis) ou `Written → Dropped` (il l'est). Soumettre un lot dont
     la case est `WritingDropped` la fait passer à `Dropped` avec sa file et sa valeur ; le
     jeter la fait passer à `Free`. Une case `Borrowed` ne s'abandonne pas : c'est la mort de
     l'emprunt qui la libère.
  5. **Une case abandonnée ne redevient libre qu'une fois son écriture finie sur le GPU** :
     `Dropped → Free` seulement quand le compteur natif de **la file notée** a atteint **la
     valeur notée**, quelle que soit la file du lot suivant. La transition est tentée par
     `service()` à chaque point de service, et par l'encodage d'un nouvel écrivain qui trouve la
     case `Dropped` (il lit le compteur, puis tente `Dropped → Free → Writing`). Tant que
     l'ancienne copie n'est pas finie, la case reste `Dropped` : aucun nouvel écrivain, donc
     aucun emprunt d'une nouvelle valeur pendant que l'ancienne copie écrit encore.

  Les trois transitions passent par le même mot : un emprunt et un écrivain ne peuvent pas
  réussir tous les deux, et aucun ordre entre lectures et écritures atomiques de deux mots
  différents n'est à supposer. Aucune fonction sûre ne rend donc un `&[u8]` d'une case en cours
  de récriture. `t3dd_gpu` ne réutilise d'ailleurs jamais une case avant qu'elle soit lue ou
  abandonnée : les refus sont le filet qui rend les fonctions sûres, pas le chemin ordinaire.
  Essais `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow` et
  `dropped_slot_waits_for_its_writer_on_another_queue` (à fils réels ; la copie abandonnée est
  sur une file, le nouvel écrivain sur une autre qui finit avant).
- **Les lots gardés n'écrivent aucune case de lecture.** Une bande qui contient une commande de
  lecture vers une case ne se garde pas : `keep` la refuse (`gpu.kept_tape_writes_readback`),
  puisque chaque resoumission récrirait la case sans repasser par l'étape 1. Les **marqueurs**
  d'une passe gardée sont écrits par un petit lot propre à l'image, soumis juste avant et juste
  après le lot gardé sur la même file (§3.21), qui suit les règles ordinaires.
- **L'anneau de marqueurs** est une allocation à part : le GPU l'écrit à chaque passe, et le
  processeur n'en fait **jamais** un `&[u8]`. Après une perte de l'appareil, la frontière le
  **recopie par des lectures volatiles, mot par mot**, dans un tampon à nous, et c'est ce tampon
  que lit le rapport de panne. Aucune hypothèse sur l'arrêt du GPU : qu'une écriture tardive
  arrive encore ou non (aucune des trois API ne dit, dans ce qui a été lu, que plus rien ne
  s'exécute après la perte : **non vérifié**), le processeur ne fait que lire des mots, et un
  marqueur incohérent (une fin sans début, un numéro d'image qui recule) se voit et se dit dans
  le rapport. En marche, `gpu.marker.read` passe par une lecture ordinaire : une copie de
  l'anneau vers une case de lecture.
- Sur une mémoire unifiée, la copie vers une case se fait par le GPU et coûte peu ; une
  ressource ordinaire n'est **jamais** lue en direct par le processeur, même visible de lui.

Les usages lents (une capture d'image) passent par un travail de fond de `commandes.md` : la
copie part dans une image, la lecture se fait quand le compteur est atteint, l'écriture du
fichier se fait sur un fil qui peut bloquer, jamais sur un fil de l'image. **Aucune lecture
synchrone n'existe** (contre la lecture directe de pixels qui vide tout, RHI-F4).

### 3.14 Pipelines natifs (EX-7, EX-14, D6, C-3, RHI-F10)

La couche ne compile pas de shader ; elle **crée l'objet natif** à partir des artefacts que
`shaders-et-pipelines.md` lui donne (forme de l'API cible et réflexion), et le garde.

- `create_pipeline(desc)` rend tout de suite un `PipelineId` à l'état `Pending` ; la création
  se fait sur une tâche de fond (bande `Deferred`), ou par le compilateur de Metal 4 sur une
  file de qualité de service que l'on choisit (A4) ; jamais sur un fil de l'image ni pendant
  l'encodage natif. Elle finit `Ready` ou `Failed { error }`, rendu à l'appelant, **jamais
  fatal** ; les pipelines de calcul se créent de même, au chargement (contre le pipeline de
  calcul paresseux, RHI-F10, CL-12).
- **Un enregistrement sur un pipeline non prêt est refusé** à l'enregistrement
  (`gpu.pipeline_not_ready`) ; ce que fait l'appelant (sauter, prendre un pipeline générique)
  est la politique de `shaders-et-pipelines.md`. Rien n'attend.
- **Compteurs** (C-3) : pipelines créés au total, en attente, en échec, et **créés après la
  fin du chargement** ; la fin du chargement est un signal que l'hôte pose
  (`GpuDevice::mark_loading_done`, appelé par la façade quand la scène est prête) ; tout
  pipeline créé ensuite incrémente le compteur et émet `gpu.pipeline.created_after_load`
  (le test bloquant de C-3 le lit).
- **Seuls des artefacts scellés entrent dans le pilote.** Donner au pilote des octets de shader
  invalides est un appel invalide **côté processeur** : sous Vulkan, le code d'un module de
  shader « doit être du SPIR-V valide » et « respecter les règles de validation d'un module »
  (VUID-VkShaderModuleCreateInfo-pCode-08736 et -08737, chapitre des shaders, lu le
  2026-11-27). Sous Direct3D 12, l'empreinte du validateur qu'exige le système n'est pas une
  protection : Microsoft dit qu'elle « n'est pas cryptographiquement forte et n'a jamais été
  une fonction de sécurité », et une valeur de contournement est admise (billets de
  Microsoft sur l'empreinte du validateur et sur le kit Agility 1.615, résultats de recherche,
  pages non ouvertes). Sous Metal, ce qu'une bibliothèque faite à partir d'octets vérifie : non
  vérifié (lot `metal-L2`). La règle de la frontière est donc la même sur les trois API, et sa
  forme est **la moins chère qui la tienne** :
  - **une signature par paquet, une empreinte par artefact.** La chaîne de compilation des
    shaders valide chaque artefact avec le validateur de son API, puis écrit pour chaque paquet
    (un ensemble d'artefacts livrés ensemble) une **table des empreintes** BLAKE3 de ses
    artefacts, et **signe cette table** (Ed25519) avec une clé privée qui ne quitte jamais la
    machine de préparation. La frontière vérifie la signature **une fois par paquet** :
    `verify_package(table, signature)` rend un `VerifiedPackage`, une valeur que seule la
    frontière construit, qui garde la table dont elle vient de vérifier la signature et
    l'empreinte BLAKE3 de ses octets. L'état « paquet vérifié » **est cette valeur**, rangée sous
    l'empreinte des octets de la table signée, jamais sous un nom ou un numéro de paquet que
    l'appelant donnerait : une table forgée sous le nom d'un paquet déjà vérifié a d'autres
    octets, donc une autre empreinte ; sa signature est vérifiée, et refusée. Puis elle
    calcule l'empreinte de chaque artefact **en lisant les octets qu'elle lit de toute façon**
    pour les donner au pilote, et la compare à la table ; tout le reste est refusé à la
    création (`gpu.artifact_unsealed`). Les octets peuvent venir de n'importe où (de `t3dd_io`,
    d'un paquet téléchargé) : sans la clé privée, du code sûr ne fabrique pas un artefact accepté.
  - **ce que chaque artefact exige de l'appareil, dans la table signée.** Le sceau prouve
    qu'un artefact a passé le validateur de son API ; il ne prouve pas que l'appareil ouvert
    porte ce que l'artefact emploie (un shader de mesh, des atomiques de 64 bits, une fonction
    que l'appareil n'a pas, ou qu'il a sans qu'elle ait été activée à l'ouverture). Sous Vulkan,
    c'est un appel invalide : le code d'un module « ne doit déclarer aucune capacité » ni
    « aucune extension SPIR-V » que l'API ne porte pas, et pour chaque capacité ou extension
    déclarée « l'une des exigences correspondantes doit être satisfaite »
    (VUID-VkShaderModuleCreateInfo-pCode-08739, -08740, -08741, -08742, chapitre des shaders, lus
    le 2026-11-27) ; ces exigences, que donne l'annexe « SPIR-V Environment », sont des fonctions
    ou des extensions **activées** à la création de l'appareil. Sous Direct3D 12 (modèle de
    shader, fonctions optionnelles) et sous Metal (famille, version du langage), ce que rend la
    création dans ce cas n'est établi par aucune page lue aujourd'hui (des fils de forum
    rapportent un refus « paramètre incorrect » sous Direct3D 12 : résultats de recherche, non
    retenus comme source) ; les lots `d3d12-L2` et `metal-L2` le relisent. La frontière n'en
    dépend pas : **pour chaque artefact, la table signée porte l'ensemble des capacités qu'il
    exige**, sous les noms de la table des chemins (§3.5). À la vérification du paquet, la
    frontière traduit chaque nom en un bit (un nom qu'elle ne connaît pas est refusé : il exige
    ce qu'elle ne sait pas offrir) ; à la création d'un pipeline, elle compare l'ensemble de
    chaque artefact à l'ensemble **activé à l'ouverture** de cet appareil (inclus dans
    l'ensemble porté, lu au §3.6) : une comparaison d'ensembles de bits par artefact, à la
    création, sur un worker de service, hors de l'image. Ce qui manque est refusé avant tout
    appel natif par `gpu.artifact_needs_unsupported`, qui nomme l'artefact et chaque capacité
    manquante, et dit si elle est absente de l'appareil ou seulement non activée (forçable alors
    par `gpu.path.force`, à la réouverture). La confiance est celle du sceau : la chaîne qui
    valide l'artefact écrit aussi ce qu'il exige (demande à `shaders-et-pipelines.md`, §13.6).
  - **la clé publique n'est pas une valeur que l'on donne à l'exécution** : c'est un réglage de
    **build** (`gpu.shader.trust_key`, prise d'effet « build »), lu par la crate-frontière à la
    compilation du jeu (`option_env!`, sans script de build, DEC-094). Du code sûr du jeu ne
    peut donc ni changer la clé ni signer.
  - **pourquoi une signature et pas une simple empreinte** : une empreinte que l'appelant donne
    avec les octets, du code sûr la recalcule ; seule une signature dont la clé privée est hors
    du processus et dont la clé publique est fixée à la compilation tient la règle « aucune
    fonction sûre ne mène à un comportement indéfini » pour des octets venus de l'appelant.
    L'empreinte suffit, elle, là où il n'existe aucune clé possible : les caches du pilote
    ci-dessous.
  - **coût, en opérations** (non mesuré) : pour un jeu de N artefacts en P paquets, P
    vérifications de signature, P empreintes de tables, N empreintes d'artefacts calculées
    sur des octets déjà lus, et N comparaisons d'ensembles de bits (capacités exigées), réparties sur les workers de service, hors de l'image, au
    chargement et à l'arrivée d'un paquet. Banc annoncé `bench/gpu-sceau-shaders` : temps de
    chargement de N artefacts en P paquets avec et sans le sceau, à 1 et à tous les workers.
  - **la boucle d'un auteur de shaders** (règle n°2, l'éditeur compris) : le rechargement à
    chaud passe par le service de compilation, un processus à part qui détient la clé de
    développement et signe un paquet d'un artefact ; la frontière vérifie une signature et une
    empreinte. La latence ajoutée (signature, écriture, lecture) est **à mesurer** par le même
    banc, cas « rechargement d'un artefact » ; la clé publique de développement est le réglage
    de build des builds de développement, et la clé privée de développement est sur la machine
    de l'auteur : dans un build de développement, du code qui la lirait sur le disque pourrait
    signer (limite déclarée, jamais dans un jeu livré, dont la clé privée n'est pas sur la
    machine du joueur).

  Dépendances (§10) : `ed25519-compact` pour la vérification ; `blake3`, déjà dans la pile du
  dépôt (`[workspace.dependencies]`, `core.md` §10), pour les empreintes. Ce qui est demandé à
  `shaders-et-pipelines.md` (§13.6) : valider, écrire la table (empreintes et capacités exigées), signer hors du jeu, le service de
  compilation de développement ; le mécanisme (format des paquets, rotation des clés) est à lui,
  la règle et le type `SealedArtifact` sont ici.
- **Cache natif** : la couche ouvre le cache de l'API (Vulkan : cache de pipelines, et binaires
  de pipelines KHR quand ils sont lus ; Direct3D 12 : bibliothèque de pipelines ; Metal :
  archives binaires, archive Metal 4 et sérialiseur) et fournit `DriverIdentity` ; la clé,
  l'inventaire et le préchauffage sont à `shaders-et-pipelines.md`. Deux sortes de caches :
  - **les archives préparées hors du jeu**, scellées comme les artefacts (signature par paquet,
    empreinte par archive) ;
  - **le cache que le pilote produit sur la machine du joueur**, **relu au lancement
    suivant** : c'est lui qui évite de recompiler tous les pipelines à chaque lancement, et
    aucune archive préparée ne le remplace, puisqu'il dépend de la carte et du pilote du joueur.
    Il est sûr ainsi : **la frontière est seule à l'écrire et à le relire**. Aucune fonction ne
    lui donne des octets de cache : elle lit et écrit elle-même un fichier qu'elle nomme, sous
    le dossier de cache de l'utilisateur (fait `os.user_cache_dir`, `reglages.md` §3.6), un
    fichier par identité de carte et de pilote. Elle n'y écrit que ce que l'API vient de lui
    rendre (Vulkan : la lecture des données du cache ; Direct3D 12 : la sérialisation de la
    bibliothèque ; Metal : l'écriture de l'archive), précédé d'un en-tête à elle : la
    `DriverIdentity`, la taille et l'empreinte BLAKE3 du contenu ; l'écriture passe par un
    fichier temporaire remplacé d'un coup. À la relecture, un fichier tronqué, une taille ou une
    empreinte fausse, une identité qui ne correspond pas donnent **un cache vide**, jamais un
    appel avec ces octets.
  - **Ce que chaque API exige de ces octets.** Vulkan : les données relues « doivent avoir été
    obtenues d'un appel précédent » de lecture du cache (VUID-VkPipelineCacheCreateInfo-initialDataSize-00769)
    et de la même taille (-00768) ; elles commencent par un en-tête (fabricant, appareil,
    identifiant du cache), et des données « incompatibles avec l'appareil » donnent un cache
    vide ; des données d'en-tête invalides sont « ignorées » (chapitre des pipelines, lu le
    2026-11-27). Ce que l'implémentation vérifie du reste : rien de promis. Direct3D 12 :
    bibliothèque recréée à partir d'une sérialisation du même pilote et du même adaptateur ;
    les erreurs rendues en cas de pilote ou d'adaptateur différents : page non relue
    aujourd'hui, lot `d3d12-L2`. Metal : archive relue d'un fichier ; ce que Metal vérifie :
    non vérifié, lot `metal-L2`.
  - **La limite, dite honnêtement.** L'empreinte protège contre un fichier abîmé, tronqué ou
    venu d'une autre carte ; elle ne protège pas contre un fichier **modifié exprès**, avec son
    empreinte refaite, par un programme qui écrit dans le dossier de cache de l'utilisateur, y
    compris du code du jeu qui le ferait par le système de fichiers au lieu de l'API de la
    frontière. Aucune clé ne peut la fermer (le cache naît sur la machine du joueur). C'est la
    même confiance que celle faite au binaire du jeu et à ses bibliothèques sur le disque, et
    aux caches que les pilotes et le système gardent eux-mêmes sur ce disque. Elle ne passe par
    aucune fonction de la frontière, mais elle sort de la lettre de la règle « aucune fonction
    sûre ne mène à un comportement indéfini ». **Décidé** (DEC-241, question 9 du §13.4) : le
    cache est relu, et cette limite est **déclarée**, comme la confiance faite aux fichiers du jeu
    installé et au dossier de cache de l'utilisateur.
  - **Ce que voit le joueur.** Premier lancement : pas de cache du pilote ; les pipelines
    viennent des archives préparées quand elles correspondent à sa carte, sinon ils se
    compilent **au chargement** (jamais après, C-3), avec la barre de chargement ; le cache est
    écrit à la fin du chargement et à la sortie, sur une tâche de fond. Mise à jour du pilote :
    l'identité change, le cache est vide une fois, les pipelines se recompilent au chargement
    suivant, puis le cache est récrit. Changement de carte (un portable qui passe de la carte
    intégrée à la séparée) : un fichier par identité, les `gpu.pipeline_cache.keep_identities`
    plus récentes sont gardées. Le gain du cache relu (temps de chargement à froid contre à
    chaud) n'est pas mesuré : `bench/pipelines-chargement` le chiffrera.
  Un binaire que l'API refuse retombe sur une compilation, au chargement, comptée (§3.2 P-10).
  La lecture et l'écriture d'un cache natif passent par la fonction F27 de la frontière ; le
  cache est possédé par une seule tâche de fond, qui ne crée aucun pipeline pendant qu'elle
  l'écrit (possession exclusive, `&mut`).
- **Pipelines en morceaux** (T-GPU-13) : la couche expose la capacité et l'objet (Vulkan :
  bibliothèques de pipelines ; Metal 4 : pipeline non spécialisé puis spécialisé, table des
  sorties des attachements ; Direct3D 12 : programmes partiels annoncés, non établis) ;
  l'usage est à `shaders-et-pipelines.md`. Un pipeline fait de morceaux ne se crée qu'à partir de
  morceaux vivants, de cet appareil et compatibles entre eux (P137).
- Pipelines gardés : tous, tant que leur propriétaire ne les rend pas (aucune éviction par
  minuterie, contre SHD-F9) ; leur mémoire se lit par `gpu.pipeline.list`.

### 3.15 Pilotage par le GPU, mesh, noyaux communs (D7, T-GPU-11, T-GPU-12, EX-12, T-EFX-1)

**Une seule opération du moteur, le lot de dessins indirect** (`IndirectBatch`) : un tampon
d'arguments, un tampon de compte écrit par le GPU, un maximum. Trois niveaux, sous le même
nom (R5) ; le moteur ne **dépend** que du premier.

| Niveau | Ce que le GPU décide | Direct3D 12 | Vulkan | Metal |
|--------|----------------------|-------------|--------|-------|
| 1 (partout) | combien de dessins, avec quels arguments | exécution indirecte à compte | dessin indirect à compte ; sans `drawIndirectCount` : dessin indirect multiple jusqu'au maximum, le GPU mettant à zéro les arguments inutiles ; sans dessin multiple : boucle de dessins indirects | tampon de commandes indirectes **encodé par un noyau**, exécuté sur une **plage écrite par le GPU** (A8) ; le noyau d'encodage est un noyau commun (ci-dessous) ; avant chaque encodage, la frontière remet à zéro la plage du tampon que le noyau va écrire et lie le tampon au noyau (F16q de l'annexe du §10) |
| 2 (où le matériel le porte) | en plus : changer de constantes, de tampons, de shader | exécution indirecte avec constantes de racine et tampons (pas de changement de pipeline) | commandes générées EXT (changement de shader permis) | tampon indirect dont chaque commande a son pipeline |
| 3 (module éteint) | lancer des nœuds de travail sans retour au processeur | graphes de travail (`gpu_work_graphs`) | `VK_AMDX_shader_enqueue` en expérience | absent |

**Exécuter le niveau 2** (F16u de l'annexe du §10). Direct3D 12 : exécution indirecte avec une
signature de commandes, sans changement de pipeline, donc **aucun indice de pipeline** : sans
objet. Vulkan : commandes générées, dont la mémoire de prétraitement est demandée à l'appareil et
réservée par la frontière. Metal : tampon indirect dont chaque commande pose son pipeline. Une
liste de pipelines vide est refusée à l'encodage (`gpu.pipeline_list_empty`) : la liste d'une
exécution a donc n ≥ 1 pipelines, et les indices valides vont de 0 à n − 1 (entiers non signés :
aucun indice négatif).

**La borne se fait dans le noyau qui écrit déjà ces indices, sans passe de plus.** La forme des
séquences est propre à chaque API ; elle reste dans la couche, et le renderer ne l'écrit pas
lui-même : il donne au noyau commun des enregistrements neutres, indice de pipeline compris
(demande faite à `renderer.md` pour P3). Sous Vulkan, c'est le noyau commun de compaction d'arguments (`noyaux-L1`), que le
pilotage par le GPU fait déjà tourner entre le tri des visibles et l'exécution, qui écrit les
séquences dans la forme des commandes générées. Sous Metal, c'est le noyau commun d'encodage
du tampon indirect (le même qu'au niveau 1). Chacun lit l'indice choisi par le producteur de la
visibilité et l'écrit **borné** :
- **Vulkan** : un indice i < n passe tel quel ; un indice i ≥ n devient une séquence vide
  (indice 0, valide puisque n ≥ 1, et nombre de sommets et d'instances à zéro). Rien ne se
  dessine avec un autre pipeline ;
- **Metal** : un indice i ≥ n ne produit aucune commande, et la case reste celle que la
  frontière a remise à zéro avant l'encodage (P96).

**Coût** : une comparaison et une sélection par séquence, dans un noyau qui tourne déjà ; aucun
lancement ni aucune barrière de plus par image. Non mesuré ; B-GPU-6, partie niveau 2, le
chiffre. **Voie écartée, par écrit** : un noyau de borne séparé, lancé juste avant l'exécution.
Il ajoutait à chaque image un lancement de calcul et une barrière qui arrête la file avant
l'exécution indirecte, pour ne rien tenir de plus : la même borne se fait gratuitement là où
l'indice est écrit.

**Ce qui tient alors la précondition, et ce qui ne la tient pas** (P144) :
- l'indice écrit est borné par notre noyau, scellé comme tout artefact (§3.14) : un indice faux
  venu des données du jeu (le producteur de la visibilité) n'atteint plus l'API ;
- entre ce noyau et l'exécution, l'ordre est la coupure que le render graph émet déjà, comme pour
  tout argument indirect : une coupure `Stages` oubliée est refusée par le contrôle des accès
  déclarés (P58, DEC-241) ;
- **personne d'autre n'écrit le tampon des séquences** : le render graph le déclare écrit par ce
  seul noyau (en-tête de la bande), et le vérificateur strict refuse en développement toute
  autre écriture déclarée. Mais sur la carte, rien n'empêche un autre shader de l'écrire par une
  vue modifiable ou une adresse qu'il fabrique : c'est la classe « ce que fait la carte ».

P144 est donc **non tenue en production**, comme P50 : limite connue du mainteneur (DEC-241) ;
la borne et le contrôle des accès déclarés réduisent le risque à l'écriture d'un autre shader. Règles de chaque API :
non relues mot à mot aujourd'hui, lots `d3d12-L3`, `vulkan-L3`, `metal-L3`.

Le lancement indirect de calcul existe partout (arguments écrits par le GPU, T-EFX-1).

**Mesh.** Dessin de mesh direct, indirect, indirect à compte ; les **limites se lisent**
(groupes par grille, charge, fils par groupe : §3.2 P-3), jamais supposées. Sur la machine de
mesure (Apple8), le mesh direct existe et le mesh indirect est **écrit et bloqué** avec sa
raison (Apple9 manque, DEC-142) ; il s'allume seul sur un M3. Le choix entre mesh et calcul
plus dessin indirect est à `renderer.md` (P3, B1 de l'étude du rendu).

**Les noyaux communs** (`t3dd_gpu_kernels`, demandée) : des noyaux de calcul écrits une fois
en Slang, que plusieurs systèmes partagent : encodage d'un tampon de commandes indirectes
(Metal, niveau 1), mise à zéro et compaction d'arguments indirects, somme préfixe, **tri par
base stable** dont la clé départage par indice de naissance (le déterminisme des effets,
T-EFX-1), remplissage. Leur forme (entrées, sorties, garanties) est fixée ici ; leur source
et leur compilation attendent `shaders-et-pipelines.md`.

### 3.16 Mémoire de tuile (T-GPU-8, Q-10, P-4, P-5, RHI-F21)

**La capacité `tile_based` se lit**, sur les trois API : Metal, tout GPU Apple (§3.2 P-4) ;
Vulkan, la présence d'un type de mémoire « allouée paresseusement » ; Direct3D 12, le drapeau
« GPU à tuiles » de l'architecture de l'adaptateur (M9 ; des GPU à tuiles tournent sous
Windows, sur les puces ARM), avec le palier des passes de rendu publié à côté
(`gpu.render_pass_tier`, M6). Elle se force par `gpu.tile.mode` (`auto`, `on`, `off`). La documentation d'Apple établit qu'une passe ne laisse
rien en tuile à la suivante (§3.2 P-5) : garder en tuile, c'est **une passe à plusieurs
phases**. La couche offre donc :

- des **cibles transitoires** : sans mémoire sous Metal (dès Apple2, Mac compris), mémoire
  allouée paresseusement et usage « attachement transitoire » sous Vulkan, ressource ordinaire
  rejetée en fin de passe sous Direct3D 12 (amendement 10 ligne 204, accordé en place le 2026-12-01, validé par DEC-233 : une texture se déclare transitoire à sa création par l'usage `TextureUsage::TRANSIENT`, pas par un champ de `TextureDesc` ; sa règle est à la ligne 204) ;
- une **passe de rendu à phases** (`RenderPassDesc` avec des phases qui partagent les
  attachements, chacune avec ses sorties et ses **lectures locales** de la tuile) : Metal, par
  le mélange programmable, les shaders de tuile et les blocs d'image ; Vulkan, par la relecture
  locale du rendu dynamique (feuille de route 2024, K2) ; Direct3D 12, en phases séparées
  (pas de relecture locale), sans changer l'appelant. Le passage d'une phase à la suivante
  (`next_phase`) est une commande de la bande, encodée par la frontière (F16p de l'annexe du
  §10) : sous Metal, dans la même passe ; sous Vulkan, par les emplacements des attachements
  du rendu dynamique ; sous Direct3D 12, par la fin d'une passe (contenu gardé) et le début de
  la suivante ;
- des actions de chargement et de stockage explicites, dont « rien » et « rejeter » (Metal :
  actions de la passe ; Vulkan : actions du rendu dynamique ; Direct3D 12 : actions de début et
  de fin des passes de rendu, toujours employées, M6).

La décision de fusionner est au render graph ; le gain se mesure (B-GPU-4) ; c'est l'un des
leviers de C-10 sur la machine de mesure, où le moteur étudié ne s'en sert pas (RHI-F21).

### 3.17 Éparse, retour d'échantillonnage, lecture directe vers la carte (T-IO-8, T-IO-9)

P2 lit et publie les **capacités** ; les chemins sont à P4 (`io-et-streaming.md`) et P10.

- **Éparse** : paliers des ressources réservées (Direct3D 12), liaison éparse (Vulkan),
  textures éparses (Apple6) et éparse à placement (Apple8, Metal 4) ; la couche offre la
  ressource réservée et la mise à jour de ses pages (file native : Metal 4 a des mises à jour
  de correspondances de tas sur la file, A2).
- **Retour d'échantillonnage** : Direct3D 12 seul (paliers lus) ; ailleurs, capacité absente,
  dite, et le chemin logiciel de P4 prend le relais.
- **Lecture directe d'un fichier vers une ressource** : la couche définit le côté carte
  (`FileToGpu`, une file de copies dont la source est un fichier : file d'entrée-sortie de
  Metal ; DirectStorage sous Windows, bibliothèque chargée au lancement, jamais liée) ;
  l'interface de lecture unique et son repli (`pread`, io_uring) sont à `t3dd_io` (P4).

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

