# gpu — 13. Écarts, risques, questions ouvertes … 13.5 Questions pour le lecteur de specs (partie 1/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles, et faits déjà décidés

| Écart | Coût | Proposition |
|-------|------|-------------|
| Liaisons Vulkan : `ash` 0.38, imposée, n'a pas la tête de chaîne décidée (DEC-158) | §10 : 0 extension de tête sur 3 | décidé : `tracel-ash` 0.39.5 à version exacte, derrière la seule crate-frontière Vulkan, retour à `ash` dès qu'il publie (DEC-241) |
| **Six crates neuves**, toutes en **couche 2** (plateforme et GPU) : `t3dd_metal_bridge`, `t3dd_vulkan_bridge`, `t3dd_d3d12_bridge` (crates-frontière, §10 ; elles ne dépendent d'aucune crate du moteur), `t3dd_offload` (module `offload`, §3.22), `t3dd_gpu_work_graphs` (module `gpu_work_graphs`, §3.3), `t3dd_gpu_kernels` (noyaux communs, §3.15) ; elles s'ajoutent au découpage provisoire (DEC-015) | six crates de plus dans la couche 2 | le premier lot de chacune inscrit sa ligne dans `tools/crates.tsv` (DEC-226), ajoute la crate aux membres et aux dépendances du `Cargo.toml` racine, et régénère `docs/regles/16-decoupage-en-crates.md` (§14) |
| Le répartiteur de DEC-173 est un module (`offload`), et non une partie de `t3dd_gpu` | une crate de plus | il dépend de la boucle et de l'ordonnanceur, et un jeu sans travail déplaçable ne le paie pas ; il est actif par défaut (DEC-241, question 6), et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` reçoit sa ligne dans la table des modules (§13.6) |
| Les graphes de travail sont un module à crate propre (`t3dd_gpu_work_graphs`) | une crate de plus, vide hors de Windows | `core.md` §3.6 point 1 veut une crate par module ; non choisi, le niveau 3 n'est pas compilé |
| La capture d'une image en fichier ne propose que PNG en P2 | pas d'image HDR en fichier | les formats à grande plage (EXR) viennent avec `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (P3c), après lecture de leur licence |
| **Écart partiel à T-GPU-9** (MUST : pas d'état par ressource en production) : la frontière garde, en production, (1) la disposition courante des images qui changent de disposition (cibles, profondeurs, images de stockage et de la chaîne d'échange), sous Vulkan et Direct3D 12 ; (2) depuis DEC-241 (question 8 (b)), le dernier accès déclaré de chaque ressource, sur les trois API, pour **vérifier** les coupures reçues | (1) une lecture, une comparaison et une écriture par sous-ressource et par coupure `Layout` ou `Handoff`, rien sous Metal, et sous Vulkan avec la disposition unifiée seulement les images présentées ; (2) une lecture, au plus quatre comparaisons de masques et une écriture par ressource déclarée et par passe, un test de bit par ressource nommée par une commande ; les deux en série dans `SubmitTask`, rien d'alloué, non mesurés | raison : une disposition fausse, comme une barrière manquante entre accès déclarés, mène l'API hors de ses règles, ce qu'une fonction sûre ne doit pas permettre (§3.9 ; décision du mainteneur, DEC-241) ; la couche ne **déduit** toujours aucune barrière, elle vérifie celles que le render graph écrit, ce qui garde l'esprit de T-GPU-9 ; le coût se publie par `bench/gpu-soumission` |
| La famille Apple et la version de système minimales | décidées : Apple7, macOS 15, iOS 18, iPadOS 18 (DEC-241), tvOS 18 et visionOS 2 (DEC-252, question 10 (a) du §13.4, amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) ; Mac à processeur Intel refusés ; un système sous sa version refusé par son nom | constantes nommées (§3.6, §9) ; tvOS et visionOS conçus sans être mesurés ni compilés, faute d'appareil, et faute des deux `rust-std` non téléchargés (écart ci-dessous ; retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) : la bibliothèque standard précompilée existe, niveau 2 de Rust) |
| **Écart à DEC-142 (3)** (un chemin qui ne s'exécute pas ici « est compilé et validé à chaque contrôle ») : le chemin de tvOS et de visionOS de la couche Metal est écrit, **ni compilé ni mesuré** (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) | les deux cibles sont au niveau 2 de Rust, avec une bibliothèque standard précompilée pour la chaîne 1.100.0 du projet, et les SDK de tvOS et de visionOS 27.2 sont dans Xcode sur la machine (§12, « le chemin UIKit compilé ») ; manque l'installation de deux `rust-std` (`aarch64-apple-tvos`, `aarch64-apple-visionos`), un téléchargement que le mainteneur a accordé le 2026-11-29 (DEC-254 : les deux cibles sont installées) | levé par son accord : les deux cibles entrent au critère du §12 (`cargo check`, `cargo clippy`) avant la fusion du lot qui suit l'accord ; d'ici là, dit au rapport ; le lot `metal-pont-xr` en a besoin (visionOS) **Précisé par le amendement [`011-ce-que-le-lot-controle-metal-cibles-telephone-a-code`](amendements/011-ce-que-le-lot-controle-metal-cibles-telephone-a-code.md)** : levé pour la compilation par DEC-254, une fois, au critère de `metal-pont-L1` ; ces deux cibles **n'entrent pas** au contrôle régulier (`mobile-targets`), ce que ce design **lit** dans DEC-256 (« plus aucun lot ne porte sur tvOS ou visionOS » tant qu'aucune interface n'existe pour les essayer) : DEC-142 (3) n'est donc tenu pour elles qu'à cette compilation d'une fois, et c'est dit ici |
| La liaison d'OpenXR n'est que dans deux crates-frontière (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), DEC-251), contre la règle de l'annexe du §10 qui écrit chaque fonction dans les trois | sous Metal, pas de F33 : la voie du casque d'Apple y est F34, les services de composition, dans la seule frontière Metal (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) ; sous macOS, iOS, iPadOS et tvOS, sans casque, la ligne `[xr_session]` se lit bloquée par son nom (§3.5) ; l'exception est dite aussi à la règle de l'annexe du §10 | décidé par le mainteneur (réponse 8 au design `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; F34 suit la même décision par analogie (les objets natifs de la carte restent dans la frontière de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, DEC-251 ; précision sans question, DEC-233) ; la scène qui donne la couche est à écrire par amendement de `presentation.md` (§13.6) |

**Faits déjà décidés, rappelés ici (ce ne sont pas des questions).**

- **La réalisation WebGPU** (chemin 2 de l'export, T-WEB-12) n'est pas écrite en P2 : DEC-215 l'a
  placée dans `export-web-webgpu.md` (P8b), où elle a son hôte. P2 en écrit le contrat et un
  profil de capacités simulé qui fait tourner le jeu de conformité (§3.24).
- **Un pilote Direct3D 12 sans barrières renforcées** est sous le plancher que DEC-158 a décidé
  (modèle de shader 6.6 **et** barrières renforcées) : il est refusé par son nom et compté dans
  les rapports. Le fait nouveau de 2026 (Microsoft dit qu'elles ne sont pas exigées des pilotes,
  M1) est consigné ici ; il ne rouvre pas la décision. Si le mainteneur voulait la rouvrir, le
  chemin à ajouter serait celui des barrières classiques, un lot de plus de `t3dd_gpu_d3d12`.

### 13.2 Risques

| Risque | Ce qui le lèverait |
|--------|--------------------|
| L'encodage par bandes coûte plus que l'encodage direct sur Metal | `bench/gpu-enregistrement` ; passes « directes » derrière la même API (§3.10) |
| Sous Metal, la concurrence de deux files n'apporte rien | B-GPU-3 ; la file reste repliée, sans changement d'appelant |
| Le tas de descripteurs Vulkan est peu porté par les pilotes en 2026, et lavapipe ne l'a peut-être pas | la chaîne de repli ; la CI joue au moins le chemin que lavapipe porte, et le profil simulé de chaque chemin |
| Les tas d'horodatages de Metal 4 rendent zéro (un fil de forum) | essai `timestamp_heap_returns_values`, repli au début et à la fin du command buffer |
| Une cible sans mémoire et les ensembles de résidence sous Metal 4 (un fil de forum) | essai `memoryless_attachment_validates` |
| `nextDrawable` peut attendre jusqu'à une seconde | l'acquisition est hors du rendu, bornée, comptée ; le chemin de la présentation le mesure |
| Une dérivée de `ash` cesse d'être entretenue | la crate-frontière est la seule touchée ; retour à `ash` ou génération des liaisons depuis le registre |
| Le trou des barrières renforcées à deux files | évité par construction (§3.9) ; essai sous WARP |
| Les machines macOS hébergées n'ont pas d'appareil Metal | l'étape `gpu-metal` sur la machine de mesure, rapportée à chaque porte |
| La réouverture après une perte de l'appareil échoue en boucle | `gpu.lost.max_reopens`, puis arrêt propre |
| Sous Metal, une notification d'événement partagé alloue dans le système à chaque armement | `bench/gpu-soumission` le relève ; une notification par file et par image en vol au plus, ou le repli à tranches (`gpu.watch.metal_mode`) |
| Sous Metal, réexécuter un tampon indirect coûte plus au GPU que réencoder la bande | `bench/gpu-enregistrement`, `bench/scene-immobile-gpu` ; `gpu.metal.kept_tape_icb = off` |
| La copie dans l'image de la couche Metal (`framebufferOnly` faux) coûte à l'affichage | `bench/gpu-presentation-copie` ; le chemin `compose` laisse la couche en cible seule |
| Un lot encodé jamais soumis ni jeté retient la clôture d'une époque, donc le rendu des objets | un lot natif est soumis ou jeté dans l'image où il est encodé (le nœud `SubmitTask` jette ce qu'il ne soumet pas) ; essai `release_refused_while_batch_open` |
| Une image employée sur une autre file sans `Handoff` en mode exclusif de Vulkan donne des valeurs fausses (« poison »), pas un appel invalide ; la barrière manquante entre accès déclarés est fermée en production (DEC-241) | le contrôle des accès déclarés refuse aussi un changement de file sans attente ; le coût du contrôle se publie par `bench/gpu-soumission` |
| La mémoire projetée pour le processeur n'est peut-être plus lisible après une perte de l'appareil | non vérifié ; nouveaux emprunts refusés après la perte ; lu au lot du diagnostic de chaque réalisation |
| Sous Metal, une ressource de son allocation propre n'est nommable qu'après le point de service qui suit sa création (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) | limite dite au contrat (§4) et au graphe de rendu (§13.6) ; l'appelant lit son état (`buffer_state`, `texture_state`) ; la création demande le point de service et celui-ci l'image suivante ; les ressources transitoires sont placées dans des tas, sans délai ; cas du jeu de conformité `own_allocation_named_in_its_creation_image` ; question 12 du §13.4 |
| Sous AppKit, une vue reçue qui héberge déjà une couche posée par son propriétaire ne doit pas recevoir notre vue fille, et rien ne la distingue d'une vue adossée (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) | `winit` 0.30.13 n'en fait pas (code lu) ; une autre bibliothèque ou une vue d'éditeur : non vérifié ; question 11 du §13.4 ; essai `metal_child_view_hosts_the_layer` sur la vue de `winit` |
| L'environnement d'Objective-C rend la page de la réserve de libération d'un fil, et chaque appel alloue (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) | les allocations du système relevées par `bench/gpu-enregistrement` et `bench/gpu-soumission` ; sinon, une réserve englobante ouverte par la boucle de chaque fil, demandée à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` |
| Les essais d'allocation de la frontière Metal ne tournent pas en CI : les machines macOS hébergées n'ont pas de carte, et l'étape `bridge-alloc` y dit « skipped » (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) | la preuve est tenue par le contrôle complet d'avant fusion sur une machine qui a une carte, dit au rapport de chaque lot |
| La destruction de l'appareil retient l'arrêt du module jusqu'à `gpu.device.close_wait_ms` (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) | une seule attente bornée (le veilleur n'attend plus après elle) ; aucune attente sur un appareil perdu |
| Sous Direct3D 12, la priorité dynamique « au repos » est refusée ou change tout le groupe d'ordonnancement | tranches bornées, comme sous Metal (§3.9) ; la file de fond a son groupe à elle |
| Un projet neuf prend `t3dd_gpu_module` (actif par défaut) avant que sa plateforme ait une réalisation, ou avant que le module déclare ses ressources : le jeu refuse de démarrer, par `gpu.backend_absent` ou par le refus de l'installation | les ressources : `gpu-L1` écrit `declared.resources(&GPU_RESOURCES)` dès `core-L6` pris, la façade les inscrit à `core-L7b` ; la réalisation : `metal-L1` (Apple), `vulkan-L1` (Linux, Android, Windows), `d3d12-L1` (Windows) ; d'ici là, aucun projet ni exemple du dépôt ne prend le module ; le refus se nomme, jamais muet (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), ligne 130) |

### 13.3 Ce qui n'a pas pu être vérifié dans la documentation des plateformes

Repris de §3.2 et du reste du design, en un seul endroit : l'exécution concurrente de deux
files Metal ; les maxima de sommets et de primitives d'un groupe de mesh sous Metal ; les
pipelines de mesh dans une archive binaire et l'invalidation des archives par une mise à jour du
système ; une borne de longueur de la plage d'un tampon indirect sous Metal 4 (celle de Metal 3,
16 384, est établie) ; si Metal alloue à chaque notification d'événement partagé posée ; le
coût chiffré de `framebufferOnly` à faux ; le délai d'expiration et les valeurs admises de la
couche de présentation Metal ; le nombre maximal d'instances des structures d'accélération
Metal ; les pilotes Vulkan qui portent le tas de descripteurs, les commandes générées EXT (hors
AMD), et `drawIndirectCount` ; l'état exact du trou des barrières renforcées dans le dernier kit
de Direct3D 12 et le niveau de pilote qui les porte ; la version de Windows qui porte la
priorité dynamique d'une file ; la copie dans une image de la chaîne d'échange DXGI et la page
du taux d'ombrage variable de Direct3D 12 (non relues aujourd'hui) ; ce que portent lavapipe et
WARP en 2026 ; la présence de Metal sur les machines macOS de GitHub ; Vulkan : budget mémoire,
mémoire paginable et priorités (non relus) ; si une barrière manquante est, sous Vulkan et
Direct3D 12, une valeur indéfinie ou un comportement indéfini de l'API ; les objets qu'un
pipeline exige vivants après sa création (signature racine, bibliothèque de pipelines,
disposition de pipeline) ; le fil qu'imposent les chaînes d'échange de Vulkan et de Direct3D 12 (sous Metal, lu : la vue sur le fil principal, la couche libre de passer d'un fil à l'autre, amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) ;
la resoumission d'une liste encore en vol sous Direct3D 12 ; la mémoire projetée et la
destruction des objets après une perte de l'appareil ; la couverture réelle de `mtl-rs` (documentation non
construite) ; la fusion automatique de passes par le pilote Apple (aucune page ; on ne s'y fie
pas). **Ajouts du amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)** (Metal) : que l'environnement d'Objective-C garde la page de
la réserve de libération d'un fil (lu dans son code source, pas un contrat documenté) ; si un
ensemble de résidence retient ses allocations (la fiche ne le dit pas ; rien n'en dépend) ;
l'étage auquel compte l'écriture des attaches d'une passe de rendu pour une coupure qui suit
(P139) ; ce que rend la création d'un tas trop grand (P7) ; la règle de résidence de l'accès par
indice sous Metal 3 ; l'emploi concurrent d'une ressource sans la changer, le passage d'un
allocateur de Metal 4 ou d'une table d'arguments d'un fil à l'autre, et l'image à présenter sur
un autre fil (P171, P174, P177, P179) ; si une vue reçue sous AppKit héberge déjà une couche
posée par son propriétaire (aucune API publique lue ne le dit ; `winit` 0.30.13, lu, n'en fait
pas) ; l'effet d'une vue fille de plus sur la composition et la latence de présentation ; ce que
deviennent, sous une vue fille, les zones de suivi et les curseurs que la vue reçue a posés ;
qu'entre deux sœurs le test des clics essaie d'abord celle du dessus ; qu'une file retienne un
command buffer validé de Metal 3, ou un allocateur de Metal 4 rendu en vol (la garde reste,
§3.10) ; qu'une ressource placée retienne son tas (P182) ; que les files retiennent un ensemble
de résidence attaché (P183). **Ajouts du amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md)** (Metal, fiches lues le 2026-11-28) :
qu'un réglage du lien d'affichage (`isPaused`, `preferredFrameLatency`,
`preferredFrameRateRange`) soit permis hors du fil principal (aucune fiche ne parle des fils ; le
fil principal est gardé) ; les bornes de la plage de cadences (P155) ; qu'un command buffer créé
sans références retenues, un command buffer de Metal 4 ou une file de Metal 4 retienne l'événement
qu'il attend ou signale (P184 ; la possession rend la question sans objet) ; le moyen, sans
dépendance neuve ni `unsafe` de plus, de savoir qu'un processus n'a pas de session graphique (le
binaire d'essai de la surface, §12 : seule piste lue, `SessionGetInfo` du cadre Security) ; le fil
où le système appelle le délégué du lien (P189), et qu'`objc2` compare la signature de sa méthode
à celle du protocole (P188) ; qu'une couche garde son dernier contenu quand la surface est lâchée
hors du fil principal (§3.20) ; que le puits n'alloue ni ne verrouille sur ce chemin (lu dans son
code, pas un contrat ; depuis le amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 1, l'`ArrayQueue` de `crossbeam-queue` au lieu
du canal de la bibliothèque standard). **Ajouts du amendement [`004-deux-defauts-que-le-troisieme-controle-de-presentation`](amendements/004-deux-defauts-que-le-troisieme-controle-de-presentation.md)** : qu'une présentation
à une heure d'une image prise par `nextDrawable` sur une couche qui a un lien, ou après une durée
minimale, provoque aussi l'assertion (la fiche ne parle que des méthodes « qui visent une heure
donnée » avec le lien ; voie prudente, tout est refusé) ; la base de temps des heures d'une mise à
jour du lien ; que le réveil de la bibliothèque standard n'alloue ni ne verrouille (lu dans son
code, pas un contrat). **Ajouts du amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md)** : la durée de validité du pointeur de
`contents()` (P190) ; qu'une file de Metal 4 puisse perdre l'ensemble de résidence
de la couche pendant qu'un lot qui nomme une image est en vol (P180, voie prudente) ; que la boucle
de l'application serve la file principale de `dispatch2`, et qu'un message `setPaused` soit permis
pendant l'appel du délégué (§3.20) ; qu'un lien batte sans écran, et que les essais de la surface
tournent sans session graphique (§12) ; sous Metal 4, que la barrière de file posée au milieu d'une
passe ne soit pas déplacée après la commande qui la suit (la documentation dit que Metal « peut
déplacer le point exact » sans dire dans quel sens ; voie prudente écrite au §3.9) ; qu'une attente
de fence de Metal 3 attende toutes les mises à jour d'avant de la file (« relevant », lu et
interprété, §3.9) ; la cadence préférée absente donnée au lien comme 0 (la
valeur « aucune » de l'initialiseur facultatif de `CAFrameRateRange`), éprouvée par l'essai qui
crée un lien sans cadence préférée ; une exception d'Objective-C levée quand AppKit est chargé
après l'ouverture de l'appareil et d'une couche, cause non trouvée (`metal-L1` ou `presentation-L2`
essaie l'ordre « appareil ouvert, puis fenêtre ») ; la compilation du chemin UIKit (§12) ; les
règles de destruction de l'appareil après ses chaînes sous Vulkan et Direct3D 12 (P194, lots
`vulkan-pont-L1`, `d3d12-pont-L1`) ; que deux encodeurs de deux fils mettent à jour la même fence
de file en même temps (la fence est déclarée `Sendable` par Apple ; la règle d'un encodage
concurrent qui la nomme n'est pas écrite). **Ajouts du amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md)** (fiches lues le
2026-11-29) : qu'un command buffer de Metal 3 à références retenues tienne aussi la fence et
l'événement qu'il nomme (l'en-tête dit « les objets dont il a besoin », la fiche « les
ressources » : interprété, gardé par les essais sous la validation de Metal, §12) ; qu'un objet que
Metal ne voit pas dans le command buffer (atteint par la table seulement, résident par l'ensemble
de la file ; le tas d'une ressource placée) puisse être rendu à la valeur atteinte, avant l'état
`completed` (la carte a fini les commandes d'avant le signal, fiche d'`encodeSignalEvent` ; aucune
fiche ne dit que Metal 3 le tienne pour employé : interprété, même garde) ; sous Metal 4, que le
signal de la file soit la fin documentée d'un command buffer (fiche de `signalEvent(_:value:)` :
« une fois fini tout le travail de la carte d'avant ce point » ; aucun état de fin propre à un
command buffer de Metal 4, et le rappel de `MTL4CommitOptions` ne dit pas quand il part :
interprété ; la validation n'a rien relevé sur ce chemin, 0 fois sur 52) ; le coût des retenues de
Metal 3, et les allocations que Metal y fait (`bench/gpu-soumission`).

Depuis le amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) : que `operatingSystemVersion` rende sous visionOS la numérotation de visionOS
(2.x) et non celle d'iOS (la fiche ne le dit pas ; P2) ; quels modèles d'Apple TV et de casque
portent une puce de la famille Apple7 ou plus ; le chemin UIKit sous tvOS et visionOS, compilé depuis DEC-254 et jamais exécuté (§13.1 ; niveau 2 de Rust, retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) ; les pages des extensions de liaison
d'OpenXR, `XR_KHR_vulkan_enable`, `XR_KHR_vulkan_enable2` et `XR_KHR_D3D12_enable` (qui crée
quoi, les versions, la synchronisation de la file sous Direct3D 12, les états attendus d'une
image rendue au runtime sous Direct3D 12 ; P196, P197, P199, P200) ; quels runtimes offrent
`XR_KHR_vulkan_enable` à côté d'`XR_KHR_vulkan_enable2` ; qu'aucune voie sûre de la crate
`openxr` ne rende une session typée depuis les espaces ou les jeux d'actions (P197) ; les marques
`Send` du flot d'images et de l'attente d'image de la crate (la session et les chaînes sont
`Send` et `Sync` par les traits automatiques quand leur API l'est, docs.rs, lu).

