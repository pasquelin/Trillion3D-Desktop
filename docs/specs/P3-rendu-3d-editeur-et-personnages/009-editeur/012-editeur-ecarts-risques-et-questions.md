# editeur — 13. Écarts, risques, questions ouvertes … 13.5 Ce que ce design demande aux autres designs
Index : [009-editeur-sommaire-et-validation.md](009-editeur-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles, et quand ils se ferment

| Écart | Règle | Se ferme au |
|-------|-------|-------------|
| des identifiants du code sont à renommer (`ActorsSelected`, `MenuActor`, `MenuPilot`, les panneaux `outliner` et `details`…, §3.2) | DEC-018, DEC-081, « Nos noms, partout » | lot E0 (avant tout déplacement) |
| ouvrir, choisir, fermer un document, tirer une poignée, et le reste de l'inventaire du §9 ne passent par aucune commande | règle 09, PIL-3 | pas 2 |
| les valeurs de l'éditeur sont des constantes, des nombres dans les expressions et des arguments | règle 10, DEC-236 | lots E1 et E2 (déclarées à l'entrée, l'étape `hardcoded` verte) ; la disposition au pas 5 |
| des génériques et des `impl Trait` dans l'API publique des composants | règle 07, D14 | lot E1 |
| chemins de polices de macOS ; texte et composants sous macOS seul | DEC-148, DEC-142 | lot E1 (composants) ; E2 (`args.rs`, essais de l'éditeur) |
| l'éditeur lie l'outil `t3dd_project` | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 (validé) | lot E2 (les lignes du projet attendent la demande à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13.5) |
| un geste continu alloue à chaque appel (la boîte des arguments, l'enveloppe, la copie JSON des arguments pour le journal de la séance, la boîte de la réponse, la ligne du journal des événements) | D4, C-2 | pas 1 (un appel par image, le journal en anneau) ; pas 1b (zéro, après la demande à `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) |
| entre L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` et le pas 3, deux registres de commandes dans le processus (celui de l'éditeur pour `editor.*`, celui de l'hôte pour `setting.*`), aucun ouvert au dehors | T-PIL-1, DEC-072 | pas 3 (demande C tenue : `editor.*` dans le registre de l'hôte) |
| aucune zone de profilage (couche, vue, bandes, copie, présentation) | règle 07, « Instrumentation » | pas 1 |
| quatre images en vol | T-LAT-2 | pas 1 si sa mesure le permet, au plus tard pas 9 (§8) |
| les fenêtres autres que la principale (réglages, fenêtres de l'éditeur, panneaux détachés, surfaces) envoient encore leur image entière à chaque image ; le présentateur commun est prêt pour leurs rectangles (`Presenter::present_changed`) | §6, « Ce qui coûte trop » ; décision intégrée 11, point 1 | pas 9 `editeur-affichage`, qui possède `panes.rs` et le présentateur (§14.2) |
| le chemin Metal 3 forcé | T-GPU-2 | pas 9 (§8) |
| les commandes ne s'ouvrent pas encore au terminal, à MCP, à UTCP | règle 09, T-PIL-3 | pas 3 |
| pas de mode sans fenêtre | EX-7, T-PIL-2 | pas 4 |
| l'historique est celui de l'éditeur, sans budget en octets ni historique par document | EX-4, EX-8, EX-10, T-EDI-4 | pas 6 |
| la disposition dans un fichier propre, pas en réglages ; la place des fenêtres non retenue | T-EDI-6, EX-22 | pas 5 (en Global) |
| les bulles sont les nôtres alors que DEC-276 (2) choisit celles du système sous macOS et Windows | DEC-276 (2) | **réponse du mainteneur du 2026-12-03** (« Les garder en attendant ») : nos bulles gardées sous macOS et Windows d'ici le service du système, la bulle à courbes du compteur comprise (écart voulu 9 (b)) ; l'écart reste ouvert jusqu'au pas 8b, temps des bulles (lot `fenetre-bulles-systeme` fusionné), qui passe le défaut d'`editor.tooltip.host` à `system` : celles du système |
| les menus du clic droit sont dessinés par l'éditeur | DEC-275 (1) | pas 8b, temps du menu (lot `fenetre-menu-natif` fusionné) ; sous Linux, le nôtre reste (le système n'en sert pas) |
| aucune notification ; les menus et surfaces sont écrits par l'éditeur (`muda`, `surfaces.rs`, `panes.rs`), pas servis par `system_ui` ; les alertes et boîtes de fichiers le sont (demande 378) | DEC-275, DEC-072, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 14.12 | pas 8b, un temps par service |
| la boucle, la fenêtre et la présentation sont celles de l'éditeur, pas celles de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; l'image est prise sur le fil de la fenêtre | `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.13 (écart suivi du 2026-12-01, 9 h 30) | pas 8 et 9 |
| des fils dédiés hors de l'ordonnanceur (bandes, monde, le fil qui lâche l'ancien monde `world-ender`, lectures de dossier ; dès L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, le fil de l'hôte du moteur) | règle 07, « Concurrence » | listés au §5 ; aux tâches de l'ordonnanceur au pas 8 ; le fil de l'hôte à la demande H à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` tenue |
| la couche de l'interface sur un seul fil | D2, brief de P3b | pas 12 |
| macOS seul | DEC-148, DEC-142 | pas 8 et 9 (bloqué visible d'ici là : un lancement sous Windows ou Linux dit qu'il n'a pas encore d'affichage, dès E2, et propose le mode sans fenêtre, dès le pas 4) |
| un doublon (`ui.rs`, hors de son rectangle) ; le second `Rect` est fermé par la décision intégrée 13 (celui de l'éditeur est celui des composants) | DEC-265 | pas 5 |
| la racine ne se tape pas dans un champ de nombre | EX-28 | pas 5 |
| la cadence en plein écran n'est pas tenue | DEC-285 | pas 1 (mesurée) ; pas 3b (jugée par la mire) |
| la remise en place d'un geste abandonné au début de la fabrication d'un monde s'écrit sur le monde sans commande (décision intégrée 1, point 1) ; d'ici le pas 6, un rejeu du journal des appels ou du script de `editor.session.export` (pas 3) ne remet pas l'entité en place (PIL-8) | règle 09, PIL-3, PIL-8 | pas 6 (le geste est une transaction ouverte, annulée par le moteur) ; d'ici là, nommée seule exception de l'essai du pas 2 |
| une direction du vol ne prend qu'une touche seule, alors qu'EX-32 accepte toute combinaison (décision intégrée 1, point 2) | EX-32 | pas 2 pour la touche seule ; le refus de ⌘, Contrôle et de la touche d'accélération reste, soumis au mainteneur (§13.4, DEC-264) |
| `editor.entity.remove` n'est pas marquée destructive, le registre n'admettant `destructive` que sur `external` (décision intégrée 1, point 3) | PIL-9, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.3 | le lot de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` qui aligne `check_decl` sur §3.3 ; puis le pas 2 |
| `editor.navigation.speed_choices` : la liste « Vitesse » de la barre de la vue offre cinq vitesses (1 à 16 m/s, `theme.rs` `CAMERA_SPEEDS`), le web douze, de 0,5 à 200 (`src/features/viewport/snapping.ts:42`, `7a9fe9d0`) ; au-delà de 16 m/s, seul l'appel par nom y mène (décision intégrée 1, point 4) | règle 10, notion du web | lot `apercu/ecarts-finition` (la liste du web dans `theme.rs`) ; le réglage déclaré au lot E2 |
| la touche qui accélère le vol est Maj, en dur (décision intégrée 1, point 2) | règle 10 (REG-1) | lot E2 (`editor.navigation.boost_key`) |
| les valeurs de la navigation (vitesse et bornes, accélération, sensibilités, pas le plus long d'un vol, borne d'un déplacement) sont des constantes de `theme.rs` (décision intégrée 1, point 4) | règle 10 (REG-1, REG-3) | lot E2 (les réglages `editor.navigation.*` et `editor.camera.travel_most_m` de la table « Réglages ») |

### 13.2 Ce qui n'est pas mesuré

La cadence de l'éditeur sur une machine au calme, à 4112×2658 : les chiffres du §3.9 sont pris sous charge
(au pas 1). Rien mesuré sous Windows ni Linux : les composants y sont seulement compilés et essayés en
CI dès E1. Le coût de la couche repeinte entière, isolé. Les services de `system_ui` (pas 8a, 8b) dans
l'éditeur. Le nombre d'allocations par geste continu aujourd'hui (lu dans le code, pas compté).

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| la relecture des parties 4 à 7 trouve des défauts qui retardent l'entrée | les composants entrent seuls dès que leurs parties sont relues, la partie 3 et la reprise de `develop` faites (lot E0) ; l'entrée de l'éditeur n'attend que ses propres parties |
| le pas 1b tarde (il attend un amendement de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, design validé) | rien ne l'attend dans la file sauf son essai : L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` et le pas 3 partent sans lui, l'allocation par appel bornée et déclarée (§13.1) |
| le registre de l'hôte n'accepte pas une piste servie par le fil de la fenêtre (demande C) | `[à vérifier au départ du lot de la demande C]` ; à défaut, l'éditeur passe ses commandes par la file de son pont et les applique à sa frontière, toujours sans second registre |
| `t3dd_ui` change son contrat de composant et le passage cesse d'être mécanique | la demande à `016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (§13.5) fixe le passage en place avant sa validation ; l'enveloppe de l'ancien contrat sert de filet |
| la branche de l'éditeur est loin de `develop` (la reprise butait sur le pont) | lot E0, après la fusion du plein écran (`metal-pont-plein-ecran`) |
| un composant de 37 000 lignes ralentit la compilation (D14) | C-1 mesuré au lot E1 ; si la mesure le montre, une découpe de `t3dd_controls` (texte à part) par une précision de ce design |
| les retouches de l'entrée (noms, génériques, valeurs en dur, plateformes) noient le déplacement dans un grand diff, difficile à relire | un commit par famille de retouche, séparé du commit qui déplace ; la relecture lit le déplacement comme un déplacement, puis chaque famille à part ; les retouches ne changent rien à l'écran (l'auto-essai et les images comparées avant et après) |
| les essais des composants ne passent pas sous Linux ou Windows à cause d'une police | seuls ceux qui comparent à un relevé fait avec la police de macOS restent liés à macOS, chacun avec sa raison, la liste publiée au lot E1 |
| le service `system_ui` d'un temps du pas 8b tarde (ses lots attendent la porte de P1 et des accords de téléchargement) | chaque service passe dans son propre temps, dès son lot fusionné ; les autres n'attendent pas ; l'écriture de l'éditeur reste jusqu'au temps qui la remplace, déclarée au §13.1 |

### 13.4 Ce qui revient au mainteneur

**La validation de ce design.** Le reste est tranché par les règles et par vos décisions (DEC-277 : ne se
pose que ce qui est à vous) :

- **Les bulles d'aide : tranché par DEC-276 (2), et d'ici le pas 8b par votre réponse du 2026-12-03.**
  Celles du système sous macOS et Windows, servies par le lot `fenetre-bulles-systeme` de
  `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, dans un temps du pas 8b ; les nôtres sous Linux, qui n'en a pas ; la bulle à courbes
  du compteur reste la nôtre, parce que vous l'avez demandée depuis (écart voulu 9 (b), qui fait foi) et
  que le système ne dessine pas de courbes (DEC-275 (2) : une fenêtre du système avec notre contenu
  dedans). **D'ici le pas 8b** (réponse du mainteneur du 2026-12-03 au questionnaire, « Les garder en
  attendant ») : l'éditeur garde nos bulles sous macOS et Windows, la bulle à courbes du compteur
  comprise ; au lot E2, `editor.tooltip.host = own` par défaut ; le temps des bulles du pas 8b passe ce
  défaut à `system` sous macOS et Windows (§3.3, §3.16, §9, §13.1, §14.1, §14.2).
- **L'entrée dans `develop` : tranché par DEC-078 et DEC-079.** Rien n'entre sans sa relecture complète ;
  chaque lot entre dès qu'il a passé sa relecture complète, sa conformité et ses contrôles. D'où les deux
  fois du §14.1 : les composants dès que leurs parties sont relues (la partie 3 et la reprise de
  `develop` faites, lot E0), l'éditeur entier quand toutes le sont.
- **Le nom du paquet des composants : tranché par ce design** (`016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` §3.16 le lui
  laisse) : `t3dd_controls` (§3.2, la raison).

**La question des bulles d'ici le pas 8b est tranchée** (réponse du mainteneur du 2026-12-03 au
questionnaire : « Les garder en attendant », l'option recommandée) ; elle est retirée de ce paragraphe. Sa
réponse change le défaut d'`editor.tooltip.host` d'ici le pas 8b (`own`, §9), la ligne du §13.1, le lot E2
(§14.1), le temps des bulles du pas 8b (§14.2), l'alternative rejetée du §11, l'essai du §12, et la demande
à `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` du §13.5.

**Question posée au mainteneur à son retour (décision intégrée 1, point 2 (a) ; DEC-264, DEC-090, absent le
2026-12-05)** : une direction du vol peut-elle refuser pour toujours une combinaison avec ⌘ ou Contrôle (le
vol n'est jamais pris avec eux) et une combinaison qui tient la touche d'accélération (elle serait la
vitesse) ? Options : (1, recommandée) **garder ces deux refus**, dits à la page et par `editor.bad_keys` :
une direction tenue avec ⌘ ou Contrôle jouerait un raccourci de menu, et avec la touche d'accélération elle
ne se distinguerait plus de la vitesse ; (2) accepter ces combinaisons et les faire voler, ⌘ et Contrôle
cédant au vol pendant qu'une direction est tenue ; (3) accepter seulement la touche d'accélération comme
part d'une combinaison, la vitesse passant alors à une autre touche. D'ici sa réponse, l'écart reste suivi
au §13.1 et EX-32 reste « en partie ».

**Signalé à la porte (DEC-081)**, pour que vous le sachiez en validant, sans rien à répondre :

1. Les libellés « Placer des acteurs », « Piloter l'acteur » (⇧⌘P), « Journal de sortie », « Navigateur de
   contenu », « Acteur », et les noms de panneaux « Détails », « Outliner » s'ils s'affichent, viennent de
   l'éditeur web ; l'éditeur garde les libellés du web tant que vous ne les renommez pas. Les noms dans le code, eux, sont déjà les nôtres (lot E0, §3.2).
2. D'ici le pas 8b aussi, les menus du clic droit restent les nôtres (DEC-275 (1) veut ceux du système) :
   le système ne s'ouvre que par un appel `unsafe`, que l'éditeur n'a pas le droit d'écrire ; ils passent
   au menu du système dès que le moteur le sert.
3. La fenêtre Réglages a son design, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, accordé avec celui-ci : sa validation et celle
   de sa demande A (la source « Global » dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, une septième source) vous reviennent avec lui ;
   répondu le 2026-12-03 (« Je valide », et pour la demande A « Oui, ajoute-le ») ; la demande A est écrite
   dans `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, en brouillon jusqu'à sa validation par l'agent qui conduit (DEC-233).

### 13.5 Ce que ce design demande aux autres designs

| Design | Demande |
|--------|---------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` | §3.16 : la crate des composants est `t3dd_controls` ; ses composants passent au contrat de §3.5 **en place**, famille par famille (§3.11 de ce design) ; `t3dd_ui_text` est faite en déplaçant `text/` de `t3dd_controls` ; `paint` est déplacé dans `t3dd_ui::paint::reference` ; l'enveloppe de l'ancien contrat vit dans `t3dd_controls`, `t3dd_ui` ne connaît pas l'ancien contrat (`t3dd_controls` dépend de `t3dd_ui`, jamais l'inverse) ; les jetons `ui.theme.*`, `ui.metric.*` prennent les défauts des réglages `controls.look.*`, qui partent dans le même lot ; `ui.tooltip.delay_ms` remplace `editor.tooltip.delay_ms`, et `ui.tooltip.host` remplace `editor.tooltip.host`, au passage (un nom, jamais deux). **Par la réponse du mainteneur du 2026-12-03 sur les bulles (§13.4)** : la phrase « D'ici le lot `fenetre-bulles-systeme`, aucune bulle sous macOS et Windows dans l'éditeur du moteur, comme dans l'aperçu (DEC-276) » (l. 2475 à 2478 à la tête de ce jour) se lit « D'ici le lot `fenetre-bulles-systeme`, l'éditeur du moteur garde ses bulles sous macOS et Windows (`ui.tooltip.host = own` par défaut, réponse du mainteneur du 2026-12-03) ; avec `system` choisi avant ce lot, aucune bulle, sauf la bulle à courbes du compteur : la capacité `[tooltip]` est bloquée et dite dans `ui.status` (DEC-142), et la raison d'un contrôle grisé se lit par `ui.element.get` » ; le lot `fenetre-bulles-systeme` passe ce défaut à `system` sous macOS et Windows |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` | décision intégrée 1 : le lot `calibreur-apercu` s'appelle `calibreur` ; ses fichiers sont ceux de A1.12 portés sous `crates/t3dd_editor/src/` (§3.12) ; ses commandes `editor.calibrator.*` ; il part après le pas 2 (§14.2) ; le temps 5 s'écrit dans le texte de ce design avec le pas 11 ; le lot de `editor-cadence` côté éditeur est `editeur-cadence` (pas 3b, le seul pas qui la livre), après `mires-L6` et l'ouverture du lien de l'éditeur (pas 3), sur la vue provisoire, jugé par la règle de C-6 ; et la **demande D** d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/004-editeur-reglages-ecarts-risques-et-questions.md` (§13.5 de ce design-là) : `007-mires-calibreur-dans-l-editeur.md` §3.14.2 E (1) écrit dans la cible choisie ; `007-mires-calibreur-dans-l-editeur.md` §3.14.4 et la part « écriture des fichiers » du temps 1 passent à L1 et L2 de la fenêtre Réglages, le temps 1 partant après L1 |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | 16.16 (c) : le lot nommé est `editeur-boutons-systeme` (pas 8a), qui part dès la fusion de `fenetre-en-tete` et retire l'adaptateur et `system_buttons.rs` de l'éditeur ; 14.12 : l'éditeur passe à chaque service de `system_ui` dans un temps du pas 8b (`editeur-services-systeme`), dès la fusion de son lot (`fenetre-menu-natif`, `fenetre-alertes-notifications`, `fenetre-boites-fichiers`, `fenetre-surfaces`, `fenetre-bulles-systeme`), et retire son écriture dans le même temps |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | **une demande neuve** (pas 1b) : un appel de la piste locale sans allocation en régime établi pour un geste continu — l'enveloppe, la boîte des arguments **et celle de la réponse** rendues à la source et réemployées (une réserve bornée par source, réglable) ; la copie JSON des arguments écrite directement dans la réserve du journal de la séance, sans tampon neuf (PIL-8 garde son rejeu) ; sans rien changer pour un appel du terminal, de MCP ou d'UTCP ; avec l'essai d'allocation du registre ; sinon l'éditeur n'a aucun moyen sûr de tenir C-2 pendant un geste. Pour le reste, l'éditeur emploie le lien (`t3dd_link`) et les transactions (§3.8) tels qu'ils sont ; **décision intégrée 1 de ce design** : (a) `check_decl` admet `destructive` sur toute classe sauf `observe`, avec `way_back`, comme §3.3 l'écrit (pour `editor.entity.remove`, point 3) ; (b) un geste ouvert (`gesture = "drag"`) est abandonné, sans pas, quand une commande de la même piste le refuse (la remise en place du point 1 (a), au pas 6) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | (1) l'ensemble de réglages `project.*` déclaré hors de `t3dd_project` (un outil, qu'aucun hôte ne lie), dans une crate qu'un hôte peut lier, pour que l'éditeur le lise sans lier l'outil ; d'ici là, les lignes du projet de la fenêtre Réglages attendent (§3.14). (2) **La demande C** d'`001-editeur-reglages-sommaire-et-validation.md`, accordée par ce design : un seul registre de commandes par processus, celui de la façade ; `HostLaunch` prend les ensembles de commandes du programme (un champ, comme `sets`), le programme y a sa piste dont il appelle lui-même la frontière sur son fil (la session de l'éditeur, sur le fil de sa fenêtre), et le lien de l'hôte sert l'une et l'autre ; le pas 3 part elle tenue. (3) **La demande H** d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` : une forme de la façade qui ouvre la boucle de service sur un fil dédié de son propre ordonnanceur et rend la main à l'appelant ; elle tenue, l'éditeur ne crée plus le fil de l'hôte (§5) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` (brouillon, accordé le 2026-12-03) | la fenêtre Réglages est à lui (§3.7). Accordé : ses demandes C, E et H sont versées ici (§3.6, §5, §9, pas 3, pas 8) ; ses renvois pour `editor.*` et `controls.look.*` vont aux lots E1 et E2 (§9, DEC-236), le pas 5 s'appelle `editeur-disposition` ; `editor-cadence` est au seul pas 3b ; `editor.settings.open` reçoit tous ses arguments (`page?`, `search?`, `name?`) au pas 2, une seule extension ; ses lots ont leur place dans la file unique du §14.2 |
| `docs/regles/16-decoupage-en-crates.md` (`tools/crates.tsv`) | ajouter `t3dd_controls` (P3b, couche 4, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`) ; la ligne de `t3dd_editor` dit « First editor: panels, windows, settings window, commands; built on t3dd_controls » ; écrit par l'agent qui conduit au lot E1, après la validation |

