# presentation — 13.6 Ce que ce design demande aux autres designs
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

### 13.6 Ce que ce design demande aux autres designs

**`010-carte-graphique/001-gpu-sommaire-et-validation.md`** (`VALIDÉ`, DEC-241). **Les dix demandes du premier brouillon sont traitées** : les
neuf premières sont acceptées par son ancien texte `001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4` (archive) (lignes 10 à 18 : `GpuSurface` est `Send` et
les appels de la couche d'Apple prennent `MainThreadToken` ; le lien d'affichage et son puits ;
DXGI ; Vulkan ; `present` à une heure et son ticket ; F31 étendue, sommeil refusé sur un worker ;
la réécriture avant la soumission et la boîte aux lettres ; `CommandTape` est `Send` ; les
`DisplayKey` des adaptateurs) ; la dixième (les poignées natives pour OpenXR), **rendue au
mainteneur** (ligne 19), est tranchée par la question 8 (a) du §13.4 (DEC-251) : ci-dessous.
**L'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive)** ne demande à ce design que de faire tourner l'essai de la vue fille sur la vue
de winit (son §13.2) : c'est `metal_child_view_hosts_the_layer_on_winit_view`, au lot
`presentation-L1`, fichier `crates/t3dd_present/tests/winit_child_view.rs` (§14). **L'ancien texte `003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre` (archive)** (2026-11-28, DEC-247) **tient la dernière demande de ce design** : régler le
lien d'affichage sans prêter la surface (`GpuSurface::display_link` rend un `DisplayLinkControl`,
avec `set_paused`, `set_latency`, `set_rate_range`, sur le fil principal ; codes
`gpu.surface.link_ended` et `gpu.surface.link_out_of_bounds` ; constante `APPLE_LINK_LATENCY_FRAMES`),
écrite au §3.6 et au §3.12. Il demande en retour à ce design de régler le lien par ce contrôle et
de détruire la surface d'une fenêtre sur le fil principal (§3.6, table « Qui crée, recrée et détruit
la surface ») : c'est fait. **L'ancien texte `004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image` (archive)** (2026-11-28, DEC-248, commit `5ea76bcc`) tient les
deux demandes que la troisième conformité de ce design a trouvées : (ligne 1) le lien **réveille le
fil de présentation** à chaque mise à jour, par un `DisplayLinkSink { wake: std::thread::Thread }`
donné à `display_link`, et ce fil lit l'image et ses deux heures par `GpuSurface::link_update()`
(`LinkUpdate`), sous l'entrelacement écrit par `010-carte-graphique/001-gpu-sommaire-et-validation.md` et tenu ici (§3.6) ; (ligne 2) **aucune
présentation à une heure tant qu'un lien sert la surface**, gardée par la frontière (`present`
refuse avant l'appel natif, `gpu.surface.target_time_with_link`, l'image tenue ; P158 ; source A6),
et ce que ce design fait d'un refus (§3.13). Leurs lots : la seconde partie de `metal-pont-L1`
(le délégué, `link_update`, le refus), `gpu-L4` (les types publics), `metal-L1` (le branchement) ;
dépendances fermes de `presentation-L2` (§14), qui seul pose le lien (`display_link` et son
puits ; `presentation-L1` n'en pose aucun). Ce que ce texte suppose du lien, de son réveil, de ses
heures, de ses réglages, de l'heure visée et de la destruction de la surface est écrit dans `010-carte-graphique/001-gpu-sommaire-et-validation.md`
sous ces noms. **Tenue autrement par `010-carte-graphique/001-gpu-sommaire-et-validation.md`, l'ancien texte `005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface` (archive), ligne 6 (P194)** : l'arrêt de `gpu` n'attend pas les surfaces ; le cœur natif de l'appareil est possédé ensemble par l'appareil et ses surfaces vivantes ; après F3, la fin d'une surface rend directement si l'attente a été atteinte, sinon tout est gardé ; rien ne change après une perte. L'ancien texte `005-le-contrat-des-modules-repris` (archive) demande en retour à ce design (ligne 13) le cas « garde des images présentées contre sans garde » sous Metal dans `bench/pacing` : il est au §12, lot `bancs-L1`. **La demande née de la réponse 8** (DEC-251, l'ancien texte `001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4` (archive)) **est servie par l'ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive) de
`010-carte-graphique/001-gpu-sommaire-et-validation.md`** (commit `235df3ed`) et ses retouches (commits `15d7e818`, `e458f819`) : la session d'un
casque dans ses frontières de Vulkan et de Direct3D 12 (F33, `create_xr_session` et `xr_adapter` de
la réalisation, sous l'option Cargo `xr` que seule `t3dd_xr` active), `XrSessionParts` (l'enveloppe
`XrSession`, l'attente `openxr::FrameWaiter`, le flot `XrFrameGate`, la surface du runtime),
l'ordre de destruction, le verrou carte par carte (`xr_audit_gate`, `gpu.path_blocked { capability:
"xr_session" }`), l'essai `xr_session_refused_until_audited` ; et, par analogie, le casque d'Apple
dans sa frontière Metal (F34, `CompositorFrameGate`, lot `metal-pont-xr`). Ce design les prend sous
ces noms (l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive) : §3.6, §3.17, §9, §10, §14), et répond à ce que `010-carte-graphique/001-gpu-sommaire-et-validation.md` lui demande en
retour : la marge de la reprise est `xr.busy_retry_margin_permille`, ses comptes sont dans
`xr.status` et `LostReason::RuntimeQueueBusy` ; `create_xr_session` est appelée sur `t3dd-xr-frame` ;
le chemin visionOS est au §3.17. **Trois demandes neuves de l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive)**, textes proposés dans
le compte rendu de l'architecte, à verser par l'agent qui conduit (DEC-233) :
1. **précision** : FX4 de `t3dd_openxr_bridge` garde l'attente d'image et ne reçoit plus le flot,
   mais **n'appelle pas `XrFrameGate`** : une crate-frontière n'emploie aucune crate du moteur
   (§10) ; c'est `t3dd_xr` qui commence et finit l'image sur `XrFrameGate` (le §13.6 de `010-carte-graphique/001-gpu-sommaire-et-validation.md`
   écrit « FX4 … appelle `XrFrameGate` ») ;
2. **la couche reçue** (F34, P204) : la couche que donne la scène (§3.17) va tout droit à la
   frontière Metal, qui l'enveloppe et la tient (`CompositorRenderer`) ; aucune crate de ce design
   ne tient son pointeur ; `t3dd_gpu_metal`, sous son option `xr`, offre un appel sûr qui rend la
   couche reçue enveloppée, ou rien ; le point d'entrée qui la reçoit est dans `t3dd_metal_bridge`
   et sa forme suit la voie que le mainteneur retiendra pour la scène (non établie, §13.1) ; ce
   qu'il faut pour passer la couche du fil principal, où la scène la donne, à `t3dd-xr-frame`, est
   une ligne d'audit de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ;
3. **la pose de l'appareil sous visionOS** : Apple la veut posée sur chaque image comme un objet
   d'ARKit prédit pour l'heure de présentation (C2) ; cet objet reste dans la frontière Metal, qui
   le prend d'ARKit et le pose sur l'image par `CompositorFrameGate`, et rend à ce design la pose
   en nombres avec les vues ; ses lignes d'audit et la liaison d'ARKit sont à `010-carte-graphique/001-gpu-sommaire-et-validation.md`, au lot
   `metal-pont-xr`.

**`002-boucle-d-image/001-frame-sommaire-et-validation.md`** (`VALIDÉ` ; amendements demandés, à faire par l'agent qui conduit, DEC-233) :

1. **Un point d'accroche au tout début du nœud 1**, avant l'étape (a′) : `BoundarySampler::sample`,
   appelé pour la seule piste des entrées, absent sans le module `input` (un test de pointeur nul),
   qui écrit les actions du pas par le puits typé demandé à `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; et, dans `t3dd_frame`,
   les types `InputSinceBoundary` et `LateInputValue` du §4 (`t3dd_frame` est en couche 1 et ne peut
   pas nommer un type de `t3dd_input` ; une valeur tardive est nommée par le `CommandId` de
   `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, aucun identifiant de plus). **Lot qui le code** : `frame-accroche-entrees`
   (`docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`, demandes 1, 2 et 4 de ce paragraphe), un lot de `002-boucle-d-image/001-frame-sommaire-et-validation.md` en P2, après
   la validation de ce design et la porte de P1 ; avant `frame-presentation-tardive`, `entrees-L2`
   et les lots de ce design qui lisent les entrées tardives (§14).
2. **Un marqueur de plus**, `PacingMarker::InputSample`, posé par l'échantillonneur (T-LAT-13 : les
   outils des fabricants le demandent) ; codé par le même lot, `frame-accroche-entrees`.
3. Aligner le nom du banc de C-7 sur le brief : `bench/latence`.
4. **Écrire au §3.5 le choix de ce design**, que `002-boucle-d-image/001-frame-sommaire-et-validation.md` laissait ouvert : le conducteur passe sur
   un fil dédié dès que le module `window` est présent, et reste sur le fil principal sans lui ; sans
   cette ligne, `002-boucle-d-image/001-frame-sommaire-et-validation.md` resterait faux sur un hôte avec fenêtre.
5. **La route de la demande d'image du système** (§3.12) : **tenue** par l'ancien texte `013-le-balayage-de-la-colonne-destructrice-du-9` (archive) de
   `002-boucle-d-image/005-scene-immobile-et-latence.md` A13.91 (`ImageRequests`, `ImageRequestHandle::request(stage: OutputId)` et
   `request_all()`, `FrameConductor::image_requests`, `OutputStage::system_image_requested`, au plus
   une image par étage entre deux images, une lecture atomique par cycle), lot `frame-demande-image`,
   fusionné avant `gpu-L3` et avant `presentation-L1`. Ce design l'emploie sous ces noms.
6. **`LatePresentation`** ne sert pas « tel quel » : `002-boucle-d-image` A13.95 (f), le sort
   de `frame-L4` et le fait écrire **en P2**, avec `InputSinceBoundary`, par le lot
   `frame-presentation-tardive` (`crates/t3dd_frame/src/publish/**`), qui attend
   `frame-accroche-entrees` ; ce design le prend sous la signature de `002-boucle-d-image/001-frame-sommaire-et-validation.md` §4
   (`present(&self, last, inputs: &InputSinceBoundary, target_display)`), sans rien y ajouter, et
   ses lots qui le lisent (`exemple-L2`, `presentation-L4`) en dépendent (§14).
7. Rien d'autre : `PresentationClock` sert tel quel ; `OutputStage` sert tel qu'il est codé
   (l'ancien texte `008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite` (archive) et l'ancien texte `009-la-reponse-du-mainteneur-au-controle-des-specs` (archive)), plus `system_image_requested` (point 5). Le texte des points 1 à 4 reste à
   écrire à `002-boucle-d-image/001-frame-sommaire-et-validation.md` par l'agent qui conduit (`002-table-des-lots.md` : « leur texte entre à `002-boucle-d-image/001-frame-sommaire-et-validation.md` par
   un amendement à la validation de `011-presentation-sommaire-et-validation.md` »).

**`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`** (`VALIDÉ`) : **un puits typé des actions de jeu** (`PlayActionSink`, §4) que le
nœud 1 tend à l'échantillonneur : chaque action est une commande `play = input` déjà déclarée, avec
l'un des quatre genres de valeur d'entrée (`InputPress`, `InputScalar`, `InputPlanar`,
`InputMotion`) ; l'estampille est posée comme à la porte (joueur de la source, source de
l'appareil, numéro par source, origine `local`, pas courant) ; les contrôles de l'étape (a′)
s'appliquent tels quels ; aucune lecture de JSON. Le défaut de `command.play.max_per_tick` doit
couvrir les fronts d'un pas (à relire avec ce design : un appui et une relâche par élément et par
pas, par joueur, plus les gestes à durée échus). Le catalogue des commandes `play = input`, gelé au
démarrage, se lit par le module `input` (`input.command.list`, `input.map.max_commands`).

**`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (`VALIDÉ`) : (1) **la remise du fil principal** : quand le module `window` est présent,
la façade crée le conducteur sur un fil dédié et donne le fil principal à `WindowPump::run` ; sans
lui, rien ne change ; **qui la code** : l'amendement est écrit par l'agent qui conduit (DEC-233),
puis codé dans `t3dd_engine` par `core-L7b` (« le reste de la façade », qui crée le conducteur et
son attache) s'il n'est pas encore fusionné quand l'amendement l'est, sinon par un lot de P2 que
l'agent qui conduit ajoute à `002-table-des-lots.md` (nom proposé : `facade-fil-principal`) ; c'est une
étape du chemin du premier résultat visible (§14) ; (2) **un type commun `DisplayKey`** dans
`t3dd_base` ; (3) la table des modules (§3.2) nomme `window`, `input`, `present` sur les lignes
existantes, et ajoute `vendor_latency` **pris par défaut pour l'hôte « jeu »** (question 2 (a), DEC-251 : sa ligne passe de la table des modules au choix à celle des modules pris par défaut) ; `xr` reste dans la table des modules au choix (éteint, DEC-182) ; (4) **dans
l'amendement « réouverture en cascade »** que `010-carte-graphique/001-gpu-sommaire-et-validation.md` demande déjà (son §13.6, avant `gpu-L8`), et
que l'agent qui conduit écrira, ce que ce design en attend : **le fil** : ses arrêts et ses
allumages tournent au nœud S3 du lot de service, sur les workers de frame, comme tout `stop` et tout
`install` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l. 1100-1116, l. 2572), posés par la commande interne du module `gpu` depuis son
fil de veille et appliqués à la frontière ; **jamais sur le fil principal** ni sur le fil de veille ;
**sans attente** : chaque étape tient dans la part de S3 (l. 1133-1136), `present` rend la main sans
attendre ses surfaces (§3.7), et la seule attente permise reste celle de F3, bornée par
`gpu.device.close_wait_ms`, qui ne joue pas après une perte ; **l'ordre** : les arrêts dans l'ordre
inverse du tri (`present`, `vendor_latency` et `xr` avant `gpu`), puis les allumages dans l'ordre du
tri (`gpu` d'abord, puis `present` et ceux qui le requièrent) ; `window` et `input`, qui ne requièrent
pas `gpu`, ne s'arrêtent pas ; une étape qui atteint la part de S3 reprend au service suivant, comme
`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` le fait déjà (l. 3328) ; un événement par étape. Lot : celui qui code l'amendement, avant
`gpu-L8` et donc avant l'essai `device_loss_keeps_windows_and_recreates_surfaces` (`presentation-L2`).

**`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** (`VALIDÉ`) : les faits `display.count`, `display.max_refresh_hz`,
`display.any_hdr`, `display.any_variable_refresh` (la famille `display.*` est déjà nommée au
§3.6) ; le module `window` est l'auteur des faits `platform.a11y.*` que `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` définit déjà
(§3.4, §3.19) ; **un seul fait de plus** dans cette famille, `platform.a11y.screen_reader` (un
lecteur d'écran est actif). Les lignes et profils propres à un joueur sont des listes bornées de
textes de portée `user` (`SettingList<SettingText>`), adressées par profil, un type que
`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` admet déjà : rien d'autre n'est demandé. **Le lien d'un profil à un joueur** est au
module des joueurs de P7 (« par le module qui les crée (P2, P7) », `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.4) : la ligne
est à porter dans le brief de P7 par l'agent qui conduit ; d'ici là, la règle du joueur seul du
§3.10.

**`docs/regles/05-criteres-chiffres.md`** (réponse 3, DEC-251) : la ligne de C-7 prend son seuil,
médiane au plus 1,5 T et p99 au plus 2,5 T (T la période de l'écran), dans les conditions du §12 ;
le texte proposé est dans le compte rendu de l'architecte, à verser par l'agent qui conduit.

**Les designs qui ne sont pas encore écrits.** Une demande à un design qui n'existe pas encore
n'est gardée nulle part d'elle-même : chacune ci-dessous est **à porter par l'agent qui conduit**
dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md` (rubrique « Reste à écrire par l'agent qui conduit »), pour P2, ou dans
le brief du chantier du design (`docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/002-chantier-premier-editeur.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/003-chantier-image-complete.md`), avant que ce design
s'écrive ; le compte rendu de l'architecte les lui remet, ligne par ligne.

| Design | Chantier | Ce qui lui est demandé | Qui le porte jusque-là |
|--------|----------|------------------------|------------------------|
| `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` | P2 | nommer le bloc de la caméra **par son adresse** dans l'anneau d'envoi, jamais par une copie faite à l'enregistrement (§3.11, chemin `submit`, le défaut du verrou de la caméra) ; poser dans le graphe de l'image le nœud du verrou juste avant `SubmitTask` et le nœud de l'avis juste après ; la marge de bord de la reprojection agrandit l'image rendue ; en retour, ce que le graphe de rendu demande à la présentation est P1.1 à P1.20 ([partie 024](024-presentation-api-publique.md)) | une ligne de `002-table-des-lots.md`, avant le premier lot de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` |
| `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | P2 | lire la caméra par cette adresse, dans toute passe qui la lit | idem, avant le premier lot de `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` |
| `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | P2 | compiler au chargement les variantes de la passe finale (une par profil de sortie) et le noyau du verrou par la carte graphique (C-3) | idem |
| `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` | P3c | remplir le contrat de la passe finale (§3.13) | le brief de P3c |
| le design de l'export et de l'empaquetage Windows (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) | P8 | **selon la réponse à la question 9 du §13.4 (DEC-273, 2026-11-30 : livrer les deux fichiers)** : poser `GameInputRedist.dll` et `GameInputRawInputProxy.exe` de l'architecture du jeu à côté de son exécutable (jamais ceux d'une autre architecture, GI4), avec **la licence de Microsoft jointe** dans le dossier livré ; **un réglage du projet de l'export qui dit si les deux fichiers sont livrés, défaut « livrés »** (le retirer fait servir le repli sur les machines sans le redistribuable, §13.1, et l'export le redit) ; **prévenir l'auteur du jeu** : à chaque export Windows qui livre les fichiers, le résultat de la commande d'export (terminal, MCP, UTCP) et le panneau d'export de l'éditeur portent un avis nommé, qui dit que deux fichiers de Microsoft sont joints sous la licence de Microsoft, ce qu'elle demande à la licence du jeu (une protection de ces fichiers au moins égale, ni démontage ni diffusion seuls, la garantie due à Microsoft, ni ses marques), que ces fichiers peuvent envoyer des données d'usage à Microsoft, et comment les retirer (le réglage) ; la page du manuel d'export (en anglais, `docs/help/`) dit la même chose et renvoie au texte de la licence ; la page `docs/manual/gamepads.md` d'`entrees-gameinput` le dit déjà pour P2 (ci-dessous) ; le moteur, lui, tient sans rien supposer : il prend ce qu'il trouve sur la machine (§3.9) ; la version du paquet épinglée et son empreinte | ce design (§10, ligne du moteur d'exécution de GameInput) et DEC-273 |
| le plan (`docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`, règles de lancement) et `010-carte-graphique/001-gpu-sommaire-et-validation.md` (lots `d3d12-*`) (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 29) | P2 | **la règle de fusion du code propre à Windows**, que ce design n'écrit que pour ses lots (§13.1, ligne « DEC-142 (3) pour le code de Windows ») : tant que le Mac ne compile pas ce code, il fusionne après sa relecture, sa conformité et les contrôles du Mac, et la CI de Windows le compile à la porte ; le rapport dit que DEC-142 (3) n'est pas tenue pour lui jusque-là ; et, pour les crates qui tirent l'allocateur, ce que demande leur compilation pour Windows sur le Mac (un compilateur C et le kit de Windows, ou une option de l'allocateur par cible, sur le modèle d'`alloc-option-par-cible`) | l'agent qui conduit (le plan) ; l'architecte de `010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| la spec des mécaniques de jeu (à écrire) | P7 | créer le profil d'un joueur et le lier à lui (`setting.user.create` et le lien que `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.4 confie « au module qui les crée ») ; d'ici là, la règle du joueur seul du §3.10 | le brief de P7 (`docs/specs/P7-code-de-jeu/000-presentation-du-chantier/001-chantier-code-de-jeu.md`) |
| `016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` | P3b | le presse-papiers ; l'allumage de la saisie de texte par champ ; la lecture des faits `platform.a11y.*` et de la zone sûre ; **l'écran de calibration du blanc de papier** (DEC-158, T-LAT-12), qui écrit `present.hdr.paper_white_nits` ; le menu de remappage (sur `input.command.list`, `input.row.*`, `input.shape.set`, `input.element.wait`) ; **trois lots écrits ici et sans lot en P2** : le stylet, la saisie de texte sous iOS et Android, l'accessibilité sous Linux et Android (table des chemins, §13.1) | le brief de P3b |

**`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`**, trois demandes de plus (l'ancien texte `008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite` (archive) points 87, 89 et 93) : (5) `BoundedQueue` : une lecture qui ne tourne jamais en attente, qui rend la valeur prête en tête, ou rien si la tête est vide ou réservée et pas encore écrite (la frontière des entrées peut sinon attendre, rarement, quand deux écrivains injectent en même temps) ; (6) `PrepareContext::offer_taken(name) -> Result<bool, EngineError>` (donné par `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 288, qui refuse un nom que le module ne déclare pas offrir ; accordé par l'ancien texte `008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite` (archive) point 108) : vrai quand un module présent déclare prendre cette offre (l'anneau de la fenêtre ne s'ouvre alors que si un module le prend) ; (7) l'hôte des modules garde entière l'erreur d'une préparation refusée, son code, son message (texte fixe et arguments) et son champ, telle que le module l'a rendue, sans la recopier en argument d'un message à lui (un argument se coupe à 47 octets), et la rend dans `module.start_failed`, le changement enregistré, `module.stopped` et `module.status`, en plus de `module.step_failed`. Lots : ceux de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` qui les donnent ; d'ici là rien ne change dans `t3dd_input`.

**`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`** : les fils se déclarent (§3.6). Une demande (l'ancien texte `008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite` (archive) point 101) : chaque raison statique d'une erreur de `t3dd_tasks` qu'un appelant met en argument de message (`ThreadSpawnFailed::reason`) tient en 47 octets, vérifié par un essai de `t3dd_tasks` (celle du fournisseur sans fil en fait 50) ; et le refus d'un travail des commandes (`job.rs`, `refusal`) écrit sa cause dans son texte fixe, selon la variante, au lieu de mettre le texte de l'erreur en argument, la règle du point 93.

