# presentation — 9. Surface de commande … Dans l'éditeur (partie 1/2)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaines `window`, `input` (réservé à ce module,
`commandes.md` §3.18.1), `present`, `vendor_latency`, `xr` : le nom de chaque module
(`commandes.md` §9.3). Classes d'effet de `commandes.md` (`observe`, `control`, `edit`, `persist`,
`destroy`, `external`, `admin`). Tous les verbes sont dans la liste fermée (`status`, `list`, `get`,
`create`, `set`, `destroy`, `reread`, `simulate`, `validate`, `reload`, `read`, `export`, `add`,
`remove`, `clear`, `wait`). Une
commande qui exige une fenêtre rend `unsupported_in_mode` dans un hôte sans fenêtre, avec la raison
(`commandes.md` §3.13). Chaque commande déclare dans son catalogue chacun des codes de refus et d'avertissement de son module que sa ligne nomme ci-dessous, les codes généraux du registre (`command.*`) étant déclarés par le registre : un agent les lit par `command.describe` (amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) point 94). **Changer le mode, le limiteur, les images en vol, le profil HDR** se fait
par `setting.set` sur les réglages ci-dessous : ce sont des commandes, et il n'y a pas de second
chemin ; `present.status` en rend la valeur **effective** et sa raison.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `window.status` | — | module (allumé, bloqué et sa raison), classe du fil principal posée et relue, nombre de fenêtres, d'écrans, voie de l'avis des écrans (avis du système, ou événements et réveil), places libres des anneaux de demandes et d'avis | `observe` | non | — |
| `window.list` | `cursor?`, `limit?` | fenêtres : identifiant, titre, taille, échelle, mode, écran, drapeaux (focus, occultée, réduite, cachée), état de la surface, nombre de porteurs | `observe` | non | — |
| `window.get` | `id` | une fenêtre : tout ce qui précède, curseur, saisie de texte, zone sûre (ou absente, avec sa raison) | `observe` | non | — |
| `window.create` | `title?`, `size_px?`, `mode?`, `display?`, `decorations?`, `ime?` | identifiant de la fenêtre, ou refus nommé (`window.table_full`, `window.no_display`, `window.system_refused`) | `control` (appliqué par le fil principal au tour suivant) | non | `window.created` |
| `window.set` | `id`, au moins un de `title`, `size_px`, `position_px`, `mode`, `cursor`, `cursor_icon`, `ime`, `decorations`, `visible`, `minimized`, `maximized`, `focus`, `attention` | valeurs appliquées (le système peut en ajuster ou en refuser : la taille rendue est celle qu'il a donnée ; une demande de focus refusée le dit, `window.focus_refused`) ; les valeurs d'avant des champs posés | `control` | **oui** (DEC-270 ; `commandes.md` amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](../../P1-coeur-du-moteur/007-commandes-et-pilotage/amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 73) : `undone_by = "window.set"` avec les valeurs d'avant, que le résultat rend (le système peut de nouveau en ajuster) | `window.resized`, `window.moved`, `window.mode_changed`, `window.visibility_changed`, `window.focus_changed` |
| `window.destroy` | `id` | détruite (la surface d'abord) ; son titre, sa taille, son mode, son écran et ses drapeaux | `control` (aucune donnée gardée n'est perdue) | **oui** : `undone_by = result` : `window.create` avec ce que le résultat rend, une fenêtre équivalente sous un identifiant neuf | `window.destroyed` |
| `window.display.list` | — | écrans : clé, nom, position, taille, échelle, cadence nominale (rationnelle), plage variable, capacités HDR, carte graphique | `observe` | non | — |
| `window.display.get` | `key` | un écran, et ses modes vidéo | `observe` | non | — |
| `window.display.reread` | — | écrans ajoutés, retirés, changés | `control` | non | `window.display.added`, `window.display.removed`, `window.display.changed` |
| `input.status` | — | producteurs (état, nom du chemin d'un kit, places libres, débordements, source d'heure, heures refusées, heures relevées, événements refusés pour leur appareil ou leur élément, doigts au-delà des places ; pour la file d'injection : la porte ouverte, ses places libres, les injections acceptées, les événements que la file pleine n'a pas pris, les heures relevées par la frontière, et la source d'heure `command`, amendement 8 point 80), échantillonneur (piste, dernier pas, enregistrements par pas : p50 et p99), carte (chargée, version, refus), chemins pris (souris, manettes, heure) | `observe` | non | — |
| `input.device.list` | `kind?` | appareils : identifiant, genre, nom, chemin (winit, entrées brutes, GameInput, gilrs, XInput, GameController, injection), état, joueur et source liés | `observe` | non | — |
| `input.device.get` | `id` | un appareil : description, boutons tenus, axes, sommes ; un identifiant d'appareil donné en argument (`id` ici, `device?` d'`input.state.get` et de chaque événement d'`input.event.simulate`) est le texte de sa poignée, `<case>v<génération>`, tel qu'`input.device.list` l'écrit, de 1 à `t3dd_base::RAW_HANDLE_TEXT_BYTES` octets (21) ; le schéma lit cette borne, et la vérification du registre refuse un texte plus long (`command.invalid_arguments`) avant la commande | `observe` | non | — |
| `input.state.get` | `device?`, `player?` | l'état courant (boutons tenus, axes, sommes) et la dernière heure | `observe` | non | — |
| `input.event.simulate` | `events` (au plus `input.inject.max_events` par appel) : pour chacun `kind`, `code`, `value`, `device?`, `window?`, `at_ns?`, `phase?`, `pressure?`, `text?` (au plus `TEXT_ARG_MAX_BYTES` caractères, sinon `command.invalid_arguments` avant la commande, amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) point 83) | identifiants d'injection, nombre accepté ; l'appel se vérifie dans cet ordre, et rien n'est injecté s'il est refusé : plus de `input.inject.max_events` événements dans l'appel, refus `command.limit_exceeded`, le code général du registre ; puis chaque événement, dans l'ordre de l'appel : ses refus nommés (`input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.time_out_of_range`, `input.value_out_of_range`), et, pour un texte qui demande à lui seul plus de morceaux que cette borne, `input.text_too_long` ; et, dès que le total des morceaux (un texte comptant un événement par morceau) dépasse la borne, `command.limit_exceeded` ; le premier refus rencontré est rendu ; à la file pleine, l'événement qui ne tient pas et ceux qui le suivent dans l'appel ne sont pas injectés : la réponse dit ceux qui sont passés (`accepted`, `injections`) et porte l'avertissement `input.ring_full` ; si rien n'est passé, la réponse est `unchanged`, avec le même avertissement | `control` : écrit dans l'anneau d'injection ; **le même chemin que l'entrée réelle** (§3.10) | non | — |
| `input.map.get` | `player?` | la carte effective (les lignes du projet, celles du joueur, ses profils de source), ses situations vraies, la version | `observe` | non | — |
| `input.map.validate` | `path` ou `text` | erreurs nommées, ou « valide » ; rien n'est appliqué | `observe` | non | — |
| `input.map.reload` | — | carte relue et appliquée au point de service suivant, ou refusée (l'ancienne reste) | `control` (travail de fond) | **oui** : quand le fichier a changé depuis sa lecture, le travail de fond qui le relit garde d'abord la version que la mémoire tient, en copie d'origine `discarded` (`commandes.md` amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](../../P1-coeur-du-moteur/007-commandes-et-pilotage/amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 68 (c) ; la règle de `scene.reload`) ; `undone_by = result` : `backup.restore` de cette copie, puis `input.map.reload` | `input.map.reloaded`, `input.map.refused` |
| `input.situation.set` | `player`, `on?` (noms), `off?` (noms) | les situations vraies du joueur, appliquées à la frontière suivante, et celles d'avant ; refus nommé (`input.unknown_situation`) | `control` | **oui** : `undone_by = "input.situation.set"` avec les situations d'avant, que le résultat rend | `input.situation_changed` |
| `input.command.list` | `player?` | les commandes d'entrée que la carte peut viser : nom, genre de valeur, et les lignes qui la visent pour ce joueur (ce que lit un menu de remappage) | `observe` | non | — |
| `input.row.set` | `player`, `command`, `slot?`, `situations?`, `element`, `gesture?` | la ligne du joueur posée (remplace celle de même cible, même emplacement, mêmes situations) ; vérifiée contre la carte avant d'être écrite ; refus nommé (`input.map.kind_mismatch`, `input.map.ambiguous_rows`, `input.map.player_rows_full`, `input.player_has_no_profile`) | `persist` : écrit `input.map.player_rows@user:<profil du joueur>` par `setting.user.set` (copie gardée) | **oui** : `undone_by = "backup.restore"` (la copie gardée par `replace_files`, son rang rendu par le résultat ; le registre de réglages relit le fichier remis) | `input.map.player_changed` |
| `input.row.remove` | `player`, `command`, `slot?`, `situations?` | la ligne du joueur retirée (la ligne du projet revient) ; refus `input.player_has_no_profile` | `persist` (idem) | **oui** : idem | `input.map.player_changed` |
| `input.row.clear` | `player` | toutes les lignes et tous les profils du joueur retirés : la carte du projet revient ; refus `input.player_has_no_profile` | `persist` (idem ; copie gardée, récupérable) | **oui** : idem | `input.map.player_changed` |
| `input.shape.set` | `player`, `element`, au moins un de `dead_inner`, `dead_outer`, `radial`, `sensitivity`, `curve_exponent`, `invert`, `smoothing_ms` | le profil de source du joueur posé ; bornes vérifiées ; refus `input.player_has_no_profile` | `persist` : écrit `input.map.player_shapes@user:<profil du joueur>` (idem) | **oui** : idem | `input.map.player_changed` |
| `input.element.wait` | `player?`, `timeout_ms` (au plus `input.element_wait_max_ms`) | le prochain élément touché (par un appareil de ce joueur), avec son geste, ou `timed_out` ; rien n'est appliqué au jeu pendant l'attente pour cet élément | `control` (elle change ce que le joueur envoie au jeu le temps de l'attente ; travail de fond borné, ne bloque aucune image) | non | — |
| `input.age.get` | `window_ms?` | âge des entrées à la frontière et au début de l'image, par genre : p50, p99, maximum | `observe` | non | — |
| `input.gamepad.status` (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | — | le chemin qui sert les manettes (`gameinput`, `fallback`, `gilrs`, `game_controller`, `off`) et pourquoi (`native`, `forced`, `no_runtime`, `api_refused`, `wrong_machine`, `load_failed` avec son code, `fallback_blocked`) ; sous Windows, le moteur d'exécution de GameInput pris (origine : `system`, `installed`, `beside_game` ; version de fichier ; version d'API) ou la raison de son absence, chaque candidat essayé et la raison de son refus, et `runtime_fixed_for_process` quand une réouverture en demandait un autre ; `input.gamepad.fallback` et son effet ; la façon dont le fil est réveillé (`handle`, ou `aimed` et pourquoi : seuil de réveil, poignée déclarée bloquée) ; le seuil de réveil effectif (ou bloqué, et pourquoi) et le plancher de changement des axes ; l'erreur de la paire d'horloges (p99) ; les comptes : lectures perdues de l'historique (`pad_history_lost`), changements que XInput n'a pas vus en repli (`pad_change_unseen`), lectures et réveils depuis l'allumage, passages vides de suite (retour d'attente immédiat ou `Again`), tranches de `Dispatch` reprises sans attendre, changements d'axe retenus sous le plancher ; les manettes par chemin | `observe` | non | — |
| `present.status` | `output?` | mode effectif et sa raison, images en vol (demandées, effectives), cadence (de l'écran, visée, m, plage variable, plafond), profil HDR et blanc de papier, chemin de l'horloge, départ tardif (travail prévu, marge, avance du dernier départ), précision de l'attente, comptes (rendues, présentées, affichées, perdues par raison, après l'heure ; sous Apple, réglages du lien refusés par code, `link_setting_refused`, et réessayés, `link_setting_retried`, et heures visées refusées par la frontière, `target_time_refused`, §3.6, §3.13 ; reprises d'une sortie, `restarts`, et, pour une sortie `failed`, sa cause et la commande qui la relance, §3.7) ; **par étage (amendement [`010-les-retouches-demandees-par-la-conformite-du-controle`](amendements/010-les-retouches-demandees-par-la-conformite-du-controle.md) et amendement [`011-les-retouches-de-la-seconde-conformite-du-controle-des-specs`](amendements/011-les-retouches-de-la-seconde-conformite-du-controle-des-specs.md))** : la raison de la dernière image (`changed_step`, `interpolating`, `input`, `activity`, `request`, `dated_request`, `continuous` ; lue de `frame.status`, `frame.md` amendement 22 point 2), au repos ou non et depuis quand, l'état du signal (`running`, `dated` avec l'heure attendue, `paused` et pourquoi : repos, occultation), les mises au repos et les reprises comptées, et les places de `OutputActivity` (détenteur, module, prises tenues, génération ; la même table que `frame.output.activity.list`) | `observe` | non | — |
| `present.path.list` | — | chaque ligne de la table des chemins : chemin pris, forcé ou bloqué, et la raison | `observe` | non | — |
| `present.output.list` | — | sorties : fenêtre, hors écran ou casque ; fil de présentation ; état de la sortie (`running`, `releasing`, `creating`, `failed` avec le code de l'erreur ou le message de la panique et le nombre de reprises faites, §3.7) | `observe` | non | — |
| `present.output.reread` | `output` | capacités relues (formats, espaces, HDR) ; surface reconfigurée hors de l'image si elles ont changé | `control` | non | `present.hdr_changed` |
| `present.output.restart` | `output`, `reason?` (`failure`) | la sortie en échec relancée : fil neuf, surface neuve par la règle d'ordre du §3.7, une image ; lancée de dehors (sans `reason`), son compte de reprises repart d'une base posée (le total reste lu, amendement [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md)) ; posée en interne par le fil d'une sortie qui finit (`reason = failure`), elle avance ce compte d'un et n'est posée que tant qu'il est sous `present.output.max_restarts` ; sans effet sur une sortie qui marche, et dit (§3.7) | `control` | non (amendement [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md)) : lancée de dehors, elle pose une **base** pour le compte qui borne les reprises internes, au lieu de l'effacer ; le total des reprises depuis la création de la sortie reste lu par `present.status` ; rien n'est retiré | `present.output_restarted` |
| `present.latency.read` | `output?`, `images?` (au plus `present.markers.records`), `cursor?` | enregistrements complets des marqueurs (§3.14) | `observe` | non | — |
| `present.latency.get` | `output?`, `window_ms?`, `by?` (`mode`, `kind`) | latence de l'entrée à l'affichage et erreur d'animation : p50, p90, p99, maximum ; part des heures estimées | `observe` | non | — |
| `present.latency.export` | `output?`, `path`, `format` (`csv`, `presentmon`) | chemin écrit, nombre d'images | `persist` (travail de fond) | **oui** sur un fichier qui existe : la version remplacée est gardée par `replace_files`, `undone_by = "backup.restore"` ; non sinon | `job.finished` |
| `present.milestone.add` | `name`, `output?`, `image?` (l'image en cours par défaut) | le jalon posé : son nom, l'image, l'heure ; refus nommé (`present.milestone_table_full`) ; au-delà de `present.milestones.per_image` pour une image, compté et dit | `control` (une écriture dans l'anneau des jalons ; aucune donnée du jeu changée) | non | — |
| `vendor_latency.status` | — | outils offerts par API et par carte, chemin pris, forcé ou bloqué et sa raison ; dernier rapport de l'outil, **dit comme sa propre mesure** | `observe` | non | — |
| `xr.status` | — | runtime (OpenXR, ou services de composition sous visionOS), état de la session (sous visionOS, aussi l'état de la couche : en pause, en marche, invalidée), vues, heure d'affichage prédite, raison d'un blocage (dont le refus de la carte, `gpu.path_blocked { capability: "xr_session" }`, tel qu'il est rendu), attentes du runtime comptées, reprises après `gpu.queue_busy` (`busy_retries`, `busy_lost`, la plus longue suite d'une image ; amendement 2, §3.17) | `observe` | non | — |
| `xr.session.create` | — | session ouverte, ou refus nommé : `xr.no_runtime` ; `xr.blocked` (module ou chemin bloqué ; sous visionOS, `reason: "compositor_layer_not_received"` tant que la couche n'est pas reçue, §3.17) ; ou **le refus de la carte tel quel**, `gpu.path_blocked { capability: "xr_session", reason }`, tant que la liste du verrou de la frontière de la carte ouverte n'est pas vide (`gpu.md` §3.20, point 6 ; une carte ne s'ouvre pas par la lecture d'une autre ; amendement 2) | `control` | non | `xr.session.created` |
| `xr.session.destroy` | — | session fermée | `control` | **oui**, marque `no_way_back` (DEC-270 ; `commandes.md` amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](../../P1-coeur-du-moteur/007-commandes-et-pilotage/amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 73) : la session du casque ne revient pas ; `xr.session.create` en ouvre une neuve ; sans accord de plus | `xr.session.destroyed` |

**Événements** : `window.created`, `window.destroyed`, `window.resized`, `window.moved`,
`window.mode_changed`, `window.visibility_changed`, `window.focus_changed`,
`window.occlusion_changed`, `window.display_changed`, `window.close_requested`,
`window.surface_revoked`, `window.surface_restored`, `window.surface_release_slow`,
`window.display.added`, `window.display.removed`, `window.display.changed`,
`input.device.added`, `input.device.removed` (charge du type `input.event_words` — remplacé par `commandes.md` amendement [`094-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](../../P1-coeur-du-moteur/007-commandes-et-pilotage/amendements/094-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md) : `event.words` —, six mots : la
case et la génération de l'appareil, son identifiant d'`input.device.list` étant
`<case>v<génération>` ; le numéro de son producteur, celui de l'ordre du amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) point 12,
`Window` 0, `GameController` 1, `Pads` 2, `Raw` 3, `Injection` 4, `Platform(n)` 5 + n ; l'instant,
en nanosecondes de l'horloge du moteur, celui de l'enregistrement remis, ou celui de la frontière
quand elle dit elle-même une arrivée ou un départ dont l'enregistrement n'a pas tenu ; puis
`perdu`, 1 dans ce dernier cas et 0 sinon ; puis 0 ; un client voit toujours l'arrivée d'un
appareil avant son départ ; un appareil injecté, ouvert avec le module et jamais retiré, n'en dit
aucun ; amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) points 104 et 106), `input.ring_overflowed` (regroupé, une fois par
`input.report_interval_ms` et par producteur, avec le compte ; charge `input.event_words` (remplacé par `commandes.md` amendement [`094-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](../../P1-coeur-du-moteur/007-commandes-et-pilotage/amendements/094-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md) : `event.words`) : le
numéro du producteur, les enregistrements qui n'ont pas tenu depuis le dernier événement de ce
producteur, ceux depuis l'allumage du module, l'instant du service qui le dit, puis 0 et 0 ; la
file d'injection n'y entre jamais, elle refuse à l'appelant, qui le lit dans sa réponse,
amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) point 105 ; `input` lit ses propres réglages, puisqu'il vit sans `present` dans un
hôte outil), `input.raw_registration_lost`,
`input.gamepad.path_changed` (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) : l'ancien et le nouveau chemin des manettes, la raison ;
au démarrage et à chaque changement), `input.pad_history_lost` (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) : regroupé comme
`input.ring_overflowed`, avec la manette et le compte),
`input.map.reloaded`, `input.map.refused`, `input.map.player_changed`, `input.situation_changed`,
`present.mode_changed`, `present.path_changed`, `present.hdr_changed`, `present.in_flight_changed`,
`present.output_failed` (la sortie, la cause, les reprises faites, la borne, et si une reprise suit),
`present.output_restarted` (la sortie, la cause de l'échec, le compte de reprises ; interne ou de dehors),
`present.images_missed` (regroupé, avec le compte et le plus grand retard), `present.wait_overrun`,
`vendor_latency.path_changed`, `xr.session.created`, `xr.session.destroyed`. L'événement de
changement de cadence est celui de `frame.md` (`frame.cadence_changed`).

**Ce qui n'est pas une commande, et pourquoi.** Échantillonner une frontière, lire le début d'une
image, présenter une image : ce sont des appels du moteur faits par ses nœuds et ses fils, pas des
actions d'un utilisateur ; leur état se lit par les commandes ci-dessus. La capture d'une image est
`gpu.surface.export` (`gpu.md` §9). Le rejeu d'une partie est celui des scripts de `commandes.md`.

**Les actions et états de la spec §16, et ce qui les porte ici** (EX-10) :

| Action ou état de la spec | Ici |
|---------------------------|-----|
| plafond d'images par seconde | réglage `present.cap_hz` (`setting.set`), effectif dans `present.status` |
| synchronisation verticale ; intervalle de synchronisation | réglage `present.mode` ; l'intervalle n'est pas exposé : il découle du mode et du pas entier m (`present.status`) |
| profondeur de synchronisation jeu, rendu, soumission | réglage `present.images_in_flight` (aucune valeur négative ni mélange de notions, spec §12) |
| mode de présentation Vulkan ; nombre d'images de DXGI | réglage `present.mode`, changé à chaud (sans recréer là où K3 est lue) ; le nombre d'images découle des images en vol |
| taux variable | réglage `present.vrr.mode` |
| marge de synchronisation (décalage d'image) | réglages `present.late_start.mode`, `present.late_start.margin_us` |
| lissage de cadence | aucun lissage de cadence : la cadence suit l'écran ; le plafond se règle |
| cadence fixe | `frame.clock_mode` et `frame.output.rate_hz` (`frame.md`) |
| cadence de test irrégulière, saccade forcée | `frame.md` (ses commandes d'essai) ; ici `input.event.simulate` et l'arrêt d'une image par `gpu.crash.simulate` (`gpu.md`) servent les essais |
| mode basse latence tiers | réglage `vendor_latency.mode` ; `vendor_latency.status` |
| indicateur de mesure | réglage `present.latency.flash` |
| lire la latence mesurée, le temps d'image, l'attente | `present.latency.read`, `present.latency.get`, `present.status` (sortie structurée) |
| lire le compteur de présentation, le temps de la soumission | `present.status`, `present.latency.read` |
| poser un jalon de latence à soi | `present.milestone.add` (et `ImageMarkers::milestone` depuis le code du jeu, §3.14) ; lu par `present.latency.read` |
| plafonnement de présentation iOS | réglage `present.cap_hz` et plage du lien d'affichage, comme sur macOS ; au-dessus de 60 Hz sur un iPhone à ProMotion, le paquet de l'application doit le permettre par sa clé de propriétés (`CADisableMinimumFrameDurationOnPhone`, non relue aujourd'hui, à écrire par l'empaquetage de P8) : jusque-là la plage lue le dit |
| réglages et état de la résolution dynamique | P3 (`niveaux-de-rendu.md`) |
| capture de trace | `profiling.*` (P0) ; `gpu.capture.export` |
| cadence cible de la plateforme | réglage `present.cap_hz` et pas entier m |
| injecter des événements d'entrée | `input.event.simulate` |
| événement de début et de fin d'image, d'échantillonnage | événements de `frame.md` ; abonnement par `event.subscribe` (`commandes.md`) ; la latence par `present.latency.read` |
| lissage de la souris | réglage `input.mouse.smoothing`, et la carte |
| souris à haute précision | réglage `input.mouse.path` ; `window.set { cursor: locked }` |
| chemin d'entrée de macOS, fil de souris brute de Windows | réglages `input.mouse.path`, `input.gamepad.path`, `input.gamepad.fallback` ; état par `input.gamepad.status` |
| mode inactif hors du premier plan | `frame.output.background_rate_hz` (`frame.md`) ; `present.occluded_policy` |
| sommeil de l'interface | `frame.output.redraw` (`frame.md`) |
| contexte de liaisons ; valeur d'une action | `input.situation.set` ; `input.command.list`, `input.state.get` |
| remapper une commande pour un joueur | `input.row.set`, `input.row.remove`, `input.row.clear`, `input.shape.set`, `input.element.wait` |
| montrer, cacher, réduire, agrandir, mettre au premier plan une fenêtre | `window.set { visible, minimized, maximized, focus, attention }` |
| état d'entrée courant | `input.state.get`, `input.device.get` |
| état de la présentation (mode, images, image perdue) | `present.status` |
| plein écran ou fenêtré | `window.set { mode }` |

