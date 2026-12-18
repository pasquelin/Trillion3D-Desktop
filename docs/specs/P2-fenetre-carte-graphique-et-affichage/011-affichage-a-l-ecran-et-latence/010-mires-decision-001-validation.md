# mires — amendement 1
Index : [mires.md](001-mires-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

### Amendement 1 — Le calibreur de mires dans l'éditeur (2026-12-03, repris après sa conformité)

> **Écrit par l'architecte (capacité neuve) ; validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315).** Aucun bloc
> « Validation » n'est touché. Cet amendement se valide à part du reste de ce design : le mainteneur
> peut valider les mires sans le calibreur, ou le calibreur avec elles. **Sa seule question (A1.13), garder
> l'aperçu de l'éditeur ou non, est tranchée le 2026-12-03** : l'aperçu devient l'éditeur et reste ; les
> temps 3 et 4 existent (accord du 2026-12-03, à la fin du §15). Repris le 2026-12-03 après sa
> lecture de conformité (`.claude/worktrees/comptes-rendus/conformite/calibreur-de-mires-conformite-2026-12-03.md` :
> M1 à M10, m1 à m13, tous versés) et les consignes de l'agent qui conduit du même jour.

**La demande.** Le mainteneur, le 2026-12-03, dans ses mots : « je veux voir les mire dans un menu debug de
l'editeur pour les jouer une sorte de qualibrateur. en gros pouvoir ouvrir une ou plusieur mires dans
l'editeur et comme on peut tout parametrer sans exceptions on pourra faire des ajustement en temps réel ».
Précisions transmises le même jour par l'agent qui conduit, sur sa parole : (1) « tout paramétrer » est la
règle n°4 déjà tenue : **le calibreur n'écrit aucun réglage neuf** ; (2) les réglages se changent **dans la
fenêtre Réglages qui existe déjà** (dans l'éditeur : `examples/p2-apercu/src/config.rs` et `src/engine_settings.rs`,
qui lisent le vrai registre `t3dd_settings` et écrivent par `preview.setting.set` et
`preview.setting.clear`) : **le calibreur ne crée ni réglages ni panneau de réglages** ; (3) confirmé par
le mainteneur : « l'editeur doit pouvoir modifier tous les reglages du moteurs en temps reel ».

**Pourquoi dans ce design.** Quand cet amendement s'écrit, aucun design ne gouverne encore l'éditeur :
`editeur.md` s'écrit d'après l'éditeur qui existe (accord du 2026-12-03, ci-dessous) ; la part éditeur du
calibreur lui est demandée (« Demandes aux autres designs »). Ce design possède les mires, leur mode
« regarder » (`test_scenes.show`, §3.8) et la demande d'un panneau des mires à l'éditeur (§9 « Dans
l'éditeur », §15) : le calibreur en est la forme ; `presentation.md` ne possède que la fenêtre et sa
présentation, pas ce qu'on y montre.

#### A1.1 En mots de tous les jours

- Dans la barre de menus du système, le menu **Outils** gagne un sous-menu **Débogage**. Il liste chaque mire
  du moteur, rangée par famille, puis l'image d'essai de la carte graphique. Une mire que le moteur ne sait
  pas encore jouer y est grisée, et dit ce qu'elle attend.
- Un clic ouvre la mire dans un onglet **Calibreur** au centre de l'éditeur. Un second clic ouvre une
  seconde mire **à côté** de la première ; jusqu'à quatre côte à côte ; chacune peut aussi partir dans sa
  propre fenêtre. La même mire peut s'ouvrir deux fois.
- Chaque mire tourne **dans son propre petit programme du moteur**, lancé par l'éditeur : si elle plante,
  l'éditeur reste ouvert et le volet le dit ; si l'éditeur s'arrête ou plante, ses mires s'arrêtent avec lui.
- **Tout réglage du moteur se change depuis la fenêtre Réglages (celle qui existe), et les mires ouvertes le
  suivent en direct** : la valeur part à la mire pendant que vous tirez le curseur. Un réglage que le moteur
  ne prend qu'en se rechargeant (une ressource, le monde, un module, le programme) s'applique une fois le
  curseur relâché, en rechargeant juste ce qu'il faut dans la mire. Seule exception, par nature : un réglage
  de **compilation**, qui demande de recompiler le moteur ; la fenêtre le dit.
- La fenêtre Réglages applique chaque valeur **dès qu'elle change**, toujours, comme l'éditeur de l'app de référence ;
  **Annuler** remet tout comme avant l'ouverture de la fenêtre, **OK** garde.
- Chaque volet a un bouton **Réglages qu'elle juge** : il ouvre la fenêtre Réglages à la page des réglages
  des systèmes que la mire juge ; Détails donne aussi le lien vers les réglages de la mire elle-même. Aucune
  liste de réglages n'est écrite à la main.
- Fermé, le calibreur ne coûte rien : aucun programme, aucun fil, aucune image.
- **Ce que vous verrez, et quand** (A1.3, sans rien promettre de plus que le plan) : dès son premier temps, le
  menu et l'onglet, **sans rien qui joue** ; après la fusion de `gpu-L3`, **l'image d'essai du moteur** dans un
  volet ; après `metal-L1`, la même rendue par la carte, à côté. **L'image d'essai n'est pas une mire** : elle
  ne juge rien (§13.1). Après `mires-L1a` et `mires-L3`, les premières vraies mires (des comptes, pas d'image)
  se jouent **au terminal** (`t3dd-test-scenes --show`) **et dans l'éditeur** (temps 3), leurs chiffres qui
  bougent quand vous changez un réglage ; puis les mires de la fenêtre (cadence, latence), lancées depuis le
  menu dans leur propre fenêtre (temps 4). Les mires d'image dans des volets attendent le rendu et la vue 3D
  de l'éditeur (temps 5, P3 et P3b). *(Accord du 2026-12-03 : l'aperçu est devenu l'éditeur et reste ; A1.13
  tranchée.)*

#### A1.2 Les décisions, et pourquoi

| # | Décision | Pourquoi |
|---|----------|----------|
| A | **Le menu : un sous-menu `Outils › Débogage`**, commande `preview.calibrator.menu` (éditeur, sous le préfixe que portent aujourd'hui ses commandes ; `editeur.md` leur donne leurs noms). Ses lignes, dans l'ordre : « Calibreur de mires » (ouvre l'onglet vide) ; une règle ; un titre par famille du §3.2 (`optimisation`, `motion`, `ghosting`…), sous lui une ligne par mire du catalogue ; un titre « Images d'essai », sous lui « Image d'essai — référence » et « Image d'essai — Metal » (et une ligne par backend que le binaire tient) ; une règle ; « Fermer toutes les mires ». Un seul niveau de sous-menu, comme les menus de l'éditeur web (`trillion3d-interface.md` §7.1). Les titres de famille sont des lignes inertes, comme ceux du menu Acteur de l'éditeur. La ligne « Débogage » du menu Outils est un **écart voulu au web**, écrit dans la table du web de l'essai de `sysmenu.rs` | **DEC-277** : l'éditeur étudié range ses outils de débogage et d'essai dans un sous-menu « Débogage » de son menu Outils, en deux groupes (débogage, essais) ; lu dans son source le 2026-12-03, reporté en mots propres dans `docs/specs/000-etudes/009-editeur/etude-reference.md` §17.11. Les mots du mainteneur (« un menu debug ») s'y lisent. La barre de menus garde l'ordre du web, sans menu de plus. Un menu « Débogage » en tête de barre (Godot, Xcode) s'écarterait de la référence de DEC-277 sans raison qui le demande |
| B | **Une ligne grisée dit pourquoi** : une mire que le moteur ne sait pas encore jouer, ou que cet hôte n'a pas (module `test_scenes` non pris, backend absent), reste dans la liste, grisée, et sa raison se lit dans la bulle de la ligne là où le menu du système en montre une, et toujours dans l'onglet Calibreur (la liste de son état vide). Une ligne grisée ne s'ouvre pas depuis le menu ; dans la liste de l'onglet, la choisir place un **volet vide qui décrit la mire**, sans lancer de programme | la règle de l'éditeur web : « une ligne sans effet sur cet onglet est grisée en disant pourquoi » (`trillion3d-interface.md` §7.1) ; le guide d'Apple : une ligne qui ne peut pas agir se grise plutôt que de disparaître ; le volet vide qui décrit est ce qui rend le temps 0 utile et essayable (A1.3) |
| C | **Où la mire s'ouvre : un onglet de document « Calibreur »**, au centre, parmi les documents. Il se partage en volets : un, deux côte à côte, deux l'un sur l'autre, trois, quatre (la liste des dispositions de la vue de scène du web, « jusqu'à quatre volets », `trillion3d-interface.md` §7.3) ; une mire ouverte va dans le volet libre suivant et l'onglet passe à la disposition qui le loge. Au-delà de quatre, ou à la demande (« Détacher dans une fenêtre »), une mire part dans **une fenêtre du système** à elle, avec l'en-tête de l'éditeur, et revient par « Rattacher » (le mécanisme des panneaux détachés de l'éditeur, `src/panel_menu.rs`). **Les mires qui chronomètrent** (`cadence-under-load`, `latency`, et la part chronométrée d'`idle-host`) ne s'ouvrent jamais dans un volet : toujours dans la fenêtre de leur propre programme, en plein écran sans bord, à la définition et à la cadence lues de l'écran (R5, §3.6), le volet disant « jouée dans sa fenêtre » | un document au centre est la place d'un sujet qu'on regarde (DEC-081, la disposition du web) ; plusieurs volets d'un même onglet, c'est « côte à côte » sans glisser d'onglets ; la fenêtre du système à part est la logique d'une application de bureau (DEC-275). R5 interdit de chronométrer dans une petite fenêtre partagée |
| D | **Chaque mire ouverte tourne dans son propre programme du moteur**, enfant de l'éditeur : l'hôte `t3dd-test-scenes` en mode regarder (`--show <mire>`, A1.5) pour une mire ; l'exemple `p2-image-d-essai` pour l'image d'essai. L'éditeur le lance, **le pilote en direct par le lien du moteur** (`t3dd_link`) quand l'enfant en ouvre un (l'hôte `t3dd-test-scenes`), et l'arrête à la fermeture du volet ; l'exemple `p2-image-d-essai`, qui fait une image et s'arrête (`gpu.md` §12, « Exemple »), n'est que relancé. **Un enfant s'arrête seul quand son lien avec l'éditeur se ferme**, que l'éditeur ait fermé le volet, se soit arrêté ou ait planté (le système ferme le lien d'un processus mort) : **aucun enfant ne survit à l'éditeur** ; l'exemple, sans lien, finit de lui-même à la fin de son image. L'image d'une mire revient à l'éditeur par la surface partagée entre processus que T-EDI-1 impose déjà au mode Jouer (P3b) ; avant elle, seule l'image d'essai s'affiche, par le fichier PNG qu'écrit l'exemple, décodé hors de la boucle de l'éditeur | **D11** : un plantage ne coûte qu'une mire, jamais l'éditeur (la même règle que `test_scenes.batch.run`, §3.8, et que T-EDI-1 pour le jeu) ; **chaque mire a son propre registre de réglages**, ce qui ouvre la porte à deux valeurs comparées côte à côte (A1.10) ; l'éditeur n'a pas à porter la façade du moteur pour jouer une mire, il n'en est que le client. **DEC-131, D16** : rien ne reste sur la machine après l'éditeur |
| E | **Tout réglage du moteur se change en direct depuis l'éditeur** (la demande confirmée du mainteneur). La règle, en trois parts. **(1) Où la fenêtre écrit** : chaque valeur va dans la source la plus forte que le réglage admet (`reglages.md` §3.4), dans cet ordre : la **séance** (`setting.set`) ; sinon le **fichier de l'utilisateur** (`setting.user.set`) ; sinon le **fichier du projet** (`setting.project.set`) ; écrire un fichier passe par la commande `persist` du registre, sa copie d'avant gardée ; ainsi tout réglage déclaré se change depuis la fenêtre, sauf un réglage de **compilation** (`build`, `reglages.md` §3.10), que seul un nouveau build change, ce que la ligne dit. Les valeurs posées avec le cadre « pour cette scène » de la fenêtre vont à la scène de l'éditeur, pas aux mires (chaque mire a son monde). **(2) Comment la valeur atteint chaque mire** : une valeur de séance part à chaque enfant vivant par `setting.set` (ou `setting.clear`), à chaque changement, même pendant qu'un curseur bouge (une commande du lien, sans relance) ; une valeur écrite dans un fichier atteint l'enfant par `setting.file.reload {path}`, une fois le fichier écrit (fin du geste, `setting.user_save_delay_ms`) ; à l'ouverture d'une mire, l'éditeur passe à l'enfant ses entrées de séance (`--set nom=valeur`, `reglages.md` §3.12), et l'enfant lit lui-même les fichiers de l'utilisateur et du projet. **(3) Quand la mire la prend**, selon la prise d'effet déclarée (`reglages.md` §3.10) : `next_boundary` (« immédiat ») à la prochaine frontière de l'enfant, sans rien de plus ; `reload(module)` par `module.disable` puis `module.enable` sur l'enfant ; `reload(scène)` en rejouant `test_scenes.show` (le monde de la mire refait) ; `reload(hôte)` ou `reload(ressource)`, en relançant l'enfant avec les valeurs du moment. **Un rechargement ne part jamais à chaque valeur** : tant que la valeur bouge (curseur tiré, saisie en cours), l'éditeur attend ; il recharge une fois, avec la dernière valeur, quand elle ne bouge plus (curseur relâché, saisie validée) ou quand le rechargement en cours a fini. L'image d'essai suit de même, par une relance de l'exemple, tout réglage d'un domaine qu'elle déclare (`gpu`), une fois la valeur arrêtée. Un réglage que l'enfant ne connaît pas (son module n'y est pas) lui est refusé par `setting.unknown` : rien ne casse, ce réglage ne le touche pas | la demande : « l'editeur doit pouvoir modifier tous les reglages du moteurs en temps reel » ; un réglage n'a qu'une source de vérité, le registre, et un seul chemin d'écriture, ses commandes (DEC-072) ; aucun réglage neuf ; une relance par pas de curseur serait un défaut de performance (DEC-080) |
| F | **La fenêtre Réglages applique chaque valeur dès qu'elle change, toujours, qu'une mire soit ouverte ou non** : le bouton Appliquer disparaît ; le pied garde **Annuler**, qui rejoue pour chaque ligne changée depuis l'ouverture de la fenêtre la valeur d'avant, dans la même source (ou l'en retire si elle n'y était pas), et la renvoie aux mires selon E ; et **OK**, qui garde et ferme. Le bouton de fin de ligne rend toujours le défaut | **DEC-275** prend l'éditeur étudié pour référence du comportement des fenêtres, le web ne donnant que l'apparence ; l'éditeur étudié écrit chaque valeur de sa fenêtre de réglages dès qu'elle change, sans Appliquer (lu dans son source, `editeur.md` §17.11) ; DEC-277 ; une même fenêtre ne se conduit pas de deux façons. Le pied garde l'apparence du web (DEC-081) moins un bouton : un **écart voulu au web**, à inscrire comme tel |
| G | **Le lien entre une mire et ses réglages : le champ `concerns` du contrat** (A1.5), la liste des **domaines** de réglages des systèmes que la mire juge (le premier mot du nom d'un réglage : `task`, `frame`, `ecs`, `gpu`, `present`, `window`, puis ceux du rendu). Elle reprend, en domaines de réglages, les systèmes de la colonne « Se code contre elle » (§3.5, §3.7) : `ordonnanceur` s'y écrit `task` ; « toute l'image » s'y écrit domaine par domaine. Le bouton « Réglages qu'elle juge » ouvre la fenêtre Réglages à la page qui range le premier de ces domaines (la fenêtre range ses sections par premier mot du nom, `config.rs`) ; Détails donne un lien par domaine, plus le lien vers le domaine `test_scenes`, les réglages de la mire elle-même. Les réglages eux-mêmes viennent du registre, jamais d'une liste | « sans liste écrite à la main » ; un domaine nommé que le registre ne déclare pas est refusé par un essai (A1.12) |
| H | **Ce que montre un volet** : l'image de la mire (quand elle en a une) ou ses **comptes en direct** (une mire de la famille de l'optimisation n'a pas d'image : `idle-core` et `scale-core` montrent les pas joués et endormis, les réveils, les tâches lancées, les lignes reçues, les allocations, en chiffres et en courbe sur la durée du volet) ; ses deux phrases au pied ; une barre : Pause, Reprendre, Un pas (`frame.pause`, `frame.resume`, `frame.step` de l'enfant), Recommencer (`test_scenes.show` rejoué), **Montrer le défaut** (la mire jouée avec un de ses mutants, pour voir la mauvaise image à côté de la bonne ; au-delà de la lettre de la demande, retenu parce que c'est ce qui fait voir à quoi sert la mire), **Juger** (l'enfant joue `test_scenes.run` avec ses réglages du moment ; le verdict et ses chiffres s'affichent dans le volet ; une partie rouge montre aussi ses images fautives dans le volet, jusqu'à leur effacement, §3.10), Réglages qu'elle juge, Détacher, Fermer | les comptes sont lus, jamais jugés, en mode regarder : **R1 tient** (une lecture n'est pas un verdict ; seul Juger rend un verdict, par la commande qui le fait déjà) ; le panneau des mires demandé au §9 garde ainsi le dernier verdict, ses chiffres et ses images fautives |
| I | **Rien ne se défait par l'historique d'édition** : `setting.set` est de classe `control` (`commandes.md` §3.4 : aucun pas ; « une autre commande le défait »). Les voies de retour sont celles qui existent : Annuler de la fenêtre (F), le bouton de fin de ligne (`preview.setting.clear`), `setting.clear` au terminal, et la copie gardée d'un fichier (`backup.restore`) ; Commande-Z dans la fenêtre Réglages ne change pas de sens | une règle écrite (`commandes.md`) passe avant une habitude ; mêler des réglages à l'historique d'un document ferait défaire un changement de scène par un réglage, et l'inverse |
| J | **Combien à la fois** : au plus `test_scenes.batch.max` mires jouées ensemble (réglage existant, défaut 5 ; sa description s'élargit : « mires jouées en même temps, en série comme dans le calibreur ») ; une série et le calibreur se comptent ensemble ; le défaut 5 vaut pour les deux, à remesurer à `mires-L3` avec la mémoire d'un enfant (A1.14) ; au-delà, refus nommé `test_scenes.too_many_shown`, qui dit le réglage à changer | aucun réglage neuf ; c'est le même sens (combien de programmes de mire la machine porte à la fois) |

#### A1.3 Ce que le mainteneur verra, et quand

| Temps | Ce que la personne voit | Où | Ce qu'il attend |
|-------|-------------------------|----|-----------------|
| **0** | le sous-menu `Outils › Débogage` avec toutes les mires du catalogue, **toutes grisées**, chacune avec ce qu'elle attend ; l'onglet Calibreur et ses dispositions ; choisir une mire dans la liste de l'onglet place un **volet vide qui la décrit** (ses deux phrases, sa famille, ce qu'elle mesure, quand elle arrivera), sans lancer de programme : c'est sur ces volets vides que jouent les essais des dispositions ; Détails décrit la mire choisie. **Rien ne joue** : le catalogue n'existe pas encore en code (ce design n'est pas validé) ; l'éditeur le lit dans une table d'exemple tirée des §3.5 et §3.7 (DEC-266 : un onglet peut être placé avec des données d'exemple). La fenêtre Réglages applique aussitôt (F) | l'éditeur | l'accord du mainteneur ; les trois composants demandés (A1.12) ; une place de l'agent de l'éditeur, après ses suites en cours (DEC-266) |
| **1** | **l'image d'essai du moteur**, rendue par le backend de référence, dans un volet ; les ensembles de réglages déjà dans `develop` et absents de la fenêtre y entrent (A1.4) ; changer un réglage `gpu.*` relance l'exemple, une fois la valeur arrêtée, et montre la nouvelle image. **Honnêtement** : cette image est fixe (envoyée, effacée, copiée : `gpu.md` §12 « Exemple ») et peu de réglages en changent le dessin ; ce temps montre surtout que le chemin marche, du menu à l'image du moteur ; **ce n'est pas une mire** | l'éditeur, qui lance `p2-image-d-essai` et lit le PNG qu'il écrit | la fusion de `gpu-L3` (sa R10 écrit l'exemple) ; que l'exemple accepte `--set` et un chemin de sortie (demande à `gpu.md`, §15 ; sinon le volet montre l'image par défaut et dit « ne suit pas encore les réglages ») ; l'éditeur qui reprend `develop` |
| **2** | la même image **rendue par la carte (Metal)**, dans un volet à côté de la référence : deux backends comparés d'un regard | l'éditeur | la fusion de `metal-L1`, qui précède `exemple-L1` (`002-table-des-lots.md`) |
| **3** | **les premières vraies mires** : `idle-core` et `scale-core`, leurs comptes en direct ; elles suivent les réglages `task.*`, `frame.*`, `ecs.*` (changer le nombre de workers, la cadence de la simulation, et voir que le repos reste à zéro) ; Juger rend leur verdict | **au terminal** (`t3dd-test-scenes --show idle-core`, lectures par `test_scenes.readings`) ; **et dans l'éditeur** : temps 3 du lot `calibreur-apercu` (accord du 2026-12-03 : l'éditeur reste) | la validation de ce design ; `mires-L1a`, puis `mires-L3` (qui attend `core-L7b`) ; le premier temps de `commandes-L3` est fusionné (la crate du lien), le second (ce que l'éditeur emploie pour piloter l'enfant) attendu |
| **4** | les mires de la fenêtre : `idle-host`, `cadence-under-load` et `latency`, chacune dans la fenêtre de son programme, en plein écran pour celles qui chronomètrent ; les réglages `present.*` et `window.*` entrent dans la fenêtre Réglages | l'hôte `t3dd-test-scenes` lancé au terminal, ou depuis l'éditeur, qui ne fait que lancer et piloter le programme : temps 4 du lot `calibreur-apercu` (accord du 2026-12-03 : l'éditeur reste) | `exemple-L1`, `mires-L5` ; `presentation-L3` et `mires-L6` ; `bancs-L1` et `mires-L7` |
| **5** | les mires d'image (§3.7) dans des volets, leur image renvoyée par la surface partagée ; les réglages du rendu dans la fenêtre | l'éditeur, avec sa vue 3D sur le rendu du moteur | P3 (le rendu et les lots de mire que ses designs nomment, R7) ; P3b (`editeur.md` : l'éditeur, la surface partagée de T-EDI-1) |

#### A1.4 Les ensembles de réglages qui manquent à la fenêtre Réglages, et quand ils y entrent

**La règle** : la fenêtre inscrit **chaque ensemble que déclare une crate ou un module que l'éditeur lie**,
comme le moteur les inscrit à son démarrage, jamais une liste choisie crate par crate ; un essai le garde
(`the_settings_window_shows_every_set_its_modules_declare`).

La fenêtre de l'éditeur (`engine_settings.rs`, branche `apercu/relecture`, lue à `f3bd71eb`) inscrit
aujourd'hui : le registre lui-même (`setting.*`), l'ordonnanceur (`task.*`), la façade (mémoire, fondations,
build, commandes), le monde (`ecs.*`), le conducteur (ses ensembles `CONDUCTOR_SETS`), le projet et la scène.
Ce qui lui manque :

| Domaine | Déclaré par | Dans `develop` ? | Entre dans la fenêtre |
|---------|-------------|:---:|------------------------|
| `gpu.*` (dix-huit ensembles : appareil, adaptateur, Metal, Vulkan, files, tuiles, maillages, rayons, indirect, chemins, images en vol, tables, tas, envoi, retrait, liaison, mémoire, poignées) | le module `gpu` (`crates/t3dd_gpu/src/module.rs`), par sa déclaration | **oui** (`gpu-L1`, `gpu-L2`) | au temps 1, quand l'éditeur reprend `develop` et inscrit les ensembles que la déclaration du module donne (`ModuleDefinition::declare`, puis `ModuleDeclarations::setting_sets`) ; ceux que `gpu-L3` ajoute (bandes, lectures, bandes gardées), à sa fusion ; page « Rendu », qui n'a aujourd'hui aucun domaine du moteur |
| `input.*` (six ensembles : base, appareils, tactile, horodatage, perte du focus, injection) | le module `input` (`crates/t3dd_input/src/module.rs`) | **oui** (`entrees-L1`) | même voie, au temps 1 ; page « Entrées » ; ceux d'`entrees-L2` et suivants à leurs fusions |
| `link.*` | `t3dd_link` (`src/settings.rs`) | **oui** (premier temps de `commandes-L3`) | au temps 1, quand l'éditeur reprend `develop` et inscrit ses ensembles ; page « MCP » |
| `frame.*` hors du conducteur (publication, historique) | `t3dd_frame` (`PUBLISH_SETS`, `settings/history.rs`) | oui | au temps 1, par la règle ci-dessus |
| `window.*`, `present.*` | `t3dd_platform`, `t3dd_present` | non | à `fenetre-L1`, puis `presentation-L1` et suivants ; dans l'éditeur par la même règle, à leurs fusions (accord du 2026-12-03 : l'éditeur reste) |
| `test_scenes.*` | `t3dd_test_scenes` | non | déclarés par `mires-L1a`, inscrits par `mires-L3` ; dans la fenêtre quand l'éditeur prend le module |
| les domaines du rendu (`render`, `upscale`, `shadow`, …) | les designs de P3 | non | à leurs lots (P3, P3c, P10), dans l'éditeur, par la même règle |

Un réglage absent de la fenêtre se change au terminal, sur l'enfant (`setting.set` par le lien), en attendant.

#### A1.5 Ce que l'amendement ajoute au reste de ce design

Rien de neuf dans les lots déjà écrits, sauf ces lignes, chacune dans les fichiers que son lot possède déjà :

1. **Le contrat (§3.2)** gagne le champ `concerns: &'static [&'static str]`, les domaines de réglages des
   systèmes que la mire juge ; écrit par `mires-L1a` (`src/contract.rs`) ; rendu par `test_scenes.describe`
   et `test_scenes.list` (`mires-L3`).
2. **`test_scenes.show`** (§9) gagne l'argument `mutant?` : la mire jouée avec son défaut volontaire, pour le
   voir ; jamais de verdict (R1) ; `mires-L3`.
3. **La requête `test_scenes.readings`** (`observe`) : les comptes de la mire chargée depuis le début du mode
   regarder (ceux de §3.5 que l'hôte tient déjà), sans seuil ni couleur de verdict ; rien n'est compté de plus
   quand personne ne lit ; `mires-L3`.
4. **L'hôte `t3dd-test-scenes` accepte `--show <mire>`** (et `--mutant <nom>`) : il ouvre la mire en mode
   regarder au démarrage, sans fenêtre (`mires-L3`) ou dans sa fenêtre (`mires-L5`). **Lancé par un éditeur, il
   s'arrête seul quand le lien de celui-ci se ferme** (`mires-L3`). À partir de P3b, il remet son image à
   l'éditeur par la surface partagée de T-EDI-1 (demande à `editeur.md`, ci-dessous).
5. **`test_scenes.batch.max`** : sa description s'élargit (A1.2, J) ; son nom, son défaut et ses bornes ne
   changent pas ; écrit par `mires-L1a` (`src/settings.rs`).

Esquisse (aucun générique entre crates) :

```rust
pub struct TestScene {
    // … the fields of §3.2 …
    pub concerns: &'static [&'static str], // setting domains of the judged systems, e.g. ["task", "frame", "ecs"]
}
pub struct Readings { pub since_show: SimDuration, pub values: Vec<ReadValue> } // read, never judged (R1)
```

#### A1.6 Surface de commande

Toutes les actions du calibreur sont des commandes ; rien n'est accessible par l'interface seule.

| Commande | Arguments | Effet | Où |
|----------|-----------|-------|----|
| `test_scenes.list`, `test_scenes.describe` | (§9) | les lignes du menu et la description de Détails ; `concerns` en plus | moteur, `mires-L3` |
| `test_scenes.show` | (§9) plus `mutant?` | `control` ; la mire en mode regarder dans l'hôte qui la reçoit | moteur, `mires-L3` |
| `test_scenes.readings` | — | `observe` ; les comptes lus | moteur, `mires-L3` |
| `test_scenes.run`, `test_scenes.stop`, `test_scenes.status` | (§9) | Juger, arrêter, l'état | moteur |
| `frame.pause`, `frame.resume`, `frame.step` | (`frame.md`) | Pause, Reprendre, Un pas, envoyés à l'enfant | moteur |
| `module.disable`, `module.enable` | (`core.md`) | le rechargement d'un module dans l'enfant (A1.2 E (3)) | moteur |
| `setting.set`, `setting.clear`, `setting.user.set`, `setting.project.set`, `setting.file.reload` | (`reglages.md` §9) | ce que la fenêtre écrit, et ce que l'éditeur envoie à chaque enfant (A1.2 E) | moteur |
| `preview.calibrator.menu` | — | `observe` ; les lignes du sous-menu et la raison de chaque ligne grisée | éditeur |
| `preview.test_scene.open` | `name`, `backend?` (image d'essai), `mutant?`, `place?` (`pane`, `window`) | `control` ; lance l'enfant (ou, pour une mire grisée, place son volet vide), ouvre le volet ; rend `view` | éditeur |
| `preview.test_scene.close` | `view` ou `all` | `control` ; arrête l'enfant, ferme le volet, retire son fichier d'image | éditeur |
| `preview.test_scene.restart` | `view` | `control` ; relance l'enfant avec les valeurs du moment | éditeur |
| `preview.test_scene.detach`, `.attach` | `view` | `control` ; le volet part dans sa fenêtre du système, ou revient | éditeur |
| `preview.test_scene.settings` | `view`, `own?` | `control` ; ouvre la fenêtre Réglages à la page du premier domaine de `concerns` (avec `own`, à celle de `test_scenes`) | éditeur |
| `preview.calibrator.layout.set` | `layout` (`one`, `two_across`, `two_down`, `three`, `four`) | `control` | éditeur |
| `preview.calibrator.status` | — | `observe` ; les volets, leur mire, leur enfant, **l'adresse de son lien**, son état, ce qu'il attend : un terminal ou un agent rejoint ainsi l'enfant d'un volet et y joue les commandes du moteur | éditeur |
| `preview.setting.set`, `preview.setting.clear` | (éditeur, existantes) | écrivent dans la source que dit A1.2 E (1), aussitôt (F), et envoient aux enfants (E (2)) | éditeur |

`editeur.md` donne aux commandes de l'éditeur leurs noms, sur cette liste ; celles qui portent ici le préfixe
`preview.` sont celles de son code d'aujourd'hui (accord du 2026-12-03). **Terminal, MCP, UTCP** : les
commandes du moteur s'y jouent dès que l'hôte ouvre son lien (`commandes-L3`) et ses serveurs (lots de
`commandes.md`) ; celles de l'éditeur restent aujourd'hui dans son registre, qu'il n'ouvre pas encore au-dehors
(son `README.md`) ; les ouvrir au terminal, à MCP et à UTCP est la règle n°3 pour tout ce qui entre dans le
moteur : quand et par quel lot, `editeur.md` le dit (accord du 2026-12-03).

#### A1.7 Coûts

- **Fermé** : aucun enfant, aucun fil, aucune allocation, aucune image ; le sous-menu est une table fixe.
- **Ouvert** : chaque mire coûte ce qu'elle coûte jouée seule (son programme, son monde, sa carte), plus
  l'éditeur. **Dessiner un volet n'alloue rien.** Les comptes se lisent **hors de la boucle de l'éditeur**, au
  plus une fois par image de l'enfant, par abonnement à un événement de l'enfant (PIL-12) ou par requête, au
  choix d'`editeur.md`, avec son essai d'allocation ; aucune lecture en pause ni au repos. L'image reçue : aux
  temps 1 et 2, un fichier décodé sur un fil à part, une fois par image neuve ; au temps 5, la surface
  partagée, sans copie par le processeur. Un rechargement (A1.2 E (3)) part une fois par geste, jamais par
  valeur. La cadence de l'éditeur baisse pendant que des mires jouent : son compteur le montre, c'est voulu.
- **Mémoire** : bornée par `test_scenes.batch.max` programmes ; chaque mire réserve la sienne (§6).
- **Fichiers** : aux temps 1 et 2, l'image d'essai s'écrit à un chemin fixe par volet, sous un dossier propre
  à l'éditeur, hors du dépôt, remplacé à chaque image et vidé à la fermeture du volet et de l'éditeur ; à partir
  de `mires-L3`, sous `test_scenes.output_dir` (DEC-131).

#### A1.8 Défauts évités

| # | S'applique ? | Réponse | Vérification |
|---|:---:|---------|--------------|
| D1 | oui | l'éditeur ne tient que des numéros de volets et d'enfants, aucun objet partagé avec le monde d'une mire | relecture |
| D2 | oui | chaque mire tourne dans son programme, sur ses workers ; l'éditeur ne l'attend jamais | `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| D3 | oui | aucune attente de l'éditeur sur un enfant : les lectures, les images et les relances arrivent hors de sa boucle | `the_editor_never_waits_on_a_child` (`calibreur-apercu`, temps 1) |
| D4 | oui | dessiner un volet n'alloue rien ; la lecture des comptes se fait hors de la boucle de l'éditeur, au plus une fois par image de l'enfant (A1.7) ; ouvrir et fermer allouent | `showing_a_test_image_allocates_nothing_per_image` (`calibreur-apercu`, temps 1) ; la lecture des comptes : essai demandé à `editeur.md` (et au temps 3 du lot) |
| D5 | non | sans objet : aucune réflexion à l'exécution dans le calibreur | — |
| D6 | oui | un rechargement d'enfant ne compile rien dans l'éditeur ; dans l'enfant, C-3 reste jugé par Juger (§3.4.5) | §3.4.5 |
| D7 | non | sans objet : le calibreur ne rend rien lui-même | — |
| D8 | oui | aucune ressource de la carte partagée à la main avant la surface de T-EDI-1 | relecture |
| D9 | oui | aucun script : tout est commande | `every_row_of_the_debug_menu_plays_a_command` |
| D10 | oui | changer un réglage ne recompile rien ; la mire se recharge sans relancer l'éditeur | `dragging_a_setting_relaunches_once_with_the_last_value` |
| D11 | oui | un programme par mire : un plantage ne coûte qu'une mire | `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| D12 | oui | les mires gardent leur partie loin de l'origine ; le calibreur n'ajoute aucune coordonnée | §3.4.5 |
| D13 | oui | aucun fichier lu sur la boucle de l'éditeur : l'image d'essai se décode sur un fil à part | `the_editor_never_waits_on_a_child` (l'image décodée pendant une image de l'éditeur plus longue que sa période) |
| D14 | oui | le calibreur ne dépend que des commandes de `test_scenes` et du lien, jamais des crates d'une mire | carte des crates |
| D15 | oui | les mires qui chronomètrent ne se jouent jamais dans un volet (R5) | `a_timed_test_scene_never_opens_in_a_pane` |
| D16 | oui | fermé, rien ne tourne ; une mire en pause ne demande aucune image à l'éditeur ; aucun enfant ne survit à l'éditeur | `the_calibrator_closed_leaves_nothing_running`, `no_child_outlives_the_editor` |

#### A1.9 Techniques et état de l'art

T-EDI-1 (un programme à part, image par surface partagée), T-EDI-3 (toute action est une commande), T-PIL-1
(un registre, trois surfaces), T-REG-1 (un registre de réglages, lu sans coût) : appliquées. Ce qu'on a regardé
le 2026-12-03 :

| Où | Ce qui s'y fait | Ce qu'on en prend |
|----|-----------------|-------------------|
| l'éditeur étudié (son source, lu le 2026-12-03) | un sous-menu « Débogage » dans Outils, groupes débogage et essais ; une fenêtre de réglages sans Appliquer ; un seul jeu de variables de réglage par processus | la place du menu et l'écriture aussitôt (DEC-277, DEC-275) ; on fait mieux sur le dernier point : un programme par mire (A1.10) |
| Unity, « Rendering Debugger » ([docs.unity3d.com](https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/Rendering-Debugger.html)) | une fenêtre (Window › Analysis) de réglages de débogage du rendu, réservée aux builds de développement, qui agit quand une valeur change | une valeur se voit quand elle change ; l'outil n'entre pas dans un jeu livré (DEC-101, R8) |
| Godot, menu « Debug » en tête de barre ([docs.godotengine.org](https://docs.godotengine.org/en/4.0/tutorials/scripting/debug/overview_of_debugging_tools.html)) | des cases de débogage qui valent pour le jeu lancé depuis l'éditeur | regardé, non retenu (A1.11) |
| le guide d'Apple sur la barre de menus ([developer.apple.com](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)) | un menu propre à l'application se range entre Présentation et Fenêtre ; une ligne qui ne peut pas agir se grise plutôt que de disparaître | la ligne grisée (B) |

#### A1.10 Mieux que l'éditeur étudié, et C-10, C-11

| Ce qui est mieux | Mesure qui le montre |
|------------------|----------------------|
| **Plusieurs mires côte à côte, chacune dans son programme** : un plantage ne coûte qu'une mire ; et, parce que chacune a son registre, deux valeurs d'un même réglage pourront se comparer côte à côte, même un réglage de tout le processus (le nombre de workers, l'appareil), ce que l'éditeur étudié ne peut pas dans un même processus (un seul jeu de variables). Viser une seule mire depuis la fenêtre Réglages n'est pas dans cet amendement : une possibilité pour plus tard | `a_second_test_scene_opens_beside_the_first`, `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| **Chaque geste est une commande** que le terminal, MCP et UTCP jouent aussi ; les menus de l'éditeur étudié n'ont aucun appel par nom depuis l'extérieur (`docs/specs/000-etudes/009-editeur/etude-reference.md` §16) | parité des surfaces (T-PIL-3) sur les commandes du moteur d'A1.6 |
| **Tout réglage du moteur se voit en marche**, même un réglage lu au démarrage (la mire se recharge, une fois par geste) ; l'éditeur étudié dit seulement qu'il faut redémarrer | `a_setting_changed_with_a_scene_open_reaches_it_once`, `dragging_a_setting_relaunches_once_with_the_last_value` |
| **Le défaut volontaire se montre à côté de la bonne image** | `show_with_a_mutant_shows_the_defect_and_never_judges` |

**C-10 et C-11** : le calibreur ne rend rien et ne change aucun temps d'image du moteur ; il rend visibles, en
direct, l'effet d'un réglage sur la cadence (les comptes, puis la cadence chronométrée en plein écran) et sur
l'image (les mires de §3.7), donc aide à trouver les valeurs qui servent les deux. C-10 et C-11 restent
mesurés aux bancs `cmp-*`.

#### A1.11 Alternatives rejetées

| Alternative | Pourquoi non |
|-------------|--------------|
| un panneau de réglages propre au calibreur, avec la liste des réglages de chaque mire | rejeté par le mainteneur : la fenêtre Réglages existe ; une seconde écriture des mêmes lignes est un doublon (DEC-265) ; une liste à la main vieillit à chaque réglage neuf |
| les mires dans le processus de l'éditeur, chacune sur sa piste | moins de mémoire et pas de surface partagée ; mais un plantage d'une mire ferme l'éditeur (D11), et toutes partagent le même registre : jamais deux valeurs d'un réglage global côte à côte ; et l'éditeur devrait porter la façade du moteur |
| un menu « Débogage » en tête de barre (Godot, Xcode) | s'écarte de la référence de DEC-277 sans raison qui le demande ; la barre garde l'ordre du web |
| garder Appliquer, ou n'appliquer aussitôt que si une mire est ouverte | DEC-275 prend l'éditeur étudié pour référence du comportement des fenêtres, et il écrit aussitôt ; une fenêtre qui se conduit de deux façons surprend ; avec Appliquer, un curseur tiré ne se voit pas dans une mire |
| ne suivre en direct que les réglages qui admettent la séance | contraire à la demande confirmée (« tous les reglages du moteurs en temps reel ») ; la règle de A1.2 E les couvre tous, sauf ceux de compilation |
| relancer le programme de la mire à chaque changement | une relance par pas de curseur (DEC-080) ; le lien porte la valeur en direct, et un rechargement part une fois par geste |
| des pas d'annulation pour les réglages | contraire à la classe `control` (`commandes.md` §3.4) ; Annuler de la fenêtre, le retour par ligne et la copie gardée d'un fichier suffisent |
| écrire des mires propres à l'éditeur (sa vue dessinée par le processeur) pour avoir tout de suite quelque chose qui joue | ce serait faux : la mire jugerait le dessin de l'éditeur, pas le moteur ; la mire de l'éditeur est `editor-cadence` (§3.11) |
| montrer l'image d'essai rendue dans le processus de l'éditeur (lier `t3dd_gpu`) | une seconde façon de jouer une mire, à côté du programme à part de D, sans son isolement (D11) ; l'exemple que `gpu-L3` écrit sait déjà la produire, lancé à part |

