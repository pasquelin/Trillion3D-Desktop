# interface-de-jeu — 13.5 Ce que ce design demande aux autres designs … 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30)
Index : [interface-de-jeu.md](../interface-de-jeu.md)

### 13.5 Ce que ce design demande aux autres designs

Texte à reprendre tel quel dans l'amendement de chaque design ; aucun de ces designs n'est modifié par
ce brouillon.

**`presentation.md`** (`VALIDÉ`) :

1. « **Le routage des entrées par l'interface (DEC-279).** `t3dd_input` déclare le contrat d'un
   routeur : le trait `InputRouter` (`Send`), `fn route(&mut self, record: &InputRecord, board:
   &InputStateBoard) -> Routed`, sans allocation ni attente ni verrou ; `Routed` vaut `App` (à
   l'application), `Ui` (le routeur l'a pris pour l'interface et l'a écrit lui-même dans sa boîte
   d'arrivée), `HoldAfter` (pris pour l'interface, et le passage s'arrête après lui) ou `HoldBefore` (le
   passage s'arrête avant lui, qui reste dans son anneau). Quand le module `ui` est installé, il remet
   au module `input`, à un point de service, sa réalisation du trait ; sans lui, rien de ce qui suit
   n'existe, et la frontière lit les anneaux des producteurs comme aujourd'hui. Avec lui, les
   producteurs (fil principal de winit, `t3dd-input-raw`, gestionnaires de GameController, fil des
   manettes, injection) écrivent leurs anneaux comme aujourd'hui, **sans décider d'aucune cible** ; le
   **passage de routage**, que `t3dd_input` offre et que le lot de routage de `frame.md` appelle
   (demande 30 de `interface-de-jeu.md` à `frame.md`), en est le seul lecteur : il les fusionne par la
   règle de la frontière (heure, producteur, numéro d'ordre) jusqu'à sa borne (ce qui est visible à son
   départ), appelle le routeur pour chaque enregistrement, et écrit ce qui va à l'application dans
   l'**anneau routé** (un `SpscRing` de `input.routed_ring_records` ; un écrivain, le passage ; un
   lecteur, la frontière) ; un arrêt laisse le reste dans les anneaux des producteurs, et le passage
   suivant reprend là ; rien n'est réécrit, réordonné ni perdu. **L'anneau routé plein n'arrête jamais
   le passage** : un enregistrement pour l'application qui ne tient plus est versé dans ses sommes et
   ses boutons tenus, marqué débordé et compté (`input.routed_full`, lu par `input.status`), et la
   frontière suivante resynchronise les fronts de l'application sur ses boutons tenus, par la règle d'un
   anneau de producteur plein (§3.9) ; une piste des entrées en pause ou lente ne fige donc jamais
   l'interface. La frontière du pas lit l'anneau routé, déjà dans l'ordre, au lieu des anneaux des
   producteurs ; au retrait du routeur, à l'arrêt du module qui l'a installé, quelle qu'en soit la cause
   (retiré, éteint, arrêté par l'hôte, avec ou sans son propre arrêt : l'hôte des modules défait la pose
   du routeur à ce point de service, sans rien attendre du module), elle lit l'anneau
   routé jusqu'au bout, puis les anneaux des producteurs, où rien n'a été pris : ce qui attendait va à
   l'application, dans l'ordre.
   Ce que la boîte de l'interface tenait encore part avec elle, **compté** : au retrait,
   `t3dd_input` lit du routeur ce qui y reste (`InputRouter::left_in_box(&self) -> u32`, sans
   allocation ni attente) et l'ajoute à `input.router_removed_dropped`, lu par `input.status`. **La
   caméra ne saute pas** : au retrait, chaque lecture par différence (la lecture du début de
   l'image, la relecture d'avant l'envoi, la frontière) repart de la valeur des sommes d'origine à
   cet instant, moins ce que les sommes de l'application et les sommes capturées ont reçu depuis sa
   dernière lecture, jamais de sa dernière valeur des sommes de l'application.
   **Un relâché et une répétition vont où est allé leur appui** : le routeur
   tient les boutons tenus de chaque côté. **Les bornes du routage** (`RouteBounds`, des mots atomiques
   de `t3dd_input`, chacun à un seul écrivain) : `image_started` (le numéro du dernier lancement de
   l'étape d'interface, une image ou une étape sans image, posé par le conducteur avant ce lancement,
   quand aucun lot de routage n'est en vol et qu'il tient l'état de l'étape, une seule entrée possédée,
   sans lancer de lot de routage entre les deux), `hand_published` et
   `geometry_published` (posés par l'étape d'interface), `pending` (« reste à router », posé par le
   passage quand il s'arrête) et `routed_until` (l'heure jusqu'où le passage a tout routé) ; tant que
   `image_started > hand_published`, un passage ne route rien du tout : il pose « reste à router », et la
   publication de la main le relance (`interface-de-jeu.md` §3.7). **Aucune relance perdue** : le
   passage pose `pending` puis relit la publication qu'il attend, l'étape publie puis lit `pending`,
   chacun avec une barrière d'ordre séquentiel (`SeqCst`) entre son écriture et sa lecture, si bien qu'au
   moins l'un voit l'autre ; un réveil de l'étape reçu pendant qu'un lot de routage est en vol est
   retenu par le conducteur et lance un lot à la fin de celui-ci. **Les arrivées qui comptent** : chaque producteur
   avance un compte atomique d'arrivées, lu par le conducteur ; seul le producteur qui le fait passer de
   zéro à un réveille le conducteur, ou celui dont l'anneau dépasse `input.routed_wake_fill_permille` de
   sa taille ; ne comptent pas, et ne réveillent rien, le mouvement relatif et la molette déjà sommés
   sous capture, et le mouvement et la position dans la zone calme de la fenêtre : ils attendent, dans
   l'ordre, le passage suivant. `InputStateBoard` gagne, par appareil : les **sommes et les boutons
   tenus de l'application**, écrits par le seul passage pour ce qu'il donne à l'application ; les
   **sommes capturées**, avancées par addition atomique (plusieurs écrivains : les producteurs du
   mouvement relatif et de la molette, et l'injection) pendant que le **mot du pointeur** de la fenêtre
   dit la capture posée ; et, par fenêtre, le **mot du pointeur** (un `AtomicU64` : la vue de
   l'application qui tient la capture, le bit « posée », le bit « zone calme », une génération ; posé
   par le seul passage, par un échange comparé contre la génération lue à sa borne ; baissé, par un
   échange comparé qui avance la génération, par le passage, par l'étape d'interface à l'instant où elle
   retire la capture, et par le producteur des touches ou des boutons, ou l'injection, **après avoir
   écrit** une touche de la table des accords qui suspendent la capture que l'interface publie ; aucun
   producteur ne le pose ni ne décide rien d'autre), le **mot de zone** (un rectangle autour du
   pointeur, sa sorte, zone calme ou zone libre d'une vue de l'application, et sa génération, sous
   numéro de séquence, écrit par le seul passage) et le **relevé de zone** du producteur des positions
   de la fenêtre (la génération qu'il teste et le nombre de positions sorties de la zone ; un écrivain,
   ce producteur, qui ne fait que ce test géométrique) ; le passage publie à sa borne, sous numéro de
   séquence, son **relevé** (le relevé de zone lu, le compte des arrivées qui ne sont ni un mouvement ni
   une position, les numéros de main et de géométrie lus, s'il s'est arrêté, la part des sommes
   d'origine qu'il a consommée). Un enregistrement sommé par son producteur porte la marque « déjà
   sommé » (un bit de ses drapeaux) et **va toujours à l'application, quelle que soit la main** ; le
   passage ne l'ajoute pas une seconde fois. La lecture du début de l'image (`InputGlance`), la relecture
   d'avant l'envoi, la frontière et sa resynchronisation après débordement lisent les sommes de
   l'application et les sommes capturées et les ajoutent (chaque mouvement est dans l'une ou l'autre,
   jamais les deux) ; les deux lectures de l'image y ajoutent ce que les sommes d'origine ont reçu
   depuis la borne du passage, **seulement** quand le relevé du passage et le relevé de zone prouvent
   qu'un passage lancé à cet instant le donnerait tout entier à l'application (le curseur libre resté
   dans la zone libre d'une vue de l'application, aucune autre entrée arrivée, la main et la géométrie
   inchangées, `interface-de-jeu.md` §3.7) ; sans routeur, elles lisent les sommes d'origine. Chaque enregistrement
   porte son **origine** (`InputOrigin` : `Person` pour un appareil réel, une action d'assistance
   remise par le système, la réponse du système à un geste d'une personne sur ce qu'il a montré ;
   `Session(id)` pour ce qu'une commande injecte, **et pour toute réponse du système écrite à cause
   d'une commande** (une alerte, un menu, une boîte fermés par une commande `system_ui.*`), avec
   l'identifiant de la session appelante), posée par le producteur et jamais réécrite ; aucune commande
   ne répond une alerte. Le relevé et le rejeu restent ceux des commandes (§3.10) ; en rejeu, les
   appareils se taisent aussi pour l'interface, et ce qui est rejoué porte l'origine `Session` de qui
   lance le rejeu, jamais l'origine relevée. **EX-14 est tenue sans exception** : aucune entrée n'est
   perdue sans être comptée (une entrée que personne ne prend : `ui.input_unclaimed` ; pour
   l'application, ce qu'elle perdrait sans interface quand son anneau déborde : `input.routed_full`),
   donnée deux fois, ni routée sur une main que l'interface n'a pas encore décidée. **EX-11 reçoit une
   exception, que le mainteneur a acceptée (DEC-279)**, écrite à la ligne `EX-11` du §2 de
   `presentation.md` : avec l'interface installée, une touche, un bouton et un mouvement non capturé
   destinés à l'application attendent le passage de routage (un passage avant chaque lot de pas et
   d'image où une entrée qui compte est arrivée) ; derrière une entrée de l'interface qui fait attendre
   le passage, jusqu'à une image plus le temps que met l'étape à publier sa main (au pire environ une
   image et demie à 60 images par seconde) ; arrivés autour du début d'une image, jusqu'à la publication
   de sa main ; un clic dans une fenêtre dont l'interface bouge à cette image, jusqu'à la publication de
   sa mise en page ; et leur relecture d'avant l'envoi (§3.11) n'apporte plus rien de neuf, sauf au
   curseur libre dans le cas prouvé. Le mouvement capturé garde son âge et sa relecture ; il s'arrête
   derrière un raccourci de l'interface qui peut retirer la capture et finalement la garde, jusqu'à la
   publication de l'étape, puis rattrape. Réglages neufs : `input.routed_ring_records` (entier ; défaut : la valeur de
   `input.ring_records` ; bornes : celles de `input.ring_records` ; enregistrements ; moteur ;
   rechargement du module ; raison : l'anneau routé reçoit la fusion de tous les producteurs, mais il
   est vidé à chaque pas de la piste des entrées, alors qu'un anneau de producteur tient déjà
   `input.ring_span_ms` à la cadence la plus haute de son appareil, bien plus qu'un pas ; plein, rien ne
   s'arrête : ce qui ne tient plus est versé dans les sommes et compté) et
   `input.routed_wake_fill_permille` (entier ; défaut 500 ; bornes 100 à 900 ; ‰ de la taille d'un
   anneau de producteur ; moteur ; immédiat ; raison : les entrées qui ne comptent pas attendent dans
   leur anneau ; à moitié plein, le producteur réveille le conducteur pour un passage, bien avant tout
   débordement). Essais : `routed_ring_keeps_one_writer`, `frontier_reads_routed_ring_in_order`,
   `frontier_drains_routed_ring_before_producers_on_router_removal` (faute : lire les anneaux des
   producteurs avant le bout de l'anneau routé), `router_removed_when_ui_fails_while_held`,
   `router_removed_counts_what_the_box_held`, `router_removed_camera_does_not_jump`,
   `routed_full_spills_into_sums_never_stops`, `captured_motion_summed_once`,
   `marked_motion_never_reaches_ui`, `capture_lowered_after_its_chord_is_written`,
   `capture_lowered_by_producer_never_reposed_blindly`, `injected_motion_follows_capture_word`,
   `app_sums_skip_ui_routed_motion`, `app_sums_have_one_writer`,
   `uncounted_records_wake_only_when_half_full`, `zone_report_has_one_writer`, `no_router_no_cost`,
   `origin_set_by_producer_only`, `command_answer_is_never_a_person`, `input_age_with_router`. **Le
   lot** : `entrees-porte`, **repris par `presentation.md`** (14.12 et 14.16 : la demande 1 est acceptée
   et portée par ce lot, après `entrees-L1` et `fenetre-L1` ; il part **avant** le lot de routage de
   `frame.md`, qui appelle son passage, et ses essais font tourner le passage sans le conducteur). » **Accord
   de la passe courte du 2026-11-30** : `presentation.md` 14.16 verse ce texte tel quel, nomme les
   fichiers du lot dans `t3dd_input` et le fait attendre aussi `fenetre-L1` (le producteur du fil
   principal). Le texte de la demande est **réécrit sur la voie tranchée par le mainteneur le
   2026-11-30 (DEC-279)** : ce que la voie écartée demandait (la porte au producteur `InputGate`, ses
   routes `Game`, `Ui`, `Both`, sa mémoire par producteur, les anneaux, la file et les anneaux de texte de
   l'interface par producteur, `input.ui_ring_records` et `input.ui_text_ring_bytes`, le mot de position
   du pointeur, le mot de transition, le numéro de prise dans l'enregistrement) en sort ; reste ce qui
   sert encore : l'origine d'une entrée, les sommes et boutons tenus de l'application, le relâché qui
   suit son appui, et, neufs, le routeur, l'anneau routé, le mot de capture et les sommes capturées ;
   `presentation.md` 14.16 en verse la même version. **Reprise après la conformité DEC-279**
   (`interface-et-presentation-14-conformite-dec-279-2026-11-30.md`) : le texte gagne l'anneau routé
   plein qui n'arrête jamais le passage (B2, M8), les bornes du routage (B1, B3), les arrivées qui
   comptent (D16), la répétition qui suit son appui (m5), le mot du pointeur baissé par le producteur
   des touches après l'accord (M3), les règles d'écrivain des sommes (M5), la zone et les relevés du
   curseur libre (M4), la portée « moteur » et la raison juste de `input.routed_ring_records` (m4), et
   l'ordre des lots (M7) ; `presentation.md` 14.16 en verse la même version, mot pour mot. **Reprise
   après la seconde lecture de cette conformité** : la borne (un passage ne route rien du tout tant que
   la main de l'étape lancée n'est pas publiée, S1), le numéro des lancements de l'étape (une étape sans
   image comprise, S6), le retrait du routeur, le clic qui attend la mise en page (S5), la caméra arrêtée
   seulement derrière un raccourci qui peut retirer la capture (S4) ; versé mot pour mot dans 14.16.
   **Reprise après la troisième lecture** : le retrait du routeur à l'arrêt du module, quelle qu'en soit
   la cause (T4), la borne posée en tenant l'état de l'étape (T2), le protocole de la relance (t12), la
   faute de l'essai du retrait (t1) ; versé mot pour mot dans 14.16.
2. « **Le texte en composition.** Un enregistrement de genre « texte » dit s'il est **validé** ou en
   **préédition** ; une préédition porte la plage de son curseur (deux entiers, en octets du texte) ;
   une préédition vide dit la fin de la composition. »
3. « **La zone du curseur de saisie.** `window.set` prend `ime: on | off` et `ime_area` (un rectangle en
   points de la fenêtre) ; l'interface les envoie par la file des demandes du fil principal, sans
   attendre ; le fil principal les applique (`set_ime_allowed`, `set_ime_cursor_area` de winit). »
4. « **Les fichiers déposés depuis le système** : les événements de winit (fichier survolé, déposé,
   survol abandonné) s'écrivent comme enregistrements, le chemin dans l'anneau de texte ; là où winit
   ne les donne pas, la capacité `[os_drop]` est dite absente. »
5. « **L'adaptateur d'accessibilité** : `t3dd_platform` déclare un crochet de création de fenêtre
   (le trait `WindowCreationHook`, `Send`, appelé sur le fil principal, à la création d'une fenêtre,
   avant qu'elle soit visible, puis pour chaque événement de fenêtre de winit) ; le module
   `ui_access`, s'il est installé, en remet une réalisation au module `window` à son installation, qui
   crée l'adaptateur d'AccessKit (`accesskit_winit`) et lui passe chaque événement (`process_event`) ;
   ses demandes (arbre initial, actions) sont écrites dans l'anneau du fil principal, que le passage de routage donne toujours à l'interface,
   avec l'origine `Person`, jamais traitées sur le fil principal. Le crochet vaut pour **chaque** fenêtre,
   celles de la réserve de ce qui s'ouvre et les dialogues compris. Aucun type de `t3dd_ui_access` n'est
   nommé par la couche 2. Le crochet est offert **par `window` à tout module**, sans passer par
   `system_ui` : l'accessibilité d'un jeu n'en dépend jamais. **Le lot** : `fenetre-accessibilite`
   (accepté, `presentation.md` 14.1, 14.12). »
6. « **Le fait d'apparence du système** : `platform.appearance.dark` (le système est en thème sombre),
   relu sur l'avis du système comme les faits `platform.a11y.*`, absent avec sa raison là où il ne se
   lit pas. »
7. « **La position des fenêtres sur l'écran**, publiée par fenêtre (deux mots atomiques, mis à jour au
   déplacement), pour le glisser entre fenêtres ; absente sous Wayland. »
8. « **Le contrat de la passe finale lit une liste de composition**, déclarée par `t3dd_present`
   (`FinalComposeList`) en termes de `gpu.md` seulement, au lieu d'une seule image d'interface : dans
   l'ordre, des images de vues (indice de liaison, rectangle, découpe), des couches de tuiles (pages
   par indice de liaison, table des tuiles, décalage, découpe, opacité), des plages d'instances (tampon,
   plage, pipeline nommée par celui qui remplit la liste, constantes de l'image), des flous de fond ;
   la liste d'une image est **déplacée** dans l'emplacement de l'image par qui la remplit, et lue par
   la passe finale ; tout ce qui vient de l'interface est en sRVB, converti en lumière linéaire et posé
   au blanc de papier ; le mélange suit le réglage que la liste porte (`ui.blend_space`). La passe
   finale ne nomme aucun type de l'interface. » (Le même texte va à `image-finale.md`.)
9. « **Les lots `ui-plateforme-saisie-mobile`, `ui-plateforme-stylet`, `ui-plateforme-a11y-faits`**
   de `interface-de-jeu.md` portent les chemins `[text]` (iOS, Android), `[pen]` et `[accessibility]`
   (Linux, Android) de la table des chemins de ce design : ils écrivent dans `t3dd_apple_bridge`,
   `t3dd_android_bridge`, `t3dd_win32_bridge` et `t3dd_input`, avec le dossier DEC-083 de chaque
   fonction, dans des fichiers neufs que chacun possède. »
10. (pour P8) « La présentation des seules régions changées (`VK_KHR_incremental_present`, rectangles
    changés de DXGI) et la vue 3D en couche du compositeur du système : capacités `[partial_present]`
    et `[os_layer]`, écrites et bloquées, pour qu'une fenêtre d'éditeur dont seule la vue bouge ne relise
    plus son interface. »

**`frame.md`** :

11. « **L'étape d'interface ne se lance que pour une racine qui a du travail** : le module `ui` tient, par
    sortie, un mot atomique « travail en attente », posé par le passage de routage, par l'arrivée d'un résultat de
    tâche, par une alimentation, une minuterie, une entrée de racine ; l'étape lit ce mot et, à zéro, n'a
    aucun nœud lancé pour cette sortie. »
12. « **Une publication réveille l'interface seulement si un type alimenté a changé** : à la prise des
    emplacements publiés, l'étape compare la version de chaque type que l'interface alimente (une liste
    courte) à la sienne ; aucune ligne lue si aucune ne bouge. »
25. (§3.17 point 2, une précision qui ne retire rien) « La mise en forme du texte qui ne tient pas dans
    le budget part en tâches de fond (bande `Deferred`) ; **la mise en page** qui ne tient pas est
    reprise **en tête de l'étape suivante**, une image étant demandée pour elle, parce que le monde
    d'interface n'a qu'un écrivain, l'étape ; dans les deux cas l'image part avec l'interface d'avant,
    l'étape n'attend jamais et le dit (`frame.ui_over_budget`). »

**`image-finale.md`** (P3c) : 13. la demande 8, mot pour mot.

**`renderer.md`** (P3) : 14. « **L'image d'une vue**, à sa résolution à elle, est une texture nommée par
son indice de liaison et un point de la chronologie, que la composition d'une fenêtre lit sans copie
(genre `View` de `t3dd_ui`) ; une image neuve de la vue demande une image de la sortie qui la montre, sans
salir l'interface. »

**`shaders-et-pipelines.md`** (P2) : 15. « Compiler au chargement la pipeline des instances de
l'interface (une, variantes par format de cible), la pipeline des courbes exactes, et la part de
l'interface dans la passe finale, en Slang, pour les trois API (C-3). »

**`render-graph.md`** (P2) : 16. « Deux passes de l'interface par sortie : le tracé des tuiles abîmées
(écriture des pages de tuiles) puis la composition (lecture) ; les plages d'instances sont envoyées par
une copie avant. »

**`reglages.md`** : 17. « Un type de valeur **couleur** (sRVBA, écrit en hexadécimal), s'il n'existe
pas ; les membres neufs du domaine `ui_access` (minimums de taille et de contraste, §9) ; les
raccourcis en réglages à clé (portée `user`, clé : portée et accord). »

**`core.md`** : 18. « Les crates `t3dd_ui_macros`, `t3dd_ui_text`, `t3dd_ui_draw`, `t3dd_ui_access`,
`t3dd_ui_debug` en couche 4, et leurs modules (`ui` : `t3dd_ui`, `t3dd_ui_draw` ; `ui_text`,
`ui_access`, `ui_debug`) ; un rectangle à flottants, des bords (`Edges`) et des encarts dans `t3dd_math`
s'ils n'y sont pas ; la liste des fils de bibliothèques du §10 ; **des arêtes refusées** dans le graphe
des crates, lues par `dev.crate_graph.check` (une colonne de `tools/crates.tsv`, ou un fichier à côté) :
`t3dd_editor` et la crate des composants ne dépendent jamais de `t3dd_ui_debug` (§3.5). » (Si
`tools/crates.tsv` et son contrôle relèvent de `workspace.md`, le même texte va à lui.)

**`commandes.md`** : 19. « Un **droit à part** pour une commande qui lit ou remplace des données de
la personne hors du moteur (le presse-papiers : `ui.clipboard.get`, `ui.clipboard.set`), refusé par
défaut à un agent MCP. Les gestes de l'interface emploient le mécanisme qui existe déjà (une commande
`edit` déclarée `gesture = "drag"` et son argument `phase` ; `gesture.open` et `gesture.close`) : rien
à y ajouter. Les commandes `ui.*` destructrices suivent l'amendement 43 (points 60, 62, 67, 69) : la
colonne « Destructrice ? » de `interface-de-jeu.md` §9 les recense, chacune avec son retour ; aucune ne
porte la marque `no_way_back`. **Une commande jouée par l'interface au nom d'une autre session** : quand
l'interface joue la commande d'un élément à cause d'une entrée injectée par une session (`ui.input.simulate`,
`ui.element.activate`…), ou la réponse d'une boîte de fichiers ouverte par une session, l'appel interne
porte l'identifiant de cette session, et le registre applique **ses** portées et **son** auteur, pas
ceux de l'interface ; seule une entrée d'origine `Person` joue sous la session de l'interface, qui a
`approve`. Essais `ui_played_command_keeps_session_grants`, `simulated_input_cannot_approve`. »

**`scene.md`** : 20. « Un élément d'un document `ui_screen` porte le genre de son composant (`NameId`),
ses règles de place, ses jetons, ses alimentations et ses intentions vers des `CommandRef` ; la
compilation d'un écran (`compile_screen`) se garde par l'empreinte du document ; une édition du document
émet l'événement que la recharge à chaud écoute. »

**`ecs.md`** : 21. « `changed_rows` sur la copie **publiée** d'un monde, lue par un monde d'un autre
hôte de systèmes (le monde d'interface), sans verrou. »

**`presentation.md`**, encore : 23. « **Le pont du menu de l'application** (module `window`) :
`t3dd_platform` déclare `NativeMenuRows` (des rangées **résolues** : identifiant stable, libellé déjà
dans la langue, raccourci déjà écrit, coche, grisure, sous-menu, séparateur, place réservée par le
système) et leurs différences ; le pont les reçoit de l'interface (rangées changées seulement, par la
file des demandes du fil principal, sans attente) et ne nomme aucun type de l'interface ; il les
donne au menu natif du système :
barre de menus du système sous macOS (menu de l'application, Fenêtre et Aide aux places attendues,
équivalents clavier sur les rangées) ; barre de menus native de chaque fenêtre qui en a sous Windows
(choix reçu par le crochet de messages de la boucle de winit, aucune table d'accélérateurs) ; menu
global du bureau par D-Bus sous Linux là où le bureau le porte, capacité `[app_menu]` bloquée et dite
ailleurs ; le choix d'une rangée s'écrit comme un enregistrement « rangée de menu choisie »
(identifiant stable) dans l'anneau du fil principal, que le passage de routage donne toujours à l'interface. **Aucune barre de menus n'est dessinée par le
moteur** ; les boutons de fenêtre, eux, relèvent de la demande 27 et de la question 12 de
`presentation.md` (sous macOS, ceux du système ; sous Windows et Linux, selon la réponse, peut-être
dessinés par l'interface, rôle `window.button`) ; la place du menu sous un en-tête à nous, sous Windows
et Linux, suit la question 13 de `presentation.md`. Une rangée
d'édition (annuler, couper, copier, coller, tout choisir) n'envoie pas sa commande elle-même : son
choix s'écrit comme les autres, et l'interface le résout **selon le focus**, comme son raccourci (dans
un champ de texte, l'annulation et le collage du champ ; ailleurs, ceux du document). Le même jeu de
rangées sert au **menu du clic droit du système** (`ContextMenuRequest`). Le choix d'une rangée s'écrit
avec l'origine `Person` quand une personne l'a fait, `Session` quand une commande a fermé le menu. »
**Acceptée** par `presentation.md` 14.4 et 14.16 (lot `fenetre-menu-natif` ; la bibliothèque, ses
appels non vérifiés et leurs dossiers sont à ce lot).

**`presentation.md`**, enfin : 24. **Les boîtes de fichiers du système : acceptée**, réalisée par
`presentation.md` 14.6 et 14.7 (`FileDialogRequest` déclarée dans `t3dd_platform` ;
`system_ui.file_dialog.create`, `.wait`, `.destroy` ; `rfd` sous Windows et macOS, sur le fil
`t3dd-os-dialog` sous Windows ; `ashpd` sous Linux, sans `libdbus-1` ; lot `fenetre-boites-fichiers`).
**Ce que l'interface attend encore** : que la réponse (`FilesChosen`, `FileDialogCancelled`) porte
l'identifiant de la demande et son origine (`file_dialog_answer_carries_its_origin`, déjà dans le lot) ;
l'interface garde elle-même l'action à jouer et la session qui a ouvert (§3.15.7). Rien d'autre.

26. **Ce qui s'ouvre par-dessus le contenu, côté système : reprise par `presentation.md`**
   (amendement 14 : 14.1 les types, 14.2 les fenêtres et la modalité, 14.5 la réserve et `place_raised`,
   14.6 menus, alertes, notifications, glisser, bulles, 14.7 le fil principal tenu, 14.13 les surfaces
   transparentes à `gpu.md`). Le texte de la passe précédente est remplacé par ce que l'interface
   **attend encore**, chaque point renvoyé à celui qui y répond :
   - (a) la réserve : la cause de reprise dans `RaisedClosed`, pour que la racine de l'interface vive
     avec sa fenêtre (§3.15.5, M3) : **fait**, `presentation.md` 14.1 déclare `CloseCause` en entier,
     dont `CloseCause::Reclaimed` (accord de la passe courte, m4) ;
   - (b) la fenêtre de rôle `Dialog` pour les replis de l'interface : 14.2, rien de plus ;
   - (c) le menu du clic droit : `absent` sous Linux, l'interface ouvre son menu (14.6) : rien de plus ;
   - (d) l'alerte : aucune commande ne répond ; `destroy` répond le choix qui ne perd rien avec
     l'origine `Session` ; le bouton par défaut d'une alerte `person_only` n'est jamais destructeur ;
     `absent` sous Windows sans manifeste (14.6) : rien de plus ;
   - (e) la notification : `NotificationActivated` porte l'identifiant de la demande, pour que
     l'interface joue l'action sous la session qui a posé l'avis (§3.7, règle 2) : 14.1, rien de plus ;
   - (f) le glisser : la source et la cible de nos types (14.6, 14.16) : rien de plus ;
   - (g) les événements d'activation, de boîte du système, et `platform.appearance.scrollbars` (14.6) :
     rien de plus ;
   - (h) le fil principal tenu par une boucle du système (14.7) : rien de plus ;
   - (i) les surfaces transparentes : demandées par 14.13 à `gpu.md`.

27. **L'en-tête à nous, servi au système : reprise par `presentation.md` 14.3**, avec le contrat inverse
   (accord, 14.16 (4)) : **l'interface publie** la carte `WindowPartMap` dans `WindowPartCell` (un seul
   écrivain, l'interface ; aucune commande ne l'écrit) ; le trait `WindowPartSource` et `part_at` de la
   passe précédente sont retirés ; `show_window_menu` de winit ne sert que sous Windows et Wayland, une
   demande au gestionnaire de fenêtres sous X11 (14.3). **Ce que l'interface attend encore** : la borne
   `system_ui.header.zones_max` lisible par commande, pour refuser une carte trop longue avant de la
   publier (14.3 la refuse à la publication : rien de plus si `system_ui.header.get` la rend) ; le
   rectangle des boutons du système (`window.get`, `system_buttons_px`) et, sous Linux, l'ordre et la
   présence des boutons du bureau (14.3) : rien de plus. Lot `fenetre-en-tete`.

28. **Les dépendances de l'interface dans la liste unique** (`presentation.md` 14.11, et sa question
   17, où se fond la question 2 de ce design) : la liste de 14.11 porte `arboard` et `accesskit_unix`,
   mais **pas les cinq autres bibliothèques que ce design demande** : `taffy` 0.16.1, `accesskit`
   0.25.2, `accesskit_winit` 0.34.2, `fluent-bundle` (et ce qu'elle tire : `fluent-syntax`,
   `unic-langid`, `intl-memoizer`, `self_cell`), `icu_plurals` (série 2 d'ICU4X), avec leurs versions,
   licences et options du §10 ; à ajouter, pour qu'une seule question nomme tout ce qui se télécharge
   pour les deux designs. `parley` est déjà sur la machine (DEC-262) : la question dit seulement qu'il
   entre dans le moteur.

**`editeur.md`** (à écrire) : 22. bâtir chaque composant sur le contrat du §3.5, un rôle par sorte ;
dire la crate (question 5, réglée par DEC-277 : un paquet à part, employé par l'éditeur et offert à ce
que l'on fabrique avec le moteur, un module choisi par le projet) ; écrire le **contenu** des menus de l'application et des menus du clic
droit, en données (jamais une barre dessinée) ; écrire le composé `window.header`, le même pour toutes
les fenêtres de l'éditeur, avec ses zones (§3.15.6) ; faire de la fenêtre de réglages, des dialogues et
des fenêtres flottantes des fenêtres du système à notre en-tête (DEC-275), et dire lesquelles sont
modales ; une ligne d'état qui garde le dernier avis ; la mémoire des fenêtres (EX-22) ; écrire le jeu
d'icônes, les thèmes à fort contraste, les raccourcis par défaut, la disposition ; trancher le rapport
entre les composants de l'éditeur (l'aperçu d'alors) et ceux de ce design, la table du §3.16 servant
d'inventaire (accord du 2026-12-03, §15).

29. **À `editeur.md` (à écrire) : les pièces de base et ce qu'elles doivent tenir** (M8 et m7 de la
   seconde conformité ciblée ; spec `editeur.md` §18 ; DEC-277), texte à reprendre tel quel : « (1)
   **Le paquet des pièces de base** (bouton, champ, liste, arbre, champ de nombre, sélecteur de
   couleur, bande d'onglets, capture de raccourci…) est une crate à part, **couche 4** comme
   `t3dd_ui`, qui ne dépend pas de `t3dd_editor` ; elle entre dans la liste des crates qui dessinent
   (`tools/ui-leaf-crates.txt`) ; c'est un **module au choix** (DEC-101) : pris par défaut pour
   l'éditeur et dans un projet neuf qui prend l'interface, absent de ce qui est livré quand le projet
   ne le prend pas, sans coût éteint ; son poids est mesuré à son premier lot ; `docs/architecture/
   crates.md` l'inscrit à la validation. (2) **Le champ de nombre** : le point toujours décimal, la
   virgule selon les formats régionaux de l'ordinateur ; aucun séparateur de milliers ; un texte
   invalide laisse la valeur, sans transaction, dit dans le champ ; expressions et affectations par
   objet, en double précision ; la personne peut taper tout ce que le calculateur sait lire, la racine
   comprise (EX-28 : rien n'est refusé à la frappe) ; en sélection multiple, un texte invalide ne
   réécrit rien ; **la virgule suit un réglage** déclaré avec ce composant, dont le défaut est « les
   formats régionaux de l'ordinateur » et l'autre valeur « le point toujours » (règle 4 ; Q-26 : le
   moteur étudié prend un réglage de son éditeur ; n4 de la seconde lecture). (3) **La grille de
   vignettes** : sans sélection, la première flèche choisit la première vignette ; les flèches passent
   aux rangées voisines aux bouts, et vont à la dernière vignette quand la rangée du dessous est plus
   courte ; Début, Fin et les touches de page ont les effets de la spec `editeur.md` §18.2 (EX-30 ; n6
   de la seconde lecture). (4) **La bande d'onglets** : un plancher de largeur
   et une liste des onglets cachés, en réglages, l'onglet actif toujours visible. (5) **La capture d'un
   raccourci** : elle valide à la première touche non modificatrice, accepte une touche seule,
   enregistre Échap comme une touche ; on en sort sans changement par la perte du focus, un appui
   ailleurs ou un bouton « annuler » visible ; un conflit se cherche dans le contexte de la commande,
   puis ses parents, puis ses enfants, et se dit avec un bouton qui remplace. (6) **Le sélecteur de
   couleur** : la ligne du §3.15.5 de `interface-de-jeu.md`, telle quelle, avec ses quatre essais
   (`color_picker_stays_open_on_outside_click`, `color_picker_cancel_leaves_no_undo_step`,
   `color_picker_ok_is_one_undo_step`, `color_picker_keeps_other_edits_separate`), qui vont au lot de ce
   composant ; la commande de son aperçu en direct est déclarée avec lui. (7) **Les styles nommés
   avec parent**, s'il en faut, se bâtissent sur les jetons du §3.9 de `interface-de-jeu.md`. »

**`frame.md`**, suite (ses demandes 11 et suivantes sont plus haut), sur la voie tranchée par DEC-279 :

30. **Le lot de routage des entrées**, texte à reprendre tel quel : « **Le lot de routage.** Quand
   un module installe un routeur d'entrées (`InputRouter` de `t3dd_input`, réalisé par le module `ui`,
   `interface-de-jeu.md` §3.7), le conducteur gagne un lot de plus : un seul nœud exclusif, dont
   l'**entrée possédée** est l'état du routeur (rendu par le port de fin comme toute entrée possédée,
   §3.6), en bande `Urgent`, avec le drapeau « prévenir à la fin » (§3.5) quand un lot attend sa fin.
   **Quand il part** : (a) avant un lot de pas de la piste des entrées ou un lot d'image, **seulement si
   une entrée qui compte est arrivée** depuis le départ du passage d'avant (un compte atomique que les
   producteurs avancent, lu sans verrou ; le mouvement déjà sommé sous capture et le mouvement dans une
   zone calme ne comptent pas, `interface-de-jeu.md` §3.7) ; sinon le pas et l'image partent sans lui,
   comme sans routeur ; (b) au repos, sans pas ni image dus, à une arrivée qui compte, au plus un par
   `ui.route.rest_min_interval_us` (défaut : la période de l'écran) ; il ne demande une image que si
   l'interface reçoit ce qui change ce qu'elle montre, ou une entrée qui fait attendre ; (c)
   **aussitôt**, sans attendre d'arrivée ni l'intervalle du repos, quand l'étape d'interface publie sa
   main ou sa géométrie et que le passage d'avant a posé « reste à router » (`RouteBounds::pending` de
   `t3dd_input`) : l'étape réveille alors le conducteur (`WakeHandle`), une fois par publication ; (d)
   **le lot d'étape sans image** : quand « reste à router » est posé et que l'étage de sortie qui porte
   l'étape d'interface **ne peut** lancer aucun lot d'image (sa fenêtre réduite ou cachée, §3.7 et
   EX-7 ; non pas seulement « aucune image due », l'état ordinaire du repos), ou qu'il n'y a pas d'étage
   de sortie (un hôte sans fenêtre), le conducteur lance un lot qui ne porte que le nœud de l'étape
   d'interface, ses sous-étapes 1 à 7, sans peinture, sans préparation du rendu ni présentation, au
   plus un par `ui.route.rest_min_interval_us` (`interface-de-jeu.md` §3.7, « Quand l'étape ne tourne
   pas ») ; ce n'est pas un lot d'image : rien n'est demandé à la carte graphique ni à la sortie, et la
   promesse de minimisation (EX-7 : aucun lot d'image, aucune attente de la carte) reste vraie ; ce qu'il
   salit se peint à la première image qui part ; sans entrée qui attend, il ne part jamais. **L'état de
   l'étape d'interface est une seule entrée possédée**, que porte le lot d'image ou le lot d'étape sans
   image et que rend le port de fin : le conducteur ne lance un lot d'étape sans image, et ne pose la
   borne, qu'en la tenant, donc **jamais tant qu'un lot qui porte l'étape est en vol**, et relit
   « reste à router » quand elle lui revient ; deux étapes ne tournent jamais à la fois.
   **Il n'y en a jamais deux à la fois** (deux lots de routage) : l'état du routeur est une seule entrée
   possédée ; un lot de routage voulu pendant qu'un autre tourne part à la fin de celui-ci : **toujours,
   s'il a été voulu par une publication (c)** (le réveil est retenu, sans condition d'arrivée) ; pour
   (a) et (b), seulement si une entrée qui compte est arrivée depuis son départ ; le conducteur ne
   relance jamais sur le seul « reste à router ». **La borne de l'image** : avant de
   lancer un lot d'image ou un lot d'étape sans image, le conducteur attend qu'aucun lot de routage ne
   soit en vol et tient l'état de l'étape, pose le numéro de ce lancement (une suite à elle, qui compte
   les lancements de l'étape) dans `RouteBounds::image_started` (une écriture atomique ; il en est le
   seul écrivain), puis lance le lot, sans lancer de lot de routage entre les deux (un lot voulu entre
   les deux part après le lancement) ; tant que l'étape n'a pas publié sa main, un passage ne route
   rien ; si le lot ne part pas (sortie retirée), il ramène la borne au numéro de la dernière main
   publiée ; deux lancements de l'étape ne se recouvrant jamais, la borne suivante suit toujours la
   publication de la main précédente, même avec deux images en vol (§3.6). **Le réveil** : le réveil
   que fait déjà le producteur à une arrivée (`presentation.md` §3.9) ne se fait, avec un routeur, qu'à
   la première entrée qui compte depuis le dernier passage (seul le producteur qui fait passer le compte
   de zéro à un réveille) ou quand un anneau de producteur dépasse `input.routed_wake_fill_permille` de
   sa taille : au plus un réveil par passage. Le nœud 1 du pas (la frontière, §3.7) lit l'anneau routé
   que ce lot remplit (`presentation.md`, demande 1 de `interface-de-jeu.md`), au lieu des anneaux des
   producteurs. **Ce que cela change à « aucun étage n'attend l'autre »** (§3.6) : le pas et l'image
   n'attendent toujours ni l'un l'autre ni l'étape d'interface ; chacun attend, quand une entrée qui
   compte est arrivée, **un passage court**, et l'image attend en plus la fin d'un passage déjà en vol ;
   et le conducteur gagne une sorte de lot, le lot d'étape sans image, (d) ; ce changement d'une
   promesse validée est validé par le mainteneur à la porte de `interface-de-jeu.md`
   (DEC-264). **Coût** : rien quand aucune entrée qui compte n'arrive (pendant une partie à la souris
   capturée sans touche, aucun lot) ; sinon un saut de lot (le conducteur, prévenu à la fin, puis un
   worker ; le seul réveil du conducteur : 43 à 53 µs au p99 sur la machine de mesure, §3.5) et le
   passage ; aucune allocation ; le lot de routage n'attend jamais l'étape d'interface : il ne lit d'elle
   que ce qu'elle a publié. **Sans routeur installé**, ce lot n'existe pas, aucune borne n'est posée, et
   rien ne change (ni borne, ni lot de routage, ni lot d'étape sans image, y compris dès que le module
   qui l'a installé s'arrête). Essais `routing_lot_runs_only_on_counted_arrivals`,
   `routing_lot_precedes_step_and_image`, `routing_lots_never_overlap`, `image_bound_set_before_image_lot`,
   `no_routing_lot_between_bound_and_launch` (faute : lancer entre la borne et le lancement un lot voulu
   par une arrivée), `image_bound_restored_when_image_not_launched`,
   `publication_relaunches_held_pass`, `publication_during_routing_lot_relaunches_at_its_end` (faute :
   appliquer au réveil retenu la condition d'arrivée), `stage_only_lot_when_output_launches_no_image`
   (faute : attendre une image qu'une fenêtre réduite ne lance pas), `stage_only_lot_never_without_pending`
   (faute : lancer le lot d'étape sans image sur la seule fenêtre réduite, sans « reste à router »),
   `stage_only_lot_never_overlaps_image_lot` (faute : le lancer sans tenir l'état de l'étape, pendant le
   lot d'image),
   `no_router_no_routing_lot` (un lot de `frame.md` qu'il nomme, qui part **après la fusion
   d'`entrees-porte`** de `presentation.md`, dont il appelle le passage). » **La variante écrite dans le
   brouillon** (le passage en premier nœud du graphe du pas et de celui de l'image, l'état passant de
   l'un à l'autre par possession) **est retirée** : elle est pire (§11) ; le seul repli, si le saut de lot
   coûte trop (le scénario « touche de l'application » de `bench/latence` le dira), est un départ chaîné
   du lot de pas ou d'image à la fin du lot de routage, sans repasser par le conducteur, si
   l'ordonnanceur l'offre.

**`commandes.md`** (`VALIDÉ`) :

31. **Les commandes `ui.*` sont jouées par l'étape d'interface** (M4 de la lecture finale), texte à
   reprendre tel quel : « Une commande du domaine `ui` est acceptée par le registre (droits, classe,
   confirmation, relevé) puis **remise à l'étape d'interface**, par la file de son monde d'interface,
   qui la joue à sa sous-étape 1, dans l'ordre d'arrivée ; aucune ne s'applique à une frontière de piste
   ni au lot de service, sauf `ui.root.open` et `ui.root.close`, jouées au point de service hors de
   l'image (elles créent une racine, ou la marquent « à fermer »), dont l'effet sur le focus et sur
   l'état « bloquée » d'une racine est posé par l'étape suivante et publié avec elle ; une racine marquée
   n'est fermée par l'étape suivante qu'après la lecture de sa boîte, et ses tables sont rendues au point
   de service qui suit (`interface-de-jeu.md` §3.7). **Sa
   phase déclarée est `ui_stage`**, un lieu d'application qui s'ajoute à `immediate`, `frame_boundary`
   et `background` (§5) : la commande est appliquée par l'étape d'interface de la prochaine image.
   **Toute commande `ui.*` demande une image de sa racine** (de toutes les racines, pour une commande
   qui n'en nomme aucune) : au repos, l'étape ne tourne qu'à une image demandée, et sans cela la
   commande attendrait. **Son aller-retour** n'est plus celui d'une commande `frame_boundary` (au plus
   un pas de la piste plus 500 µs au p99, 8,8 ms au défaut de 120 pas par seconde) : il va jusqu'à la
   prochaine étape d'interface, au plus une période de l'écran plus le temps jusqu'à la sous-étape 1
   (environ 17 ms à 60 Hz) ; `ui.root.open` et `ui.root.close` gardent celui du point de service ; ce
   changement d'une promesse validée est validé par le mainteneur à la porte de `interface-de-jeu.md`
   (DEC-264). Essais `ui_command_plays_at_ui_stage_substep_1`, `ui_command_requests_an_image`,
   `ui_command_round_trip_within_one_screen_period`, `root_open_changes_hand_at_next_stage`. »

**`presentation.md`**, suite :

32. **Le protocole de C-7 avec l'interface installée** (M4 de la conformité DEC-279), texte à reprendre
   tel quel au §12, pas 2 du protocole de `bench/latence` : « Quand l'exemple installe le module `ui`
   (`interface-de-jeu.md`), la scène se joue deux fois, chacune au seuil de C-7 : **la caméra tenant
   la capture du pointeur** (sa vue `input_owner = game`, souris capturée), et **au curseur libre**, le
   pointeur sur une partie de la vue sans élément de l'interface, aucune autre entrée pendant la
   série, **l'interface de la fenêtre immobile** (aucune mise en page qui change pendant la série) ;
   publiés à côté, sans seuil : le curseur libre avec une touche tenue (la relecture d'avant l'envoi
   désarmée jusqu'au passage suivant), le curseur libre avec une interface qui bouge à chaque image (une
   barre animée : la relecture désarmée à chaque image) et la caméra capturée derrière un raccourci qui
   peut retirer la capture et finalement la garde (arrêtée jusqu'à la publication de l'étape, puis
   rattrapée), avec les comptes `route.free_rereads`, `route.free_rereads_disarmed` et
   `route.capture_suspended_then_kept`. Sans le module `ui`, le protocole est
   inchangé. La série A injecte par `input.event.simulate`, qui suit le chemin de la souris réelle sous
   capture comme au curseur libre (`interface-de-jeu.md` §3.7). » Ce n'est pas un retrait : le
   protocole gagne deux cas, et le seuil de C-7 vaut pour la caméra capturée et pour le curseur libre ;
   `presentation.md` 14.18 le dit.

### 13.6 Ce qu'il faudrait verser à la spec `interface-en-jeu.md`

Le source d'Unreal n'a pas été relu pour ce design : chaque point ci-dessous a été conçu sur l'état
de l'art, et la spec devrait le lire pour confirmer qu'on fait mieux (sa §15 les liste comme non lus).
À confier à un lecteur de spec :

1. **La saisie de texte et la méthode de saisie** : comment la composition arrive aux champs, sur quel
   fil, avec quel coût, et ce qui bloque l'image.
2. **Le presse-papiers et le curseur** : appels synchrones ou non ; formes de curseur ; curseur logiciel
   ou du système.
3. **Le mode d'entrée** (interface seule, jeu, mixte), la capture et le verrou de la souris, le focus
   clavier, la molette : leur règle et leur coût par image.
4. **Les menus et fenêtres surgissantes** : **lus pour l'éditeur** le 2026-11-30 (`editeur.md` §17.4,
   §17.5) ; reste, pour `interface-en-jeu.md`, ce que fait l'interface d'un jeu (couche de la fenêtre,
   jeu en plein écran, réalité virtuelle) et ce que cela coûte par image.
5. **Le glisser-déposer** : **lu pour l'éditeur** (`editeur.md` §17.6) ; reste le glisser dans
   l'interface d'un jeu.
6. **Les arbres et tableaux** : vues en liste, recyclage, hauteurs variables, coût d'une régénération
   (CL-15 le décrit en surface).
7. **Les styles et thèmes** : comment une couleur arrive au dessin, et ce qu'un changement de thème
   refait.
8. **Le texte bidirectionnel et les écritures complexes** : la mise en forme, le cache, la coupe des
   lignes.
9. **L'accessibilité** : ce qui est exposé aux lecteurs d'écran, quand l'arbre se construit, ce qu'il
   coûte sans client.
10. Les **manques annoncés** de sa §15 : vocabulaire des contraintes de mise en page ; primitives
    visuelles (coins, ombres, dégradés, anticrénelage, HDR) ; animations d'interface ; interface dans
    le monde et ses entrées.
11. Les `[à vérifier]` de sa §15 qui pèsent sur la comparaison du banc `bench/cmp-interface` : l'état
    par défaut de l'invalidation globale dans les modèles de projet, et le réglage au mieux à poser dans
    la fiche du banc.

### 13.7 Ce qui n'a pas pu être vérifié

- **Le routage (DEC-279), reprise sur la conformité DEC-279** : que la frontière tire le déplacement
  d'un pas des sommes et non des enregistrements (`presentation.md` §3.10 ; sinon le mouvement déjà
  sommé sous capture compte comme une arrivée, et le gain « aucun lot pendant une partie à la souris
  capturée » tombe, sans rien d'autre) ; qu'un seul lot d'image soit en vol à la fois par étage de
  sortie et qu'un seul étage porte l'étape d'interface (`frame.md` §3.6, §3.17 ; sinon le texte dit
  déjà ce que fait le conducteur) ; que les touches, les boutons, le mouvement relatif et la molette
  d'une souris et d'un clavier viennent bien du même fil sur chaque plateforme de bureau, comme la table
  de `presentation.md` §3.9 l'écrit (sous macOS, les rappels de GameController et les événements de
  winit sur le fil principal) : **une règle imposée au lot `entrees-L4`** (les gestionnaires du clavier
  et de la souris de GameController sur la même file), qui la vérifie ; si elle ne tient pas, le reste
  (1) du §3.7 vaut aussi pour le clavier réel, à sa taille, compté de même (n2) ; le délai de lecture
  de gilrs sous Linux (lot `entrees-L3`) ; le temps s que met l'étape à publier sa main et g sa
  géométrie, le coût du saut de lot au-delà du réveil du conducteur, celui du passage, et la durée de la
  caméra arrêtée derrière un raccourci qui garde finalement la capture : rien n'est mesuré ; la place
  de l'étape d'une racine `offscreen` d'un hôte sans fenêtre dans les lots de `frame.md`, que le lot
  d'étape sans image suppose (demande 30 (d)) : à relire avec `frame.md` au lot qui la porte.
- Les chaînes complètes de dépendances d'`accesskit_winit` (sous Linux surtout), d'`arboard`, de
  `fluent-bundle` : non résolues, rien n'est téléchargé ; `cargo deny` au départ des lots.
- La dernière version de `fluent-bundle` ; la licence de `wl-clipboard-rs` et de `x11rb`.
- Les fils propres d'`arboard` sous X11 et d'`accesskit_unix`.
- Le dépôt de fichiers sous Wayland dans winit 0.30 ; les positions pendant un survol de fichier venu du
  système.
- Les propriétés d'accessibilité de l'éditeur de texte de Parley 0.13 (l'étude dit que Parley a ajouté
  les propriétés de texte d'AccessKit en 2026 ; la page de l'éditeur lue ne les montre pas).
- L'absence d'`unsafe` dans le chemin de Taffy employé.
- La valeur de « vitesse du zoom à la molette » de l'éditeur web (charte règle 10), et l'éditeur web
  lui-même, pas relu pour ce design (T3D-11 : sa mise à jour est la première étape du chantier).
- Le brevet Loop-Blinn (non employé) ; aucune recherche d'antériorité sur la navigation spatiale, la
  découpe arrondie dans le shader, les tuiles (étude §11).
- Tout ce que la couche du système doit vérifier pour DEC-275 : la liste est celle de `presentation.md`
  14.14 ; ce design ne le tranche pas.
- Si `arboard` 3.7.0 sait écrire un format propre à une application (défaut retenu de la question 16 ;
  `presentation.md` 14.14 le dit aussi).
- (Levé à la passe courte, m4 : `presentation.md` 14.1 déclare `CloseCause::Reclaimed`, la cause de
  reprise d'une fenêtre de la réserve, dans `RaisedClosed`.)
- Le défaut `ui.alert.arm_delay_ms` (1 000 ms) : choisi par raisonnement, non mesuré ni comparé ;
  à juger par le mainteneur.
- La barre de titre que winit 0.30.13 dessine sous GNOME et Wayland ; qu'une version de Windows 11 de
  2026 assombrisse d'elle-même la barre de menus de Win32 ; le menu du système d'iPadOS.
- La correction de la vision des couleurs sur les teintes de la charte (à juger à l'écran). Le numéro
  de la ligne directrice de Microsoft sur le mouvement est vérifié : XAG 117, « Visual distractions and
  motion settings » (Microsoft Learn, consultée le 2026-11-30).
- Le poids des polices Noto par écriture (question 9), donné en ordre de grandeur.

### 13.8 Ce que la conformité du 2026-11-30 a trouvé (seconde passe, 2026-11-30)

La relecture de conformité du premier brouillon (1 bloquant, 18 majeurs, 21 mineurs) a été vérifiée
point par point sur le texte, sur les designs cités (lus sur `develop`) et sur le code de l'aperçu.
Tous les constats sont justes ; aucun n'est écarté. Ce qui a changé, et où :

| Constat | Correction | Où |
|---------|------------|----|
| B1 actions sans commande | `ui.root.open`, `ui.root.close` (cible hors écran), `ui.root.set` et `ui.root.reset` (zone sûre, échelle, direction, langue…), `ui.animation.list`, `.play`, `.stop` (et les animations déclarées en données), `ui.hit.get` ; plus `ui.file_dialog.open` et `ui.image.*` ; essai `ui_actions_have_commands` | §9, §3.10, §4 |
| M3 la demande 1 change `presentation.md` | (remplacé par DEC-279) la porte **décide avant l'écriture**, le producteur écrit lui-même ; rien n'est réécrit ; file d'injection et anneau de texte de l'interface ; un relâché suit son appui ; ce que garde le rejeu ; table des garanties tenues ; la course bornée et comptée, déclarée | §3.7, §5, §13.1, §13.5 (demande 1), §11 |
| M4 les clics et glissés passaient au jeu | sommes et boutons tenus **du jeu** dans `InputStateBoard`, lus par le jeu ; essais `ui_drag_does_not_move_game_camera`, `hud_press_is_not_a_game_press` | §3.7, demande 1 |
| M5 les mouvements sur un même élément | `Interaction.moves` (`none`, `over`, `captured`), `input_owner` d'une vue 3D (`ui` ou `game`) | §3.2, §3.7, §4 |
| M1 « une seule écriture » mal imposée | liste fermée des rôles en un fichier ; `Leaf` permis dans deux crates seulement ; `game.*` refusé au moteur ; primitives sans intention ; composé sans pointeur brut ; `ui_debug` interdit à l'éditeur ; traits de surface en données ; un essai par voie ; résumé ramené à ce que le code impose | §3.5, §4, résumé |
| M2 dépendances vers le haut | les contrats sont déclarés en couche 2 (`InputGate` dans `t3dd_input`, remplacé par DEC-279 par `InputRouter`, `FinalComposeList` dans `t3dd_present`, `NativeMenuRows` et `FileDialogRequest` dans `t3dd_platform`) | §3.21 (neuf), §3.1, §4, demandes 1, 5, 8, 23, 24 |
| M6 partage entre fils | instantané par cellule sous numéro de séquence ; cache de formes écrit par la seule sous-étape 5, lu par emprunt partagé ; tampons de tracé déplacés ; peinture par tranches disjointes | §3.22 (neuf), §5, §6 |
| M7 les listes et leurs changements | `RowChange`, remis par le composant quand son alimentation émet | §3.15.1, §4 |
| M9 boîtes de fichiers | boîtes du système par un pont de `presentation.md` (demande 24), commande `ui.file_dialog.open`, choix dans le projet resté dessiné ; G2 et G3 corrigés | §3.15, §3.15.7 (neuf), §3.19, §10, §11 |
| M8 échelle et accessibilité | règle d'échelle d'une racine selon sa taille, avec arrondi pour la netteté ; `ui_access.*` déclarés avec défauts et bornes ; vision des couleurs appliquée à la palette | §3.2, §3.17, §9 |
| M10 table de l'aperçu | refaite sur `apercu/premiere-fenetre` à `ef428199` (qui contient `apercu/texte` à `dfc3c7a9`) : `sysmenu.rs`, `labels.rs`, `shell.rs`, `ui.rs`, `drop.rs`, `pointer.rs`, la fenêtre de réglages et tous les composants ; `muda` repris de l'aperçu | §3.16, §10 |
| M11 le chiffre de 13 ms | dit relevé du journal, pas un banc ; « la cause » devenue une hypothèse | §1, §3.16, résumé |
| M12 écarts non déclarés | lecture de la spec non faite, `vello_cpu`, fichiers partagés entre lots (et la course, la possession par fenêtre, le budget de mise en page, les gestes, le presse-papiers) | §13.1 |
| M13 techniques | T-EDI-1 à 5, 7, 8, 11, 15, 18, 19, T-RND-21, T-RND-29, T-PHY-16, T-EFX-23 ; T-UI-6 en écart | §8 |
| M14 images en P4 | `ImageRef`, `UiImages`, le raccord par `ImageRef::Asset` | §3.10, §4 |
| M15 lots qui se chevauchent | table fixe des sous-étapes et points d'accroche dans `stage.rs`, remplis par chaque lot depuis ses fichiers ; exception d'une ligne déclarée ; `ui-ecrans-moteur` sans dépendance de code | §14, §13.1 |
| M16 questions | douze questions, rangées, en mots simples, une phrase sur ce que chacune change ; téléchargements, barre de Windows, lecture de la spec ajoutées ; « votre consigne » ramené à la lecture de DEC-272 ; option interdite par DEC-265 retirée ; question de GNOME refaite sans la prémisse de GTK | §13.4, résumé |
| M17 Xbox | une colonne par plateforme | §3.19 |
| M18 gestes venus du moteur étudié | signalés à la porte (question 6) | §3.16, §13.1 |
| Mineurs 1 à 21 | noms de réglages accordés ; valeurs de la charte déclarées (écarts, icônes, barres sur la vue, courbe) ; `ui.capture` en `persist` avec un fichier ; noms de capacité de `presentation.md` ; le geste de `commandes.md` cité ; T3D-6 et DEC-081 signalés ; mise en page hors budget (demande 25 à `frame.md`) ; retour de la couche vivante sans image ; survol sans effet sans image ; première ouverture comptée ; `gate_allocates_nothing` (remplacé par DEC-279 : `routing_allocates_nothing`) ; INV-5 et INV-10 ; noms de styles de texte à nous ; rangée d'édition du menu selon le focus ; Fluent dû en P3b ; poids des polices chiffré ; résumé ; GNOME sous Wayland ; chemin `copy` ; seuil de C-11 ; source des exigences | passim |

**Complément du même jour** (demandé par l'architecte de `commandes.md`) : la colonne
« Destructrice ? » du §9 est accordée à `commandes.md` amendement 43 (points 60, 62, 67, 69) et à
DEC-270 et DEC-274 ; fermer un écran ou une racine garde ses brouillons (DEC-270 : garder coûte peu) ;
la marque « ne peut pas être annulée » se montre avant d'agir, sur le contrôle (§3.5).

### 13.9 Ce que la troisième passe a changé (2026-11-30)

Après la seconde conformité (2 bloquants, 6 majeurs, 13 mineurs ;
`.claude/worktrees/comptes-rendus/conformite/interface-de-jeu-conformite-2-2026-11-30.md`), après DEC-275
et la spec éditeur §17. Aucun constat écarté ; aucune promesse retirée sans question (le glisser simulé
entre fenêtres reste le repli ; la seule perte, la touche de la course, est la question 13).

| Constat | Correction | Où |
|---------|------------|----|
| N1 une IA peut approuver à la place d'une personne | l'origine d'une entrée (`Person` ou `Session`), posée par le producteur ; une commande jouée par l'interface garde la session et les droits de l'origine ; l'accord d'une perte de travail n'accepte que `Person` (alerte du système, élément `person_only`) ; la réponse d'une boîte de fichiers garde l'auteur de qui l'a ouverte ; table par chemin ; demande 19 complétée | §3.7, §3.5, §3.15.5, §3.15.7, §3.17, §9, §13.5 |
| N2 DEC-275 | chaque objet classé dans une ligne de DEC-275 ; une forme unique de ce qui s'ouvre (`RaisedSpec`, `RaisedAsk`), deux hôtes (`system` pour l'éditeur, `layer` pour un jeu), une règle par racine ; la réserve de fenêtres ; plus de voile ni de pile dessinée dans l'éditeur ; l'en-tête à nous sur chaque fenêtre, ses zones servies au système ; le glisser-déposer du système ; demandes 26 et 27 à `presentation.md` ; spec éditeur §17 reprise (EX-15 à EX-26, Q-16 à Q-25, EDT-F18 à F32) | résumé, §1, §2, §3.2, §3.15.4 à §3.15.7, §3.16, §3.19, §3.21, §4, §5, §6, §7, §8, §9, §10, §11, §12, §13, §14 |
| N3 la septième voie de « une seule écriture » | `tools/ui-leaf-crates.txt` à trois colonnes, ne change que par un amendement validé, écrit par l'agent qui conduit ; genre `game.*` refusé dans un panneau de l'éditeur ; raccourcis locaux refusés sur un genre primitif ; trois essais | §3.5, §14 |
| N4 la touche perdue | écrite comme le retrait d'une promesse de `presentation.md` ; question 13 ; la perte écrite dans la demande 1 ; scénario de banc | §3.7, §13.1, §13.4, §13.5, §12 |
| N5 les lots du côté producteur | lots de `presentation.md` proposés et nommés dans les demandes (`entrees-porte`, `fenetre-accessibilite`, `fenetre-menu-natif`, `fenetre-boites-fichiers`, `fenetre-surfaces`, `fenetre-alertes-notifications`, `fenetre-glisser-systeme`, `fenetre-en-tete`) ; nos lots en dépendent ; `ui-surcouches` coupé en `ui-surfaces` et `ui-surfaces-systeme`, `ui-en-tete` neuf | §13.5, §14 |
| N6 un fait non établi sur DEC-272 | « lecture de l'agent qui conduit (DEC-272), à confirmer » partout | résumé, §1, §3.15.6 |
| N7 la question 3 | recommandation : garder la barre claire ; l'exception à la règle sur le code non vérifié et le vrai risque dits | §13.4 |
| N8 le fil et la licence des boîtes de fichiers | la chaîne exacte de `rfd` 0.18.0 (aucune crate D-Bus, `libdbus-1` du système chargée au lancement, précédent de `libudev`) ; le fil de Windows inscrit | §3.15.7, §10, §13.1, demande 24 |
| mineurs 1 à 3 | ordres de mémoire de Boehm écrits ; numéro de génération de la grille ; numéro du bloc des prises ; essai sur ARM | §3.22 |
| mineur 4 | arbre équilibré de blocs de hauteurs (O(k + log n) à l'insertion) | §3.15.1, réglage `ui.rows.block` |
| mineur 5 | boutons tenus de l'interface ; un relâché après `Both` va aux deux | §3.7, demande 1 |
| mineur 6 | `t3dd_present` dans les dépendances de `t3dd_ui` | §3.1 |
| mineur 7 | la possession par fenêtre : précédent de `WindowKeepAlive` cité, aucune question | §13.1 |
| mineur 8 | le remplacement de `vello_cpu` dit dans le résumé | résumé |
| mineur 9 | renvoi à la question 5 | §1, §3.5 |
| mineurs 10 et 11 | « Unreal » nommé ; « par épaisseur de lettre (normale, grasse) » | §13.4, §3.16, §13.1 |
| mineur 12 | `ui.metric.*.title_bar` gardé : hauteur de notre en-tête sur toutes les fenêtres | §3.15.6, §9 |
| mineur 13 | le mot de position du pointeur : `InputStateBoard::pointer_at`, dans `t3dd_input`, un écrivain (le fil principal) (remplacé par DEC-279 : le passage lit la position dans l'ordre de la fusion) | §3.7, §3.21, demande 1 |
| §3 du rapport : la barrière du cache de formes | dite : une barrière commune à toutes les racines entre les sous-étapes 5 et 6 | §3.22 |
| §5 du rapport : les questions | toutes relues ; 3, 6, 9, 10, 11, 12 réécrites ; 13 à 18 ajoutées ; ce qui relève de la couche du système renvoyé à `presentation.md` | §13.4, résumé |

### 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30)

Après la troisième conformité (1 bloquant, 8 majeurs, 14 mineurs ;
`.claude/worktrees/comptes-rendus/conformite/interface-de-jeu-conformite-3-2026-11-30.md`) et
`presentation.md` amendement 14 (commit `cc467214`, point 14.16 : un seul propriétaire par chose ; ses
dix points pour l'interface appliqués tels quels). Aucune promesse retirée sans être dite : ce qui
passe à `presentation.md` y est tenu.

| Constat ou point | Correction | Où |
|------------------|------------|----|
| B1 deux chemins vers les droits d'une personne | l'action d'un avis joue sous la session qui l'a posé ; toute réponse écrite par une commande porte `Session` ; aucune commande ne répond une alerte ; chaque chemin rejoué ; essais `notice_action_keeps_poster_session`, `command_written_answer_is_session` | §3.7 (trois règles, table), §3.15.5, §4, §9, demande 1 |
| accord (1) les noms | types de `presentation.md` 14.1, déclarés dans `t3dd_platform` ; l'interface n'en déclare aucun | §3.21, §4 |
| accord (2) les commandes | `ui.alert.answer`, `ui.alert.list`, `ui.file_dialog.open` retirées ; `ui.raised.*`, `ui.menu.open`, `ui.notice.*` appellent `system_ui.*` | §9, §3.15.5, §3.15.7 |
| accord (3) les réglages | `ui.raised.pool`, `.pool_keep_ms` retirés ; `ui.raised.max_work_share_permille` à 1 000 ‰ avec la raison de `presentation.md` (le chiffre d'Unreal retiré) ; `ui.tooltip.host` seul réglage des bulles ; `ui.alert.arm_delay_ms` neuf (1 000 ms) | §9 « Réglages » |
| accord (4) l'en-tête | la carte `WindowPartMap` publiée par l'interface ; `WindowPartSource` et `part_at` retirés ; `SystemMenu` ; `window.button` selon la question 12 de `presentation.md` | §3.15.6, §3.21, §3.22, §5, demande 27, lot `ui-en-tete` |
| accord (5) la réserve et le placement | la réserve de `presentation.md` ; `place_floating` remplacé par `place_raised` | §3.15.5, §4, §6 |
| accord (6) les replis | ouverts par l'interface sur `absent` ; réponse de son dialogue d'origine `Person` sur la même demande ; défaut jamais destructeur ; armement | §3.15.5 |
| accord (7) les affirmations corrigées | Wayland (question 16 de `presentation.md`), la fenêtre clé de macOS, `show_window_menu` sous X11, `ashpd` sans `libdbus-1`, le fil `t3dd-os-dialog` | §3.15.4 à §3.15.7, §3.19, §8, §10, §13.1 |
| accord (8) les lots | ceux de `presentation.md` 14.12 ; `ui-surfaces-systeme` réduit à la part de l'interface | §14 |
| accord (9) les dépendances | la liste unique de `presentation.md` 14.11 ; les cinq qui y manquent demandées (demande 28) | §10, §13.5 |
| accord (10) les questions | 2 fondue dans la 17, 3 et 10 dans la 13 de `presentation.md` ; 14 posée une seule fois, ici | §13.4 |
| M2 le bouton par défaut | « Annuler » par défaut et focalisé ; armement ; `enter_never_approves_loses_work` | §3.7, §3.15.5 |
| M3 zéro allocation sur l'hôte `system` | la racine vit avec sa fenêtre ; rangées dans une réserve ; instantané borné ; « autre taille » dit ; essai rejoué | §3.15.5, §6, §9 |
| M4 la fenêtre clé | la règle de la chaîne dans `CloseRules` ; `click_in_list_keeps_it_open` | §3.15.5, §4, §11 |
| M5 le glisser du système | « Wayland compris » retiré ; la cible par `presentation.md` 14.16 ; le coût de la question 11 corrigé | §3.15.4, §3.19, §13.4 |
| M6 `libdbus-1` | `ashpd` ; `rfd` retiré sous Linux, et ses fils | §3.15.7, §10, §13.1 |
| M7 la demande 23 | « aucune barre de menus » seulement ; les boutons renvoyés à la demande 27 et à la question 12 | §13.5 |
| M8 un seul questionnaire | six questions posées (4, 5, 12, 13, 14, 15) ; 2, 3, 10 fondues ; 1, 6, 7, 8, 11, 16, 17, 18 en défaut retenu ; 9 plus tard ; table en tête | résumé, §13.4 |
| mineurs 1 à 14 | Fenwick du lot `ui-rangees` ; essai de la bulle déplacé à `ui-surfaces` ; `ui-debogage` dépend de `ui-surfaces-systeme` ; liste de DEC-269 ; `show_window_menu` sous X11 ; fils de `rfd` sous Linux (tombés avec M6) ; barres posées sur la vue 3D classées ; le résumé dit la limite de l'accessibilité du système ; le rejeu sous la session qui le lance ; le partage du clavier dans le champ qui propose (`Shares`) ; `ui.raised.pool` retiré ; question 2 et ce que tirent les bibliothèques ; mots des questions 1, 9, 11, 13 ; les services de texte du système ; l'hôte `system` refusé dans un jeu sans `system_ui` | passim |
| **Passe courte du 2026-11-30**, après la conformité ciblée des deux designs (`interface-et-presentation-14-conformite-ciblee-2026-11-30.md`), faite dans les deux fichiers pour qu'ils restent accordés | **MA** : la carte de l'en-tête n'alloue plus à chaque publication (l'écrivain `WindowPartWriter` recycle `system_ui.header.map_slots` cartes ; publication différée et comptée si toutes sont lues ; `ui_stage_allocates_nothing` joué pendant un redimensionnement) ; **MP1** : accord sur la demande 1 (texte versé et lot complété par `presentation.md`, `fenetre-L1` ajouté) ; **MP2 / m6** : le glisser-déposer de la question 11 devient « sous condition » (winit 0.31 en Rust sûr s'il est publié au départ du lot, sinon FW16 et FA10 décidées alors avec leur dossier) ; **m1** : ce qui protège d'un clic en route sur la feuille de macOS, et la limite ; **m2** : la réponse du dialogue de repli par `FallbackAnswerPort::answer`, origine recopiée de l'événement, identifiant de la demande, essai `fallback_answer_copies_event_origin` ; **m3** : l'avis de fin d'une tâche lancée par une session joue sous elle ; **m4** : `CloseCause::Reclaimed` écrit, la demande et le « non vérifié » retirés ; **m5** : la question 14, option 2, dit son coût en code non vérifié, la bulle de Windows (un titre et quelques lignes) et renvoie Linux à la question 19 de `presentation.md` ; **m7** : mots des questions 5, 12, 13, 15 ; une alerte `person_only` jamais par `zenity` (m-P1 de la couche) | §3.7, §3.15.4, §3.15.5, §3.22, §4, §13.4, §13.5, §13.7, §14, résumé |
| **Seconde conformité ciblée** (`interface-et-presentation-14-conformite-ciblee-2-2026-11-30.md`) et `editeur.md` §18 corrigée | **B1** : la porte suit elle-même les changements de cible déclarés, entrée par entrée (tables de prises et de transitions, mot de transition, réglages `ui.hit.prise_slots` et `ui.hit.transitions_max`, sept essais) ; l'exception à EX-14 réduite au changement de cible imprévisible, moins bien qu'Unreal dans un seul cas, tranché par le mainteneur (élargi aux deux sens par la seconde lecture, puis remplacé par DEC-279 : plus d'exception à EX-14) ; **M1** textes périmés ; **M2** comptes dans `ui.stats`, essais, seuil ; **M4** le sélecteur de couleur comme Unreal (fenêtre à notre en-tête, non modale, valeur et pas d'annulation à chaque fermeture, EDT-F38 évité) ; **M5** sélection, Échap, validation au clic dehors, icônes directionnelles, nœud accessible par rôle, pointeur commun à la vue, dans le corps ; **M6** F17, F18, F27, F36, F45, EX-19 (verrouillage et capture à concevoir au lot), EX-31 ; **M7** réglages de bulle sans effet dits, `[tooltip]` bloquée ; **M8** demande 29 à `editeur.md` ; m2, m3, m4, m7, m8, m9, m11, m12 ; EDT-F36 à F40, Q-32, Q-33, §18.9 | §3.5, §3.7, §3.8, §3.15.1, §3.15.3, §3.15.5, §9, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14, résumé |
| **Seconde lecture de la seconde conformité ciblée** (même rapport, section « Seconde lecture ») | (tout ce qui suit sur la voie « tout de suite » est retiré par la ligne DEC-279, ci-dessous) **S1** : le reste dit dans ses deux sens (perdue, ou donnée à l'application), moins bien qu'Unreal dans les deux ; réduit par la republication des prises à la fin de la sous-étape 3 ; le sens « application » compté par les traces de la porte (`ui.input_misrouted_to_app`, `ui.hit.app_trace_slots`) ; les deux voies et leur prix écrits pour le mainteneur ; **S2** : chaque portée publie ses transitions ; **S3** : la couverture par le numéro d'ordre, la place des champs du mot de transition, l'ordre des deux fils imposé dans l'essai ; **S4** : §3.22 (tables, prise d'arrivée dans la grille, mot à plusieurs écrivains, traces), le numéro de prise dans l'enregistrement (demande 1) ; **S5** : chaque essai dans la ligne de son lot ; EX-19 (la ligne du rapport) ; n1 à n7 ; « l'application » pour ce que l'on fabrique, dans les sections touchées | résumé, §3.7, §3.15.5, §3.22, §5, §9, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14 |
| **DEC-279, la réponse du mainteneur (« comme Unreal »), et la lecture finale** (`interface-et-presentation-14-conformite-ciblee-3-2026-11-30.md`) | la voie (b) : chaque entrée livrée une par une, dans l'ordre, à ce qui a la main à cet instant, décidé par l'interface ; le passage de routage dans un lot court avant chaque pas et chaque image (demande 30 à `frame.md`) ; l'attente derrière une entrée dont l'effet ne se connaît qu'à l'étape ; les demandes de main publiées une fois par étape ; la capture du pointeur par l'application et les sommes capturées (C-7 tenu) ; EX-14 tenue sans exception ; l'exception à EX-11 dite à sa vraie taille ; la mécanique de la voie (a) retirée (prises et transitions publiées pour les producteurs, mot de transition, traces, republication en fin de sous-étape 3, `ui.hit.prise_slots`, `ui.hit.transitions_max`, `ui.hit.app_trace_slots`, les comptes `input_misrouted`, `input_misrouted_to_app`, `prise_overflow`, `transition_contended`, `trace_overrun`) ; M1, M2, M3 tombés avec elle ; M4 (demande 31 à `commandes.md`, `ui.root.open`) ; n1, n2, n5 (les réglages de l'anneau routé), n9 versés ; n3, n4, n6, n7, n8 sans objet | résumé, §3.7, §3.22, §5, §6, §7, §9, §11, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14 |
| **Conformité DEC-279** (`interface-et-presentation-14-conformite-dec-279-2026-11-30.md` : 3 bloquants, 8 majeurs, 10 mineurs), reprise par un second architecte | **B1** : la borne de l'image (`image_started`, `hand_published`), aucun passage ne route pendant que l'étape peut changer la main ce qui est arrivé après le début de son image ; **B2** : l'anneau routé plein versé dans les sommes, jamais d'arrêt ; **B3** : « reste à router », relance à chaque publication, toute entrée qui fait attendre demande une image, la question de choix par la boîte et sa réponse par une place gardée, `routed_until` pour les minuteries ; **M1** : l'entrée qui active, déclarée par rôle (`changes_hand`, `activates_on`, `may_refuse_close`, `hand_neutral`), dix familles ; **M2** : le prix à la formule (de s à T + s + w, environ une image et demie au pire), la caméra suspendue, l'image retardée de w, le repos ; **M3** : la capture retirée à l'arrivée de la touche par son producteur, ou par l'étape à l'instant, la molette, le reste des deux fils à sa taille ; la seconde chose à trancher retirée ; **M4** : la caméra au curseur libre par relevés prouvés, demande 32 à `presentation.md` ; **M5** : écrivains des sommes, « un mouvement marqué va toujours à l'application » ; **M6** : les promesses de `frame.md` et `commandes.md` dites et mises dans la liste du mainteneur, la variante retirée ; **M7** : `entrees-porte` avant le lot de `frame.md` ; **M8** : `input.routed_full`, `route.read_retries_out` ; m1 à m10 ; et, pour réduire le prix sans rouvrir de reste : la main publiée au départ de l'étape ou après sa sous-étape 3, les entrées qui ne comptent pas et la zone calme | résumé, §3.7, §3.21, §3.22, §4, §5, §6, §7, §9, §11, §12, §13.1, §13.3, §13.5, §13.11, §14 |
| **Seconde lecture de la conformité DEC-279** (même rapport, section « Seconde lecture » : 0 bloquant, 6 majeurs, 8 mineurs), reprise par un troisième architecte | **S1** : un passage ne route rien du tout tant que la main de l'étape lancée n'est pas publiée, aucun lot de routage entre la borne et le lancement, rejoué ; **S2** : la boîte lue jusqu'à la marque du départ (`inbox_mark`), un passage arrêté ne reprend que sur la publication qui répond à son arrêt (`route.relaunch_before_answer`), rejoué ; **S3** : les deux restes à leur taille (la manette en repli sous Windows, environ 8 ms ; la table pleine, fermée du côté sûr), la source juste (spec `presentation-et-latence.md` §4.1), l'injection sans équivalent ; **S4** : la marque `keeps_capture`, contrôlée à l'enregistrement, seuls les raccourcis qui peuvent retirer la capture la suspendent, le reste dit moins bien qu'Unreal (`route.capture_suspended_then_kept`) ; **S5** : g et le clic qui attend la mise en page au prix (vii), l'interface immobile dans la demande 32, l'interface qui bouge dite, le pointeur capturé ou pris qui n'attend pas ; **S6** : le lot d'étape sans image (demande 30 (d), `route.stage_only_lots`), la pause, l'arrêt du moteur, le retrait du module ; **n1** à **n8** : la relecture fausse au plus une image, la règle imposée à `entrees-L4`, le `[à vérifier]` dans le texte du mainteneur, la liste de 14.18, le résumé, la phase `ui_stage`, l'historique marqué, la source juste ; la table des cas tenue à jour | résumé, §3.7, §3.22, §4, §5, §9, §11, §12, §13.1, §13.5, §13.7, §13.11, ce tableau |
| **Troisième lecture de la conformité DEC-279** (même rapport, section « Troisième lecture » : 0 bloquant, 6 majeurs, 13 mineurs), reprise par un quatrième architecte | **T1** : un réveil de l'étape reçu pendant un lot de routage est retenu et lance un lot à sa fin, sans condition d'arrivée ; jamais de relance sur le seul « reste à router » ; rejoué ; **T2** : l'état de l'étape est une seule entrée possédée, le lot d'étape sans image ne part jamais pendant un lot qui porte l'étape, la borne posée en la tenant (ce qui retire la règle à part des « deux images en vol ») ; rejoué ; **T3** : `hand_neutral` accepté seulement sur la liste des commandes neutres que tient le module `ui`, refus `ui.shortcut_neutral_mark_refused` ; le seul reste, un module dont le code ment, dit ; **T4** : le routeur retiré à l'arrêt du module `ui`, quelle qu'en soit la cause, et où vont les entrées ; **T5** : la manette, une image en pause, le programme et son heure passée, partout ; **T6** : la souris soumise au mainteneur, (a) recommandée, (b) dite avec son prix et ce qu'elle change ; **t1** : chaque essai neuf a sa faute ; **t2** : « ne peut lancer aucune image », et ce que l'étape sans image a sali se peint après ; **t3** : un seul nœud pose les mots de l'étape après toutes les racines ; **t4** : la file commune, demande acceptée en `presentation.md` 14.16 (5) ; **t5** : `ui.root.close` marque, l'étape ferme après la lecture de la boîte ; **t6** : la table des accords tient chaque accord possible (2 Kio), le réglage `ui.route.capture_break_chords`, le compte `route.capture_break_overflow` et leur essai retirés ; **t7** à **t9** : les listes du mainteneur complètes ; **t10** : s + w à T + s + w ; **t11** : une seule liste des restes ; **t12** : le protocole de la relance dans la demande 1 ; **t13** : la réserve de la file commune dans le résumé | résumé, §3.7, §3.22, §4, §6, §9, §13.1, §13.5 (demandes 1, 30, 31), §13.11, §14, ce tableau |
| **Quatrième lecture de la conformité DEC-279** (même rapport, section « Quatrième lecture » : propre, 0 majeur, 5 mineurs), reprise par l'architecte, brouillon | **q1** : le clic qui attend la mise en page n'est plus dit moins bien qu'Unreal (il le lit à l'image suivante, sur la même grille ; ici il part plus tôt) ; **q2** : la voie écartée s'appelle « tout de suite », (a) et (b) ne nomment plus que la question de la souris ; **q3** : le résumé dit le coût de la voie (b), le travail de l'interface sans image (`frame.md`) et `ui_stage` (`commandes.md`) ; **q4** : au retrait du routeur, ce que la boîte tenait est compté (`input.router_removed_dropped`, `InputRouter::left_in_box`) et chaque lecture par différence repart des sommes d'origine du moment (essais `router_removed_counts_what_the_box_held`, `router_removed_camera_does_not_jump`) ; **q5** : les modificateurs tenus connus du producteur, `[à vérifier au lot entrees-L4]`, et le repli d'un accord sans bit (`route.capture_break_fallback`, essai `pad_chord_suspends_on_the_safe_side`) ; aucune promesse retirée | résumé, §3.7, §9 (`ui.stats`), §13.5 (demande 1), §13.11, ce tableau |
| **Cinquième lecture de la conformité DEC-279** (même rapport, section « Cinquième lecture » : 2 majeurs, 3 mineurs), reprise par l'architecte, brouillon | **M1** : le repli « modificateurs inconnus » dit à sa vraie taille (une touche seule d'un raccourci qui rend la souris arrête la caméra à chaque appui, compté) dans le résumé, au §3.7, dans la table des cas et au §13.11 (1) ; **M2** : `router_removed_counts_what_the_box_held` et `router_removed_camera_does_not_jump` dans la liste des essais de la demande 1, `pad_chord_suspends_on_the_safe_side` à la ligne du lot `ui-entrees` ; **m1** : les points du prix au §13.11 (1) en tirets, (a) et (b) ne nomment plus que la souris ; **m2** : au retrait du routeur, chaque lecture par différence retire de son départ ce que les sommes de l'application et les sommes capturées ont reçu depuis sa dernière lecture ; **m3** : « chaque accord d'une touche et de modificateurs », « le seul cas où un accord hors de la table arrête la caméra », `ui.stats` compte les deux replis ; aucune promesse retirée | résumé, §3.7, §4 (croquis), §9 (`ui.stats`), §13.5 (demande 1), §13.11, §14, ce tableau |

