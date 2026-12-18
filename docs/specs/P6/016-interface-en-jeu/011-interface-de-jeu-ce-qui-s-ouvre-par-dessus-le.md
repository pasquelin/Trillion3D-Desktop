# interface-de-jeu — 3.15 Ce qu'il faut aux grands composants (partie 2/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

#### 3.15.5 Ce qui s'ouvre par-dessus le contenu : une forme, deux hôtes (DEC-275)

**La règle.** L'éditeur est une application de bureau qui utilise le système, pas une page web
(DEC-275). Trois lignes : **(1)** ce que le système sait faire vient du système (fenêtres, menu de
l'application, menu du clic droit, notifications, boîtes « ouvrir / enregistrer », alertes) ; **(2)** ce
que le système n'a pas mais qui s'ouvre par-dessus le contenu (une liste déroulante à notre style, un
sélecteur de couleur, une palette) s'ouvre dans **une fenêtre du système sans bordure**, avec notre
contenu, et peut dépasser de la fenêtre qui l'ouvre ; une fenêtre de l'éditeur (réglages, dialogue,
fenêtre flottante, panneau détaché) est **une fenêtre du système à notre en-tête**, sans barre de titre
du système ; **(3)** jamais rien de dessiné flottant dans la fenêtre qui l'ouvre, jamais de voile. Pour
un cas que la règle ne cite pas, la ligne 1 d'abord ; garder à nous ce que le système offre se dit et
se demande au mainteneur. La passe précédente de ce design dessinait tout cela dans une pile de
surcouches de chaque fenêtre, avec un voile derrière les dialogues : c'était transposer une limite du
navigateur. Cette pile n'est plus celle de l'éditeur : elle devient **l'hôte des jeux**, qui n'ont
qu'une surface.

**Chaque objet, sa ligne, ce qu'il devient.** La colonne « jeu » vaut pour une racine de jeu (plein
écran, console, téléphone, casque, et par défaut un jeu en fenêtre, question 18).

