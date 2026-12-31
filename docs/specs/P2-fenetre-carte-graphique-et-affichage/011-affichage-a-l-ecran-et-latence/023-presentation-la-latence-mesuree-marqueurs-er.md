# presentation — 3.12 Le rythme des images … 3.20 L'interface qu'une console remplit (DEC-148 point 4) (partie 2/2)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### 3.14 La latence mesurée : marqueurs, erreur d'animation, sources de saccade

**Un enregistrement par image** (`ImageMarkers`, taille fixe), dans un anneau par sortie de
`present.markers.records` enregistrements (dérivé de `present.markers.history_ms` et de la cadence
la plus haute lue). Chaque champ a **un seul écrivain**, qui l'écrit par une écriture atomique ;
l'enregistrement est **complet** quand l'heure d'affichage (ou la raison de sa perte) est
écrite, et seuls les enregistrements complets se lisent (un numéro de séquence le garde).
**Un écrivain en retard n'écrit jamais dans la case d'une autre image** : les temps GPU, par
exemple, reviennent par l'anneau de lecture plusieurs images plus tard, quand la case a pu être
réemployée. Chaque champ a donc à côté de lui le numéro de l'image qui l'a écrit (32 bits bas),
écrit **après** la valeur ; l'écrivain lit le numéro de l'image de la case avant d'écrire et
n'écrit pas s'il a changé, et le lecteur ne prend un champ que si son numéro est celui de
l'enregistrement : une valeur arrivée trop tard se perd et se compte
(`present.marker_late_dropped`), jamais elle ne se mêle à une autre image. Essai
`late_marker_never_lands_in_a_reused_slot`.

**Les jalons du jeu** (spec §16, « poser un jalon de latence à soi »). Un jeu nomme ses jalons
(« visée prise », « tir envoyé ») ; chacun se pose par `present.milestone.add` (ou par l'appel
qu'elle enveloppe, `ImageMarkers::milestone`, depuis le code du jeu sur un worker de frame : une
écriture atomique, aucune allocation). Un jalon porte son nom (au plus `present.milestones.max`
noms, réservés à la première pose, au-delà : refus nommé `present.milestone_table_full`), l'heure
et le numéro de l'image ; il s'écrit dans un anneau à côté des marqueurs, de
`present.markers.records` × `present.milestones.per_image` entrées, et se lit avec eux par
`present.latency.read`. Au-delà de `present.milestones.per_image` jalons pour une image, le jalon
se compte (`present.milestone_dropped`) et ne s'écrit pas. L'énumération des marqueurs de
`002-boucle-d-image/001-frame-sommaire-et-validation.md` reste fermée : les jalons du jeu ne vont pas aux outils des fabricants, qui ne
connaissent que leurs propres points.

| Champ | Écrit par |
|-------|-----------|
| numéro de l'image, sortie, pas montré | le premier nœud du lot d'image |
| heure de la plus récente entrée consommée par la frontière du pas montré, sa source d'heure, le numéro de l'injection qu'elle porte s'il y en a une | la frontière (relevé publié) |
| heure de la plus récente entrée lue au début de l'image, puis à la soumission | les deux lectures du §3.11 |
| début et fin de la simulation du pas montré | `002-boucle-d-image/001-frame-sommaire-et-validation.md` (`PacingMarkers`) |
| début et fin de la préparation de l'image, soumission | le lot d'image |
| début et fin GPU | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21, à leur retour par l'anneau de lecture |
| signal de l'écran reçu, départ calculé, départ réel, heure visée | le fil de présentation |
| acquisition (durée), appel de présentation (début, fin) | le fil de présentation |
| heure d'affichage rapportée, ou estimée (drapeau), ou la raison de la perte | le fil de présentation |

**La latence d'une image**, pour chaque genre de lecture : heure d'affichage moins heure de la
plus récente entrée qui l'a changée. **L'erreur d'animation** (C-6) : pour deux images
affichées qui se suivent, l'écart entre l'avance de l'instant simulé montré et l'avance de l'heure
d'affichage ; une image affichée au bon rythme mais avec un instant simulé faux se voit ainsi, ce
qu'un nombre d'images par seconde cache. Les deux se calculent sur l'enregistrement complet, sans
outil extérieur. `present.latency.read` rend les enregistrements, `present.latency.get` leurs
centiles par mode et par genre d'entrée, `present.latency.export` les écrit dans un fichier (CSV,
et sous Windows un fichier aux colonnes de PresentMon, outil MIT : les colonnes sont lues par
le lot `presentation-L3`).

