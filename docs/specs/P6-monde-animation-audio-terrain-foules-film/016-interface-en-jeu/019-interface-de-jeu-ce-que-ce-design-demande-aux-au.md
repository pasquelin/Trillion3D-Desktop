# interface-de-jeu — 13.5 Ce que ce design demande aux autres designs … 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30) (partie 1/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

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
   ne le prend pas, sans coût éteint ; son poids est mesuré à son premier lot ; `docs/regles/
   16-decoupage-en-crates.md` l'inscrit à la validation. (2) **Le champ de nombre** : le point toujours décimal, la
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

