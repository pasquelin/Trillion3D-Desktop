# presentation — 6. Mémoire
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin d'une image ? |
|--------|------------|--------------|-----------------------------|
| anneaux d'entrée | un `SpscRing` par producteur, `input.ring_records` enregistrements de 64 octets, réservé à l'allumage du module | le module | une écriture par événement, une lecture par événement à la frontière ; **aucune allocation** |
| anneau de texte | `input.text_ring_bytes` octets par producteur de texte | le module | une copie par texte reçu |
| cases des appareils (`InputStateBoard`) | tableau de `input.devices.max` cases, réservé | le module | mots atomiques |
| table des appareils | idem | le module | une lecture de génération par enregistrement |
| carte d'entrées | tables réservées au chargement : `input.map.max_rows` lignes du projet, `input.map.max_player_rows` lignes par joueur, une table par code d'élément ; un mot de situations par joueur | jusqu'au rechargement, rendue quand plus aucune époque ne la tient (§3.10) | une recherche en table par front, un test de masque par ligne de l'élément |
| gestes en attente | `input.map.max_pending_gestures` cases par joueur, réservées | le module | lues seulement quand elles sont occupées |
| tampon des valeurs tardives d'une image | réservé dans les réserves du lot d'image, `input.map.max_commands` × joueurs | l'image | aucune allocation |
| table des fenêtres | `window.max` cases, réservée au démarrage | le module | lue par le fil de présentation à ses changements |
| anneaux des demandes et des avis de fenêtre | `window.request_capacity`, `window.notice_capacity` | le module | hors de l'image |
| liste des écrans | tableau réservé de `window.display.max` entrées, publié par une vue séquencée | le module | lecture séquencée par le fil de présentation |
| anneau des avis « image soumise » | `gpu.images_in_flight_capacity` places par sortie, jamais pleines (la borne des images en vol compte les avis en attente, §3.12) | la sortie | une écriture par image |
| anneau des marqueurs | `present.markers.records` enregistrements par sortie, chaque champ marqué de son image | la sortie | une écriture atomique par champ, plus celle de son numéro |
| anneau des jalons du jeu, table de leurs noms | `present.markers.records` × `present.milestones.per_image` entrées ; `present.milestones.max` noms | la sortie ; les noms, le module | une écriture atomique par jalon |
| table des cases du chorégraphe (Android) | `present.choreographer.slots` cases, réservées à la création de la boucle, pour tout le processus | le processus | aucune allocation ; table pleine : aucun rappel neuf n'est posé, l'image part sur le minuteur de repli et se compte (`present.choreographer_slots_full`) |
| histogrammes de prévision et de précision | fixes (même forme que D dans `frame.md` §3.9) | la sortie | deux incréments par image |
| la table des manettes de GameInput (Windows ; amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | réservée par la frontière à l'allumage : `input.devices.max` cases (l'appareil tenu, sa dernière lecture tenue, la marque « à lire ») ; la table des états de `GameInputPads`, de même taille | le module | une marque par rappel, une lecture tenue et rendue par lecture parcourue ; **aucune allocation** de notre code |
| ce que winit, gilrs et le moteur d'exécution de GameInput allouent eux-mêmes | leurs allocateurs | leurs objets | **hors de nos fils de l'image** ; le texte d'une méthode de saisie est une chaîne allouée par winit (W5) ; ce que GameInput alloue par lecture n'est pas écrit (la documentation dit les appareils et les lectures « des singletons comptés », GI9) ; le test C-2 compte ce que winit et gilrs allouent par l'allocateur de Rust s'ils tombent dans sa fenêtre (§12) ; **GameInput a son propre tas, que cet allocateur ne voit pas** : la CI de Windows relève hors du processus la croissance de sa mémoire privée sur dix mille lectures et la publie à part, comme une croissance de mémoire, pas comme un compte d'allocations (§3.9) |

**Budget en régime établi : 0 allocation du tas de notre code** (C-2), sur le chemin de l'entrée
(datation, écriture, échantillonnage, carte, actions), de l'image (lecture, verrou, avis) et de la
présentation (boucle du fil, marqueurs) ; 0 verrou ; aucune entrée-sortie sur un fil de l'image.
Les seules allocations : à l'allumage, au chargement d'une carte, à la création d'une fenêtre ou
d'une surface, à l'arrivée d'une manette (son nom), et dans winit, gilrs et GameInput (dites ci-dessus).

**Ce que coûte chaque passage** (cibles proposées, **estimations, non mesurées** ; les bancs du
§12 les chiffrent sur la machine de mesure) :