Depuis les retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) : **quelle version `operatingSystemVersion` rend à un
binaire d'iOS qui tourne sur un Mac ou sur le casque** (Apple ne l'écrit pas ; des développeurs
rapportent celle d'iOS, forum d'Apple, fil 742432) : sans effet sur le plancher, qui se lit par
`objc2::available!` (la version d'iOS que l'hôte porte, `kern.iossupportversion`), mais à
constater au premier lot qui fait tourner un tel binaire ; que le système ne lance pas un
binaire sous sa cible de compilation (sans effet aujourd'hui : la cible n'est pas relevée au
plancher, et la macro lit la version à l'exécution, amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 33) ; les règles de Direct3D 12 et de `XR_KHR_vulkan_enable2` que P201, P202 et P203
nomment ; la vie de la couche des services de composition, l'ordre entier de leur boucle, la vie
de leurs textures et la file de la couche sous Metal 4 (P204 à P206) ; comment une application en
Rust reçoit la couche hors d'une scène SwiftUI (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; quels messages natifs de la
couche Metal ne sont pas sur chacun des systèmes où ils sont compilés, au-delà des trois faits de
la carte déjà rangés (P207, la relecture de `metal-pont-L1`).

**amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ce qui reste non vérifié** : ce que Metal fait d'une image du lien lâchée sans
présentation sur le fil principal, quand une plus récente la remplace (P157, comme avant : la même
image était lâchée, la neuve au lieu de l'ancienne) ; que `force_push` reste sans verrou d'une
version à l'autre de `crossbeam-queue` (un fait de son code, pas un contrat écrit) ; que la plus
longue suite de command buffers d'un même `commit(_:count:)` n'ait pas de borne chez Apple (aucune
n'est écrite ; l'essai `single_commit_per_submission` en passe une de plus de lots que de workers) ;
le gain de temps du processeur d'un appel par envoi au lieu d'un par lot, et celui d'une lecture
des heures par tour (`bench/gpu-soumission`, `bench/pacing`) ; la durée de l'animation implicite
d'une sous-couche sous UIKit, et qu'AppKit n'en fasse pas sur la couche qu'il héberge (la
transaction sans actions vaut sur les deux chemins, sans rien supposer) ; la règle de Vulkan sur le
décalage d'une copie d'un tampon vers une image (lot `vulkan-pont-L1`).

**Retouches du amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ce qui reste non vérifié** (ligne 31), en plus : qu'une image du
lien lâchée sans présentation revienne à la couche (P157) : l'essai `replaced_link_updates_never_starve_the_layer` le
vérifiera sur la machine (lot `metal-pont-L1`), sans contrat écrit d'Apple ; la durée par défaut de
l'animation implicite d'une sous-couche (§3.20), sans page lue qui la donne ; ce qu'une lecture d'un
descripteur nul rend sous Vulkan (la fiche de `nullDescriptor` dit « comme si rien n'était lié »,
lue le 2026-11-29, pas la valeur lue), et sous Direct3D 12 la vue de tampon constant nulle (seule
la fiche de la vue de lecture est lue : « reading 0s », 2026-11-29) ; ce que deviennent les
métadonnées HDR d'une chaîne quand son espace change, sous Vulkan et Direct3D 12 (non relu, lots
`vulkan-pont-L1`, `d3d12-pont-L1`) ; la longueur maximale des tableaux de `vkQueueSubmit2` et
d'`ExecuteCommandLists` (non relue) ; la provenance du défaut de `gpu.bind.neutral_buffer_bytes`
(4 096 éléments de 16 octets pour une vue de tampon constant sous Direct3D 12, et la plage courante
d'un tampon uniforme sous Vulkan), donnée sans source ni date, `reasoning` à relire à leurs lots ;
qu'une barrière de file de Metal 4 qui nomme des étages d'une autre sorte que son encodeur passe la
validation de l'API (§3.9 ; N1 de la zone C) ; ce qui ramène en résidence le tas évincé d'un tampon
dont la vue est refusée sous Direct3D 12 (F20, P151, lot `d3d12-L3`). **Non fait** : relire les
sources de Vulkan et de Direct3D 12 au-delà des pages citées (`MakeResident`,
`CreateShaderResourceView`, la fonction `nullDescriptor`, la copie de textures par un tampon).

**Arrêts de l'auteur de `metal-pont-L1`, ce qui reste non vérifié** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), lignes 32 à
34) : quand Metal appelle un bloc de notification après que la valeur est atteinte (la fiche dit
« après », pas combien de temps ; d'où l'attente par pas, bornée par l'échéance) ; que la lecture
de la version par `objc2` (un appel système, sinon la liste des propriétés du système) ne
manque jamais : son source arrête le processus si elle échoue, plutôt que de rendre une version
fausse, « impossible à déboguer » selon son commentaire (`__macro_helpers/os_version/apple.rs`
d'`objc2` 0.6.5, lu dans le cache le 2026-11-29 ; une lecture faite une fois, au premier
appel du processus, hors image) ; les autres voies sont écartées au §11 ; que le système refuse
de lancer un binaire sous sa cible de compilation (déjà dit plus haut) ; que le fait `os.version`
de la façade rende, pour un binaire d'iOS sur un Mac, la même numérotation que celle que compare
`available!` (non lu : rien n'en dépend, le verdict ne lit que la macro) ; le coût, en mémoire, de
la boîte de retour d'une réserve (estimé d'après le source de `crossbeam-queue`, non mesuré).

**Retouches des arrêts, ce qui reste non vérifié** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), lignes 35 à 38). **Sous Metal 3,
la justesse d'une coupure à l'intérieur d'un seul lot** (P139 ; second tour de la relecture de
`metal-pont-L1`, zone 2, N1) : depuis la ligne 10, une passe d'une autre sorte que `after`
s'ouvre sans attendre la fence, peut tourner pendant la passe d'avant la coupure, et met à jour
la fence en se fermant ; la passe retenue attend ensuite la fence. C'est juste seulement si une
attente sur la fence attend **toutes** les mises à jour encodées avant elle, et pas seulement la
dernière finie. La fiche `MTLFence` (relue le 2026-11-29) dit qu'une attente retient une passe
« jusqu'à ce qu'une passe mette à jour la fence », et de « encoder les passes qui produisent avant
celles qui consomment » ; elle ne dit pas ce que vaut une fence mise à jour plusieurs fois :
**non vérifié**. La même lecture portait déjà la coupure de tête entre deux lots ; elle porte
désormais aussi une coupure dans un lot. **Ce qui le vérifierait** : une page d'Apple qui dise
l'attente de toutes les mises à jour d'avant ; à défaut, l'essai
`pending_cut_waits_for_a_command_of_its_stages` étendu sous Metal 3, une longue copie A, la
coupure, une courte passe B d'une autre sorte, puis la passe C qui lit A, mille fois sous la
validation de Metal, C ne lisant jamais une donnée d'avant A ; **lancé par `metal-pont-L1`**
(ligne 39), qui fait déjà tourner ses essais sous la validation, sous le nom
`metal3_fence_wait_covers_every_earlier_update`. **Si l'essai échoue** : sous Metal 3
seulement, toute passe qui suit une coupure en attente l'attend aussi (un message d'attente de
plus par telle passe, sous Metal 3 seulement), et la ligne 10 se corrige par un amendement. Le
coût par image de la boîte de retour et du compte des réserves vivantes n'est pas mesuré
(estimé nul : ni l'un ni l'autre n'est sur le chemin d'un envoi ordinaire). **Ce que suppose la
règle du défaut de `gpu.pools.max_per_queue`** (ligne 39) : par file, une réserve propre au plus
par participant de l'ordonnanceur (appelant compris), plus les réserves des deux réservoirs à
leurs bornes, et **aucune autre réserve faite par la réalisation** (présentation, outils,
copies à part) ; non vérifié contre `metal-L1`, qui crée ces réserves. Au-delà, rien ne casse :
la création de trop est refusée par `gpu.table_full`, hors image, et la réalisation le dit ; si
`metal-L1` fait d'autres réserves, il les ajoute à la règle par un amendement.

