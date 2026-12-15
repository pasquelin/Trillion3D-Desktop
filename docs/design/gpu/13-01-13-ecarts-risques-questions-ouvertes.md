# gpu — 13. Écarts, risques, questions ouvertes … 13.5 Questions pour le lecteur de specs
Index : [gpu.md](../gpu.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles, et faits déjà décidés

| Écart | Coût | Proposition |
|-------|------|-------------|
| Liaisons Vulkan : `ash` 0.38, imposée, n'a pas la tête de chaîne décidée (DEC-158) | §10 : 0 extension de tête sur 3 | décidé : `tracel-ash` 0.39.5 à version exacte, derrière la seule crate-frontière Vulkan, retour à `ash` dès qu'il publie (DEC-241) |
| **Six crates neuves**, toutes en **couche 2** (plateforme et GPU) : `t3dd_metal_bridge`, `t3dd_vulkan_bridge`, `t3dd_d3d12_bridge` (crates-frontière, §10 ; elles ne dépendent d'aucune crate du moteur), `t3dd_offload` (module `offload`, §3.22), `t3dd_gpu_work_graphs` (module `gpu_work_graphs`, §3.3), `t3dd_gpu_kernels` (noyaux communs, §3.15) ; elles s'ajoutent au découpage provisoire (DEC-015) | six crates de plus dans la couche 2 | le premier lot de chacune inscrit sa ligne dans `tools/crates.tsv` (DEC-226), ajoute la crate aux membres et aux dépendances du `Cargo.toml` racine, et régénère `docs/architecture/crates.md` (§14) |
| Le répartiteur de DEC-173 est un module (`offload`), et non une partie de `t3dd_gpu` | une crate de plus | il dépend de la boucle et de l'ordonnanceur, et un jeu sans travail déplaçable ne le paie pas ; il est actif par défaut (DEC-241, question 6), et `core.md` reçoit sa ligne dans la table des modules (§13.6) |
| Les graphes de travail sont un module à crate propre (`t3dd_gpu_work_graphs`) | une crate de plus, vide hors de Windows | `core.md` §3.6 point 1 veut une crate par module ; non choisi, le niveau 3 n'est pas compilé |
| La capture d'une image en fichier ne propose que PNG en P2 | pas d'image HDR en fichier | les formats à grande plage (EXR) viennent avec `image-finale.md` (P3c), après lecture de leur licence |
| **Écart partiel à T-GPU-9** (MUST : pas d'état par ressource en production) : la frontière garde, en production, (1) la disposition courante des images qui changent de disposition (cibles, profondeurs, images de stockage et de la chaîne d'échange), sous Vulkan et Direct3D 12 ; (2) depuis DEC-241 (question 8 (b)), le dernier accès déclaré de chaque ressource, sur les trois API, pour **vérifier** les coupures reçues | (1) une lecture, une comparaison et une écriture par sous-ressource et par coupure `Layout` ou `Handoff`, rien sous Metal, et sous Vulkan avec la disposition unifiée seulement les images présentées ; (2) une lecture, au plus quatre comparaisons de masques et une écriture par ressource déclarée et par passe, un test de bit par ressource nommée par une commande ; les deux en série dans `SubmitTask`, rien d'alloué, non mesurés | raison : une disposition fausse, comme une barrière manquante entre accès déclarés, mène l'API hors de ses règles, ce qu'une fonction sûre ne doit pas permettre (§3.9 ; décision du mainteneur, DEC-241) ; la couche ne **déduit** toujours aucune barrière, elle vérifie celles que le render graph écrit, ce qui garde l'esprit de T-GPU-9 ; le coût se publie par `bench/gpu-soumission` |
| La famille Apple et la version de système minimales | décidées : Apple7, macOS 15, iOS 18, iPadOS 18 (DEC-241), tvOS 18 et visionOS 2 (DEC-252, question 10 (a) du §13.4, amendement 7) ; Mac à processeur Intel refusés ; un système sous sa version refusé par son nom | constantes nommées (§3.6, §9) ; tvOS et visionOS conçus sans être mesurés ni compilés, faute d'appareil, et faute des deux `rust-std` non téléchargés (écart ci-dessous ; retouches de l'amendement 7 : la bibliothèque standard précompilée existe, niveau 2 de Rust) |
| **Écart à DEC-142 (3)** (un chemin qui ne s'exécute pas ici « est compilé et validé à chaque contrôle ») : le chemin de tvOS et de visionOS de la couche Metal est écrit, **ni compilé ni mesuré** (retouches de l'amendement 7) | les deux cibles sont au niveau 2 de Rust, avec une bibliothèque standard précompilée pour la chaîne 1.100.0 du projet, et les SDK de tvOS et de visionOS 27.2 sont dans Xcode sur la machine (§12, « le chemin UIKit compilé ») ; manque l'installation de deux `rust-std` (`aarch64-apple-tvos`, `aarch64-apple-visionos`), un téléchargement que le mainteneur a accordé le 2026-11-29 (DEC-254 : les deux cibles sont installées) | levé par son accord : les deux cibles entrent au critère du §12 (`cargo check`, `cargo clippy`) avant la fusion du lot qui suit l'accord ; d'ici là, dit au rapport ; le lot `metal-pont-xr` en a besoin (visionOS) **Précisé par l'amendement 11** : levé pour la compilation par DEC-254, une fois, au critère de `metal-pont-L1` ; ces deux cibles **n'entrent pas** au contrôle régulier (`mobile-targets`), ce que ce design **lit** dans DEC-256 (« plus aucun lot ne porte sur tvOS ou visionOS » tant qu'aucune interface n'existe pour les essayer) : DEC-142 (3) n'est donc tenu pour elles qu'à cette compilation d'une fois, et c'est dit ici |
| La liaison d'OpenXR n'est que dans deux crates-frontière (amendement 7, DEC-251), contre la règle de l'annexe du §10 qui écrit chaque fonction dans les trois | sous Metal, pas de F33 : la voie du casque d'Apple y est F34, les services de composition, dans la seule frontière Metal (retouches de l'amendement 7) ; sous macOS, iOS, iPadOS et tvOS, sans casque, la ligne `[xr_session]` se lit bloquée par son nom (§3.5) ; l'exception est dite aussi à la règle de l'annexe du §10 | décidé par le mainteneur (réponse 8 au design `presentation.md`) ; F34 suit la même décision par analogie (les objets natifs de la carte restent dans la frontière de `gpu.md`, DEC-251 ; précision sans question, DEC-233) ; la scène qui donne la couche est à écrire par amendement de `presentation.md` (§13.6) |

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
| Sous Metal, une ressource de son allocation propre n'est nommable qu'après le point de service qui suit sa création (amendement 2) | limite dite au contrat (§4) et au graphe de rendu (§13.6) ; l'appelant lit son état (`buffer_state`, `texture_state`) ; la création demande le point de service et celui-ci l'image suivante ; les ressources transitoires sont placées dans des tas, sans délai ; cas du jeu de conformité `own_allocation_named_in_its_creation_image` ; question 12 du §13.4 |
| Sous AppKit, une vue reçue qui héberge déjà une couche posée par son propriétaire ne doit pas recevoir notre vue fille, et rien ne la distingue d'une vue adossée (amendement 2) | `winit` 0.30.13 n'en fait pas (code lu) ; une autre bibliothèque ou une vue d'éditeur : non vérifié ; question 11 du §13.4 ; essai `metal_child_view_hosts_the_layer` sur la vue de `winit` |
| L'environnement d'Objective-C rend la page de la réserve de libération d'un fil, et chaque appel alloue (amendement 2) | les allocations du système relevées par `bench/gpu-enregistrement` et `bench/gpu-soumission` ; sinon, une réserve englobante ouverte par la boucle de chaque fil, demandée à `ordonnanceur.md` |
| Les essais d'allocation de la frontière Metal ne tournent pas en CI : les machines macOS hébergées n'ont pas de carte, et l'étape `bridge-alloc` y dit « skipped » (amendement 2) | la preuve est tenue par le contrôle complet d'avant fusion sur une machine qui a une carte, dit au rapport de chaque lot |
| La destruction de l'appareil retient l'arrêt du module jusqu'à `gpu.device.close_wait_ms` (amendement 2) | une seule attente bornée (le veilleur n'attend plus après elle) ; aucune attente sur un appareil perdu |
| Sous Direct3D 12, la priorité dynamique « au repos » est refusée ou change tout le groupe d'ordonnancement | tranches bornées, comme sous Metal (§3.9) ; la file de fond a son groupe à elle |
| Un projet neuf prend `t3dd_gpu_module` (actif par défaut) avant que sa plateforme ait une réalisation, ou avant que le module déclare ses ressources : le jeu refuse de démarrer, par `gpu.backend_absent` ou par le refus de l'installation | les ressources : `gpu-L1` écrit `declared.resources(&GPU_RESOURCES)` dès `core-L6` pris, la façade les inscrit à `core-L7b` ; la réalisation : `metal-L1` (Apple), `vulkan-L1` (Linux, Android, Windows), `d3d12-L1` (Windows) ; d'ici là, aucun projet ni exemple du dépôt ne prend le module ; le refus se nomme, jamais muet (amendement 10, ligne 130) |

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
disposition de pipeline) ; le fil qu'imposent les chaînes d'échange de Vulkan et de Direct3D 12 (sous Metal, lu : la vue sur le fil principal, la couche libre de passer d'un fil à l'autre, amendement 2) ;
la resoumission d'une liste encore en vol sous Direct3D 12 ; la mémoire projetée et la
destruction des objets après une perte de l'appareil ; la couverture réelle de `mtl-rs` (documentation non
construite) ; la fusion automatique de passes par le pilote Apple (aucune page ; on ne s'y fie
pas). **Ajouts de l'amendement 2** (Metal) : que l'environnement d'Objective-C garde la page de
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
de résidence attaché (P183). **Ajouts de l'amendement 3** (Metal, fiches lues le 2026-11-28) :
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
code, pas un contrat ; depuis l'amendement 8, ligne 1, l'`ArrayQueue` de `crossbeam-queue` au lieu
du canal de la bibliothèque standard). **Ajouts de l'amendement 4** : qu'une présentation
à une heure d'une image prise par `nextDrawable` sur une couche qui a un lien, ou après une durée
minimale, provoque aussi l'assertion (la fiche ne parle que des méthodes « qui visent une heure
donnée » avec le lien ; voie prudente, tout est refusé) ; la base de temps des heures d'une mise à
jour du lien ; que le réveil de la bibliothèque standard n'alloue ni ne verrouille (lu dans son
code, pas un contrat). **Ajouts de l'amendement 5** : la durée de validité du pointeur de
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
concurrent qui la nomme n'est pas écrite). **Ajouts de l'amendement 6** (fiches lues le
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

Depuis l'amendement 7 : que `operatingSystemVersion` rende sous visionOS la numérotation de visionOS
(2.x) et non celle d'iOS (la fiche ne le dit pas ; P2) ; quels modèles d'Apple TV et de casque
portent une puce de la famille Apple7 ou plus ; le chemin UIKit sous tvOS et visionOS, compilé depuis DEC-254 et jamais exécuté (§13.1 ; niveau 2 de Rust, retouches de l'amendement 7) ; les pages des extensions de liaison
d'OpenXR, `XR_KHR_vulkan_enable`, `XR_KHR_vulkan_enable2` et `XR_KHR_D3D12_enable` (qui crée
quoi, les versions, la synchronisation de la file sous Direct3D 12, les états attendus d'une
image rendue au runtime sous Direct3D 12 ; P196, P197, P199, P200) ; quels runtimes offrent
`XR_KHR_vulkan_enable` à côté d'`XR_KHR_vulkan_enable2` ; qu'aucune voie sûre de la crate
`openxr` ne rende une session typée depuis les espaces ou les jeux d'actions (P197) ; les marques
`Send` du flot d'images et de l'attente d'image de la crate (la session et les chaînes sont
`Send` et `Sync` par les traits automatiques quand leur API l'est, docs.rs, lu).

Depuis les retouches de l'amendement 7 : **quelle version `operatingSystemVersion` rend à un
binaire d'iOS qui tourne sur un Mac ou sur le casque** (Apple ne l'écrit pas ; des développeurs
rapportent celle d'iOS, forum d'Apple, fil 742432) : sans effet sur le plancher, qui se lit par
`objc2::available!` (la version d'iOS que l'hôte porte, `kern.iossupportversion`), mais à
constater au premier lot qui fait tourner un tel binaire ; que le système ne lance pas un
binaire sous sa cible de compilation (sans effet aujourd'hui : la cible n'est pas relevée au
plancher, et la macro lit la version à l'exécution, amendement 8, ligne 33) ; les règles de Direct3D 12 et de `XR_KHR_vulkan_enable2` que P201, P202 et P203
nomment ; la vie de la couche des services de composition, l'ordre entier de leur boucle, la vie
de leurs textures et la file de la couche sous Metal 4 (P204 à P206) ; comment une application en
Rust reçoit la couche hors d'une scène SwiftUI (`presentation.md`) ; quels messages natifs de la
couche Metal ne sont pas sur chacun des systèmes où ils sont compilés, au-delà des trois faits de
la carte déjà rangés (P207, la relecture de `metal-pont-L1`).

**Amendement 8, ce qui reste non vérifié** : ce que Metal fait d'une image du lien lâchée sans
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

**Retouches de l'amendement 8, ce qui reste non vérifié** (ligne 31), en plus : qu'une image du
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

**Arrêts de l'auteur de `metal-pont-L1`, ce qui reste non vérifié** (amendement 8, lignes 32 à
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

**Retouches des arrêts, ce qui reste non vérifié** (amendement 8, lignes 35 à 38). **Sous Metal 3,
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

**La règle de réemploi sous Metal 4, à vérifier** (`metal-pont-L1` ; amendement 10, lignes 65 et 74) : à vérifier par la sonde (ligne 64) et par le nombre, sous la charge de la suite de la bibliothèque : deux suites lancées ensemble, l'une du code d'avant la règle (`ae0661c2`), l'autre de la règle (lignes 79 et 93) ; une réussite montre que le code du lot ne plante plus là où le code d'avant plantait, sous la même charge, sans dire lequel de ses changements l'obtient ; rien ne montre que la condition de réouverture est nécessaire : l'essai `metal4_parts_reopen_only_after_their_commit_feedback` montre qu'elle est appliquée, la sonde qu'elle est sûre ; ce qui la fonde est la fiche `reset()` et la cause de la ligne 55 (ligne 94 et ligne 107) ; cette preuve ne montre ni l'ordre des appels internes de Metal, ni le comportement sous une autre charge, ni sous la validation de Metal ; si la comparaison finit sans conclusion, la règle reste à vérifier, le rapport ne l'écrit pas vérifiée, et le lot attend la décision du mainteneur (ligne 88) ; elle dépend de deux comportements de Metal que la documentation d'Apple n'écrit pas, vus sur macOS 27.0 (26A428), M2 Max, seulement par des essais de travail (ligne 70) : les blocs de retour d'un objet d'options sont vidés à son envoi, et le bloc n'est appelé qu'une fois par envoi ; en production, rien ne verrait un appel en trop (ligne 75) ; à refaire à chaque version du système et sur chaque famille de puce qui prend Metal 4. Une fois la comparaison de la ligne 79 passée, et alors seulement, le rapport du lot écrit la phrase qui suit, avec n, le nombre de paires lancées, et K, les plantages du témoin (cinq) : « Code de réemploi sous Metal 4 (envoi avec retour et réouverture sur la marque) : réouverture à la marque montrée sûre par une sonde ; sous la charge de la suite, aucun plantage là où le code d'avant plantait ; la nécessité de la condition n'est pas montrée (zéro plantage de la règle en n lancements de la suite de la bibliothèque, essais en parallèle, sans la validation de Metal, contre K plantages en n lancements de la suite du code d'avant la règle (`ae0661c2`), les deux lancées ensemble, les trois essais propres à la règle sautés côté règle ; amendement 10, lignes 79 et 93), pas par l'observation de l'ordre des appels internes de Metal ; sur macOS 27.0 (26A428), M2 Max ; à refaire à chaque version du système et sur chaque famille de puce qui prend Metal 4 ». **Fait le 2026-11-30 : la comparaison est passée (n = 271, K = 5 ; amendement 10, ligne 148), sur un M2 Max et macOS 27.0 ; ce qu'elle ne montre pas reste dit, et elle est à refaire à chaque version du système et sur chaque famille de puce qui prend Metal 4.**

**Metal 4 sous tvOS et visionOS, non vérifié** (amendement 10, lignes 149 et 158) : les en-têtes lus ne nomment que macOS 26 et iOS 26 pour les messages de Metal 4 ; la frontière prend tvOS 26 et visionOS 26 sans en-tête lu, et le commentaire d'`APPLE_METAL4_SYSTEMS` le dit (DEC-256 : rien à étudier d'ici là).

### 13.4 Questions pour le mainteneur

Les questions 1 à 9 sont **toutes tranchées** par le mainteneur le 2026-11-27 (DEC-241, DEC-242) :
sa réponse suit chaque question, et les options non retenues restent écrites, comme écartées.
Les questions 10, 11 et 12 (amendement 2 : le plancher de tvOS et de visionOS ;
la vue de fenêtre qui héberge déjà une couche ; l'image neutre sous Metal) sont **tranchées** le 2026-11-29 (DEC-252). Les questions 13 et 14 (amendement 23 ; la question 13 reprise par l'amendement 24 ligne 3) sont **ouvertes**, posées au retour du mainteneur. Recommandation en premier, sauf aux questions 3 et 8, qui n'en avaient pas (la conduite
du chantier ; la règle du projet contre son coût) ; pour chacune, en une phrase simple, ce que le
choix change pour vous.