| Objet | Ligne de DEC-275 | Éditeur (hôte `system`) | Repli de l'éditeur, là où le système manque (DEC-142 : bloqué et dit) | Jeu (hôte `layer`) |
|-------|:---:|-------------------------|-------------------------------------------------------------------------|--------------------|
| menu du clic droit, menu sous un bouton (`choice.menu_button`), menu d'un panneau, et leurs sous-menus | 1 | **menu du système**, bâti sur le même `MenuModel` que le menu de l'application (une seule définition) ; ouvert en un point ou sous un rectangle | Linux, qui n'a pas de menu du système hors des boîtes à outils : `system_ui.context_menu.create` y rend `absent` (`presentation.md` 14.6, sa question 19), et l'interface ouvre son composant `menu` dans une fenêtre de la réserve (ligne 2) | couche |
| liste déroulante (`choice.list`), champ qui propose (`choice.combo`), menu de valeurs en grille (G3) | 2 | fenêtre sans bordure de la réserve de `presentation.md` (14.5), notre contenu ; **la liste** (spec `editeur.md` §18.6, EX-31 ; M6 de la seconde conformité ciblée), dans les deux hôtes : elle se ferme au clic sur son propre bouton et ne se rouvre pas au même appui ; le clic ailleurs qui la ferme **n'est pas mangé** (il va à ce qu'il vise) ; la molette au-dessus d'une liste fermée ne change pas la valeur ; Haut et Bas sur une liste fermée qui a le focus la changent ; un clic sur le bouton d'une liste ouverte la ferme sans rien choisir (EDT-F39) ; essais `list_outside_click_reaches_its_target`, `list_button_click_closes_without_choosing` | sous Wayland natif, selon la question 16 de `presentation.md` (winit 0.30.13 n'offre pas la surgissante du système) : posée au départ du lot de Linux, sinon capacité `[popup]` bloquée et dite, **jamais** remplacée par un dessin flottant ; sans fenêtre du tout : racine hors écran | couche |
| palette et recherche de commandes, choix d'un asset ou d'un dossier **du projet** (G2) | 2 | fenêtre sans bordure, notre contenu | — | couche |
| **sélecteur de couleur** (`field.color`) | 2 | **comme l'app de référence** (DEC-277 ; spec `editeur.md` §18.7, EX-33 ; M4 de la seconde conformité ciblée) : **une fenêtre de l'éditeur à notre en-tête** (rôle `Editor` de `presentation.md` 14.2), non modale, qui **reste ouverte quand on clique ailleurs** ; la valeur change en direct, sans pas d'annulation pendant le réglage, chaque changement étant la commande `ui.element.set` du sélecteur avec `live` (§9 : relevée et rejouée comme toute commande ; n5 de la seconde lecture) ; **un seul sélecteur est ouvert à la fois** : en ouvrir un second ferme le premier en gardant sa valeur, comme valider (spec `editeur.md` §18.7) ; **valider** garde la valeur en **un seul pas d'annulation** ; **annuler** et **Échap** remettent la valeur d'avant, **sans pas d'annulation** ; **fermer sa fenêtre** (sa croix, ou sa fenêtre parente fermée) garde la valeur, comme valider ; il **se ferme seul quand ce qu'il règle disparaît** (la sélection change ou l'objet est détruit), en gardant la valeur, comme valider. **EDT-F38 évité** : aucune transaction n'est ouverte pendant qu'il est ouvert ; il tient la valeur d'avant en mémoire et n'écrit le pas d'annulation qu'à la validation (la différence entre la valeur d'avant et celle validée), si bien que les autres modifications faites entre-temps restent chacune leur propre pas ; essais `color_picker_stays_open_on_outside_click`, `color_picker_cancel_leaves_no_undo_step`, `color_picker_ok_is_one_undo_step`, `color_picker_keeps_other_edits_separate`, au lot du composant, à `editeur.md` (demande 29). DEC-275 le range en ligne 2 alors que macOS et Windows en ont un : c'est dit ici, pas redemandé | — | couche |
| bulle d'aide | non citée, donc 1 d'abord | **celle du système** sous macOS et Windows (DEC-276 (2), question 14 tranchée) | Linux : la nôtre dans une fenêtre sans bordure | couche |
| notification | 1 | **notification du système** ; dans la fenêtre, seulement la ligne d'état de l'éditeur (du contenu, pas une surface) qui garde le dernier avis | notifications refusées par la personne ou absentes du bureau : la ligne d'état et le journal, la capacité `[notification]` dite bloquée | pile d'avis dans la couche |
| alerte, boîte de confirmation (`commandes.md` §3.9.2) | 1 | **alerte du système** (`presentation.md` 14.6) : une feuille de sa fenêtre sous macOS (aucune alerte modale de toute l'application) ; sous Windows, les libellés du système (Oui, Non, Annuler, dans la langue du système) tant que l'exécutable n'a pas son manifeste (P8), nos libellés ensuite | Linux (aucune alerte du système), et, sous Windows sans manifeste, toute confirmation qui fait perdre du travail (la boîte du système n'y sait pas choisir son bouton par défaut) : `system_ui.alert.create` rend `absent`, et l'interface ouvre son composant `alert` dans une fenêtre de rôle `Dialog` (notre en-tête, modale pour sa parente) | couche modale, voile au choix du jeu |
| dialogue, fenêtre de réglages, fenêtre flottante, panneau détaché | 1 (une fenêtre) | **fenêtre du système à notre en-tête** (`window.header`, §3.15.6), modale ou non ; son contenu est une racine | — | couche (un écran de jeu) |
| boîte « ouvrir / enregistrer », choix d'un dossier du disque | 1 | boîte du système (§3.15.7) | refus dit, chemin par commande | aucune : un jeu choisit dans ses propres écrans |
| fenêtre de candidats de la saisie, curseur, plein écran | 1 | ceux du système (§3.7) | — | ceux du système |
| glisser-déposer | non cité, donc 1 | glisser-déposer du système sous Windows et macOS (`presentation.md` 14.6 et 14.16 : la source et la cible de nos types), défaut retenu (question 11) | X11 et Wayland : le glisser de l'interface entre nos fenêtres (le passage de routage suit le pointeur ; sous Wayland, aucune position globale : bloqué entre fenêtres et dit), son fantôme dans une fenêtre de la réserve ; vers le bureau : X11 par XDND, Wayland hors de portée | simulé dans la racine |
| barre de défilement | non citée ; elle est dans le contenu | la nôtre, dans le contenu ; sa visibilité suit la préférence de l'ordinateur (DEC-276 (3), `platform.appearance.scrollbars`) | — | la nôtre |
| presse-papiers | 1 | celui du système ; les formats du moteur aussi, sous notre type et en texte : défaut retenu (question 16) | interne au processus là où le système n'accepte pas notre type | celui du système (texte), sur un bureau |
| choisir une police installée sur l'ordinateur | non cité, donc 1 | la fenêtre du système : défaut retenu (question 17), le jour où `editeur.md` en a besoin (`presentation.md` 14.6, ligne « choix d'une police ») | Linux, sans fenêtre du système pour cela : notre liste dans une fenêtre de la réserve | sans objet |
| services de texte du système (correction orthographique, dictionnaire, lecture à voix haute du texte choisi) | non cités, donc 1 | **un manque dit** : nos champs ne les offrent pas en P3b (ils demandent de brancher le champ sur l'interface de texte du système, au-delà de la saisie composée) ; ce n'est pas une question, c'est une suite, notée au §13.1 | — | sans objet |
| barres posées sur la vue 3D (genre `Backdrop`, réglages `ui.overlay_bar.*`) | **aucune** : ce ne sont pas des surfaces qui s'ouvrent, mais des barres **fixes** du panneau de la vue, du contenu de ce panneau, dessinées par-dessus l'image 3D du panneau comme le texte d'un panneau l'est sur son fond | dans le contenu du panneau de la vue | — | idem |
| voile | 3 | **aucun** | — | permis : jeton `scrim`, au choix du jeu |

**La forme unique : ce qu'un composant rend** (DEC-265). Aucun composant n'ouvre lui-même une
fenêtre, un menu du système ou une couche : il **déclare** ce qu'il ouvre, dans sa table
(`ControlSpec::raises` : une petite liste fixe de `RaisedSpec`), et le demande dans son `event` par
`ControlCtxMut::raise(slot, anchor)`. Une demande (`RaisedAsk`) porte, toujours les mêmes champs :

| Champ | Ce qu'il dit |
|-------|--------------|
| propriétaire | l'élément qui ouvre ; sa racine donne le thème, la langue, l'échelle, le joueur, l'hôte |
| **ancre** | un rectangle de l'élément (par défaut le sien), ou un point (le clic droit), ou « centré sur la fenêtre » (une alerte, la palette) ; **jamais une position absolue à l'écran** (EX-26) : la couche du système place à partir de l'ancre (`place_raised`, `presentation.md` 14.5) |
| côtés et alignement | côtés préférés (dessous, puis dessus ; à droite pour un sous-menu), alignement, permission de basculer et de glisser |
| **taille voulue** | celle que mesure le contenu, bornée par un minimum (la largeur de l'ancre, pour une liste), un maximum, et une part au plus de la zone de travail de l'écran de l'ancre (`ui.raised.max_work_share_permille`) ; au-delà, le contenu défile |
| **contenu** | `Menu` (un `MenuModel`), `Alert` (un `AlertModel`), `Notice` (un `NoticeModel`), `Tip` (un `TipModel`), ou `Screen` (un écran compilé de genres inscrits : la liste d'un champ à choix, le sélecteur de couleur, la palette, un dialogue) ; les quatre premiers sont des **modèles en données**, que le système sait montrer lui-même ; le dernier est notre contenu |
| **entrées** | `RaisedKeys::Takes` (la palette, une liste ouverte au clavier : le clavier va au contenu), `Shares` (un champ qui propose : **le texte tapé reste au champ**, qui filtre la liste ; les flèches, Page, Début, Fin, Entrée et Échap vont à la liste) ou `Leaves` (une bulle) ; `pointer_through` (une bulle laisse passer le pointeur) ; `modal` (un dialogue, une alerte) |
| **fermeture** | `CloseRules`, un champ de bits : Échap, appui hors de la **chaîne**, perte du focus vers une fenêtre hors de la chaîne, perte d'activation de l'application, défilement du propriétaire, ancre disparue ou sortie de la vue, ouverture d'une boîte du système ou d'une modale (EX-19, INV-15 de la spec éditeur) ; une liste se ferme aussi par son choix. **La règle de la chaîne** (celle de `presentation.md` 14.5) : la chaîne est la fenêtre propriétaire et tout ce qu'elle a ouvert (une liste, son sous-menu) ; un passage du focus ou un clic **dans** la chaîne n'est ni un appui dehors, ni une perte de focus, ni une perte d'activation : un clic dans une liste ne la ferme pas, même sous macOS où la fenêtre de winit devient fenêtre clé au clic (essai `click_in_list_keeps_it_open`) |

`RaisedSpec` (la part fixe : sorte de contenu, entrées, fermeture, côtés) est une constante de la
table du composant, lue par `ui.control.list` ; `RaisedAsk` ne porte en plus que l'ancre, le
propriétaire et les données du contenu, déjà tenues par l'élément : **aucune allocation à
l'ouverture**, aucun calcul tant que rien ne s'ouvre, et rien du tout au repos. Les composants qui
ouvrent (champ à choix, champ qui propose, bouton à menu, champ de couleur, champ de fichier, bouton de
la palette, toute cible à bulle) n'ont donc **qu'une** façon d'ouvrir, que l'hôte réalise.

**Les deux hôtes, et la règle par racine** (EX-18, Q-19 ; contre `EDT-F32`). Chaque racine a une
entrée `raised_host` (§3.2), posée à son ouverture d'après sa sorte, lisible par `ui.root.get` et
forçable par `ui.root.set` (pour un essai) :

- **`system`** (défaut de toute racine de l'éditeur et d'outil) : un modèle `Menu`, `Alert` ou `Notice`
  va à **la couche du système** de `presentation.md` (module `system_ui`, amendement 14), par ses
  commandes (`system_ui.context_menu.create`, `system_ui.alert.create`, `system_ui.notification.create`)
  et ses demandes (`ContextMenuRequest`, `AlertRequest`, `NotificationRequest`, déclarées dans
  `t3dd_platform`, 14.1) ; elle le montre avec les moyens du système et rend la réponse comme un
  enregistrement de l'interface (`SystemUiAnswer`, avec son origine, §3.7) ; un `Screen` (et un `Tip`,
  sous Linux seulement : DEC-276 (2) a pris les bulles du système sous macOS et Windows) s'ouvre dans **une racine à part** (`RootTarget::Raised`), posée dans une
  fenêtre sans bordure que la couche prend dans **sa** réserve (`system_ui.popup.create`,
  `RaisedWindowRequest`, 14.5), ou dans une fenêtre de rôle `Dialog` à notre en-tête pour un dialogue.
  **Les replis sont à l'interface** (accord, `presentation.md` 14.16 (6)) : quand la couche rend
  `absent` (menu et alerte sous Linux, confirmation qui fait perdre du travail sous Windows sans
  manifeste), l'interface ouvre son menu dans une fenêtre de la réserve et son dialogue dans une
  fenêtre de rôle `Dialog` ; la réponse de son dialogue rejoint la même demande. **Comment, dit
  exactement** (m2 de la conformité ciblée) : (1) la réponse part **par un appel en Rust de l'étape**
  au port que la couche offre (`FallbackAnswerPort::answer`, un trait de `t3dd_platform` réalisé par
  `t3dd_system_ui`, `presentation.md` 14.1 ; froid, hors de l'image), **jamais par une commande** ; (2) elle **reprend l'origine de l'événement** qui a activé le bouton (l'appui, la
  touche ou l'action d'assistance lus dans l'anneau, posés par leur producteur, §3.7) : l'étape ne la
  pose pas elle-même, elle la recopie, et un bouton `person_only` n'est activé que par une origine
  `Person` ; (3) elle rejoint l'accord de `commandes.md` §3.9.2 par **l'identifiant de la demande**
  que `system_ui.alert.create` a rendu avec `absent`, si bien que l'accord n'accepte que la réponse
  d'une alerte qu'il a lui-même créée. Essai `fallback_answer_copies_event_origin` (un clic simulé par
  commande sur le dialogue de repli ne répond rien ; un vrai appui répond, et la réponse porte
  l'origine de cet appui). **Une racine de l'éditeur ne se rabat jamais sur une couche dessinée**
  dans sa fenêtre. Sur un hôte sans fenêtre (essais, CI, agents), un `Screen` s'ouvre dans une racine
  hors écran, qu'on lit et capture par commandes ; les modèles s'y lisent par `ui.raised.list`.
- **`layer`** (défaut d'une racine de jeu) : la **pile de couches** de la racine (ci-dessous), dessinée
  dans son image ; c'est le seul moyen là où il n'y a qu'une surface (plein écran exclusif, console,
  téléphone, casque, export web), et une fenêtre du système posée sur un plein écran le casserait.
  Un jeu en fenêtre sur un bureau prend `layer` par défaut ; `system` en réglage du projet
  (`ui.raised.game_host`) est un défaut retenu sans question (question 18). **Un jeu qui choisit
  `system` sans avoir pris le module `system_ui`** (absent par défaut d'un jeu, `presentation.md`
  14.1) est refusé **à la configuration du projet** (`ui.raised_host_needs_system_ui`, dit par
  `project.module.check`), jamais à l'exécution. En réalité virtuelle, la couche d'un panneau du monde
  (P6b).

La règle est donc écrite, réglable et lisible, racine par racine ; elle ne dépend d'aucun composant
ancêtre (ce que fait l'app de référence, spec éditeur §17.4, `EDT-F32`), et un écran de jeu montré dans l'éditeur
(la vue d'un jeu, CL-24) garde la règle de **sa** racine. Essais `raised_host_follows_root_rule`,
`editor_root_never_falls_back_to_layer`, `same_component_two_hosts` (la même liste déroulante,
ouverte dans une racine d'éditeur puis dans une racine de jeu, donne la même intention et la même
commande).

**La réserve de fenêtres est celle de la couche du système** (Q-18 ; contre `EDT-F21` ; accord,
`presentation.md` 14.5 et 14.16 (5)). Une réserve unique par processus, `system_ui.popup.pool`
fenêtres sans bordure cachées, avec leur garde (`system_ui.popup.keep_ms` : cachée plus longtemps,
une fenêtre rend sa surface et son fil de présentation), leur borne en octets
(`system_ui.popup.pool_bytes`) et leur préparation d'avance (`system_ui.popup.prewarm`) ; au-delà de
la réserve, une fenêtre neuve se crée, comptée par la couche (`raised_created_beyond_pool`). Sous
Wayland, une fenêtre ne se cache pas : la réserve y vaut zéro (dit par la couche). L'interface ne
crée, ne cache et ne compte aucune fenêtre : elle demande (`system_ui.popup.create`, `.destroy`) et
pose sa racine dans la fenêtre rendue. **Ce qui est à l'interface, et le « zéro allocation à la
seconde ouverture » sur l'hôte `system`** (M3) :
- **la racine vit avec sa fenêtre de la réserve** : à la première prise d'une fenêtre, l'interface y
  ouvre une racine (`RootTarget::Raised`) et la garde tant que la couche garde la fenêtre (elle
  l'apprend par `RaisedClosed` avec la cause `CloseCause::Reclaimed`, que `presentation.md` 14.1
  déclare : la réserve a repris la fenêtre, cachée plus de `system_ui.popup.keep_ms` ou la borne
  `system_ui.popup.pool_bytes` atteinte ; ou `WindowLost`) ; ouvrir une liste n'y **projette que
  l'écran**, aux colonnes gardées par empreinte (§3.2), et la fermer détruit l'écran, **pas la
  racine** ; une racine de la réserve qui change d'ouvreuse reprend seulement ses entrées (thème,
  langue, échelle, joueur) ;
- **son instantané de choix est borné** à la plus grande surface qu'elle peut montrer
  (`ui.raised.max_work_share_permille` de la zone de travail du plus grand écran connu), pas au plus
  grand écran entier, et son tableau d'instances à `ui.raised.instances_initial` ;
- **les rangées résolues d'un menu du clic droit** (`NativeMenuRows`, libellés déjà dans la langue)
  sont écrites dans une **réserve de rangées** de taille fixe (`ui.menu.resolved_bytes`), faite à
  l'installation, réemployée à chaque ouverture ; un menu plus long que la réserve est refusé et dit
  (`ui.menu_too_long`), jamais coupé en silence ;
- **une ouverture à une autre taille** : la couche recrée alors la chaîne d'images de la fenêtre hors
  de l'image (`presentation.md` 14.5) ; l'interface n'alloue rien de plus (sa racine se remet en page
  dans le rectangle neuf), mais la première image de la liste peut venir une image plus tard : c'est
  dit, compté (`ui.raised_late_first_image`) et mesuré par le scénario « ouvrir des listes de tailles
  différentes » de `bench/interface-charge` et par B11 (`bench/surgissantes` de `presentation.md`) ;
- essais : `ui_stage_allocates_nothing` joué **aussi sur l'hôte `system`**, par le pont d'essai qui joue
  la couche (une liste ouverte, fermée, rouverte, à la même taille puis à une autre :
  zéro allocation de l'interface à la seconde ouverture) ; `raised_root_lives_with_its_pool_window`.

**La place à l'écran.** L'interface calcule la taille voulue (mesure du contenu, bornes ci-dessus) et
remet à la couche **l'ancre, les côtés, l'alignement et les permissions de basculer et de glisser**,
pas une position ; **la fonction de placement est une seule, `place_raised` de `t3dd_platform`**
(`presentation.md` 14.5 ; elle remplace le `place_floating` des passes d'avant), que la couche emploie
pour l'hôte `system` (dans la zone de travail de l'écran qui contient le centre de l'ancre, bascule,
glisse) et que l'hôte `layer` appelle aussi, avec la racine pour seule zone. **Sous Wayland**, winit
0.30.13 n'offre pas la surgissante du système et garde l'objet de surface : la voie suit la question
16 de `presentation.md` (sa recommandation : l'éditeur par XWayland, où tout ce qui précède vaut) ;
l'affirmation des passes d'avant (« sous Wayland, le compositeur place ») est retirée. Le rectangle
obtenu revient (`RaisedWindowPlaced` : rectangle, côté, écran, échelle), et la racine se met en page
dedans (une image). Elle prend l'échelle de **son** écran (EX-23).

**Le focus et le clavier** (EX-19). Une fenêtre de la ligne 2 est **montrée sans activation**, et les
touches arrivent à la fenêtre qui a le focus, l'ouvreuse : la portée du propriétaire prend les touches
que le contenu demande tant qu'il est ouvert (toutes pour `Takes` ; les touches de navigation et
Entrée et Échap pour `Shares`, le texte restant au champ qui propose), le passage de routage les donne à
l'interface, et l'étape les remet à la racine ouverte, à son focus. **Sous macOS, la fenêtre sans
bordure de winit devient pourtant fenêtre clé au clic** (winit 0.30.13 répond toujours « oui »,
relevé par la troisième conformité et par `presentation.md` 14.5 ; l'affirmation des passes d'avant,
« macOS refuse », est retirée) : la règle de la chaîne (ci-dessus, `CloseRules`) fait que ce passage
n'est pas une perte de focus, et les touches qui arrivent alors à la fenêtre de la liste sont routées
de même. Un menu du système tient le clavier lui-même. À la fermeture, le focus revient à l'élément
qui a ouvert (charte §4.12).

**La fermeture.** Les règles du `CloseRules`, avec la règle de la chaîne ; ce qui vient du système
(perte d'activation de l'application, ouverture d'une boîte du système, fenêtre propriétaire déplacée,
réduite ou fermée) arrive par les événements de la couche (`system_ui.app_activation_changed`,
`system_ui.os_box_opened`, `window.moved`, `window.visibility_changed`, `window.destroyed`,
`presentation.md` 14.6) ; un appui dans une autre de nos fenêtres hors de la chaîne arrive à sa racine,
qui ferme ce qui ne la contient pas. Échap ferme la plus haute ; un sous-menu se ferme avec son parent.

**La modalité** (EX-21, Q-20 ; contre `EDT-F24`). Une alerte ou un dialogue modal **ne fait tourner
aucune boucle imbriquée** et n'arrête ni l'étape d'interface, ni la simulation, ni le rendu des autres
fenêtres : la fenêtre bloquée l'est **par le système** là où il le fait (`presentation.md` 14.2 :
propriétaire désactivée sous Windows, feuille sous macOS, transitoire et modale sous X11 ; sous Wayland,
le compositeur ne le sait pas et seule notre porte la tient), et, dans le monde d'interface, sa racine
publie « bloquée » dans sa main : le passage de routage lui donne tout et l'étape le jette (compté), le jeu
n'en reçoit rien. Essai `modal_keeps_engine_and_other_windows_running`.

**Les notifications** (Q-23 ; contre `EDT-F22`). Un avis est un `NoticeModel` : niveau (information,
réussite, avertissement, erreur), titre et corps par clés de texte et arguments, une action
facultative (une `CommandRef` et son libellé), l'avis qu'il remplace, et **la session qui l'a posé**
(un mot). Dans l'éditeur, il va **au système** par `system_ui.notification.create` (le système gère
le « ne pas déranger », le regroupement, l'historique), pour les niveaux de `ui.notice.system_levels`
(défaut : tous, DEC-275), et la ligne d'état de l'éditeur (un panneau de `editeur.md`, lisant
`ui.notice.list`) garde le dernier : rien ne flotte dans la fenêtre. **Toucher la notification**
arrive comme `NotificationActivated`, d'origine `Person` pour le toucher, et **son action joue sous la
session qui a posé l'avis** (§3.7, règle 2) : une personne qui touche un avis posé par un agent ne lui
prête pas ses droits (essai `notice_action_keeps_poster_session`). Là où la personne a refusé les
notifications ou où le bureau n'en a pas, la couche le dit (`NotificationRefused`), la ligne d'état et
le journal restent, et `ui.status` le dit ; ce que fait l'éditeur pendant le développement (paquet,
inscription) est la question 15 de `presentation.md`. Dans un jeu, les avis s'empilent dans la couche
(`ui.notice.max`, `ui.notice.duration_ms`, demande datée).

**Les alertes.** Un `AlertModel` : message et détail (clés et arguments), boutons (libellé, rôle :
par défaut, annuler, destructeur), la marque « ne peut pas être annulée » et ce qui sera perdu pour
une confirmation de `commandes.md`, et `person_only` pour une confirmation qui fait perdre du travail.
Dans l'éditeur, l'alerte du système par `system_ui.alert.create` (`AlertRequest`) ; libellés : sous
macOS, nos messages dans la langue de l'éditeur (contre `EDT-F30`) ; sous Windows, ceux du système
tant que l'exécutable n'a pas son manifeste (P8, `presentation.md` 14.13). **Aucune commande ne
répond une alerte** (`presentation.md` 14.6 : un agent la lit par `system_ui.alert.list` et
`.wait`, et peut l'annuler par `system_ui.alert.destroy`, ce qui répond le choix qui ne perd rien, avec
l'origine `Session`) ; la réponse d'une personne arrive comme `AlertAnswered`, d'origine `Person`.
**Une confirmation qui fait perdre du travail** (DEC-270, DEC-274 ; M2) :
- **le bouton par défaut**, celui qu'Entrée choisit, est **toujours « Annuler »** (le choix qui ne perd
  rien) ; le bouton qui approuve porte le rôle destructeur ; la couche refuse une alerte `person_only`
  dont le défaut serait destructeur (`system_ui.alert_destructive_default`), et la rend `absent` là où
  le système ne sait pas choisir son défaut (Windows sans manifeste) ;
- **dans le dialogue de repli de l'interface** (Linux, Windows sans manifeste, consoles), le **focus
  s'ouvre sur « Annuler »**, et le bouton qui approuve, `person_only`, **ne s'arme qu'après
  `ui.alert.arm_delay_ms`** : pendant ce délai, aucun appui, aucune touche ne l'active (il se montre
  grisé, avec sa raison dans sa bulle) ; Échap, la croix, la fenêtre parente fermée répondent
  « Annuler » ;
- le délai d'armement n'existe pas dans l'alerte du système (macOS) : il y est remplacé par le défaut
  « Annuler », qu'une touche Entrée en route choisit sans rien perdre ; **pour un clic de souris déjà
  en route** (m1 de la conformité ciblée ; accord avec `presentation.md` 14.6) : un bouton d'AppKit
  n'agit que sur un appui et un relâché faits tous deux sur lui, donc un appui commencé avant la
  feuille ne la répond pas `[à vérifier au lot]`, et la couche n'ouvre pas une feuille `person_only`
  pendant qu'un bouton de la souris est tenu ; **limite dite** : un appui commencé dans les premiers
  instants où la feuille paraît n'est pas couvert ; si l'essai de la couche
  (`macos_sheet_ignores_a_press_begun_before_it`) le montre, l'alerte `person_only` prend sous macOS
  notre dialogue (`absent`), qui a son délai ;
- **une alerte `person_only` ne passe jamais par `zenity`** sous Linux (sa question met « OK » par
  défaut ; `presentation.md` 14.6, m-P1) : la couche rend `absent`, et notre dialogue s'ouvre ;
- essais `enter_never_approves_loses_work` (une confirmation s'ouvre à cause d'un agent pendant que la
  personne tape ; une rafale de touches avec Entrée : rien n'est perdu, la confirmation répond
  « Annuler » ou reste ouverte), `approve_button_arms_after_delay`, `person_only_dialog_opens_on_cancel`.
Jeu : le composant `alert` dans la couche, mêmes règles.

**Les bulles d'aide** (charte §4.14, Q-21). Le comportement ne change pas : une seule par fenêtre ;
elle s'ouvre après `ui.tooltip.delay_ms` (demande d'image datée, aucune image avant), laisse
`ui.tooltip.grace_ms` au pointeur pour la traverser, se ferme à Échap, au défilement et dès qu'une
autre cible à bulle est atteinte ; un élément **refusé** garde sa bulle (`Availability::Refused`, qui
dit quoi activer, charte règle 9) ; un élément **inerte** n'en a pas. Où elle s'ouvre : **tranché par
le mainteneur (DEC-276 (2), question 14), contre notre recommandation : la bulle du système sous macOS
et Windows**, réglage `ui.tooltip.host` à `system` (le texte du `TipModel` mis à plat : le nom,
l'explication, le raccourci écrit en texte, la raison d'un refus ; sous Windows un titre et quelques
lignes, sous macOS du texte seul ; servie par le lot `fenetre-bulles-systeme` de `presentation.md`,
ferme, avec le dossier de son `unsafe`, 14.18) ; **sous Linux, qui n'en a pas, la nôtre**
(`own_window` : notre `TipModel` dans une fenêtre de rôle `Tip` de la couche du système, qui ne prend
ni l'activation ni le pointeur, `presentation.md` 14.5 ; ou celle du bureau si sa question 19 prend la
boîte à outils). Le réglage garde ses deux valeurs (la personne peut prendre `own_window` partout) ;
son défaut suit la plateforme, par une règle lue au démarrage (le défaut d'un réglage de
`reglages.md` peut être une règle, comme `system_ui.popup.pool_bytes` ; DEC-105 ; m4). C'est le
**seul** réglage du choix des bulles (accord, 14.16). **Avec la bulle du système, nos réglages de
bulle ne s'appliquent pas tous** (M7 de la seconde conformité ciblée) : sous Windows, le délai
d'ouverture et la durée se posent sur le contrôle de bulles du système ; sous macOS, délai, grâce,
décalage et longueur sont ceux du système `[à vérifier au lot fenetre-bulles-systeme]` ; une écriture
d'un réglage sans effet le dit dans sa réponse (REG-14, « sans effet avec `ui.tooltip.host = system` »),
et l'essai `tooltip_opens_after_delay_without_images_before` ne vaut que pour `own_window`. **D'ici le
lot `fenetre-bulles-systeme`**, aucune bulle sous macOS et Windows dans l'éditeur du moteur, comme dans
l'aperçu (DEC-276) : la capacité `[tooltip]` est **bloquée et dite** dans `ui.status` (DEC-142), et la
raison d'un contrôle grisé, que la bulle porte d'habitude, se lit par `ui.element.get`.

**Le modèle de menu unique** (`MenuModel`). Des rangées en données (commande, coche, choix exclusif,
sous-menu, titre de groupe, séparateur), dont le libellé, l'aide, le raccourci (lu de la table des
raccourcis), la **grisure avec sa raison** (lue de la disponibilité de la commande, `commandes.md`
§3.10) et la **marque « ne peut pas être annulée »** de sa commande (§3.5) viennent du registre. Le
menu de l'application (§3.15.6), le menu du clic droit et les menus sous un bouton du système, et le
menu dessiné (jeu, repli de Linux) lisent le même modèle, résolu en rangées prêtes à montrer
(`NativeMenuRows`, §3.21) pour le système : **une seule définition** (charte EX-31). Le menu du système
ne montre pas la bulle d'une rangée grisée : sa raison se lit par `ui.menu.get`, et la rangée garde sa
marque dans son libellé.

