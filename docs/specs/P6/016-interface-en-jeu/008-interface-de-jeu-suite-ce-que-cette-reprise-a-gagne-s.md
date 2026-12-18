# interface-de-jeu — 3.8 Le texte, les polices, les glyphes, les icônes, les messages … 3.14 L'interface dans le monde et le multijoueur : les points d'accroche (P6b) (partie 1/2)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

**Ce que cette reprise a gagné sur le brouillon, sans rouvrir de reste** (C) : le passage ne s'arrête
que pour une entrée qui **active** un élément qui peut changer la main, selon sa déclaration, et jamais
pour un raccourci marqué `hand_neutral` ni pour un rôle qui ne change jamais la main ; l'étape publie
sa main **à son départ** quand rien ne peut la changer, sinon après sa sous-étape 3 au lieu de la
sous-étape 7 (s plus court : la mise en page, le texte et la grille sortent de l'attente) ; la
publication **relance** le passage aussitôt (le brouillon attendait le passage suivant, jusqu'à un pas
de plus : l'attente au pire passe d'environ 1,6 image à environ 1,5) ; les entrées qui ne comptent pas
ne font partir aucun lot (zéro lot pendant une partie à la souris capturée sans touche, zéro lot au
repos tant que la souris ne change pas d'élément sensible, là où le brouillon en lançait un par
période de l'écran) ; la caméra au curseur libre garde sa relecture dans le cas prouvé. **Le prix qui
reste** est celui de la liste ci-dessus ; rien n'en est mesuré.

- **ce que ce routage fait mieux que l'app de référence** (règle 2 ; seulement ce qui est vrai et a sa mesure ou
  son essai, m3) : il ne tourne pas quand rien n'arrive, ni quand la souris bouge sans rien changer,
  là où l'app de référence relève ses messages à chaque image (`ui.stats`, passages à zéro au repos,
  `bench/interface-au-repos`) ; une entrée sans destinataire est comptée et lisible
  (`ui.input_unclaimed`, essai `stats_report_unclaimed_entries`), là où l'app de référence la perd sans trace ;
  Échap qui ferme une surface rend la lettre suivante au focus de l'historique, là où l'app de référence la perd
  (essai `escape_closes_then_letter_goes_to_the_returning_focus`) ; une entrée arrivée après l'heure
  d'un appui long attend que l'étape ait décidé de lui (essai `long_press_menu_then_letter_goes_to_it`) ;
  la caméra à la souris capturée garde la relecture d'avant l'envoi, que l'app de référence n'a pas (sa caméra est
  mise à jour à la fin du travail du monde, `frame.md` §3.12 ; `bench/latence`, scénario « caméra
  capturée », contre la borne calculée de l'app de référence que publie le protocole de C-7) ; l'âge de chaque
  entrée, porté par son enregistrement jusqu'à la commande l'application, se lit dans le relevé de
  la frontière (`presentation.md` §3.10). Garder l'ordre d'une touche et d'un clic n'est **pas** un
  gain sur l'app de référence, qui traite aussi ses messages un par un : c'en est un sur la voie écartée.

**Chaque cas, rejoué** (la liste de la conformité DEC-279, point 1, et les cas de même famille ; « la
main » : la table publiée ; « attend » : jusqu'à la publication nommée, que le passage relance) :

| Cas | Qui décide | Où attend la suite | Essai |
|-----|------------|--------------------|-------|
| Tab, puis une lettre ; deux Tab, puis une lettre | le passage (voisins de Tab) | rien n'attend | `tab_then_letter_same_image_goes_to_field`, `two_tabs_then_letter_goes_to_the_second_field` |
| un clic dans un champ, puis une lettre ; Tab hors d'un champ vers l'application | le passage (la grille : prend le focus) | rien n'attend | `click_in_field_then_letter_same_image_goes_to_field`, `tab_out_of_field_then_letter_goes_to_game` |
| Échap qui ferme une surface qui ne refuse jamais, puis une lettre | le passage (l'historique du focus) | rien n'attend | `escape_closes_then_letter_goes_to_the_returning_focus` |
| Échap sur une surface qui peut refuser ; une validation refusée | l'étape | la main de l'image qui traite Échap | `escape_on_refusing_surface_waits`, `refused_close_then_letter_stays_in_dialog` |
| le relâché qui finit une prise, puis un clic | le passage | rien n'attend | `capture_end_then_click_goes_under_pointer` |
| un relâché, une répétition, un appui tenu pendant que la main change | le passage (boutons tenus) | rien n'attend | `release_follows_its_press`, `key_repeat_follows_its_press` |
| un bouton activé au relâché, à l'appui, à Espace, à Entrée, puis une lettre | l'étape | la main de l'image qui le traite | `release_activates_then_letter_goes_to_new_window`, `button_opens_window_then_letter_goes_to_it` |
| un double clic sur une rangée qui ouvre, puis une lettre | l'étape | idem | `double_click_opens_editor_then_letter_goes_to_it` |
| un raccourci qui joue une commande, puis des lettres ; un raccourci `hand_neutral` | l'étape ; le passage pour le neutre | idem ; rien n'attend pour le neutre | `shortcut_opens_palette_then_letters_go_to_it`, `hand_neutral_shortcut_never_holds` |
| la personne marque `hand_neutral` un raccourci qui ouvre une palette (T3) | le registre des raccourcis, à l'enregistrement | refusé (`ui.shortcut_neutral_mark_refused`) : le raccourci fait attendre, la lettre suivante va à la palette | `hand_neutral_refused_on_unlisted_command` |
| un appui long, un dépôt, une action d'assistance, une fermeture de fenêtre | l'étape | idem | `long_press_menu_then_letter_goes_to_it`, `drop_then_letter_goes_to_the_opened_dialog` |
| un rôle qui ne déclare rien | l'étape | à l'appui et au relâché | `undeclared_role_holds_on_press_and_release` |
| un élément au-delà de la table ; une cellule pleine | l'étape (question de choix) | la réponse publiée avec la main | `focus_map_overflow_holds_never_misroutes`, `exact_hit_question_answered_by_next_publication` |
| une minuterie ou une commande qui ouvre un dialogue pendant l'étape ; une lettre arrivée après le lancement de l'image, ou pendant le dernier passage d'avant la borne sans qu'il l'ait vue ; un passage de pas qui part pendant l'étape | l'étape | la main de cette image : le passage ne route rien du tout avant elle | `pass_during_stage_waits_for_its_publication`, `timer_opens_dialog_then_letter_goes_to_dialog`, `command_opens_field_then_letter_goes_to_field` |
| un passage en vol quand l'image est due | le conducteur | la borne attend sa fin ; aucun lot de routage entre la borne et le lancement | `image_bound_set_before_image_lot`, `no_routing_lot_between_bound_and_launch` |
| une lettre routée par un passage fini avant la borne, son champ fermé par l'étape | le passage d'avant l'image | lue par l'étape avant la fermeture | `letter_before_close_is_read_before_the_close` |
| la main publiée au départ de l'étape, puis une entrée qui fait attendre routée pendant que la sous-étape 1 lit | l'étape suivante (la boîte lue jusqu'à la marque du départ) | la main qui porte une marque au-delà de cette entrée ; une relance plus tôt ne route rien | `stage_reads_inbox_up_to_its_start_mark`, `held_pass_resumes_only_on_its_answer` |
| un passage qui lit la main d'avant et pose « reste à router » juste après la dernière publication de l'étape, au repos | le passage (il relit) ou l'étape (elle voit « reste à router ») | jamais la prochaine arrivée : l'un des deux relance | `pending_set_after_publication_is_never_missed` |
| une publication de l'étape pendant qu'un lot de routage est en vol, le passage de ce lot ayant lu la main d'avant (T1) | le conducteur (réveil retenu) | un lot part à la fin de celui en vol, sans condition d'arrivée ; jamais de relance sur le seul « reste à router » | `publication_during_routing_lot_relaunches_at_its_end` |
| deux images en vol ; deux étages de sortie avec une étape chacun | le conducteur (il ne pose une borne qu'en tenant l'état de l'étape) | la borne suivante après la main précédente ; aucun routage tant qu'une borne est ouverte | `image_bound_set_before_image_lot` (variante à deux étages, quand ils existeront) |
| la fenêtre réduite pendant que l'étape tourne dans un lot d'image, un passage arrêté pendant elle (T2) | le conducteur (l'état de l'étape, une seule entrée possédée) | le lot d'étape sans image attend la fin du lot d'image, puis part si « reste à router » est encore posé | `stage_only_lot_never_overlaps_image_lot` |
| plusieurs racines sur un même étage (t3) | un seul nœud de l'étape | `hand_published` posé après la main de toutes | `hand_published_after_every_root` |
| `ui.root.open` ; une racine fermée par l'interface pendant qu'une entrée l'attend | l'étape suivante | sa main ; la réponse est publiée, l'entrée comptée non prise | `root_open_changes_hand_at_next_stage`, `held_pass_resumes_only_on_its_answer` |
| `ui.root.close` par une commande, une lettre déjà routée vers un champ de la racine (t5) | l'étape suivante (boîte lue, puis fermeture) | la lettre livrée au champ, puis la racine fermée | `letter_routed_before_root_close_reaches_its_field` |
| un clic dans une fenêtre dont la géométrie change à cette étape ; l'interface qui bouge à chaque image | le passage, sur la géométrie de cette image | la géométrie de cette image (prix (vii)) | `click_waits_for_geometry_of_its_image` |
| un clic sous une capture de l'application ou une prise de l'interface | le passage | rien n'attend la géométrie | `captured_or_held_pointer_never_waits_for_geometry` |
| une partie en pause, la souris sur sa vue, un clic de l'éditeur | le passage (anneau routé plein versé) | rien n'attend l'application | `paused_app_never_blocks_ui_routing` |
| Entrée enfoncée et relâchée, « a », puis plus rien | l'étape, puis le passage relancé | une publication, jamais plus | `held_pass_resumes_without_new_arrival`, `held_entry_always_requests_an_image` |
| une entrée qui fait attendre vers une fenêtre réduite, ou sans sortie (essais, `ui.input.simulate`) | l'étape, dans un lot d'étape sans image | sa main | `held_entry_with_hidden_window_is_answered`, `held_entry_without_output_is_answered` |
| l'arrêt du moteur pendant une attente | personne | rien à router | — |
| l'arrêt du module `ui` pendant une attente, quelle qu'en soit la cause, son propre arrêt compris ou non (T4) | l'hôte des modules retire le routeur ; la frontière | tout ce qui attendait et tout ce qui suit va à l'application, dans l'ordre, comme sans interface ; la boîte part avec l'interface | `router_removed_while_held_delivers_in_order`, `router_removed_when_ui_fails_while_held` |
| une touche tenue dont le relâché attend derrière un arrêt | la minuterie de l'étape, sur `routed_until` | la publication suivante | `nav_repeat_never_fires_past_a_pending_release` |
| un raccourci de l'éditeur qui reprend la souris pendant une partie lancée | le producteur des touches baisse le mot (même fil que la souris) ; l'étape décide de la touche | le mouvement qui suit attend le passage | `break_chord_stops_camera_at_once` |
| un raccourci marqué `keeps_capture` pendant une partie lancée ; un raccourci non marqué qui garde finalement la capture ; un accord qui ne suspend pas (P seul quand Ctrl+P suspend) | l'étape ; le producteur ne suspend pas, suspend, ne suspend pas (la table tient chaque accord d'une touche et de modificateurs, t6), sauf si le producteur ne connaît pas les modificateurs tenus (`[à vérifier au lot entrees-L4]`) : il suspend alors, par le repli | la caméra continue ; s'arrête puis rattrape (moins bien que l'app de référence, compté) ; continue, ou, par le repli, s'arrête à chaque appui puis rattrape (compté, `route.capture_break_fallback`) | `keeps_capture_shortcut_never_stops_camera`, `keeps_capture_refused_on_capture_command`, `break_table_holds_every_chord` |
| une capture retirée par une commande, une minuterie, une couche modale | l'étape, à l'instant | le mouvement d'après attend le passage | `stage_lowers_capture_at_decision` |
| la molette sous capture ; un clic ou une touche pendant la capture | le producteur (sous le mot) ; le passage | dans l'ordre | `captured_wheel_follows_capture_word`, `app_key_and_click_keep_system_order` |
| un accord injecté, ou un bouton de manette, qui suspend la capture pendant que la souris réelle bouge | le fil de l'accord, puis le passage | **le reste (1) ci-dessous** | `capture_after_break_counted` |
| le curseur libre sur une vue, à la relecture ; le pointeur qui sort de la zone à cet instant | les relevés, prouvés | rien, ou le cas d'avant ; **le reste (2) ci-dessous** | `free_cursor_camera_rereads_what_a_pass_would_route`, `free_cursor_excursion_over_hud_never_reaches_camera` |
| une touche que personne ne prend | le passage | comptée, jamais donnée | `key_nobody_takes_is_counted_never_twice` |

**Ce qui reste, et rien d'autre.** Une entrée n'est jamais perdue faute de destinataire sans être
comptée, jamais donnée deux fois, jamais à une surface fermée, jamais à une autre main que celle que
l'interface a décidée pour elle, dans l'ordre de la fusion : la promesse EX-14 de `presentation.md`
(« un appui plus bref qu'une image n'est jamais perdu ; ordre gardé ») est tenue **sans exception**,
l'interface installée comme sans elle (l'application, elle, perd ce qu'elle perdrait sans interface
quand son anneau déborde : `input.routed_full`). **Pour chaque touche, chaque bouton, chaque clic, la
molette hors capture et le texte, il n'y a aucun reste** : chacun attend que l'interface dise à qui il
va, quand un passage tourne pendant une étape (il ne route rien), quand la main est publiée au départ
de l'étape (la boîte lue jusqu'à la marque), quand l'étape ne tourne pas (le lot d'étape sans image),
quand l'application ne lit plus (l'anneau routé plein versé), quand un passage est relancé trop tôt (il
ne route rien), quand une publication arrive pendant un lot de routage (le réveil retenu), quand la
fenêtre se réduit pendant une étape (une seule étape à la fois), quand le module `ui` s'arrête (tout
va à l'application, dans l'ordre). **La liste unique des restes** (t11 ; « Ce qui reste de la capture »
et la relecture du curseur libre, plus haut, y renvoient) : **deux cas, qui ne touchent que le
mouvement de la souris, jamais un appui**, chacun à sa vraie taille et compté, et **tous deux propres
à la voie choisie pour la souris**, que le mainteneur tranche (§13.11 (1), T6 : si la souris attend
elle aussi, il n'en reste aucun) : (1) **sous capture, un accord qui la suspend venu d'un autre fil
que la souris** (une manette, une injection) : la caméra tourne encore pendant le délai de lecture du
fil de l'accord, environ 8 ms pour une manette en repli sous Windows, jusqu'à une image quand la
simulation est en pause, et, pour un programme, le temps de son appel plus l'heure passée qu'il donne
lui-même (« Ce qui reste de la capture », plus haut, avec la comparaison : l'app de référence, qui lit les manettes
une fois par image, ne fait pas mieux pour la manette ; il n'a pas d'injection) ; c'est l'incertitude
que la fusion a, pour toute entrée, entre deux fils (`presentation.md` §3.10) ; (2) **au curseur libre,
la relecture d'avant l'envoi** peut montrer pour une image un mouvement que le passage donne ensuite au
HUD, quand le pointeur sort de la zone à cet instant, sur le décalage des deux fils du mouvement et de
la position ; l'image suivante le reprend, et aucune entrée n'en est mal routée : **moins juste
que l'app de référence sur ce seul mouvement** (il n'a pas cette relecture, donc pas ce décalage), mais une caméra
plus fraîche. **Ce qui n'est pas un reste mais un coût moins bon que l'app de référence**, rien n'y étant mal dirigé :
la caméra arrêtée derrière un raccourci non marqué `keeps_capture` dont la commande garde finalement
la capture, de s + w à T + s + w (S4), et de même derrière un accord qui n'a pas de bit dans la table,
ou derrière une touche seule d'un tel raccourci quand le producteur ne connaît pas les modificateurs
tenus (le repli de q5, `route.capture_break_fallback`) ; les autres sont au prix (« Ce que coûte la voie
choisie »).
Enfin, **la règle suppose un code qui dit vrai** : les rôles (une liste fermée, vérifiée à l'inscription,
`role_hand_declaration_matches_its_intents`) et les listes des commandes neutres et des commandes qui
touchent la capture, que seul le code d'un module remplit ; la personne ne peut rien déclarer à tort
(ses marques sont refusées hors de ces listes, `hand_neutral_refused_on_unlisted_command`,
`keeps_capture_refused_on_capture_command`) ; un module dont le code inscrit à tort une commande est en
défaut : compté et nommé au journal (`route.declared_neutral_changed_hand`,
`route.declared_keeps_capture_released`), et **dans ce seul cas une touche qui suit peut aller au
mauvais endroit**. Hors de cela, ni pour le clavier et la souris réels, qui partagent leur fil (sous la
règle acceptée par `entrees-L4`, `[à vérifier à ce lot]`), ni pour rien de ce que décide l'interface,
il n'y a de reste.