1. **Quelles liaisons Vulkan, puisque `ash` 0.38 n'a pas les extensions décidées ?** Ce que ça
   change pour vous : sur Windows, Linux et Android, le moteur a tout de suite le mode de
   liaison le plus rapide décidé en DEC-158, ou il l'attend.
   (a) **Recommandé** : `tracel-ash`, dérivée entretenue par une entreprise, à version exacte,
   derrière la crate-frontière Vulkan, et retour à `ash` dès qu'il publie : seule la
   crate-frontière dépend du choix. (b) `jay-ash`, plus à jour mais tenue par une personne et
   changeante chaque semaine. (c) `vulkanalia`, générée du registre, tenue par une personne,
   moins à jour (février 2026), avec une API à elle : changer plus tard réécrirait la
   crate-frontière. (d) Générer nos propres liaisons depuis le registre de Khronos par une
   commande de l'outillage : aucune dépendance de tiers, un lot de plus. (e) Rester sur `ash`
   0.38 et mettre le tampon de descripteurs en tête jusqu'à sa prochaine publication : contraire
   à DEC-158.
   **Réponse du mainteneur (DEC-241)** : (a), `tracel-ash` 0.39.5 à version exacte, derrière la seule crate-frontière Vulkan (§10) ; (b) à (e) sont écartées.