**L'hôte des jeux : la pile de couches.** Dans une racine `layer`, ce qui s'ouvre est une sous-racine
avec sa couche, au-dessus de l'arbre principal, dans l'ordre d'une pile (`LayerStack`, au plus
`ui.raised.max_depth`) :

- **placement** (`place_raised` de `t3dd_platform`, la seule fonction de placement, avec la racine
  pour zone) : l'ancre, les côtés préférés et l'alignement ; elle retourne la couche de l'autre côté
  quand la place manque, la glisse pour qu'elle reste dans la racine, borne sa hauteur et la fait
  défiler dedans ; appelée à la mise en page, sans allocation ;
- **fermeture légère** : un appui hors des couches non modales les ferme (de la plus haute à celle qui
  contient l'appui) ; Échap ferme la plus haute ; un défilement ferme les bulles ; une couche modale
  garde le focus en boucle (piège de focus, charte §4.12) et pose un voile si le jeu le demande
  (jeton `scrim`) ;
- **focus** : une couche prend le focus du joueur qui l'a ouverte et le rend à l'ouvrant ;
- **les avis** s'empilent (`ui.notice.max`), chacun avec sa durée et son statut (jetons de statut,
  l'encre seule).

Essais : `overlay_flips_when_no_room`, `overlay_scrolls_when_too_tall`, `escape_closes_topmost_overlay`,
`modal_traps_focus_and_returns_it` (hôte `layer`) ; `system_context_menu_from_menu_model`,
`list_opens_in_borderless_window_beyond_owner`, `notice_goes_to_system`, `alert_answer_is_a_person_record`,
`no_scrim_in_editor`, `raised_closes_on_app_deactivation`, `click_in_list_keeps_it_open`,
`combo_text_stays_in_field`, `notice_action_keeps_poster_session`, `command_written_answer_is_session`,
`enter_never_approves_loses_work`, `raised_root_lives_with_its_pool_window` (hôte `system`, par un pont
d'essai qui joue la couche du système) ; `game_system_host_refused_without_system_ui`.