**Ce qui se mesure sur la machine de mesure, et ce qui ne s'y mesure pas.**

| Grandeur | macOS (Metal) | Ailleurs |
|----------|---------------|----------|
| heure de l'entrée | réception (winit) ; GameController si la fiche la donne | conçu sans être mesuré |
| heure d'affichage | heure de présentation du drawable, lue sur les images gardées, arrivée une image plus tard au moins (`010-carte-graphique/001-gpu-sommaire-et-validation.md` P149) ; le marqueur de l'image se complète alors ; au repos, le marqueur de la dernière image reste incomplet jusqu'à l'image suivante, et `present.latency.read` le dit en attente | statistiques de DXGI, `present_timing` : conçu sans être mesuré |
| temps GPU | début et fin du tampon de commandes (`010-carte-graphique/001-gpu-sommaire-et-validation.md`) | conçu sans être mesuré |
| ce que rien ne mesure | la pile d'entrée du système avant l'heure de réception ; le balayage de l'écran après l'heure d'affichage rapportée ; la réponse des cristaux de l'écran | idem (DEC-157 : pas de capteur) |

**L'indicateur de mesure** (`present.latency.flash`, éteint par défaut) : à un clic marqué (réel
ou injecté), un petit carré de `present.latency.flash_size_px` pixels logiques, au coin
`present.latency.flash_corner`, d'un gris de `present.latency.flash_level_permille` du blanc,
s'écrit dans l'image de sortie par une copie d'un petit tampon (sans shader, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10) ; il
sert au banc matériel le jour où il existe (B8, conçu, non lancé, DEC-157).

**Les neuf sources de saccade de la spec et leur compteur** (EX-9, l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive)) :

| Source | Ce qui la rend observable |
|--------|---------------------------|
| 1. phase du plafond contre la synchronisation | impossible sur écran fixe (pas entier, §3.12) ; `present.status` : m et les images dont l'intervalle affiché diffère de l'intervalle visé (`phase_slips`) |
| 2. images perdues quand la carte graphique dépasse | `missed_target` et son retard ; temps GPU par image |
| 3. blocage de la présentation ou de l'acquisition | durées dans les marqueurs ; `signal_missed`, `acquire_timeout`, `present_wait_overrun` |
| 4. file pleine, carte graphique qui limite | images en vol effectives, `FrameLoad` (`002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| 5. redimensionnement, changement d'écran | `recreations`, `display_changes`, images sautées pendant la recréation |
| 6. changement de résolution dynamique | P3 : son compteur ; ce design publie ce dont la boucle a besoin (§3.12) |
| 7. précision du sommeil | précision mesurée du fil de présentation (p99, p99,9) et celle du conducteur (`002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| 8. boîte aux lettres et pilote naïf | mode effectif et sa raison ; images remplacées sans être montrées |
| 9. mode changé en silence | impossible : `present.mode_changed` avec sa raison à chaque changement |

### 3.15 Une seule interface de « mode basse latence » (T-LAT-13, T-LAT-5, R3)

`LatencyAssist` (§4) a un chemin présent partout, **`engine`** : notre pilote de rythme (§3.12).
Les outils des fabricants s'y branchent par le module `vendor_latency`, **par le pilote
seulement** (DEC-156) :

| Chemin | Vulkan (Windows, Linux) | Direct3D 12 (Windows) | Ailleurs |
|--------|-------------------------|-----------------------|----------|
| `reflex` | `VK_NV_low_latency2`, par `010-carte-graphique/001-gpu-sommaire-et-validation.md` F31 | bibliothèque livrée avec le pilote, chargée au lancement, après lecture de sa licence (DEC-156) | — |
| `anti_lag` | `VK_AMD_anti_lag`, par F31 | bibliothèque du pilote, idem | — |
| `xell` | — | la bibliothèque est livrée **avec le jeu**, pas avec le pilote : hors de DEC-156, **pas en P2** (question 4 (a) du §13.4, DEC-251) : bloquée et dite ; la question se rouvre quand une machine Windows de mesure existe et que sa licence est lue | — |

Le contrat répond à une question : « a-t-on attendu ? ». Quand un outil fait
le sommeil de l'image, notre pilote ne dort pas en plus ; quand il ne le fait pas, le nôtre le fait.
**Le fil du sommeil** : `LatencyAssist::sleep_before_input` est appelé par le fil de présentation
de la sortie (`t3dd-present-<n>`), après le signal de l'écran et avant qu'il lève le drapeau de
départ, jamais par un worker de frame, que `010-carte-graphique/001-gpu-sommaire-et-validation.md` refuse (`gpu.wait_in_frame`, F31, `002-boucle-d-image` A1
ligne 15) ; ce fil est un fil dédié qui a le droit d'attendre (§3.6).
**Les marqueurs sont posés toujours** (T-LAT-13), même chemin éteint : les mêmes points que
`PacingMarkers` de `002-boucle-d-image/001-frame-sommaire-et-validation.md`, plus l'échantillon d'entrée (demande à `002-boucle-d-image/001-frame-sommaire-et-validation.md`, §13.6) et la
présentation ; avec le module absent, ils ne vont qu'aux marqueurs du moteur (§3.14). Le chemin
pris, forcé ou bloqué se lit par `vendor_latency.status`.

### 3.16 Plusieurs fenêtres, l'éditeur, le processus du jeu

Chaque fenêtre est une sortie de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.16 point 5) avec sa surface, son fil de
présentation, son horloge et ses réglages de portée `output` : un rythme par fenêtre (T-EDI-6),
redessin à la demande dans l'éditeur, rien au repos. Une fenêtre détachée sur un autre écran prend
la cadence de cet écran. L'image du jeu lancé par « Jouer » vient d'un processus enfant par une
surface partagée (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.19, DEC-207) et se compose dans la fenêtre de l'éditeur comme
n'importe quelle image ; ses entrées passent par l'éditeur, qui les **injecte** dans le processus
enfant par le canal de l'éditeur (P8), donc par le même chemin qu'une entrée réelle de l'enfant ;
le coût de ce passage se mesure par `prep-editeur-latence-entree` (T-EDI-6), non mesuré ici.