**Ce que l'application ne voit pas, et les vues 3D.** La règle, écrite une fois :
ce que le passage donne à l'interface n'atteint jamais l'application, ni par l'anneau routé, ni par ses
sommes, ni par ses boutons tenus ; essais `ui_drag_does_not_move_game_camera` (un glisser de curseur d'interface
pendant qu'une commande de caméra lit le mouvement de la souris : la caméra ne bouge pas) et
`hud_press_is_not_a_game_press`. `Interaction` porte deux réglages d'entrée par élément :

- `moves` : `none` (défaut : l'interface ne voit que l'entrée et la sortie du pointeur), `over` (chaque
  mouvement sur l'élément va à l'interface, avec une demande d'image : une surface libre dont les
  câbles, les clés de courbe et les ports se survolent, alors que ce sont des traits et non des
  éléments ; une ligne de temps dont la tête suit le pointeur ; une vue de l'éditeur dont les poignées
  d'un manipulateur s'allument au survol, T-EDI-7), `captured` (seulement pendant une prise). Une
  surface libre qui demande `over` fait son propre choix sous le pointeur par son index spatial
  (§3.15.2) ; l'étape ne lit, pour le survol, que le dernier mouvement de chaque pointeur d'une image
  (les mouvements intermédiaires ne servent qu'au glisser), et les demandes d'image se fondent en une
  par image (`ImageRequestHandle`) : une souris à 8 000 Hz sur une surface ne coûte qu'une image par
  image affichée ;
- pour un élément `View` (une vue 3D posée dans l'interface), `input_owner` : `ui` (la vue de
  l'éditeur : caméra, sélection et manipulateurs sont des outils de l'éditeur, joués par ses commandes ;
  défaut d'une vue posée par un composant de l'éditeur) ou `game` (l'image d'un jeu montrée dans
  l'interface, et toute vue d'un jeu : sous elle, le pointeur va au jeu comme hors de l'interface ;
  défaut d'une vue d'un jeu) ; une vue `game` qui a le focus (on a cliqué dedans) laisse le clavier au
  jeu : sa table de touches prises est vide. Le propriétaire se change par `ui.element.prop.set`
  (`input_owner`). Les entrées de l'éditeur vers sa vue suivent ainsi le même chemin que tout autre
  élément ; ce que l'éditeur en fait (navigation, manipulateurs, choix par le tampon de visibilité)
  est à `editeur.md`.

**Le routage : dans le passage, puis la livraison dans l'étape.** Le passage décide la cible, dans cet
ordre : la prise du pointeur d'abord (par l'interface ou par une vue de l'application), puis la
modalité (une racine bloquée par une modale ne reçoit rien ; dans un jeu, la couche modale d'abord),
puis l'élément sous le pointeur ; touches et texte au focus du joueur, puis aux raccourcis de la portée
(ci-dessous). L'étape lit sa boîte d'arrivée dans l'ordre et livre chaque enregistrement à l'élément
marqué, puis le long du chemin vers la racine, chaque composant pouvant répondre « pris » par son
intention ; une touche que ni le focus ni la portée n'emploient est abandonnée et comptée, jamais
réécrite pour l'application. Les rappels des composants tournent ici, jamais dans la peinture
(INV-9). Le passage, la capture et le chemin sous le pointeur sont écrits au lot `ui-entrees` ; la
modalité, ce qui s'ouvre par-dessus le contenu et la session de glisser s'y branchent par des points
d'accroche du routage, remplis par leurs lots (§14). Une liste ou un menu ouvert dans une fenêtre du
système est une racine à part : le système envoie le pointeur à la fenêtre qui est dessous, chaque
fenêtre a son instantané, et le passage route chaque enregistrement par la fenêtre qu'il nomme.

**L'origine d'une entrée, et l'accord d'une personne** (DEC-270, DEC-274 ; `commandes.md` §3.9.2).
Chaque événement de l'interface porte son **origine** (`InputOrigin`), posée par le producteur qui
l'écrit, jamais par l'étape, et que rien ne réécrit ensuite :

- `Person` : un enregistrement venu d'un appareil réel (souris, clavier, manette, toucher, stylet), par
  le fil principal, le fil des entrées brutes, les gestionnaires de manettes ; une **action
  d'assistance** remise par l'adaptateur du système (un lecteur d'écran, un contrôle par la voix, passés
  par l'interface d'accessibilité du système, §3.17) ; la réponse du système à un **geste d'une
  personne** sur ce qu'il a montré lui-même (rangée choisie dans un menu du système, bouton d'une alerte
  du système, boîte de fichiers validée, notification touchée), écrite par la couche du système
  (`SystemUiAnswer`, `presentation.md` 14.1) ;
- `Session(id)` : tout ce qui est injecté par une commande (`input.event.simulate`, `ui.input.simulate`,
  `ui.drag.simulate`) ou joué par une commande `ui.*` qui agit sur un élément (`ui.element.activate`,
  `ui.element.set`, `ui.menu.choose`, `ui.raised.open`) ; **et toute réponse que la couche du système
  écrit à cause d'une commande** (une alerte fermée par `system_ui.alert.destroy`, un menu fermé par
  `system_ui.context_menu.destroy`, une boîte annulée par `system_ui.file_dialog.destroy`) :
  `presentation.md` 14.16 le tient de son côté (« une réponse écrite par une commande porte toujours
  `Session`, jamais `Person` »), et aucune commande ne répond une alerte (14.6). L'identifiant est celui
  de la **session qui a appelé** la commande (une connexion MCP, HTTP, le terminal, un essai, un rejeu).

Trois règles en découlent :

1. **Une commande jouée par l'interface garde l'auteur et les droits de l'origine.** L'intention d'un
   élément devient une commande jouée sous la session de l'interface (celle de la personne devant
   l'éditeur, `commandes.md` §3.9.2) **seulement** si l'événement est d'origine `Person` ; sinon, sous la
   session qui l'a injecté, avec ses portées à elle : un agent MCP qui « clique » sur un bouton obtient
   ce qu'il aurait obtenu en appelant la commande du bouton lui-même, ni plus ni moins (classe sous
   confirmation, `needs_confirmation`, refus). L'étape ne copie que l'identifiant de session, un mot :
   aucune allocation.