| Passage | Cible proposée | Banc |
|---------|----------------|------|
| dater et écrire un événement | ≤ 100 ns sur le producteur | B6 `bench/entree-haute-frequence` |
| échantillonner à la frontière | ≤ 50 ns par enregistrement, plus une recherche par front ; aucun enregistrement : une lecture d'index par anneau, et une lecture du compte des injections acceptées (amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) point 81) | `bench/latence`, partie « frontière » |
| lire le début de l'image | ≤ 2 µs pour une population de quelques appareils | idem |
| décider le départ d'une image (fil de présentation) | ≤ 2 µs, plus le réveil du conducteur (dont `frame.md` §3.5 a mesuré le coût du réveilleur sur la machine de mesure) | B1 `bench/pilote-de-rythme` |
| marqueurs d'une image | ≤ 20 écritures atomiques, plus leurs numéros d'image | `bench/latence` |
| le réveil du fil de présentation par le lien d'affichage (Apple, chaque mise à jour) | sur le fil principal, le corps du délégué de `gpu.md` (un `force_push`, et, place prise, la libération de l'image remplacée ; un échange atomique, un signal du sémaphore si le fil dort) ; sur le fil de présentation, un réveil et un `pop` par tour ; aucune allocation ; aucun code de ce design sur le fil principal ; pas de cible chiffrée (le retard du réveil est une mesure, pas une estimation) | B2 `bench/modes-de-presentation`, `bench/pacing` |
| attente active du départ | au plus `present.wait.spin_budget_permille` d'un cœur à la cadence courante | B5 `bench/precision-limiteur` |
| lire GameInput (Windows ; amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)), sur `t3dd-input-raw`, à chaque lecture neuve | un réveil par signal du répartiteur (plusieurs lectures peuvent arriver en un réveil), un `Dispatch`, et par lecture : un appel au système, une différence d'états, au plus un enregistrement par élément changé ; ≤ 1 µs par lecture proposé, **non mesuré** ; rien sans lecture neuve | B6 (Windows, dès qu'une machine existe) |
| lire XInput (Windows, en repli seulement), sur `t3dd-input-raw`, à chaque pas et à chaque image tant qu'une manette est branchée | un réveil et un appel au système par manette, sur un fil qui n'est pas un worker ; son coût n'est pas donné par la documentation (aucune page lue ne le chiffre), **non mesuré** ; rien sans manette XInput | B6 (Windows, dès qu'une machine existe) |
| un front par la carte d'entrées | une recherche en table et un test de masque par ligne de l'élément ; un pas sans événement : une comparaison par anneau | B10 `bench/carte-entrees` |

**Quand rien ne change** (D16, C-5) : aucune image due, donc aucune lecture, aucun verrou, aucun
avis, aucune présentation ; le lien d'affichage et le chorégraphe sont en pause ; les producteurs
dorment dans le système.

**Les réveils au repos, tous, et ce qu'ils coûtent** (C-5 ; DEC-241 a fixé pour la carte graphique
« sans redessin : aucun réveil » ; ce design s'y tient partout où le système donne un avis, et dit
chaque exception) :