### 3.17 Le module `xr` (T-XR-1, T-XR-2, T-XR-5 à T-XR-7)

**Éteint par défaut, bloqué et visible sans casque** (DEC-142, DEC-182). Deux chemins, un module
(l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive), accordé à l'ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive) de `010-carte-graphique/001-gpu-sommaire-et-validation.md` et à ses retouches) : **OpenXR** (Windows,
Linux, Android) et **les services de composition d'Apple** (visionOS ; macOS 26 pour le rendu d'un
Mac vers un casque). Sur l'un et l'autre, les objets natifs de la carte vivent dans les
crates-frontière de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (DEC-251 ; par analogie sous Apple, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 point 7) : ce module
n'en reçoit que des types sûrs et de simples valeurs, et reste en Rust sûr. Le module non choisi, ni
OpenXR, ni les services de composition, ni la liaison de la carte ne sont compilés (§3.3).

**Ce qui est commun aux deux chemins.** Des surfaces faites des images du runtime
(`SurfaceTarget::Runtime`, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §4), en **vues au pluriel**. Le fil `t3dd-xr-frame`
(`spawn_dedicated`, `Peripheral { clock: true }`, §3.6) est **le fil de présentation de la sortie
du casque** : il crée la session et tout ce qu'elle rend, et rien n'en sort ; les marques `Send` de
l'attente et du flot ne sont pas vérifiées (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §13.3), et ce choix n'en demande aucune (PX7).
Sa boucle est pilotée par le runtime : attendre le signal d'image du runtime ; fournir à `002-boucle-d-image/001-frame-sommaire-et-validation.md`
une source d'horloge extérieure de genre `XrRuntime` (`002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 3), avec l'heure
d'affichage prédite ; commencer l'image ; acquérir ; réveiller le conducteur ; recevoir « image
soumise » ; présenter ; finir l'image. La pose se relit au dernier instant avant la soumission
(même chemin `submit` que la caméra, §3.11). L'attente du runtime n'a pas de délai dans son API :
comme l'appel de présentation sous Wayland (§3.13), elle est **non bornée, comptée et dite**, sur ce
seul fil, sans arrêter un fil de l'image. La reprojection est celle du runtime ; la nôtre reste
**rotation seule** (T-XR-5). Le regard et les mains ne passent jamais par le journal ni par une
réplique sans accord explicite (T-XR-6 : un filtre de genre dans les enregistrements d'entrée, test
`gaze_and_hands_never_logged`). La latence publiée va de la pose prédite à la soumission, jamais
« du mouvement au photon » (T-XR-7).