2. **Que faire quand la carte graphique « se perd » (pilote planté, carte retirée) ?** Ce que
   ça change pour vous : le joueur garde sa partie après une courte coupure de l'image, ou le
   jeu s'arrête proprement.
   (a) **Recommandé** : écrire le rapport, puis rallumer le module `gpu` et ceux qui en
   dépendent, au plus `gpu.lost.max_reopens` fois par session (3 par défaut) ; la durée de la
   coupure se mesure par l'essai `device_lost_reopens_modules` sur la machine de mesure, aucun
   chiffre n'est promis avant. (b) Écrire le rapport et arrêter proprement le jeu.
   **Réponse du mainteneur (DEC-241)** : (a), rouvrir et continuer (§3.21) ; (b) reste une valeur de `gpu.lost.policy`, sans être le défaut.
3. **Le code de P2 peut-il partir avant la porte de P1 ?** (DEC-240 demande de poser la
   question à cette première porte de P2.) Ce que ça change pour vous : l'image d'essai à
   l'écran arrive plus tôt, contre des agents de plus qui compilent en même temps que la fin de
   P1. Les faits, pour décider (§14 : ce que chaque lot emploie de P1) : `metal-pont-L1`,
   `vulkan-pont-L1` et `d3d12-pont-L1` n'emploient **rien** de P1 ; `gpu-L1` emploie
   `t3dd_module` (`ModuleDefinition`, `PreparedModule`, `RunningModule`,
   `ModuleDeclarations`), qui n'est **pas encore** dans le code de `develop` le 2026-11-27 ; les
   autres types de P1 que le chemin du premier aperçu emploie y sont déjà (liste au §14).
   Aujourd'hui, la neuvième place de DEC-240 ne sert qu'à un agent qui ne compile rien.
   (a) Les crates-frontière seules partent avant la porte de P1 : elles n'attendent rien de P1 ;
   cela demande une place qui compile, prise sur les huit de DEC-238 ou ajoutée par vous en
   changeant DEC-240. (b) Les crates-frontière et `gpu-L1` à `gpu-L4`, dès que `t3dd_module` est
   fusionné : même demande de place, et ces lots suivent les lots de P1 qu'ils emploient.
   (c) Attendre la porte de P1 pour tout le code de P2 : rien ne change à DEC-240.
   Ce design ne recommande rien ici : c'est une décision sur la conduite du chantier.
   **Réponse du mainteneur (DEC-241)** : (a), les trois crates-frontière seules partent avant la porte de P1, sur deux places de plus (DEC-242), la crate Metal en premier (§14) ; (b) et (c) sont écartées.
