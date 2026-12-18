# P2 — Lots de code : conduite — partie 11/11
Index : [P2-lots.md](../P2-lots.md)

## Inscrit le 2026-11-30, après les conformités des designs

Les amendements cités sont marqués « validé par DEC-233 » (`1b1f378b`, `d52ebf65`) ; le design fait foi. **Rien de neuf ne part tant que ce qui est commencé n'est pas fini (DEC-266).**

- **`frame-sortie-au-repos`** (sur le chemin de la fenêtre) : `frame.md` amendement 22 (dix-sept essais, dont `dated_request_survives_a_news_image_and_a_new_rest`, `resting_next_due_stage_serves_a_dated_request_at_its_time`, `dated_request_wakes_a_resting_conductor`, `rest_lowers_what_makes_a_stage_due`) et amendement 24 points 3 à 5 (`OutputBoard` né avant le conducteur, `ActivityReleaser`, `ServiceContext::output`, `src/service/swap.rs`). Il n'attend pas `commandes-destruction-annulable` : s'il part avant sa fusion, la marque de `frame.output.activity.reset` est posée par `frame-L9` (amendement 24 points 5 et 7 (c)). **À accorder avant son départ** : la ligne du §14 de `frame.md`, que l'amendement 22 a récrite avec cette dépendance.
- **`hote-places-de-sortie`** (`core.md` amendement 25 point 268) : après `core-L6`, `core-L6b`, `frame-sortie-au-repos` et `arret-garde-travail` (`core.md` point 275 : l'ordre changé le 2026-11-30, pour qu'un lot de P1 n'attende plus un lot de P2 ; il reprend à sa fusion les lignes de `src/host/mod.rs` qu'ils ont en commun) ; `modules-reouverture` part après lui **`core.md` amendement 30 point 7 (b)** (2026-12-05) : la part de la façade du point 268 lui revient aussi, `core-L7b` ne l'écrivant pas : par exception dans `crates/t3dd_engine/src/run/start.rs`, l'appel de `ModuleHost::give_activity_releaser` avant le premier `prepare` et la remise du tableau des sorties au `ServiceContext` du premier lot, avec l'essai du point 268 sur un hôte à conducteur ; il part donc aussi après `core-L7b`.
- **`metal-pont-table-plate`** (neuf, 2026-12-05, hors du chemin de la fenêtre ; `gpu.md` amendement 26 ligne 4 (e), en brouillon) : la table des objets natifs de la frontière Metal plate, ses mots faits à zéro par `t3dd_alloc`, ses rangs par `RankStock`, ses objets dans un tableau plat d'`ArcSwapOption` (une lecture de moins par nom lu dans l'image ; l'écart de l'amendement 24 ligne 5 fermé) ; fichiers : `crates/t3dd_metal_bridge/src/table.rs` et `Cargo.toml` (deux dépendances neuves, `t3dd_alloc` et `t3dd_collections`, couche 0 vers couche 2 ; la carte des crates régénérée par l'agent qui conduit à la fusion) ; part après la fusion de `metal-L1` et la validation de `core.md` amendement 33, avant `metal-L2` ; suit la règle de repli de la ligne 4 (e) (objets vides écrits hors du bruit : la question au mainteneur ; la case `AtomicPtr` à zéro pesée au compte rendu, jamais écrite sans dossier `unsafe`) ; **ne fusionne qu'après la réponse du mainteneur** sur le retrait de `gpu.objects.table_chunk_slots`. Pas lancé.
- **`gpu-L8`** : dépendance en plus, `commandes-destruction-annulable` ; essais de `gpu.md` amendement 13 point 5 ; plus d'exception sur `gpu.memory.trim` (elle n'est pas destructrice). **`offload-L1`** : dépendance en plus, `commandes-destruction-annulable`. **`gpu-L3`** : il prend la poignée de demande d'image dans `ServiceContext::output` si `frame-sortie-au-repos` est fusionné quand il part, sinon par `FrameConductor::image_requests` après l'étape 8 (à trancher à son départ).
- **Les entrées** (`presentation.md` amendement 12 points 25 à 31) : `entrees-L2` reçoit `src/native/{mod,pad_path}.rs`, `src/axis_floor.rs`, `src/settings/pad_path.rs`, trois réglages (`input.gamepad.path`, `input.gamepad.fallback`, `input.gamepad.axis_change_floor_permille`) et onze essais ; `entrees-L3` et `fenetre-L2` attendent en plus `entrees-L2` ; `entrees-L4` n'attend plus `entrees-gameinput` et ajoute les dépendances de Windows de `t3dd_input` ; `win32-pont-L1` : `LoopSource` avec `signaled(immediate) -> Rearm`, `StopWaitingHandle` ; `presentation-L2` : l'essai `offscreen_dated_request_served_by_its_timer`.
- **`entrees-gameinput`** (hors du chemin de la fenêtre ; DEC-268, DEC-273) : après la porte de P1, `win32-pont-L1`, `entrees-L2` et `entrees-L4` ; **avant tout code, deux questions au mainteneur** : la question 10 (les téléchargements : le paquet `Microsoft.GameInput` 4.1.315, la bibliothèque standard des cibles Windows ; avec les tailles) et la question 11 (la bibliothèque de Microsoft gardée en mémoire quand les manettes sont éteintes en cours de partie) ; l'élargissement de l'inscription de la frontière `t3dd_win32_bridge` (DEC-086).
- **La règle de fusion du code propre à Windows** (`presentation.md` §13.1 et §13.6 ; vaut aussi pour les lots `d3d12-*` de `gpu.md`) : tant que le Mac ne compile pas ce code, un lot qui en porte fusionne sans l'avoir compilé pour Windows, la CI de Windows le compile à la porte, et le rapport dit que DEC-142 n'est pas tenue jusque-là.
- **Les commandes des fenêtres et des entrées** (`presentation.md` amendement 13) : chaque commande est déclarée avec son retour (`way_back`) ; un lot qui part avant la fusion de `commandes-destruction-annulable` la déclare sans ce champ, et le premier lot de ce design qui part après le pose.
- **DEC-275 (l'éditeur est une application native qui utilise le système)** : `presentation.md` devra porter plusieurs fenêtres, des fenêtres sans bande de titre à notre en-tête avec les boutons de fenêtre du système, des fenêtres sans bordure qui ne prennent pas le focus, le menu du clic droit, les notifications et les alertes du système, par plateforme : demandé par la troisième passe de `interface-de-jeu.md` (à venir), pas encore écrit.

## Retouches reportées (DEC-256)

Le desktop d'abord : rien ici ne se fait avant qu'une interface existe pour essayer. À reprendre juste avant le premier lot d'un casque, d'Apple TV ou du casque d'Apple, par un architecte puis une conformité neuve.

**`metal-pont-L1`**, relevé par son auteur le 2026-11-29 en relisant la liste des messages natifs : sous tvOS, le réglage d'une surface envoie à chaque fois un message de plage étendue qui n'existe pas sur ce système (la surface s'arrêterait au premier réglage). Correction proposée, non faite : ne rien envoyer sous tvOS et refuser une plage étendue ou ses métadonnées par `gpu.path_blocked` (une douzaine de lignes sous condition).

**`presentation.md` amendement 2**, relecture de conformité du 2026-11-29 (« conforme après retouches » : aucun bloquant, six majeurs, huit mineurs) :

- M1 — majeur : DEC-254 est contredite à sept endroits, et aucun lot ne compile les chemins de tvOS et de visionOS de ce design
- M2 — majeur : sous tvOS et visionOS, ce design n'affiche rien et ne lit aucune manette ; l'écart est déclaré sous la mauvaise règle et son coût n'est dit qu'en partie
- M3 — majeur : le refus « casque d'Apple bloqué » n'est codé que par `xr-L2`, qui attend justement qu'il ne serve plus
- M4 — majeur : l'ordre du démarrage du casque se contredit (réouverture de la carte, instance, verrou, fil)
- M5 — majeur : la sortie du casque passe sur `t3dd-xr-frame`, sans dire ce qu'elle garde de la mécanique d'une sortie
- M6 — majeur : l'arrêt du module, ou la fin d'une session, pendant une attente sans borne n'est pas écrit ; deux phrases se contredisent
- m1 — mineur : le verrou du §3.17 ne nomme pas la liste de Metal, et aucun essai de ce design ne couvre le refus de la carte sous Metal
- m2 — mineur : la reprise après `gpu.queue_busy` ne dit pas son coût au pire, et la phrase « lu à chaque reprise » est ambiguë
- m3 — mineur : qui lit les exigences du runtime, et sous quelle cible `t3dd_xr` prend `openxr`
- m4 — mineur : PA12 ne couvre que la frontière d'Apple
- m5 — mineur : la question de la couche du casque n'est pas dite comme une question du mainteneur
- m6 — mineur : des renvois périmés par la ligne 11 de `gpu.md`, entrée dans le même commit
- m7 — mineur : la ligne de dépendance de `t3dd_gpu_metal` dans le `Cargo.toml` de `t3dd_xr` n'est donnée à aucun lot
- m8 — mineur : l'ordre série de la boucle du casque n'est pas pesé

**`gpu.md`, de son côté** (même relecture) :

- **l. 408**, ligne `[xr_session]` : « macOS, iOS, iPadOS, tvOS : aucun casque, bloqué par son nom ». Son §3.20 point 7, F34 (l. 4863) et `presentation.md` l. 430 ouvrent macOS 26 (rendu d'un Mac vers un casque).
- **l. 5384**, §13.1 : l'écart est encore titré « ni compilé ni mesuré », alors que la troisième colonne le dit levé par DEC-254.
- **l. 3108-3109**, §3.20 point 2 : les exigences lues « par `t3dd_openxr_bridge` » (m3). Et l. 3117-3118 : « quand le module `xr` s'allume » (M4 (a)).
- **l. 3620**, §4 : « received from presentation.md's **shell** » suppose une coquille, une des options de la question encore ouverte au mainteneur. À écrire sans présumer la voie.
- **La ligne 11 (c) acceptée n'est pas portée au corps** :
- l'accès sûr de `t3dd_gpu_metal` à la couche reçue manque au §4 (l. 3615-3621) ;
- la prise de la pose par ARKit dans `t3dd_metal_bridge` manque à F34 (l. 4863), à la ligne `metal-pont-xr` (l. 6104) et au §10 : la liaison d'ARKit, sa licence, et le dossier DEC-083 (« les trois écrits précèdent tout `unsafe` » et s'écrivent dans le design, `07-conventions-rust.md`), qu'on ne peut pas remettre au lot ;
- pourquoi une crate-frontière « qui ne fait qu'une chose » enveloppe aussi le suivi d'ARKit n'est pas justifié.
- **l. 5846**, §13.6 : la marge « à nommer par son amendement » s'appelle maintenant `xr.busy_retry_margin_permille`, avec ses comptes `busy_retries` et `busy_lost`.
- **F34 et `gpu.queue_busy`** : `gpu.md` ne dit pas si les appels de `CompositorFrameGate` ou d'`acquire` et `present` de la surface de la couche prennent le jeton de soumission. `presentation.md` l. 1927 ne couvre ce cas que par un « si ».
- **CompositorServices sous macOS avant 26** : rien ne dit que le cadre est lié faiblement. Sans cela, un jeu qui prend `xr` ne démarrerait pas sous macOS 15 à 25, au lieu d'y être refusé par son nom. Non vérifié.

**DEC-255 (2)**, reportée : l'étude de recherche sur la réception de l'écran immersif du casque d'Apple par une application en Rust, puis la question au mainteneur.