**OpenXR.** **Décidé** (question 8 (a) du §13.4, DEC-251) et **écrit par `010-carte-graphique/001-gpu-sommaire-et-validation.md`** (`002-boucle-d-image` A7,
§3.20 « la session d'un casque », F33) : la création de la session, sa liaison graphique et les
chaînes d'images du runtime vivent dans les crates-frontière de Vulkan et de Direct3D 12 de
`010-carte-graphique/001-gpu-sommaire-et-validation.md`, avec leurs lignes d'audit ; `t3dd_openxr_bridge` ne garde que **le chargeur, l'instance
et l'attente d'image** (FX1, FX2, FX4) ; FX3 et FX5, PX2, PX3 et PX5 sont passées à `010-carte-graphique/001-gpu-sommaire-et-validation.md` (§10).
Le déroulé, sur `t3dd-xr-frame` :

1. FX1 charge le chargeur ; FX2 crée l'instance d'OpenXR 1.1 avec l'extension de liaison de la
   carte : sous Vulkan, `XR_KHR_vulkan_enable` quand le runtime l'offre, sinon
   `XR_KHR_vulkan_enable2` (la première laisse la frontière Vulkan créer seule son instance et son
   appareil, sans appel non sûr de plus) ; sous Direct3D 12, `XR_KHR_D3D12_enable`. L'instance se
   prête (`&openxr::Instance`), avec l'identifiant du système.
2. `t3dd_xr` lit les exigences du runtime par des appels sûrs de la crate et les passe à
   `t3dd_gpu` en simples valeurs (`DeviceOptions::runtime`, `RuntimeConstraints` : noms
   d'extensions, bornes de version, adaptateur imposé) ; sous Vulkan, l'adaptateur que le runtime
   impose se lit par `t3dd_gpu_vulkan::xr_adapter`. Si l'appareil ouvert ne les tient pas,
   l'allumage du module `xr` **rouvre une fois** le module `gpu` (le chemin de la réouverture,
   `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21 ; une coupure de l'image comme une réouverture, dite par son événement).
3. `create_xr_session` **de la réalisation de l'appareil ouvert** (`t3dd_gpu_vulkan` ou
   `t3dd_gpu_d3d12`, sous leur option `xr` ; `t3dd_gpu` ne nomme aucun type d'OpenXR) rend
   `XrSessionParts` : `session`, l'enveloppe `XrSession` (commencer et finir la session, demander
   la sortie, jeux d'actions, espaces, vues situées ; aucune création de chaîne d'images) ;
   `waiter`, l'attente d'image telle quelle (`openxr::FrameWaiter`) ; `frames`, le flot d'images
   derrière le jeton de soumission de la file principale (`XrFrameGate::begin`,
   `end(display_time, views, blend)`, qui construit les couches de projection dans la frontière :
   ce design ne donne que la pose, le champ et le rectangle de chaque vue) ; `surface`, la surface
   du runtime.
4. L'attente d'image passe à FX4, qui ne reçoit plus le flot de la crate : **le début et la fin
   d'une image sont appelés par `t3dd_xr` sur `XrFrameGate`**, parce qu'une crate-frontière
   n'emploie aucune crate du moteur (§10, « Règles de la frontière ») ; les vues se situent par
   l'enveloppe ; les modes de mélange se lisent sur l'instance (FX4).

**Le verrou, carte par carte** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20, point 6) : tant que la liste des lignes d'audit
que la frontière **de la carte ouverte** engage et qui ne sont pas lues pour son API n'est pas vide
(Vulkan : P113, P196, P197, P199, et P202, P203 pour la seule voie `XR_KHR_vulkan_enable2` ;
Direct3D 12 : P113, P196, P197, P200, P201), `xr_adapter` et `create_xr_session` refusent par
`gpu.path_blocked { capability: "xr_session", reason }` avant de toucher à leurs arguments, et
`xr.session.create` rend ce refus tel quel (§9) ; une carte ne s'ouvre jamais par la lecture d'une
autre. **L'ordre de destruction** (PX6, tenu par la possession) : la surface du runtime d'abord (ses
images sortent de la table à leur époque, puis ses chaînes sont détruites) ; puis l'enveloppe, le
flot et l'attente, dans n'importe quel ordre : la dernière copie de la session détruit la session
native, et la session de la crate tient son instance (`SessionInner`, lu par `010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; l'instance
tient son chargeur et ne le lâche qu'après l'instance native (X2). Aucun ordre n'est donc à tenir à
la main entre `t3dd_openxr_bridge` et `010-carte-graphique/001-gpu-sommaire-et-validation.md`.

**La reprise après `gpu.queue_busy`** (retouches de l'ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive) de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, §3.20 point 4).
`XrFrameGate::begin` et `end`, et `acquire` et `present` d'une surface de runtime, prennent le jeton
de soumission de la file principale comme une soumission ; tenu, l'appel est refusé par
`gpu.queue_busy` sans rien faire. Le jeton n'est tenu que le temps de l'appel natif d'une
soumission, sans aucune attente dedans (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, invariant 6). `t3dd-xr-frame` **cède son tour**
(`std::thread::yield_now`, sans sommeil ni verrou) et refait l'appel, jusqu'à une **borne** :
l'échéance que le runtime a donnée pour l'image, moins une marge de
`xr.busy_retry_margin_permille` millièmes de la période d'affichage du runtime (sous OpenXR :
l'heure d'affichage prédite et la période prédite, rendues par l'attente ; sous visionOS : l'échéance
de rendu de l'image et l'écart entre ses deux dernières heures de présentation prédites, rendus par
la boucle de la couche, si `010-carte-graphique/001-gpu-sommaire-et-validation.md` y fait refuser un appel par `gpu.queue_busy`). La borne passée,
l'image du casque est **perdue et comptée** (`LostReason::RuntimeQueueBusy`, §4) ; ce que le runtime
fait d'une image commencée et non finie est la règle de la boucle, non relue (PX4). Comptes, dans
`xr.status` : `busy_retries` (appels refaits), `busy_lost` (images perdues à la borne), la plus longue
suite de reprises d'une image. **Coût** : rien sur le chemin d'une soumission, rien pour un jeu sans
casque ; une reprise coûte un `yield_now` et l'échange atomique du jeton ; aucun cœur n'est pris
au-delà de la borne. Le défaut de la marge attend une mesure sur un casque (TM-P5, §13.2).

**Le casque d'Apple** (visionOS ; macOS 26 pour le rendu d'un Mac vers un casque ; T-XR-2,
DEC-184). visionOS n'a pas d'OpenXR : un espace immersif s'y dessine par les services de composition
d'Apple. Leurs textures et la boucle d'une image sont **dans la frontière Metal de `010-carte-graphique/001-gpu-sommaire-et-validation.md`** (F34 :
`compositor_adapter`, `create_compositor_session`, `CompositorFrameGate`, la surface de la couche ;
lot `metal-pont-xr`, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20 point 7), pas dans une crate-frontière de ce design. Ce que ce
design en écrit :

1. **La scène et la couche.** La couche n'est donnée à une application que par une scène SwiftUI,
   contenu d'un espace immersif (C1) ; UIKit a un rôle de scène pour un espace immersif, sans moyen
   écrit d'en tirer la couche (C2), et l'essai rapporté échoue (C3). **Comment une application
   écrite en Rust reçoit la couche n'est pas établi** : ce design n'invente pas la voie. Ce qu'il
   fixe, quelle qu'elle soit : la couche reçue passe tout droit à la frontière Metal, qui l'enveloppe
   et la tient (`CompositorRenderer`, P204 de `010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; aucune crate de ce design ne tient son
   pointeur ni ne le passe comme une simple valeur (la voie (a) que DEC-251 a écartée pour la
   carte) ; `t3dd_xr` demande la couche reçue à `t3dd_gpu_metal` par un appel sûr qui la rend
   enveloppée, ou rien (demande à `010-carte-graphique/001-gpu-sommaire-et-validation.md`, §13.6). D'ici là, ce chemin est **bloqué par son nom** :
   sous visionOS, `xr.session.create` rend `xr.blocked { reason: "compositor_layer_not_received" }`.
   Écart au §13.1.
2. **Le fil de la boucle.** `CompositorFrameGate` n'est ni `Send` ni `Sync` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` P205) :
   `compositor_adapter` puis l'ouverture de l'appareil sous l'adaptateur imposé
   (`RuntimeConstraints`), puis `create_compositor_session`, se font sur `t3dd-xr-frame`, où vivent
   ensuite la boucle et la surface de la couche, un appel à la fois, comme pour OpenXR. La boucle,
   dans l'ordre que tient `CompositorFrameGate` : prendre l'image suivante ; prévoir ses heures ;
   attendre l'heure optimale de lecture de l'entrée (l'attente de ce fil, `park_timeout` jusqu'à
   l'heure lue ; la base de temps des heures de la couche contre l'horloge monotone du moteur n'est
   pas lue, lot `xr-L2`) ; lire la pose et les vues ; mettre l'image à jour ; commencer la
   soumission ; acquérir (les textures inscrites dans la table) ; réveiller le conducteur ; recevoir
   « image soumise » ; présenter (encodé par la frontière) ; finir la soumission. **L'état de la
   couche** (en pause, en marche, invalidée, C2) : en pause, le fil attend qu'elle reparte, et
   `xr.status` le dit ; invalidée, la session finit comme à `xr.session.destroy`.
3. **Les heures et les vues, de simples valeurs.** L'heure de présentation prédite fait la source
   d'horloge `XrRuntime` de `002-boucle-d-image/001-frame-sommaire-et-validation.md`, comme l'heure d'affichage prédite d'OpenXR ; l'échéance de
   rendu borne la reprise ; les vues (transformation, tangentes, rectangle de chaque vue) arrivent
   en nombres, et la caméra s'en sert par le chemin `submit` (§3.11). **La pose de l'appareil** :
   Apple la veut posée sur l'image comme un objet d'ARKit, prédit pour l'heure de présentation (C2) ;
   cet objet ne quitte pas la frontière Metal, qui le prend d'ARKit et le pose sur l'image, et ce
   design n'en reçoit que la pose en nombres (demande à `010-carte-graphique/001-gpu-sommaire-et-validation.md`, §13.6). Les mains et le regard
   sous visionOS ne sont pas écrits par cet amendement (ARKit, avec l'accord de la personne ; non
   lus) : T-XR-6 s'y appliquera tel quel.
4. **Le lot** : `xr-L2` (§14), après `xr-L1` et `metal-pont-xr`.

**Le regard** (T-XR-4) arrive comme un genre d'enregistrement d'entrée, filtré du journal
(T-XR-6) ; la fovéation qu'il piloterait est à P3, et la fovéation pilotée par le regard n'est pas
écrite avant le conseil sur les brevets (T-NON-21). **Le mélange avec les caméras du casque**
(T-XR-9, NICE) : le mode de mélange de l'environnement que le runtime annonce (opaque, additif, par
transparence) se lit et se choisit par `xr.blend_mode` ; bloqué sans casque, comme le reste.