| Réveil | Plateformes | Quand | Coût | Ce qui le retirerait |
|--------|-------------|-------|------|----------------------|
| relecture des écrans | toutes | **jamais au repos** : sur avis (Windows, macOS), aux événements de la fenêtre, au réveil après un repos (§3.8) | rien au repos | — |
| fil de présentation, lien d'affichage, chorégraphe | toutes | **jamais au repos** : l'étage mis au repos par le conducteur, signaux en pause, fil garé sans délai (§3.12, « Le repos de l'étage ») ; pendant une image datée attendue (une vidéo), le fil seul à chaque rafraîchissement, le conducteur seulement aux images dues | rien | — |
| fil des entrées brutes, gestionnaires de GameController, fil principal | Windows ; Apple ; toutes | seulement sur un événement du système | rien sans événement | — |
| manettes par GameInput, sur `t3dd-input-raw` (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | Windows | **jamais de notre fait** : seulement à l'arrivée d'une lecture (au-dessus du seuil de réveil quand il est posé, pas par défaut) ou d'un avis d'appareil (la poignée du répartiteur, GI8) ; poignée déclarée bloquée (§3.9) : toutes les `input.pad.rest_poll_ms`, dit | rien sans lecture ; **qu'un appareil immobile produise des lectures n'est pas écrit** (GI7, GI9) ; s'il en produit : sous le plancher des axes, **un réveil du fil par lecture**, sans événement (la case prend la valeur, ni conducteur ni image) : **par défaut, ce réveil existe**, à la cadence des rapports de l'appareil, tant qu'une manette bruitée est branchée ; **au-dessus du plancher, un enregistrement, donc un réveil du conducteur et une image, à la cadence des rapports de l'appareil** : écart déclaré (§13.1, ligne de C-5) ; relevé par manette sur la CI de Windows, puis par C-5 et B6 sur une machine Windows (lectures, enregistrements, réveils du conducteur, images) | `input.gamepad.axis_change_floor_permille` monté par le joueur ou le jeu (l'image) ; `input.gameinput.wake_threshold_permille`, une fois sa référence lue (le réveil du fil, §3.9) |
| les fils propres du moteur d'exécution de GameInput (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 13) | Windows, dès le chargement de GameInput et jusqu'à la fin du processus | non écrit (GI12 : seul son fil de travail par défaut l'est) | non connu ; compté sur la CI de Windows (`task.thread.list`, fils vus) et par C-5 | écart déclaré au §13.1 |
| lecture de XInput au repos, par `t3dd-input-raw` | Windows, **en repli seulement** (GameInput absent) | toutes les `input.pad.rest_poll_ms`, **seulement tant qu'une manette XInput est branchée** et qu'aucune sortie ne présente | un réveil et un appel au système par période et par manette (non mesuré) | XInput n'a pas d'avis ; GameInput, qui en a, sert dès P2 (DEC-268) : ce réveil n'existe que dans le repli |
| fil `t3dd-input-pad` (gilrs) | Linux ; Windows, en repli seulement, tant qu'une manette que XInput ne voit pas est branchée ; macOS si on le force | toutes les `input.pad.idle_wait_ms`, pour lire son jeton d'arrêt (gilrs n'offre pas d'attente qu'un autre fil interrompe, G1) | un réveil par période (non mesuré) | une lecture des appareils du noyau en Rust sûr sous Linux (`evdev`, L1, avec l'arrêt par un descripteur à nous : l'option (b) de la question 5, **non retenue** : DEC-251 admet `libudev`) |
| fil de `zbus` (amendement [`014-les-surfaces-du-systeme-dec-275`](amendements/014-les-surfaces-du-systeme-dec-275.md)) | Linux, dès la première demande au bureau, avec `system_ui` | seulement sur un message du bureau qui nous est adressé (une réponse, un clic sur une de nos notifications, un réglage du bureau qui change) | rien sans message ; un réveil par message | une demande au bureau faite par nos tâches de fond, sans fil à `zbus` (§13.1) |
| fils de gilrs | Windows (en repli, tant que gilrs est lancé) ; macOS si on le force | Windows : toutes les **8 ms**, manette ou non (G2, GI10) ; macOS : sur événement | Windows : 125 réveils par seconde, tant qu'une telle manette est branchée (d'après son source, non mesuré) | GameInput, qui sert dès P2 (DEC-268) : ce réveil n'existe que dans le repli |
| système, à une application sans fenêtre (`window` éteint en marche) | toutes | ce que le système livre (activation, veille) : non lu | publié par `window_off_in_operation_costs_one_parked_thread` | — |

Ces exceptions sont dites au §13.1 (écart au seuil « aucun réveil ») avec leur coût ; C-5 les
compte une à une (§12).

**Tout ce qui est ouvert, branché ou abonné a une fin, et ce qui la fait.** Les fenêtres et les
appareils ont leur table d'états (§3.7, §3.9) ; le reste :

| Objet | Ouvert par | Fermé par | Ce qui le décompte |
|-------|------------|-----------|--------------------|
| une sortie et son fil de présentation | la surface créée (fenêtre avec surface, hors écran ; la sortie d'un casque a pour fil `t3dd-xr-frame`, ligne ci-dessous, amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) | la destruction de la surface (fenêtre fermée ou retirée ; `present` arrêté, rechargé, ou arrêté par une perte de la carte ; fin du fil sur une erreur ou une panique, §3.7) : le fil détruit la surface (sous Apple, le fil principal, §3.6 : le fil de présentation la lui prête sans retour), rend le porteur de fenêtre, confirme, puis finit ; l'ordonnanceur le reprend par son jeton d'arrêt | `present.output.list` ; `task.thread.list` |
| les avis « image soumise » encore dans l'anneau d'une sortie qui se ferme | le nœud après `SubmitTask` | jetés à la fermeture : leurs images ne sont pas présentées et se comptent (`Lost(Recreating)`) | les comptes de la sortie |
| le lien d'affichage d'une surface (Apple) | `display_link` de la surface (`gpu.md` §3.20), sur le fil principal | invalidé avec la surface, sur le fil principal (surface prêtée, §3.6), quelle que soit la fin de la surface (§3.7) | `present.status` (chemin de l'horloge) |
| la boucle du chorégraphe (Android) | l'allumage de `present` sous Android | FN2 ; la case de l'état d'un rappel en attente reste prise jusqu'à son tir (PN4) | `task.thread.list` ; `present.status` (cases prises) |
| les observateurs et gestionnaires de GameController | FA1, à l'allumage d'`input` | FA2, à l'arrêt d'`input` (gestionnaires, puis observateurs, puis appareils) | `input.device.list` |
| les observateurs des écrans et de l'accessibilité (macOS) | FA4, à l'allumage de `window` | la destruction de `ScreenWatch`, sur le fil principal, à l'arrêt de `window` (PA10) | `window.status` |
| la boucle des entrées brutes et sa fenêtre cachée (Windows) | l'allumage d'`input` | `RawStop::stop`, puis désinscriptions (entrées brutes, avis d'appareils) et destruction de sa fenêtre (PW13, PW14, PW25) | `input.status` |
| le moteur d'exécution de GameInput, son répartiteur, sa poignée, ses deux rappels, ses appareils et lectures tenus (Windows ; amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | l'allumage d'`input` sous Windows, le chemin des manettes n'étant pas `off` (FW7) | à l'arrêt d'`input`, ou au changement du chemin des manettes, sur `t3dd-input-raw`, dans cet ordre : les deux rappels retirés (sur ce fil, hors d'une tranche de `Dispatch`, donc sans rappel en cours ni attente, GI12), les lectures et les appareils rendus, la poignée fermée, le répartiteur rendu, l'interface rendue ; **la bibliothèque n'est jamais déchargée avant la fin du processus** (invariant 1 du §10, PW47 : que plus aucun fil du moteur d'exécution n'exécute son code après la dernière interface rendue n'est écrit nulle part, GI12) : une réouverture la reprend par le même chemin (§3.9, « un seul moteur par processus ») | `input.gamepad.status` ; `task.thread.list` (fils de GameInput vus, encore après l'arrêt) |
| le fil des manettes et l'objet de gilrs | là où gilrs sert (§3.9) : l'allumage d'`input` sous Linux ; dans le repli de Windows, l'arrivée d'une manette que XInput ne voit pas | son jeton d'arrêt, lu au plus tard après `input.pad.idle_wait_ms` (arrêt d'`input`, ou retrait de la dernière telle manette sous Windows) ; un rallumage attend la fin de l'ancien fil ; **les fils propres à gilrs** : ce qui les arrête quand son objet est lâché n'est pas lu (G2) : le lot `entrees-L3` le lit, et l'essai `input_off_costs_nothing` compte à part les fils de gilrs encore vivants après l'arrêt ; s'il en reste, c'est un écart dit, pas un fil caché | `task.thread.list` ; `input.status` (« en arrêt », fils de gilrs vus) |
| la carte d'entrées, et la carte effective d'un joueur | son chargement en fond | remplacée à un point de service ; l'ancienne est rendue quand plus aucune frontière en cours **ni image en vol** ne tient son époque (§3.10) | `input.map.get` (version) |
| un prêt de la surface au fil principal (Apple) | le fil de présentation, pour un appel de la couche | la remise de la surface dans la case de retour ; à la destruction, la surface n'est pas rendue et le fil principal la détruit ; de même si le fil de présentation a fini pendant le prêt (mot « orpheline », §3.7) | `present.output.list` (surface prêtée) |
| le fil `t3dd-xr-frame` | `xr.session.create` | la fin de la session (son jeton d'arrêt) | `task.thread.list` ; `xr.status` |
| le minuteur réveillable (Windows) | le fil de présentation, si `present.wait.method` le prend | la fin du fil ; ses réveilleurs le gardent jusqu'au dernier (PW2) | — |
| la bibliothèque de l'horloge du compositeur | FW4 | la destruction de `CompositorClock` (PW20) | — |
| une session de casque | `xr.session.create` | `xr.session.destroy`, l'arrêt du module, la perte du runtime ; sous visionOS, la couche invalidée ; dans l'ordre de PX6 et de `gpu.md` §3.20 point 5 (la surface du runtime d'abord) | `xr.status` |