2. **Ce qu'une session a préparé joue sous elle, même si c'est une personne qui le déclenche.** Une
   personne qui touche une notification, valide une boîte de fichiers ou choisit une rangée ne prête pas
   ses droits à la session qui a posé la notification, ouvert la boîte ou fourni la rangée : **l'action
   d'un avis joue sous la session qui l'a posé** (`NoticeModel` garde son identifiant, un mot ; un avis
   posé par la personne ou par l'éditeur lui-même joue sous la session de l'interface ; **mais l'avis
   de fin d'une tâche lancée par une session** (un import lancé par un agent, par exemple), même posé
   par l'éditeur, **joue sous la session qui a lancé la tâche** : la tâche garde l'identifiant de sa
   session, et l'avis le reprend (m3 de la conformité ciblée ; essai
   `task_end_notice_plays_under_launching_session`) ; **la réponse
   d'une boîte de fichiers joue sous la session qui l'a ouverte** (§3.15.7) ; la rangée d'un menu fourni
   par une session (un panneau d'extension, P8) joue sous elle. Ainsi un agent en lecture seule qui pose
   un avis dont l'action est une commande `edit` n'obtient, au toucher de la personne, que
   `needs_confirmation`.
3. **L'accord d'une perte de travail n'accepte que `Person`, sans exception.** La confirmation d'une
   commande `loses_work` (§3.5) s'approuve par l'alerte du système, dont aucune commande n'écrit la
   réponse d'approbation, ou, là où l'alerte manque, par le bouton d'approbation de notre dialogue de
   repli, un élément marqué `person_only` : il ignore tout événement d'origine `Session`, et
   `ui.element.activate`, `ui.element.set`, `ui.input.simulate` et toute injection qui le visent sont
   refusés (`ui.needs_a_person`) ; même une session qui a `approve` (le terminal) n'approuve pas par un
   clic simulé : elle a son propre chemin, `t3dd confirm`, que `commandes.md` tient. Le droit `approve`
   de la session de l'interface ne sert donc qu'à un geste réel. **Et même un geste réel n'approuve pas
   par mégarde** : le bouton par défaut (celui qu'Entrée choisit) n'est jamais celui qui fait perdre le
   travail, le focus s'ouvre sur « Annuler », et le bouton qui approuve ne s'arme qu'après
   `ui.alert.arm_delay_ms` (§3.15.5, « Les alertes ») : une touche Entrée déjà en route quand une
   confirmation s'ouvre à cause d'un agent ne l'approuve pas.

| Chemin | Origine | Peut approuver une perte de travail ? | Peut jouer une commande sous les droits de la personne ? |
|--------|---------|:---:|:---:|
| souris, toucher, stylet sur le bouton qui approuve | `Person` | oui, après le délai d'armement | oui |
| clavier : Espace sur le bouton qui approuve, focalisé à la main | `Person` | oui, après le délai d'armement | oui |
| clavier : Entrée sur une confirmation qui vient de s'ouvrir | `Person` | **non** : le défaut est « Annuler » | — |
| manette (bouton de validation sur le bouton focalisé) | `Person` | oui, après le délai, le focus initial étant sur « Annuler » | oui |
| lecteur d'écran ou contrôle par la voix, par l'interface d'accessibilité du système | `Person` | oui (une personne qui s'en sert) | oui |
| bouton de l'alerte du système, appuyé par une personne | `Person` (écrit par la couche du système) | oui | oui, pour une alerte ouverte par l'interface de la personne ; sous la session qui l'a ouverte sinon (règle 2) |
| alerte, menu ou boîte fermés par une commande (`system_ui.*.destroy`) | `Session` | **non** : la fermeture répond le choix qui ne perd rien | **non** |
| action d'une notification touchée par une personne | `Person` pour le toucher | — (la confirmation, s'il en faut une, se redemande) | **non** : sous la session qui a posé l'avis (règle 2) |
| réponse d'une boîte de fichiers ouverte par une session | `Person` pour le choix | — | **non** : sous la session qui l'a ouverte |
| `ui.input.simulate`, `input.event.simulate`, `ui.drag.simulate` | `Session` | **non** | **non** |
| `ui.element.activate`, `ui.element.set`, `ui.menu.choose`, `ui.raised.open` | `Session` | **non** | **non** |
| rejeu d'entrées ou de commandes relevées | `Session` de qui lance le rejeu, jamais l'origine relevée | **non** : une confirmation `loses_work` se redemande | **non** |
| `t3dd confirm` au terminal | hors interface (`commandes.md`) | selon `commandes.md` §3.9.2 | — |
| un programme (une IA comprise) qui pilote l'ordinateur par l'accessibilité du système ou fabrique ses événements | `Person` | oui, **on ne peut pas l'empêcher** (ci-dessous) | oui |

