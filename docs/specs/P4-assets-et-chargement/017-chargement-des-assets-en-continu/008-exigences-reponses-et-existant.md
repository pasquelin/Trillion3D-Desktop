# chargement — 2. Exigences reprises des specs ; ce qui existe déjà ; la frontière avec 018
Index : [chargement](007-chargement-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Les exigences de la spec (`001-etude-reference.md`, §14)

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` aucun chargement ne bloque le fil de rendu ou de jeu au-delà du budget ; toute étape lourde est découpable ou hors du fil de jeu | spec §14 | Lecture et décompression hors de l'image (partie 010) ; préparation en `JobTask` en pas, `should_yield` à chaque objet (partie 011, §3.18) ; installation au lot de service sous `stream.install.budget_fraction` de la période (partie 011, §3.19) ; essai `install_respects_budget`, `bench/stream-coupure` |
| `EX-2` lecture sans désérialisation pour les données plates | spec §14 | Le format est à 018 (§2.5) ; ce design exige que l'en-tête d'un paquet et ses tables se lisent en place (`zerocopy`) et que les données riches se valident une fois (`rkyv` validé) à la préparation ; aucune copie champ par champ |
| `EX-3` lectures asynchrones à profondeur > 1 sur macOS, priorisées, annulables, en lots ; mappage utilisable là où le système le permet | spec §14 | Groupe de fils `pread` à profondeur réglée par la mesure et Metal IO en lot (partie 010, §3.11) ; classes et annulation (§3.8, §3.10) ; dépôt en lot (`submit_batch`). **Mappage : interdit par règle** sur le chemin du chargement, partout (DEC-336) (`005-…` §13.5 : 2 à 20 fois plus lent cache plein, blocages, `SIGBUS`) ; ce n'est pas un manque de plateforme, c'est une décision mesurable (`bench/io-mmap`) |
| `EX-4` décompression hors CPU ou en parallèle sans concurrencer le reste ; coût documenté sur la machine de mesure | spec §14 | Processeur pendant le jeu, en tâches de fond qui rendent la main ; carte pendant les chargements (DEC-329) ; microbanc de démarrage qui choisit (partie 010, §3.13) ; coût publié par `bench/codecs-blocs` et `bench/decodage-carte` sur la machine de mesure |
| `EX-5` clôture de dépendances connue avant lecture, calculable hors ligne | spec §14 | Écrite par la cuisson dans la table du conteneur (018, exigence F-4 du §2.5) ; le chargeur la lit et lance toutes les lectures en un lot (partie 011, §3.17) |
| `EX-6` chargement bloquant exceptionnel, mesuré, journalisé, restreint aux paquets requis | spec §14, DEC-327 | `load_blocking` permis, journalisé comme **erreur** `stream.blocking_load` avec le nom du demandeur, la clôture et la durée ; il ne sert que la clôture demandée (partie 011, §3.21) |
| `EX-7` déchargement déterministe, sans ramasse-miettes global | spec §14 | Comptes de détenteurs, liste des non tenus, libération au point de service, mémoire GPU après les images en vol (partie 011, §3.20) |
| `EX-8` un asset cuit se recharge à chaud au runtime, références remplacées | spec §14 | `tools/crates.tsv` donne le rechargement à chaud à `t3dd_cook` (design de 018) : l'orchestration (déclencheur, choix des paquets) y vit. Ce design livre la **primitive** que l'orchestration appelle : construire à côté, permuter au lot de service, poignée inchangée, version incrémentée, ancien rendu après les images en vol (partie 011, §3.23) ; partage gardé (DEC-336) |
| `EX-9` streaming au repos quand rien ne change ; budget strict ; priorité par taille projetée et visibilité réelle ; latence mesurable | spec §14 | Époques de changement (partie 012, §3.28) ; budget par genre de mémoire, dépassement d'une unité au plus (§3.26) ; priorité (§3.27) ; `bench/stream-reaction` |
| `EX-10` aucune allocation par objet sur les chemins chauds, vérifiable par test | spec §14 | Réserves fixes (§6 de la tête) ; essais `submit_allocates_nothing`, `mip_raise_allocates_nothing`, `install_allocates_nothing_in_frame` |
| `EX-11` réglages déclarés une fois, lisibles et modifiables à chaud, avec journal | spec §14 | Tous dans la table des réglages (partie 014) ; registre de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; chaque changement journalisé par le registre |
| `EX-12` rappels de fin à ordre et fil définis ; annulation qui libère lectures et références | spec §14 | Aucun rappel : des **événements** au lot de service, dans l'ordre de publication, plus un état lisible par ticket (partie 011, §3.22) ; l'annulation retire les lectures dont personne d'autre n'a besoin et rend les comptes (§3.10, §3.22) |
| `EX-13` service par priorité puis par proximité ; attente bornée par un délai réglable actif par défaut, unité et calcul prouvés par test ; tri jamais annulé par la protection ; latence de queue mesurée | spec §14 | Classes, échéances, promotion par âge (partie 010, §3.8 et §3.9) ; l'ordre par place est un réglage choisi par banc (DEC-327) et ne dépend pas de la protection ; essai `aging_bound_unit_is_milliseconds` ; `bench/io-file-attente` publie le 99,9e centile |
| `EX-14` l'outil de conteneurs expose compression, chiffrement, signature comme réglages, méthode par défaut = meilleur compromis mesuré | spec §14 | **Écriture : 018** (l'outil de conteneurs est la préparation). Ce design lit toutes les méthodes que 018 peut écrire (§2.5, F-6 à F-9) et livre au banc `bench/codecs-blocs` la mesure qui fixe le défaut |
| `EX-15` classe de service et type de cœur des fils d'E/S depuis un réglage ; ce que la plateforme refuse est un défaut, pas une erreur | spec §14 | Fils créés par `spawn_dedicated` avec la classe de `io.thread.*_class` ; l'ordonnanceur pose et relit la classe (`ordonnanceur.md` §3.4) ; un refus est un état « dégradé », lu et dit (partie 010, §3.12) |
| `EX-16` une baisse de priorité d'une requête non démarrée se répercute ; une annulation ne retire que ce dont personne n'a besoin | spec §14 | Clé changée dans le tas (hausse ou baisse) ; priorité d'une lecture partagée = maximum de ses demandes, **recalculée à chaque changement** (partie 010, §3.10) ; essai `lowering_priority_reorders_queue` |
| `EX-17` écart de signature d'un bloc : action par défaut visible, jamais d'octets douteux livrés | spec §14 | Échec de la lecture, code `io.block_digest_mismatch`, événement `io.integrity_failed`, compte ; l'asset passe en échec nommé (partie 010, §3.14) |
| `EX-18` montée de mips sans tampon par mip ni ressource par étape sur le fil de rendu ; calcul arrêté au repos et réaction en moins de sept images | spec §14 | Deux chemins (partie 012, §3.29) ; époques (§3.28) ; réaction visée : 2 images au plus |
| `EX-19` nombre de blocs décompressés en parallèle suivant les cœurs lus, sans plafond à quatre | spec §14 | Une tâche par bloc sur l'ordonnanceur ; le parallélisme est celui des familles (`ordonnanceur.md` §3.3) ; plancher : un ; borne mémoire seulement (`io.decode.max_inflight_bytes`) (partie 010, §3.13) |
| `EX-20` un réglage déclaré a un effet prouvé par test | spec §14 | Essai `every_setting_has_an_effect` : chaque réglage de ce design a une ligne d'essai qui le change et constate l'effet (partie 015, §12.2) |

### 2.2 Les questions de la spec (`001-etude-reference.md`, §14)

| Question | Réponse | Où |
|----------|---------|----|
| `Q-1` unité de chargement : paquet entier ou sous-ensembles ? | **Le paquet** est l'unité d'identité, de dépendance et de chargement (DEC-328, Q-3) ; **le bloc de 64 Kio** est l'unité d'adresse et de résidence (T-IO-6, DEC-329 Q2) ; les charges diffusées d'un asset (mips, niveaux de détail, morceaux de son) sont des **étendues** lisibles seules. Latence du premier octet : un bloc ; surcoût : la trame zstd groupe 1 à 4 blocs, valeur fixée par banc par sorte de donnée | partie 010 §3.7, partie 011 §3.16 |
| `Q-2` dépendance statique contre références douces découvertes au runtime | Les dépendances dures sont cuites (clôture) ; une référence douce découverte au runtime est **une nouvelle demande, chargée en arrière-plan ; l'image ne s'arrête jamais** (DEC-327) | partie 011 §3.22 |
| `Q-3` budgets de temps : fixe, part d'image, ou piloté par la charge ? | **Part de la période d'image visée** (lue sur le conducteur, `ordonnanceur.md` §3.13), puis **corrigée par la charge mesurée** : si l'image dépasse sa cible, la part baisse par paliers ; elle remonte après `stream.budget.recover_frames` images tenues | partie 012 §3.26 |
| `Q-4` macOS : lecture asynchrone, mappage, décompression ? | Groupe de fils `pread` sans cache du système, aligné sur la page lue, profondeur mesurée au démarrage ; Metal IO en lot derrière la même interface, choisi par `bench/io-lecture` ; **aucun mappage** ; décompression par nos tâches (la file de Metal ne décompresse pas plus vite, ★ §8 de la tête) | partie 010 §3.11 |
| `Q-5` rechargement : en place, ou nouvel exemplaire puis permutation ? | **Nouvel exemplaire construit à côté, permuté au lot de service** ; la poignée ne change pas ; l'ancien part après les images en vol | partie 011 §3.23 |
| `Q-6` visibilité : entrée du rendu ou prédiction par le monde ? | **Mixte** : la liste visible publiée par le rendu (une image de retard), la prédiction par le mouvement des vues sur `stream.predict.horizon_ms`, et les traces rejouées aux coupures | partie 012 §3.27, §3.34 |
| `Q-7` texture : recréation ou pages partielles ? Que permet Metal ? | **Deux chemins** : éparse matérielle (Metal Apple6 et plus, Metal 4 à placement dès Apple8 ; D3D12 ressources réservées ; Vulkan liaison éparse), sans recréation ; sinon **recréation placée** dans un tas déjà réservé, copie sur la file de copie, aucun tampon par mip | partie 012 §3.29 |
| `Q-8` unifier le pilotage d'objets, textures, maillages, pages | **Un gestionnaire de résidence**, un budget par genre de mémoire, des clients (trait objet), les mêmes commandes `stream.*` | partie 012 §3.25 |
| `Q-9` tracer la cause d'un chargement bloquant jusqu'à l'appelant | Chaque demande porte son **demandeur** (`Requester` : module, système ou commande, et un nom) ; un chargement bloquant écrit l'erreur avec ce nom, la clôture et la chaîne de dépendances qui l'a forcé (DEC-327) | partie 011 §3.21 |
| `Q-10` part du format de propriétés qui reste évolutive | Le cuit suit un schéma fixé (018) ; l'évolution se fait par recuisson adressée par contenu (DEC-295 : deux états) ; un paquet d'une version de format inconnue est refusé par un code nommé (`stream.format_version_unknown`), jamais lu de travers | partie 011 §3.18 ; 018 |
| `Q-11` trier par proximité sur un disque flash ? | **Un réglage déclaré, sa valeur choisie par banc** (DEC-327) : `io.queue.order` = `auto` (défaut), `priority_only`, `by_offset` ; `auto` lit la latence aléatoire mesurée au démarrage : au-dessus de `io.queue.seek_threshold_us`, l'ordre par place s'allume ; la source téléchargée fusionne toujours les plages voisines | partie 010 §3.9 |
| `Q-12` classe de service et type de cœur de chaque fil | Table par rôle (partie 010, §3.12), chaque classe étant un réglage ; la règle vient de l'ordonnanceur ; aucune propriété de la machine du moment n'est prise pour règle (DEC-148) | partie 010 §3.12 |
| `Q-13` contenu par le réseau dans P4 ? | **Oui, complet** (DEC-327) : cache disque, installation d'avance, lecture par bloc avec priorité et annulation | partie 013 |

### 2.3 Les questions des études (`006-…`, §21), tranchées par DEC-329

| Question | Réponse du mainteneur | Où ce design l'applique |
|----------|------------------------|-------------------------|
| Q1 décompression sur la carte pendant le jeu ? | « processeur pendant le jeu, carte graphique pendant les chargements ; un microbanc au démarrage choisit sur chaque machine » | `io.decode.gpu_when = loading_only` (défaut), microbanc `IoCalibration` (partie 010, §3.13) |
| Q2 unité de compression zstd | « le bloc de 64 Kio reste l'unité d'adresse ; une trame zstd groupe 1 à 4 blocs ; le banc fixe la valeur » | lecteur d'étendues ; la trame est écrite par 018 ; `bench/codecs-blocs` fixe la valeur par sorte de donnée (partie 010, §3.7) |
| Q3 étage froid sur SSD | « écrit dès P4 ; le conseil en brevets lit d'abord les brevets du chargement en flux (DEC-214) » | partie 012, §3.35 ; lot `stream-etage-froid` qui attend la lecture des brevets |
| Q4 décodeur zstd | « banc de `libzstd-rs-sys`, `ruzstd`, `rusty_zstd` et de la version C en crate-frontière ; le plus rapide à licence admise gagne » ; **DEC-331** : lamelle-zstd, petunia-zstd et le zstd-rs de Shiguredo entrent au banc, licences lues d'abord | `bench/codecs-blocs`, lot `io-codecs` (partie 010, §3.13) ; la version C passe par la crate-frontière `t3dd_zstd_c_bridge` (lot `io-zstd-c`, §10 de la tête) ; si elle gagne, elle est livrée (DEC-336) ; aucun décodeur en préversion n'est livré (DEC-336) ; `lamelle-zstd` (MIT OU Apache-2.0) et `shiguredo_zstd` (Apache-2.0) y entrent ; `petunia-zstd` (MPL-2.0) est hors du banc (DEC-338) |
| — préparation des textures (DEC-331) | « une préparation avant zstd, au banc, avec un format à nous ; GACL 1.2 (MIT) sert d'étalon » | format et transformation : 018 ; inversion au chargement et sa mesure : ce design (partie 010, §3.13 ; §2.5 ci-dessous ; F-16) ; DEC-338 : si GACL bat nettement notre format au banc, on prend celui de GACL |

### 2.4 Ce que le brief, les décisions et les autres designs demandent ici

| Demande | Source | Prise en compte |
|---------|--------|-----------------|
| I/O natives asynchrones, streaming par priorité, rechargement à chaud | brief P4, « But » | parties 010, 011, 012 |
| D13 : aucun chargement bloquant ; D1 : aucun ramasse-miettes ; D4, D15 : ni allocation ni saccade ; D6 : pipelines prêts | brief P4, « Défauts visés » | §7 de la tête |
| C-S2 < 2 s ; C-3 ; C-10 | brief P4, « Critères mesurés » | partie 015, §12.1 |
| Surface minimale « chargement : charger, décharger, lire l'état et la priorité d'une requête ; streaming : budgets, occupation, requêtes en attente ; événements » | brief P4 | partie 014, §9 |
| Metal IO mesuré ; `io_uring` et DirectStorage conçus sans être mesurés ; chaque backend derrière la même interface | brief P4, « Techniques » | partie 010, §3.11 ; table des chemins (partie 009, §3.6) |
| Raccorder `t3dd_ui` (polices, images) au pipeline | brief P4, « Dans l'éditeur » | le chargeur sert tout asset ; le raccord de `t3dd_ui` passe par une précision dans le texte de son design (`016-interface-en-jeu`, en brouillon) : demande écrite au §13.3 de la partie 015 |
| La lecture de fichiers de la scène, tâche bloquante en P1, « P4 la remplace par l'interface de lecture unique » | `scene.md`, partie 007 (table des plateformes) et partie 005 §3.12 (étape 2) | `t3dd_scene` est en couche 1 et ne dépend pas de `t3dd_io` (couche 2) : la lecture d'un document est l'**étape 2 du §3.12 de `scene.md`** (« lire le fichier ») : un travail de fond qui lit par les fichiers de son contexte, donc par `StorageBackend` de `t3dd_command` (couche 1, `crates/t3dd_command/src/persist.rs`), une interface **déjà asynchrone** (`begin` rend tout de suite `Ready` ou un ticket, `woken` annonce la fin, le travail qui l'attend est repris par l'ordonnanceur ; rien n'attend sur un fil d'image) ; **le module `io` la remplit** par `IoStorageBackend` (fichier `crates/t3dd_io/src/storage_backend.rs`) : `Read` et `ReadAtMost` deviennent des demandes de classe `Visible`, la fin réveille le ticket ; les écritures, renommages et verrous passent au backend que l'hôte tenait avant, enveloppé ; la façade l'installe quand le module `io` est pris. `DocumentFiles` (le trait synchrone `list`, `read_head` de l'index des documents) reste à l'hôte : c'est l'index de l'éditeur, pas le chargement ; aucune ligne de `t3dd_scene` ne change (lot `raccord-scene`) |
| « La poignée de session (`AssetHandle`) est posée par P4 » ; sans registre, l'asset est « non chargé », jamais une erreur | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, partie 004 §3.10 | `AssetHandle` **existe déjà** : `t3dd_ecs::AssetHandle` (`crates/t3dd_ecs/src/identity/mod.rs`, design validé `P1-coeur-du-moteur/004-monde-entites-et-composants`) ; `t3dd_asset` le réexporte (DEC-342) ; la table des résidents de ce design le résout (§2.5, F-12). La scène (couche 1) ne le connaît pas : un système du module `streaming` lit dans le monde les composants `AssetRef` ajoutés et retirés (changements différés de l'ECS) et pose la poignée dans un composant à lui ; l'état `NotLoaded` reste un état, jamais une erreur |
| Géométrie dense : « premier client du gestionnaire de résidence unique » ; « quand `t3dd_io` existera, les codecs y passeront » ; lecture « puis `t3dd_io` (T-IO-8) » | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, partie 014 §4.8 | partie 012 §3.32 ; lot `raccord-geometrie-dense` |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` : lignes `[sparse]` et `[file_to_gpu]` « chemins en P4 » ; tas « évinçables » réservés au chargement progressif de P4 | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, partie 003 et partie 004 §3.8 | partie 012 §3.29 ; partie 010 §3.11 ; demandes à `gpu.md` (§13.3 de la partie 015) |
| T-NON-71 : ne pas écrire les procédés des brevets du chargement en flux avant leur lecture | DEC-214, `06-a-ne-pas-faire.md` | lots `io-telechargement` et `stream-etage-froid` attendent la lecture ; le design décrit un mécanisme générique, à revoir après la lecture (risque R-1, partie 015) |

## Ce qui existe déjà et que ce design réutilise

Rien de ce qui suit n'est réécrit ici. Chaque ligne nomme le fichier et la section qui fait foi.

| Ce qui existe | Où (fichier, section) | Ce que ce design en prend |
|---------------|-----------------------|---------------------------|
| Fils dédiés, seule façon de créer un fil | `005-ordonnanceur-de-taches/005-…`, « Thread dédié » (`spawn_dedicated`, §3.11) | le répartiteur et les fils de lecture |
| Classes de fil (`Critical`, `Prompt`, `Standard`, `Economy`, `Idle`) et leur traduction par plateforme | `005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md`, table `ThreadClass` (§3.4) | la classe de chaque fil d'E/S, par réglage (EX-15) |
| Travaux de fond en pas (`JobTask::step`, `should_yield`, `is_cancelled`, bande `Deferred`, famille d'image entre deux exécutions) | `005-…/005-ordonnanceur-le-monde-pendant-une-etape-une-s.md`, §3.13 | décompression et préparation ; budget d'un pas = fraction de la période (`task.background_step_budget_fraction`) |
| Tâches bloquantes réservées à la famille de service, plafonnées | `005-…/002-…`, Q-7 ; §3.10 | aucune tâche bloquante ici : les lectures bloquantes sont sur des fils dédiés |
| Lot de service, nœuds exclusifs, point de service | `005-…/005-…`, §3.12 ; `002-boucle-d-image/004-point-de-service-et-publication.md`, §3.8 | l'installation et la publication des assets ; la permutation du rechargement |
| Période d'image visée (`Scheduler::set_target_frame_period`) | `005-…/005-…`, §3.13 | les budgets en fraction de période |
| Pools plats, comptes mémoire, arènes, `RetainedVec` | `001-socle-du-moteur-et-reglages/011-core-api-publique.md` (`Pool<T>`, `PoolLimits`, `MemoryAccount`, `FrameBuffer`) | toutes les réserves de ce design |
| Pression mémoire (`pressure()`, `memory.pressure.changed`), vidage `trim` par le propriétaire | `001-…/013-core-vider-les-caches-du-moteur-sur-c.md`, §6.4 ; crate `t3dd_apple_pressure_signal` | le budget qui baisse sous pression ; l'étape `trim` du module |
| Faits de la machine (`MachineMemoryFacts` : page, ligne de cache, mémoire totale et permise) | `001-…/011-core-api-publique.md` | alignement des tampons ; budget du processeur |
| Identités : `AssetId(u128)`, `RawHandle`, `StableId`, `NameKey`, horloge monotone | `001-…/011-core-api-publique.md` (`t3dd_base`) | identité des assets, poignées, échéances |
| Journal, canaux, enregistrements typés | `001-…/005-core-t3dd-journal-le-journal-du-moteu.md` | l'erreur nommée du chargement bloquant ; les échecs |
| Déclaration des réglages, portées, prise d'effet, défauts dérivés de la machine | `001-…/163-reglages-sommaire-et-validation.md` et ses parties (§3.3) | tous les réglages (partie 014) |
| Commandes, classes `observe`/`control`, événements, essai à blanc | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | toute la surface (partie 014) |
| Modules au choix, étapes `prepare`, `install`, `trim`, `settings_changed`, `stop` | `001-…/003-core-architecture.md` (§3.7) ; `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | le module `streaming` (partie 009, §3.2) |
| Genres de mémoire GPU, tas, sous-allocation à deux niveaux, placement, budget lu, pression GPU, tas « évinçables » | `010-carte-graphique/004-gpu-memoire-gpu-genres-tas-sous-allo.md`, §3.8 | tas de streaming ; budget GPU |
| Anneau d'envoi (`UploadRing`, `upload_slice`) | même fichier, §3.8 « Anneau d'envoi » | destination du décodage des petites données |
| Files graphique, calcul, copie, file de fond (`gpu.queue.copy`, `gpu.queue.background`) | `010-…/003-gpu-table-des-chemins-dec-142-dec-14.md` ; `005-gpu-files-…`, §3.9 | copies de mips, décodage sur la carte |
| Lignes `[sparse]`, `[sampler_feedback]`, `[file_to_gpu]` de la table des chemins | `010-…/003-…` | les chemins que ce design remplit (P4) |
| Durée de vie des ressources après les images en vol | `010-…/008-gpu-duree-de-vie-rendre-apres-le-co.md` | libération des données GPU retirées |
| Ensembles de résidence Metal, résidence par tas | `010-…/002-gpu-architecture.md` (P-9) ; `004-…` | aucun suivi par ressource ici : les tas de streaming entrent dans l'ensemble de l'appareil une fois |
| Temps GPU (horodatages) | `010-…/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` | le budget GPU du streaming |
| Lien d'asset dans une scène : `AssetRef(AssetId)`, chemin refusé, état « non chargé » | `006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md`, §3.10 | la résolution `AssetRef` → `AssetHandle` |
| Lecture de fichiers de la scène en P1 (tâche bloquante), « remplacée en P4 » | `006-…/005-projection-chargement-et-enregistrement.md`, §3.12 ; `007-…` table des plateformes | raccord `raccord-scene` |
| Géométrie dense : conteneur (un bloc par groupe, DEC-320), codage de disque, `lz4_flex`, `ruzstd`, GDeflate à nous, chemins de lecture, budget `render.dense.stream_ms_per_image` | `014-rendu-de-la-scene/014-geometrie-dense-parcours-residence-et-disque.md`, §4.7 et §4.8 ; `015-…` (lots `rendu-flux-geometrie`, `flux-gdeflate`) ; `016-…` (décision sur le conteneur) | la géométrie dense devient un client ; ses lectures passent par `t3dd_io` ; ses codecs y déménagent ; son format ne change pas |
| Empreinte BLAKE3, signature Ed25519 des paquets de shaders | `Cargo.toml` (clés `blake3`, `ed25519-compact`) ; `gpu.md` §3.14 | intégrité des blocs, signature de la table d'un conteneur |
| Client et serveur HTTP de l'espace de travail (`hyper`, `tokio`) | `Cargo.toml` (clés `hyper`, `hyper-util`, `tokio`, en serveur pour les commandes) | le client de la source téléchargée (partie 013) |
| Répartiteur CPU/GPU, file de fond du GPU | DEC-173 ; `gpu.md` §3.9 | le décodage sur la carte pendant un chargement passe par lui |

## La frontière avec la préparation des assets (018)

### 2.5 Ce que 018 possède, ce que ce design possède

Le format des paquets **vient de la préparation** (consigne du chantier). Ce design ne fixe aucun octet
du format ; il dit **ce que le chargeur exige** du format, sous forme d'exigences `F-#`. Le design de 018
les reprend ou répond par une question au mainteneur.

| Sujet | 018 (préparation) | 017 (ce design) |
|-------|-------------------|-----------------|
| Identité (`AssetId`, `AssetPackageId`), nom lisible | définit (DEC-328) | lit |
| Format du paquet, de la table d'un conteneur, de l'en-tête | définit, écrit (`t3dd_asset`) | lit par l'interface de lecture de `t3dd_asset` |
| Compression : codec par bloc, niveau, taille de trame zstd, dictionnaires | choisit à l'écriture | décode tous les codecs que 018 peut écrire ; mesure (`bench/codecs-blocs`) |
| Chiffrement : algorithme, clés, identifiants | écrit | déchiffre ; refuse au montage un conteneur dont la clé manque |
| Signature : clé privée, signature de la table | écrit | vérifie (clé publique du projet) |
| Ordre des paquets sur le disque, regroupement | écrit (d'après les traces de ce design, partie 012 §3.34) | fournit les traces |
| Classement des charges : en ligne, diffusées, optionnelles (018 EX-25) | décide par type | lit le classement ; une charge optionnelle absente n'empêche rien |
| Premier morceau d'un son dans le paquet (DEC-329) | écrit | lit d'abord ce morceau |
| Table de développement (`<magasin>/dev/<plateforme>.t3dt`, drapeau `dev_table`) | l'écrit, la réécrit d'un bloc à chaque lot ; sa génération part avec `cook.package_written` | la monte comme source à plusieurs fichiers, ouvre chaque fichier à la demande, remonte à la génération neuve (partie 010, §3.15) |
| Codeur zstd de la cuisson | **appelle** `t3dd_zstd_c_bridge::compress_to` | **fournit** `compress_to` (lot `io-zstd-c`) |
| Préparation des textures avant zstd (DEC-331) | définit le format (à nous), transforme à la cuisson, mesure la qualité | déclare le type unique `Conditioning { None, BcnV1, AstcV1, Gacl }` dans `t3dd_io` (couche 2 ; `t3dd_io` ne peut pas lire `t3dd_asset`), que 018 réutilise ; inverse au chargement (processeur ou carte), mesure le débit d'inversion et la taille finale contre GACL 1.2 |
| Registre, index, requêtes, navigateur | possède | aucune requête de registre au runtime chaud : la table du conteneur suffit |
| `AssetHandle` (type) | **réexporte** `t3dd_ecs::AssetHandle`, sans le redéfinir (DEC-342) | possède la **table des résidents** que la poignée désigne (DEC-338) |
| Contrat par type d'asset (DEC-328, « un contrat unique par type ») | possède la moitié « cuisson » et la table d'enregistrement des types | possède la moitié « runtime » (`RuntimeKind` : préparer, installer, rendre, permuter), branchée dans la même entrée |
| Détection d'un changement de source, recuisson | possède (surveillance, DEC-295) | livre la primitive de permutation (partie 011, §3.23) ; l'orchestration du rechargement vit dans `t3dd_cook` (`tools/crates.tsv`) |
| Cache local de cuisson | possède | lit le cuit qu'il contient comme une source `LocalFile` |
| Cache d'installation du téléchargement, étage froid | — | possède (parties 012 et 013) |

### 2.6 Les exigences du chargeur sur le format (`F-#`)

| Id | Exigence | Pourquoi |
|----|----------|----------|
| **F-1** | La table d'un conteneur se lit en une seule lecture (ou en un petit nombre fixe), sans désérialisation : structures à disposition fixe, lues par `zerocopy`, alignées | elle sert de dictionnaire chaud ; aucun mappage (§7 de la tête) |
| **F-2** | Recherche d'un paquet par identifiant en temps constant (table de hachage parfaite ou équivalente, écrite à la cuisson) | aucune comparaison de chaîne au runtime |
| **F-3** | Par paquet : la liste de ses étendues (décalage, taille sur disque, taille décodée, codec, empreinte BLAKE3 de 32 octets, nombre de blocs logiques) ; **précision acceptée de 018** (sa partie 009, §2.8) : un champ `file: u16`, rang dans la **liste des fichiers** de la table (0 = le fichier de la table ; toujours 0 dans un conteneur livré, **sauf dans un conteneur de correctif** de drapeau `patch`, où les fichiers 1 à n sont des conteneurs de base, DEC-360 et demande D-8 de 023) ; il sert la **table de développement** (018 partie 013, §3.35), montée ici comme une source à plusieurs fichiers (partie 010, §3.15) ; **seconde précision acceptée de 018** : un drapeau `tiled` et un champ `first_tile` **sur 32 bits** (`u32` partout ; la table de 018, partie 013, le range encore sur 2 octets à la position 38 : demande au §13.3 de la partie 015) disent quelles tuiles d'une texture éparse couvre l'étendue ; le chemin éparse (partie 012) les lit | lecture et vérification par étendue |
| **F-4** | Par paquet : sa clôture de dépendances dures (identifiants), déjà calculée, et ses composantes fortement connexes marquées | EX-5 : une seule vague de lectures, aucun parcours au runtime |
| **F-5** | Par asset : ses charges diffusées (mips, niveaux, morceaux) en étendues séparées, chacune lisible seule, avec sa taille en mémoire par genre (processeur, GPU) | résidence par niveau ; budget calculable avant lecture |
| **F-6** | Codec par étendue dans l'ensemble fermé { aucun, LZ4, zstd, zstd avec dictionnaire n°k, GDeflate, réservé neuronal } ; trame zstd de 1 à 4 blocs logiques ; une étendue zstd ne dépasse pas 256 Kio décodés | T-IO-6, DEC-329 Q2 ; tampons de taille fixe |
| **F-7** | Dictionnaires zstd rangés comme des étendues du conteneur, référencés par numéro | décodage sans recherche |
| **F-8** | Chiffrement facultatif par conteneur : identifiant de clé, algorithme dans { aucun, AES-256-GCM, ChaCha20-Poly1305 }, une étiquette d'authentification par étendue | intégrité incluse dans l'algorithme |
| **F-9** | Signature facultative : la table signée par Ed25519 (clé du projet) ; l'empreinte de chaque étendue est dans la table signée | une table vérifiée protège chaque bloc |
| **F-10** | Alignement : chaque étendue commence sur une frontière de `F_ALIGN` = 16 Kio (multiple des pages de 4 et de 16 Kio, ces dernières sous Apple, `005-…` §13.1 ; des pages de 64 Kio existent aussi sur certains ARM : là, une lecture couvre le bord de la page, compté par `io.read.align_waste_bytes`, partie 009 §3.5) ; le bourrage est compté | lecture sans cache sans copie de bord |
| **F-11** | Version du format dans l'en-tête ; une version inconnue est refusée par code | Q-10 |
| **F-12** | `AssetHandle` : le type `t3dd_ecs::AssetHandle` (poignée générationnelle de `define_handle!`, `t3dd_base`), réexporté par `t3dd_asset` (DEC-342), jamais redéfini ; aucune donnée derrière lui hors de la table des résidents | une poignée qui suit le rechargement (DEC-328) |
| **F-13** | Marque « à la demande » d'un conteneur (téléchargé), avec l'adresse de sa source et la taille totale | partie 013 |
| **F-14** | La liste des pipelines qu'un paquet demande (T-IO-11) | D6 |
| **F-15** | L'écart de la géométrie dense (un bloc par groupe, DEC-320) reste lisible comme des étendues de taille variable | aucun format à part |
| **F-16** | Une étendue de texture dit sa préparation par le type unique `t3dd_io::Conditioning` { `None`, `BcnV1`, `AstcV1`, `Gacl` } (format à nous ou de GACL, DEC-331, DEC-338 ; 018 le réutilise, l'agent qui conduit le dit à 018) ; la préparation est **sans perte** à inverser ; une réduction d'entropie avec perte, si 018 la prend, ne demande aucune inversion et n'apparaît pas ici | l'inversion se fait au décodage, droit dans la destination |
| **F-17** | Le **paquet de démarrage** contient le **jeu d'étendues témoin** de la calibration : pour chaque sorte (BC7, ASTC, géométrie, son) et chaque codec que le projet écrit, de 8 à 32 étendues réelles du jeu, choisies par la cuisson (les plus fréquentes dans les traces) ; **producteur : la cuisson de 018** ; la table les marque `calibration_probe` | la calibration mesure les décodeurs que le premier chargement n'a pas exercés sur de vraies données, sans fichier d'essai écrit (partie 009, §3.6.1) |

**Si 018 refuse une exigence**, la question revient au mainteneur (partie 015, §13.4) ; ce design ne
choisit pas à la place de 018.

### 2.7 « Elle fait, nous faisons » : vue d'ensemble

Chaque partie détaille ses lignes ; cette table résume les choix structurants.

| L'app de référence fait | Nous faisons | Gain attendu | Banc qui le prouve |
|-------------------------|--------------|--------------|--------------------|
| un fil de chargement qui crée et désérialise, post-initialisation sur le fil de jeu (`STR-F2`, `STR-F3`) | préparation en tâches en pas sur toute la machine, installation bornée au point de service | aucune image bloquée ; chargement plus court (tous les cœurs à l'écran de chargement) | `bench/stream-coupure`, `bench/chargement-niveau` |
| graphe de dépendances bâti à chaque chargement, trois attentes transitives | clôture cuite, une vague de lectures | moins de travail par paquet ; latence d'un niveau plus courte | `bench/chargement-niveau` |
| une lecture de 256 Kio à la fois sur Mac (`STR-F5`) | 4 à 16 lectures en vol, alignées, sans cache du système | débit ×2,6 au plus (calcul, à mesurer) | `bench/io-lecture` |
| quatre zones de décompression, lecture bloquée au-delà de 32 blocs (`STR-F7`, `CL-16`) | autant de décodages que de travailleurs ; carte pendant les chargements | débit de décompression qui suit la machine | `bench/codecs-blocs`, `bench/decodage-carte` |
| file à verrou unique, coût linéaire, protections inopérantes (`STR-F17`, `STR-F20`) | tas par classe sans verrou, promotion par âge prouvée | latence de queue bornée | `bench/io-file-attente` |
| ramasse-miettes pour décharger (`STR-F8`) | comptes de détenteurs, libération au point de service | mémoire prévisible | `bench/stream-pression` |
| cycle de streaming d'au moins sept images, refait au repos (`STR-F12`) | époques : rien au repos, réaction ≤ 2 images | C-5 ; moins de flou | `bench/stream-repos`, `bench/stream-reaction` |
| recréation de texture et tampon temporaire par mip (`STR-F11`) | éparse matérielle ; sinon recréation placée sans tampon par mip | zéro allocation, moins de copies | `bench/stream-montee-mips` |
| pool de 70 % de la mémoire graphique, statique | budget lu au système, pression, hystérésis, dégradation douce | aucune saturation ; mémoire rendue aux autres | `bench/stream-pression` |
| signature de bloc qui n'arrête rien (`STR-F19`) | bloc douteux jamais livré | sûreté | essai `corrupt_block_is_never_delivered` |
| rechargement seulement dans l'éditeur (`STR-F9`) | rechargement d'un cuit au runtime | itération | `bench/rechargement` |
| préchargement « cinématique » expérimental | traces rejouées, de base | zéro flou aux coupures | `bench/stream-coupure` |
| aucun étage froid | étage froid sur SSD (après brevets) | mémoire utilisable en plus | `bench/etage-froid` |
| contenu à la demande expérimental, plages fixes (4 Mio, trou de 128 Kio) | source téléchargée de base, plages fusionnées selon le produit débit × délai mesuré | moins de requêtes pour le même débit | `bench/telechargement` |