4. **Quels Mac et iPhone au minimum : quelle famille de GPU Apple, et les Mac à processeur
   Intel (famille Mac2), absents des tables de fonctionnalités d'Apple de 2026 ?** Ce que ça
   change pour vous : la liste des Apple qui lancent le jeu, contre des lots de plus pour les
   plus anciens. (a) **Recommandé** : famille Apple7 au moins (la recommandation de l'étude GPU,
   que DEC-158 n'a pas fixée), Mac à processeur Intel refusés par leur nom ; on rouvre la
   question si une machine de mesure de ce genre arrive. (b) Apple6 au moins : quelques chemins
   Metal 3 de plus, conçus sans être mesurés. (c) Écrire aussi le chemin Metal 3 à mémoire
   séparée des Mac Intel : quelques lots de plus, conçus sans être mesurés.
   **Réponse du mainteneur (DEC-241)** : (a), famille Apple7 au moins, Mac à processeur Intel refusés par leur nom (§3.6) ; (b) et (c) sont écartées.
5. **Quelle version minimale des systèmes Apple ?** Ce que ça change pour vous : les
   utilisateurs d'un macOS ou d'un iOS plus ancien ne peuvent pas lancer le jeu, contre un
   chemin Metal 3 plus simple. Faits lus (A13) : les ensembles de résidence demandent macOS 15
   et iOS 18 ; l'attente bornée d'un événement partagé, macOS 12 et iOS 15 ; Metal 4, macOS 26
   et iOS 26. (a) **Recommandé** : macOS 15 et iOS 18 au moins : le chemin Metal 3 a toujours
   ses ensembles de résidence, et la déclaration de nos tas par encodeur n'a pas à être écrite.
   (b) macOS 12 et iOS 15 : le chemin Metal 3 déclare ses tas par encodeur, un morceau de lot
   de plus. (c) macOS 26 et iOS 26 seulement : plus de chemin Metal 3 du tout, contraire à
   DEC-158.
   **Réponse du mainteneur (DEC-241)** : (a), macOS 15 et iOS 18 au moins (§3.6, §3.7) ; (b) et (c) sont écartées.
6. **Le module `offload` (qui déplace du travail entre processeur et carte graphique) est-il
   pris par défaut dans un nouveau projet ?** Ce que ça change pour vous : un nouveau jeu
   profite tout de suite du temps libre de la carte graphique, contre un module de plus dans le
   jeu livré tant que l'auteur ne le retire pas. (a) **Recommandé** : oui, actif par défaut ;
   éteint, il ne coûte rien, et sans tâche à double version il ne lit que deux compteurs par
   image ; il faut alors amender `core.md` (§13.6). (b) Non : l'auteur le prend quand il a du
   travail à déplacer.
   **Réponse du mainteneur (DEC-241)** : (a), actif par défaut ; l'amendement de `core.md` est demandé mot pour mot (§13.6).
7. **Quel seuil pour C-5, la scène immobile, côté carte graphique ?** La règle 05 vous le fait
   fixer. Ce que ça change pour vous : quand rien ne bouge, la carte graphique ne travaille
   (presque) pas, ce qui économise la batterie et la chaleur, et le banc le vérifie à chaque
   porte. (a) **Recommandé** : sans redessin, 0 soumission, 0 réveil du fil de veille et 0 µs de
   carte graphique par seconde ; avec redessin à la cadence de l'écran, au plus une soumission
   par image présentée et au plus 2 % de la période en temps de carte graphique (la copie ou la
   passe de sortie). (b) Seulement « sans redessin » ; le cas avec redessin se fixe en P3, avec
   le renderer.
   **Réponse du mainteneur (DEC-241)** : (a), les deux seuils (§12) ; (b) est écartée.

8. **Une barrière oubliée dans une passe : la refuse-t-on aussi en production ?** Ce que ça
   change pour vous : soit le jeu livré ne paie rien de plus, mais une erreur d'écriture des
   coupures (par le render graph ou par un module qui enregistre lui-même une passe) peut,
   d'après les spécifications, faire faire au pilote n'importe quoi, jusqu'à l'arrêt du jeu ;
   soit on paie un petit contrôle à chaque image, ou on change qui écrit les coupures, et cette
   erreur devient impossible pour tout ce qui est déclaré. **Ce que disent les spécifications
   lues** (§10, table par classes) : sous Vulkan, une dépendance manquante est une course, que
   les applications « doivent » éviter, et un emploi incorrect de l'API a un comportement
   « indéfini, qui peut aller jusqu'à l'arrêt du programme » ; sous Direct3D 12, les états
   doivent concorder, sans conséquence écrite ; Metal 4 laisse les dangers à l'application.
   Ce design ne recommande rien : c'est la règle du projet (aucune fonction sûre ne mène à un
   comportement indéfini) contre son coût.
   (a) **Une limite déclarée**, vérifiée seulement en développement par le vérificateur strict :
   aucun coût en production. D'après les textes lus, elle **laisse une fonction sûre mener
   l'API à un comportement indéfini** (Vulkan l'écrit ; Direct3D 12 ne dit pas la conséquence) :
   elle enfreint la règle du projet, et ce choix serait une exception écrite à cette règle.
   (b) **Un contrôle des accès déclarés gardé en production** : à la soumission, en série, pour
   chaque ressource déclarée par l'en-tête d'une passe, une lecture de son dernier accès (étage,
   accès, file), deux ou trois comparaisons contre les coupures reçues, une écriture : environ
   cinq opérations par ressource déclarée et par passe (estimation : 50 passes de 10 ressources,
   quelques milliers d'opérations par image, non mesuré). Il ne voit pas un accès **non
   déclaré** (un shader qui lit par indice une ressource que la passe n'a pas déclarée), qui
   reste dans la classe « ce que fait la carte ».
   (c) **Les coupures ne s'écrivent plus à la main** : `PassRecorder::cuts` cesse d'être public ;
   la frontière déduit elle-même les coupures des accès que chaque passe déclare, une fois par
   graphe compilé (hors image : le travail que le render graph fait déjà à sa compilation passe
   dans la frontière), et rend un plan validé ; chaque bande porte le rang de sa passe dans ce
   plan, et la soumission vérifie que la suite soumise est celle du plan : une comparaison par
   bande en régime. Ce n'est pas tout à fait sans coût : un graphe qui change à chaque image se
   recompile à chaque image, et ce coût entre alors dans l'image ; il ne voit pas non plus un
   accès non déclaré ; et il demande l'accord de `render-graph.md`, qui cède le calcul des
   coupures. **Elle demande aussi une seconde exception, à une autre règle** : les
   crates-frontière n'ont « aucune logique du moteur » (`07-conventions-rust.md`) ; déduire les
   coupures des accès déclarés, c'est le calcul du render graph, qui entrerait dans les trois
   crates-frontière. Vous liriez donc deux exceptions à vos règles, ou aucune selon la voie.
   **Ce que la voie (c) changerait dans ce design**, si elle était choisie : `PassRecorder::cuts`
   et le type `SyncCut` (§4) cessent d'être publics ; le format des bandes (§3.10) n'a plus de
   mots de coupures écrits par l'appelant, mais le rang de la passe dans le plan validé ; le
   §13.6 ne demande plus à `render-graph.md` d'émettre les coupures, mais de donner à la couche
   son graphe compilé (passes, ressources, accès déclarés, ordre) et de recevoir le plan validé ;
   la chaîne des dispositions du §3.9 devient une partie du plan ; les lots touchés sont
   `gpu-L3` (format des bandes, vérification du plan à la soumission), `gpu-L5` (le
   vérificateur ne juge plus que les accès non déclarés qu'il voit en développement), les lots
   L1 des trois crates-frontière (le calcul du plan), et les lots du render graph.
   La même question couvre la part de même nature de la classe « ce que fait la carte » (accès
   hors bornes sans robustesse, case lue pendant sa mise à jour, indice du niveau 2 qu'un autre
   shader récrirait après notre noyau, P144) : aucune des trois voies ne la
   ferme ; seules les fonctions de robustesse des API, demandées partout où elles existent, la
   bornent.
   **Réponse du mainteneur (DEC-241)** : (b), le contrôle des accès déclarés gardé en production (§3.9) ; (a) et (c) sont écartées. Ce qu'il ne voit pas (un accès non déclaré) reste la limite connue du mainteneur.

9. **Relit-on, au lancement suivant, le cache de pipelines que le pilote a produit sur la
   machine du joueur ?** Ce que ça change pour vous : relu, le jeu démarre vite et ne saccade pas
   en recompilant ses pipelines à chaque lancement ; pas relu, chaque lancement recompile au
   chargement ce que les archives préparées ne couvrent pas. **Ce qui est tenu dans les deux
   cas** : la frontière seule écrit et relit le fichier, n'y écrit que des octets rendus par
   l'API, et un fichier abîmé, tronqué ou d'une autre carte donne un cache vide (§3.14). **Ce
   qui ne l'est pas** : un fichier modifié exprès, avec son empreinte refaite, par un programme
   ou par du code du jeu qui écrirait ce dossier par le système de fichiers ; sous Vulkan, ces
   octets « doivent » venir de l'API, et un emploi incorrect a un comportement indéfini. C'est la
   même confiance que celle faite au binaire du jeu et aux caches que les pilotes gardent
   eux-mêmes sur ce disque.
   (a) **Recommandé** : le relire, et déclarer cette limite comme la confiance faite aux
   fichiers installés et au dossier de cache de l'utilisateur ; le temps de lancement gagné
   n'est pas mesuré (`bench/pipelines-chargement`, à froid contre à chaud, le chiffrera).
   (b) Ne jamais le relire : la règle tient à la lettre ; chaque lancement recompile au
   chargement les pipelines que les archives préparées ne couvrent pas (sous Vulkan et
   Direct3D 12, presque tous, puisque leurs binaires dépendent du pilote) ; le temps ajouté
   n'est pas mesuré (même banc).
   **Réponse du mainteneur (DEC-241)** : (a), le cache est relu et la limite déclarée (§3.14) ; (b) est écartée.

10. **(Tranchée le 2026-11-29, DEC-252 ; posée par l'amendement 2, ligne 12.) Le moteur s'ouvre-t-il sur Apple TV (tvOS) et sur le
    casque d'Apple (visionOS) ?** Ce que ça change pour vous : un jeu fait avec le moteur peut
    tourner, ou non, sur ces deux appareils ; aujourd'hui, la couche graphique y refuse de
    démarrer, en le disant. Le plancher validé (DEC-241) ne nomme que macOS 15, iOS 18 et
    iPadOS 18.
    (a) **Recommandé** : ajouter **tvOS 18 et visionOS 2**, sous la même famille de carte
    (Apple7). Raisons : les ensembles de résidence, qui fondent le plancher actuel, existent dès
    ces versions (fiche `MTLResidencySet`, lue le 2026-11-27) ; le chemin visionOS est déjà
    décidé, écrit avec OpenXR et bloqué sans appareil (DEC-184, DEC-142) ; aucune fonction n'est
    absente faute d'une machine (DEC-142). Ce que cela demande au reste du design :
    - la table des chemins (§3.5) : sa colonne d'Apple devient « macOS, iOS, iPadOS, tvOS,
      visionOS (Metal) » ;
    - la poignée de fenêtre (§3.20, P169) : la sorte UIKit est acceptée aussi sous tvOS et
      visionOS, avec la même attache en sous-couche (P170) ;
    - `APPLE_SYSTEM_FLOOR` prend les deux versions ; `APPLE_BUFFER_COPY_ALIGNMENT` est déjà la
      valeur la plus stricte, partout (§9) : rien à changer ;
    - le jeu de conformité tourne sur ces systèmes quand une machine les porte ; d'ici là,
      conçu sans être mesuré ;
    - le code `gpu.system_floor_undecided` est retiré, et les passages qui disent « non décidé »
      sont repris : §3.6 (plancher), §9 (constantes et codes), §13.1, P2, F2 et l'essai
      `undecided_apple_system_is_refused_by_name`, qui devient un essai du plancher ;
    - ce que la famille Apple7 laisse de côté sur ces appareils : d'après la fiche des familles
      (*Metal Feature Set Tables*, page 2, lue), une puce A12 est Apple5 et une A15 est Apple8 ;
      un appareil à puce A12 reste donc refusé. Quels modèles d'Apple TV portent quelle puce
      n'est pas vérifié ici.
    (b) Garder le plancher de DEC-241 : tvOS et visionOS restent refusés par leur nom
    (`gpu.system_floor_undecided`) ; le chemin visionOS de DEC-184 n'a pas de couche graphique
    où s'ouvrir tant que (b) tient. Rien d'autre ne change.
    **Avant la réponse** : (b) s'appliquait, sans constante de version pour ces deux
    systèmes dans le code.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), tvOS 18 et visionOS 2 entrent au plancher, sous la même famille de carte (Apple7) ; conçus sans être mesurés tant qu'aucun appareil ne les porte ; portée au corps par l'amendement 7 (§3.5, §3.6, §3.20, §9, §13.1, P2, P169, P170, F2) ; (b) est écartée.
11. **(Tranchée le 2026-11-29, DEC-252 ; posée par l'amendement 2, ligne 17.) Sous macOS, que faire d'une vue de fenêtre qui porte
    déjà une couche posée par son propriétaire ?** Ce que ça change pour vous : le moteur dessine
    dans sa propre petite vue, posée sous les autres vues de la fenêtre ; une vue qui « héberge »
    déjà sa propre couche ne doit pas recevoir de vue en plus (règle d'Apple), et rien ne permet
    de la reconnaître. La bibliothèque de fenêtres retenue (`winit` 0.30.13, code lu) ne fait pas
    de telles vues.
    (a) **Recommandé** : accepter la limite, dite au §3.20 et au §13.2. Raison : la bibliothèque
    retenue n'en fait pas, et un éditeur pose ses vues à côté de celle du moteur. Coût : rien.
    (b) Demander à `presentation.md` que la couche des fenêtres crée, pour chaque surface, une vue
    faite pour elle, que le moteur reçoit : la limite disparaît. Coût : une vue de plus que
    `presentation.md` crée et tient, et un amendement de ce design-là.
    **Avant la réponse** : (a) s'appliquait.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), la limite est acceptée, dite au §3.20 et au §13.2 ; (b) est écartée.
12. **(Tranchée le 2026-11-29, DEC-252 ; posée par l'amendement 2, ligne 11.) Sous Metal, une ressource neuve peut-elle montrer une
    image neutre pendant une image ?** Ce que ça change pour vous : sur Mac et iPhone, une texture
    ou un tampon de grande taille, créé à part (hors des grands blocs de mémoire), n'est
    utilisable par la carte qu'après le point de service qui suit sa création. Sous Windows,
    Linux et Android, pas de délai. Les ressources du graphe de rendu, placées dans les grands
    blocs, ne sont pas touchées.
    (a) **Recommandé** : garder ce délai, dit au contrat.
    - Ce que voit le joueur : si la ressource sert dans l'image même où elle est créée, cette
      image montre une texture neutre à sa place (ou ne fait pas la copie qui la remplit), puis
      l'image suivante, demandée tout de suite, est juste ; une ressource chargée en fond avant
      d'être employée, le cas ordinaire, ne montre rien de tel.
    - Ce que cela coûte : rien sur le chemin d'une image ; quand c'est arrivé, un réveil par
      création et une image de plus, une fois.
    - Raison : c'est la seule option sans aucun coût par image ; le délai ne touche que les
      grandes ressources propres employées dans l'image de leur création, et l'appelant peut le
      voir (`buffer_state`, `texture_state`).
    (b) Un ensemble de résidence porté par chaque lot, pour les seules commandes qui nomment la
    ressource (copie vers elle, cible).
    - Ce que voit le joueur : la copie qui remplit la ressource se fait dès l'image de création ;
      les shaders qui la lisent par indice voient encore la texture neutre pendant une image.
    - Ce que cela coûte : par lot qui nomme une ressource neuve, une validation d'ensemble et son
      attache à la soumission (non mesuré, `bench/gpu-soumission`) ; une liste bornée par lot et
      un compte par ressource, en mémoire.
    - Ce que cela rouvre : §3.8 (la règle), §3.10 (les pièces d'un lot portent leur ensemble),
      P27 et P180 (le rendu d'une ressource tenue par l'ensemble d'un lot), la seconde partie de
      `metal-pont-L1`, ses essais.
    (c) Un ensemble de résidence par file, que chaque soumission vide de ses ressources neuves
    sous son jeton.
    - Ce que voit le joueur : rien, aucun délai.
    - Ce que cela coûte : une lecture atomique par soumission et par file, toujours ; une
      validation d'ensemble par soumission dans une image qui crée une telle ressource (non
      mesuré, `bench/gpu-soumission`).
    - Ce que cela rouvre : P29 et P175 (les méthodes de cet ensemble ne sont plus appelées par le
      seul point de service, mais par la soumission sous le jeton de sa file, qui le possède),
      P180, P183, §3.11 (la soumission), §3.12 (le retrait, fait sous le jeton au point de
      service), la seconde partie de `metal-pont-L1`, ses essais ; un mécanisme de plus.
    **Avant la réponse** : (a) s'appliquait.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), le délai d'une image est gardé pour une grande ressource créée à part sous Metal, dit au contrat (§3.8, `buffer_state`, `texture_state`) ; (b) et (c) sont écartées.

13. **(Posée le 2026-12-05 par l'amendement 23, ligne 6 ; reprise le même jour par l'amendement 24,
    ligne 3.) Retire-t-on le réglage de la longueur du nom d'une carte dans le journal,
    `gpu.adapter.name_bytes`, qui n'a plus d'objet ?** Ce que ça change pour vous : quand le moteur
    refuse une carte graphique (trop ancienne, ou qui tourne sur le processeur), il écrit pourquoi
    dans le journal, puis le nom de la carte sur une seconde ligne. Le nom y paraît entier, jusqu'à la longueur que règle déjà `name.max_bytes` pour tous les noms
    (255 octets par défaut) ; un nom plus long est coupé à cette longueur, la carte gardée. Le réglage `gpu.adapter.name_bytes`
    promettait de choisir où couper ce nom : il n'y a plus rien à couper.
    (a) **Recommandé** : le retirer.
    - Ce que vous voyez : la raison du refus et le nom de la carte, entiers.
    - Ce que cela coûte : rien.
    - Raison : un réglage qui ne change rien serait trompeur, doublerait `name.max_bytes`, et serait
      du code mort.
    (b) Le garder écrit au design, sans l'écrire dans le moteur, pour un usage à venir.
    - Ce que vous voyez : la même chose qu'en (a).
    - Ce que cela coûte : une ligne du design sans effet, et un écart qui reste ouvert.
    **Avant la réponse** : le réglage n'est pas écrit ; l'écart est suivi dans `docs/plan/ETAT.md`.

14. **(Posée le 2026-12-05 par l'amendement 23, ligne 1.) Quand on baisse à la main le nombre de
    réserves de commandes d'une file (`gpu.pools.max_per_queue`), que doit-on perdre d'abord ?**
    Ce que ça change pour vous : rien avec les valeurs par défaut. Si quelqu'un baisse ce réglage,
    le moteur doit renoncer à quelque chose : soit encoder chaque image avec moins de fils en même
    temps (l'image reste entière, elle prend un peu plus de temps à préparer), soit garder moins
    de réserve pour les moments de pointe (là, une image peut être sautée).
    (a) **Recommandé** : moins de fils en même temps (ce que fait l'amendement 23).
    - Ce que vous voyez : sous un réglage trop bas, des images un peu plus lentes à préparer,
      jamais une image sautée pour cette raison.
    - Ce que cela coûte : rien de plus ; le moteur sait le faire sans connaître le nombre de fils.
    - Raison : une image plus lente se voit moins qu'une image sautée.
    (b) Moins de réserve pour les pointes, comme le promettait d'abord le design.
    - Ce que vous voyez : sous un réglage trop bas, l'encodage reste aussi rapide, mais une image
      peut être sautée lors d'un pic.
    - Ce que cela coûte : faire savoir au module graphique combien de fils travaillent vraiment
      (un changement de l'ordonnanceur et un lot de plus).
    **Avant la réponse** : (a) s'applique ; l'écart est suivi dans `docs/plan/ETAT.md`.

### 13.5 Questions pour le lecteur de specs

1. `rhi.md` §6 dit l'acquisition de l'image Metal faite sur le fil qui encode les commandes natives, « établi par
   la chaîne d'appels plutôt que par une exécution » : une observation de l'application
   lancée (DEC-068) le confirmerait-elle ? Le design s'en garde de toute façon (§3.20) ; la
   comparaison de latence (C-7) en dépend.
2. `rhi.md` RHI-F13 : les signets du rapport d'erreur d'encodeur viennent-ils des groupes de
   débogage ? Utile pour dire, au rapport de P2, ce que le moteur étudié rapporte d'une panne
   Metal face à nos marqueurs.
3. `presentation-et-latence.md` : quel est le nombre d'images de la couche Metal que le moteur
   étudié demande, et change-t-il avec la synchronisation verticale ? Il fixe la latence de
   comparaison de C-7.