Ce que ce design ne peut pas empêcher, dit comme `commandes.md` le dit de son terminal (et redit au
résumé) : un programme qui pilote l'ordinateur par l'interface d'accessibilité du système, ou qui
fabrique des événements du système sous le compte de la personne, passe pour une personne ; c'est le
modèle de menace de `commandes.md` §3.9.2, pas une voie du moteur. Essais : `simulated_input_cannot_approve`
(une connexion MCP joue `ui.input.simulate` sur le bouton d'approbation, puis `ui.element.activate` :
refus, rien de perdu), `ui_played_command_keeps_session_grants` (un agent en lecture seule clique un
bouton dont la commande est `edit` : `needs_confirmation`, comme s'il l'avait appelée),
`file_dialog_reply_keeps_caller_author`, `notice_action_keeps_poster_session` (un agent en lecture
seule pose un avis dont l'action est `edit` ; un toucher réel de la notification : `needs_confirmation`),
`command_written_answer_is_session` (une alerte fermée par `system_ui.alert.destroy` arrive d'origine
`Session` et répond le choix qui ne perd rien), `enter_never_approves_loses_work`,
`replay_runs_under_the_replaying_session`, `real_press_approves_only_once` (un vrai appui approuve, une
seule fois, le jeton n'est plus valable après).

**Chaque chemin rejoué après correction** (troisième passe de reprise) : appareil réel, assistance,
réponse d'alerte, de menu, de boîte et de notification, commande de fermeture, injection, commande sur
un élément, rejeu : aucun ne donne à une session les droits de la personne, et aucun sauf le geste
réel armé n'approuve une perte de travail. Le seul chemin ouvert est celui que le système lui-même ne
distingue pas (un programme qui se fait passer pour la personne auprès du système), dit ci-dessus.

**Le focus, par joueur** (`commandes.md` §3.18.2) : chaque joueur local a son élément focalisé, sa
portée et son historique (retour au précédent à la fermeture d'un menu). L'ordre de tabulation est
l'ordre du lien ordonné dans la portée, déterministe ; une portée modale le garde en boucle (piège
de focus d'un dialogue, charte §4.12). **Un appui hors d'un champ en saisie le valide**, même sur une
zone qui ne prend pas le focus (comme l'app de référence, `editeur.md` §18.5), avec la cause `focus_lost` ; le focus
va alors au **plus proche ancêtre sous le pointeur qui sait le recevoir** (spec `editeur.md` §18.5 ; s'il
n'y en a aucun, plus aucun élément n'a le focus), et c'est cet élément que nomme l'entrée de la grille de choix de
l'élément touché, pour que le passage de routage suive ce clic comme les autres (§3.7) ; essai
`outside_press_commits_the_field` (lot `ui-saisie-texte`). **La prise et le verrouillage du pointeur sont communs à la vue**
(une fenêtre n'a qu'un pointeur du système), comme chez l'app de référence ; le focus, la prise du clavier et de la
manette sont par joueur (EX-19 ; M5 de la seconde conformité ciblée).

**La navigation à la manette et aux flèches** (T-UI-9, EX-13, Q-11) : d'abord les **arêtes
explicites** de l'élément (`nav.up`, `nav.down`, `nav.start`, `nav.end`, par chemin stable), puis la
**recherche spatiale** sur les rectangles placés de la portée : candidats dans le demi-plan de la
direction, score = distance sur l'axe + `ui.nav.cross_axis_weight_permille` / 1 000 × écart sur l'autre axe, égalité
départagée par l'ordre du lien ; retour au début en fin de liste si la portée le dit. Même placement
que le dessin, aucun arrangement refait (EX-11). Les voisins des quatre flèches de chaque élément
focalisable sont calculés ainsi à la mise en page, seulement dans les portées où une place a changé,
et publiés dans la table de la main : le passage de routage les suit sans calcul (§3.7). Répétition à la tenue : `ui.nav.repeat_delay_ms`,
`ui.nav.repeat_ms`. Sélection initiale à l'ouverture d'un menu (XAG 112).

**Les gestes**, reconnus dans l'étape à partir de l'heure des enregistrements : clic, double clic
(`ui.pointer.double_ms`, lu du système quand il le donne), appui long (menu contextuel au toucher),
glisser après `ui.pointer.drag_threshold_px`, défilement par la molette (lignes ou pixels selon
l'appareil), défilement au doigt avec inertie (`ui.scroll.inertia_*`), pincement (zoom d'une surface
libre), pivot. Une inertie en cours tient une **activité de sortie** (`OutputActivity`, `frame.md`
amendement 22 point 3) jusqu'à l'arrêt, puis la rend : aucune image après.

**Les raccourcis** (charte §5.4, Q-18) : une table de données (`ShortcutTable`), chord → commande,
avec une **portée** (globale, une sorte de panneau, un champ de saisie), chargée et vérifiée hors de
l'image : deux liaisons en conflit dans une même portée sont refusées au chargement en nommant les
deux (`ui.shortcut_conflict`), comme les lignes de la carte d'entrées (`presentation.md` §3.10), et
un raccourci réservé par le système est signalé. `Mod` vaut ⌘ sous Apple et Ctrl ailleurs, une seule
touche logique. Un champ de saisie focalisé absorbe les touches, sauf les liaisons marquées
`global` ou `from_field`. Chaque liaison peut porter la marque `hand_neutral` (sa commande ne peut ni
ouvrir, ni fermer, ni déplacer le focus) ; sans elle, l'accord fait attendre le passage de routage
(§3.7, « Ce qui fait attendre »). **La marque n'est acceptée que sur une commande de la liste des
commandes neutres** (T3 de la troisième lecture), que tient le module `ui` : ses propres commandes
neutres, et celles qu'un autre module y inscrit avec ses raccourcis par défaut (annuler, rétablir,
copier, par `editeur.md`), par la même voie que la liste des commandes qui touchent la capture (§3.7,
(i)). Ailleurs, la marque est refusée à l'enregistrement, au chargement de la table comme par `ui.shortcut.set`, en
nommant la liaison et la commande (`ui.shortcut_neutral_mark_refused`) : la personne ne peut pas rendre
neutre un raccourci qui ouvre quelque chose. Elle est vérifiée à l'usage
(`route.declared_neutral_changed_hand`, le défaut du code d'un module). Essai
`hand_neutral_refused_on_unlisted_command` (faute : accepter la marque sur une commande hors de la
liste). Une liaison qui fait attendre peut porter à la place la
marque `keeps_capture` (sa commande ne change jamais la main de la vue qui tient la capture : la caméra
d'une partie lancée continue pendant qu'elle attend ; contrôlée de même, §3.7, (i)).
La touche affichée dans une bulle ou un menu est lue de cette table,
jamais écrite à la main. Les liaisons par défaut de l'éditeur sont à `editeur.md` ; la
personnalisation passe par `ui.shortcut.set` (portée `user`).

**Le texte et la méthode de saisie.** Quand un champ de texte prend le focus, l'étape demande à la
fenêtre d'allumer la saisie de texte et lui donne la **zone du curseur** (le rectangle du caret, pour
placer la fenêtre de candidats) ; elle l'éteint quand il le perd (`window.ime_default` éteint par
défaut dans un jeu, `presentation.md` §3.9). Le texte en composition (préédition) arrive avec sa
plage de curseur et s'affiche souligné dans le champ ; le texte validé remplace la sélection (§3.15.3).
Sous iOS et Android, ces deux voies passent par le lot `ui-plateforme-saisie-mobile` (§14), qui écrit
les chemins natifs que `presentation.md` a laissés à P3b.

**Le presse-papiers** (demandé par `presentation.md` §13.6). Jamais sur le fil de l'image : lire ou
écrire le presse-papiers peut attendre le système (sous X11, le propriétaire de la sélection répond
quand il veut). Un **service du presse-papiers** tourne sur une tâche de fond (bande `Deferred`) :
« copier » lui remet le texte (copié dans un tampon réservé) et l'étape continue ; « coller » lui
demande le texte, qui revient **une image plus tard** par la file des résultats de tâches de l'étape,
adressé au champ qui l'a demandé (s'il a perdu le focus entre-temps, le collage est abandonné et
compté). Formats : texte en P3b, par le presse-papiers du système (DEC-275, ligne 1). Les images et
les formats propres au moteur (un nœud de graphe copié, des entités) : DEC-275 veut d'abord le
système, ce qui permet de coller d'une fenêtre ou d'un éditeur à l'autre : **défaut retenu**
(question 16), sous un type à nous et en texte, servi par la couche du système (`presentation.md`
14.6, ligne « presse-papiers »). Là où le système n'accepte pas notre type, ils passent en interne,
dans le processus, et la capacité `[clipboard_formats]` le dit dans `ui.status`.

**Le curseur** est celui du système (`presentation.md` §3.18 : aucune image de retard) : l'élément
sous le pointeur dit sa forme (`Interaction.cursor`), l'étape la pose par `window.set` seulement
quand elle change.

**Les minuteries** (délai d'une bulle, clignotement du caret, survol qui ouvre un dossier après
600 ms, notification qui se ferme) sont des **demandes d'image datées** (`request_at`) : aucune image
avant l'heure, une image à l'heure, rien si la minuterie est annulée avant. Le caret clignote à
`ui.caret.blink_ms` (lu du système ; 0 = fixe ; fixe aussi quand `ui_access.reduce_motion` est vrai)
et seul son enregistrement change, dans la couche vivante (§3.11).