### 3.18 Réglages système d'accessibilité, zones sûres, curseur (T-UI-7, T-UI-9)

Le module `window` est **l'auteur des faits d'accessibilité de la plateforme que `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
définit déjà** (§3.4, table par plateforme §3.19) : `platform.a11y.text_scale`,
`platform.a11y.high_contrast`, `platform.a11y.reduce_motion`, `platform.a11y.captions`, dont les
réglages `ui_access.*` de P3b tirent leurs valeurs de départ. Il n'en crée pas d'autre famille ;
il demande **un seul fait de plus** dans cette famille, `platform.a11y.screen_reader` (un lecteur
d'écran est actif), à `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§13.6). Chacun est **absent avec sa raison** là où il n'est
pas lu (table des chemins, ligne `[accessibility]`) ; il se relit **sur l'avis du système** là où
il en donne un (Windows : `WM_SETTINGCHANGE` de la fenêtre cachée de la frontière ; macOS : la
notification des options d'affichage de l'accessibilité, par la frontière d'Apple), sinon au
retour du focus, jamais sur un minuteur. La zone sûre d'une fenêtre (encoche, coins arrondis,
bords d'un téléviseur) se lit par `window.get`, par le chemin natif de la ligne `[safe_area]`
(lot `fenetre-L2`) ; d'ici là, absente avec sa raison. Le curseur est celui du système (aucun
curseur dessiné par le moteur, donc aucune image de retard sur le curseur) : visible, caché,
confiné, verrouillé, et sa forme, par `window.set`.