**La règle de réemploi sous Metal 4, à vérifier** (`metal-pont-L1` ; amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), lignes 65 et 74) : à vérifier par la sonde (ligne 64) et par le nombre, sous la charge de la suite de la bibliothèque : deux suites lancées ensemble, l'une du code d'avant la règle (`ae0661c2`), l'autre de la règle (lignes 79 et 93) ; une réussite montre que le code du lot ne plante plus là où le code d'avant plantait, sous la même charge, sans dire lequel de ses changements l'obtient ; rien ne montre que la condition de réouverture est nécessaire : l'essai `metal4_parts_reopen_only_after_their_commit_feedback` montre qu'elle est appliquée, la sonde qu'elle est sûre ; ce qui la fonde est la fiche `reset()` et la cause de la ligne 55 (ligne 94 et ligne 107) ; cette preuve ne montre ni l'ordre des appels internes de Metal, ni le comportement sous une autre charge, ni sous la validation de Metal ; si la comparaison finit sans conclusion, la règle reste à vérifier, le rapport ne l'écrit pas vérifiée, et le lot attend la décision du mainteneur (ligne 88) ; elle dépend de deux comportements de Metal que la documentation d'Apple n'écrit pas, vus sur macOS 27.0 (26A428), M2 Max, seulement par des essais de travail (ligne 70) : les blocs de retour d'un objet d'options sont vidés à son envoi, et le bloc n'est appelé qu'une fois par envoi ; en production, rien ne verrait un appel en trop (ligne 75) ; à refaire à chaque version du système et sur chaque famille de puce qui prend Metal 4. Une fois la comparaison de la ligne 79 passée, et alors seulement, le rapport du lot écrit la phrase qui suit, avec n, le nombre de paires lancées, et K, les plantages du témoin (cinq) : « Code de réemploi sous Metal 4 (envoi avec retour et réouverture sur la marque) : réouverture à la marque montrée sûre par une sonde ; sous la charge de la suite, aucun plantage là où le code d'avant plantait ; la nécessité de la condition n'est pas montrée (zéro plantage de la règle en n lancements de la suite de la bibliothèque, essais en parallèle, sans la validation de Metal, contre K plantages en n lancements de la suite du code d'avant la règle (`ae0661c2`), les deux lancées ensemble, les trois essais propres à la règle sautés côté règle ; amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), lignes 79 et 93), pas par l'observation de l'ordre des appels internes de Metal ; sur macOS 27.0 (26A428), M2 Max ; à refaire à chaque version du système et sur chaque famille de puce qui prend Metal 4 ». **Fait le 2026-11-30 : la comparaison est passée (n = 271, K = 5 ; amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), ligne 148), sur un M2 Max et macOS 27.0 ; ce qu'elle ne montre pas reste dit, et elle est à refaire à chaque version du système et sur chaque famille de puce qui prend Metal 4.**

**Metal 4 sous tvOS et visionOS, non vérifié** (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), lignes 149 et 158) : les en-têtes lus ne nomment que macOS 26 et iOS 26 pour les messages de Metal 4 ; la frontière prend tvOS 26 et visionOS 26 sans en-tête lu, et le commentaire d'`APPLE_METAL4_SYSTEMS` le dit (DEC-256 : rien à étudier d'ici là).