### 3.19 Sans fenêtre

Un hôte sans fenêtre (`window` absent ou éteint) garde le conducteur sur le fil principal ; le
module `input` sert l'injection et le rejeu, et les manettes **seulement si leur chemin est nommé**
(`input.gamepad.path` à `native`, `xinput` ou `gilrs`) : sans fenêtre, `auto` vaut `off`, rien n'est
chargé (ni GameInput, ni gilrs, ni fil des entrées brutes), ce qui est le cas d'un serveur dédié ;
un outil sans fenêtre qui veut les manettes nomme leur chemin, et sous Windows le fil
`t3dd-input-raw` est alors lancé pour elles seules (§3.6 ; l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 17) ; le module `present` sert les surfaces hors
écran de `010-carte-graphique/001-gpu-sommaire-et-validation.md` à `frame.output.rate_hz`, par le minuteur de son fil de présentation (aucun
signal d'écran). **Ce minuteur est le signal de cet étage** : il suit le même protocole du repos
que la fenêtre (§3.12 : `running`, `dated`, `paused`), le fil de présentation réveille le conducteur
à chaque image due, et `PresentStage::next_due` y vaut `None` comme ailleurs ; **cet étage n'est donc
pas un étage « à cadence propre qui suit `next_due` »** au sens de `002-boucle-d-image` A22.10
(a) (3), qui ne vaut que pour un étage sans fil de présentation, comme l'étage d'essai de P1 ; une
demande datée au repos y est servie par le minuteur en `dated`, à son heure (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 23).
Les marqueurs s'y écrivent de même (heure d'affichage : celle de la fin GPU,
dite estimée). C'est ainsi que `examples/p2-fenetre` se lance sans fenêtre (§12).

### 3.20 L'interface qu'une console remplit (DEC-148 point 4)

winit est **une** réalisation, pas le contrat. La boucle, les fenêtres, les écrans et les
producteurs d'entrées passent par quatre traits objets, appelés à des frontières froides (D14 :
aucun générique public entre crates), comme `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.23 le fait pour la carte graphique :

| Trait | Appelé | Ce qu'il fait | Réalisé par |
|-------|--------|---------------|-------------|
| `WindowBackend` | une fois, au démarrage, sur le fil principal ; puis par la boucle qu'il fait tourner | faire tourner la boucle du système jusqu'à l'arrêt ; créer, régler, détruire une fenêtre native à la demande ; donner ses poignées (`raw-window-handle`) ; réveiller la boucle | winit (toutes les plateformes de bureau et mobiles) ; le kit d'une console, dans le dépôt du constructeur |
| `DisplaySource` | à chaque relecture (§3.8) | écrire la liste des écrans dans un tableau réservé ; dire s'il donne un avis de changement | winit, complété par la frontière de Windows et `NSScreen` ; le kit |
| `InputProducer` | une fois, à l'allumage d'`input`, puis sur son fil | écrire des enregistrements de 64 octets dans **son** anneau et avancer la case de ses appareils (§3.9), jusqu'à son jeton d'arrêt | winit (dans `WindowBackend`), gilrs, les entrées brutes avec GameInput (et XInput en repli) sous Windows, GameController ; le kit (GameInput sous Xbox, l'interface d'entrée du kit ailleurs) |
| `TimingSource` | sur le fil de présentation (§4) | le signal de l'écran, borné ; la pause | chaque chemin de la ligne `[clock]` ; le kit |

Tout le reste (la table des fenêtres et son cycle de vie, les anneaux, la frontière, la carte
d'entrées, le rythme, les marqueurs, les commandes, les réglages) est **commun** et n'est jamais
réécrit par une réalisation. Un dépôt de console fournit ses quatre réalisations, sous sa
licence, et se branche sans changer le moteur. Pour le prouver juste, `t3dd_platform::conformance`
et `t3dd_input::conformance` sont des jeux d'essais que toute réalisation joue (derrière une
option que seuls les essais activent, absente d'un jeu livré, DEC-101) : une boucle d'essai qui
crée, règle et détruit des fenêtres dans l'ordre des surfaces, des écrans qui changent, un
producteur qui remplit et déborde son anneau. winit et la source de rythme d'essai les jouent en
CI.

