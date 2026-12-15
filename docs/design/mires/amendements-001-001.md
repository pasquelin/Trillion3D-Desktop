# mires — amendements 1
Index : [mires.md](../mires.md)

## 15. Amendements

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
- La fenêtre Réglages applique chaque valeur **dès qu'elle change**, toujours, comme l'éditeur d'Unreal ;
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
| A | **Le menu : un sous-menu `Outils › Débogage`**, commande `preview.calibrator.menu` (éditeur, sous le préfixe que portent aujourd'hui ses commandes ; `editeur.md` leur donne leurs noms). Ses lignes, dans l'ordre : « Calibreur de mires » (ouvre l'onglet vide) ; une règle ; un titre par famille du §3.2 (`optimisation`, `motion`, `ghosting`…), sous lui une ligne par mire du catalogue ; un titre « Images d'essai », sous lui « Image d'essai — référence » et « Image d'essai — Metal » (et une ligne par backend que le binaire tient) ; une règle ; « Fermer toutes les mires ». Un seul niveau de sous-menu, comme les menus de l'éditeur web (`trillion3d-interface.md` §7.1). Les titres de famille sont des lignes inertes, comme ceux du menu Acteur de l'éditeur. La ligne « Débogage » du menu Outils est un **écart voulu au web**, écrit dans la table du web de l'essai de `sysmenu.rs` | **DEC-277** : l'éditeur étudié range ses outils de débogage et d'essai dans un sous-menu « Débogage » de son menu Outils, en deux groupes (débogage, essais) ; lu dans son source le 2026-12-03, reporté en mots propres dans `docs/specs/editeur.md` §17.11. Les mots du mainteneur (« un menu debug ») s'y lisent. La barre de menus garde l'ordre du web, sans menu de plus. Un menu « Débogage » en tête de barre (Godot, Xcode) s'écarterait de la référence de DEC-277 sans raison qui le demande |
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
| **2** | la même image **rendue par la carte (Metal)**, dans un volet à côté de la référence : deux backends comparés d'un regard | l'éditeur | la fusion de `metal-L1`, qui précède `exemple-L1` (`P2-lots.md`) |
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
| **Chaque geste est une commande** que le terminal, MCP et UTCP jouent aussi ; les menus de l'éditeur étudié n'ont aucun appel par nom depuis l'extérieur (`docs/specs/editeur.md` §16) | parité des surfaces (T-PIL-3) sur les commandes du moteur d'A1.6 |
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

#### A1.12 Les lots

**Ordre et place dans le plan.** Rien ne part avant l'accord du mainteneur sur cet amendement. Aucun de ces
travaux ne prend la place d'un lot du chemin de la première fenêtre (DEC-258). Côté éditeur, **un seul lot,
`calibreur-apercu` (le nom que lui donne le plan), en temps successifs**, par l'agent de l'éditeur, sur sa branche,
après ses suites en cours (DEC-266) et dans l'ordre du plan (la base du moteur d'abord, puis les mires dans
l'éditeur : `P2-lots.md`, « L'éditeur ») : il est le seul à posséder ses fichiers. Ses chemins sont ceux de
l'éditeur aujourd'hui (`examples/p2-apercu`) ; si `editeur.md` lui donne une autre place, ils la suivent. Côté
moteur, des lignes de plus dans `mires-L1a` et `mires-L3`, dans leurs fichiers. Le reste est demandé à
`editeur.md`. *(Accord du 2026-12-03.)*

**Composants (DEC-265, DEC-267).** Le calibreur n'emploie que ceux de `widgets/` : bouton, barre d'outils,
onglets, état vide, poignée de partage, liste. Il lui en manque trois, **demandés à l'agent des composants
avant le temps 0** : la **division d'un onglet en un à quatre volets** (les dispositions de A1.2 C), le **volet
qui montre une image reçue**, la **courbe d'un compte sur la durée** (H). `calibrator.rs` ne dessine rien
lui-même (`no_file_outside_the_components_draws_anything_itself`).

| Lot, temps | Contenu | Fichiers | Attend | Essais nommés, et la faute que chacun voit |
|------------|---------|----------|--------|---------------------------------------------|
| `calibreur-apercu`, temps 0 | le sous-menu, l'onglet Calibreur et ses dispositions, les volets vides qui décrivent, Détails d'une mire ; une table d'exemple tirée des §3.5 et §3.7 ; les mots en quinze langues ; la ligne « Débogage » du menu Outils dans la table du web de l'essai de `sysmenu.rs`, marquée écart voulu au web ; la fenêtre Réglages qui applique aussitôt (F) | `examples/p2-apercu/src/{shell.rs,sysmenu.rs,calibrator.rs (neuf),sample_data.rs,labels.rs,command.rs,documents.rs,panels.rs,config.rs}` | l'accord du mainteneur ; les trois composants ; une place (DEC-266) | `the_debug_menu_lists_every_test_scene_of_the_catalogue_by_family` (une mire absente, ou sous une autre famille) ; `a_test_scene_not_yet_playable_is_greyed_and_says_what_it_waits_for` (ligne active, ou sans raison) ; `a_greyed_test_scene_chosen_in_the_list_places_a_pane_that_describes_it` (un programme lancé, ou rien de placé) ; `a_second_test_scene_opens_beside_the_first` (la seconde remplace la première) ; `a_fifth_test_scene_opens_in_a_window_of_its_own` (un cinquième volet, ou un refus) ; `a_timed_test_scene_never_opens_in_a_pane` (`cadence-under-load` mise dans un volet) ; `the_settings_link_of_a_test_scene_opens_the_window_on_its_domains` (page fausse) ; `every_row_of_the_debug_menu_plays_a_command` (une ligne qui agit hors du registre) ; `the_settings_window_applies_each_value_at_once_and_cancel_puts_back_the_values_from_before` (une valeur qui attend, ou Annuler qui ne rend pas tout) ; `the_calibrator_closed_leaves_nothing_running` (un minuteur, un fil ou une image demandée au repos) ; l'essai existant `each_menu_lists_the_rows_of_the_editor_of_the_style` (la ligne « Débogage » absente de sa table, ou non marquée) ; et `no_file_outside_the_components_draws_anything_itself` (DEC-265) |
| `calibreur-apercu`, temps 1 | l'enfant `p2-image-d-essai` lancé, relancé une fois par geste, arrêté ; son PNG décodé hors de la boucle et montré ; les ensembles inscrits par la règle de A1.4 ; l'écriture de chaque réglage dans la source que dit A1.2 E (1), les fichiers par les commandes `persist` du registre | les mêmes, plus `examples/p2-apercu/src/{child.rs (neuf),engine_settings.rs}`, `examples/p2-apercu/Cargo.toml` | le temps 0 ; la fusion de `gpu-L3` ; l'éditeur qui reprend `develop` | `the_test_image_shown_is_the_file_the_example_wrote` (une ligne décalée, une couleur permutée) ; `a_setting_changed_with_a_scene_open_reaches_it_once` (la mire ne le reçoit pas, ou deux fois) ; `dragging_a_setting_relaunches_once_with_the_last_value` (une relance par pas du curseur, ou une valeur d'avant) ; `every_setting_but_a_build_one_is_written_by_the_window` (un réglage qui n'admet ni la séance ni l'utilisateur, laissé sans écriture) ; `cancel_in_the_settings_window_puts_back_what_the_open_scenes_ran_with` (Annuler ne rend qu'à l'éditeur) ; `the_settings_window_shows_every_set_its_modules_declare` (un ensemble de `gpu`, d'`input` ou de `link` oublié) ; `closing_the_test_image_removes_its_file` (fichier laissé) ; `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` (l'éditeur s'arrête, ou le volet reste muet) ; `no_child_outlives_the_editor` (un enfant encore vivant après l'arrêt forcé de l'éditeur) ; `the_editor_never_waits_on_a_child` (une image de l'éditeur plus longue que sa période pendant une relance ou un décodage) ; `showing_a_test_image_allocates_nothing_per_image` (une allocation par image de l'éditeur avec un volet ouvert) |
| `calibreur-apercu`, temps 2 | une ligne par backend que le binaire tient ; la référence et Metal côte à côte | les mêmes | le temps 1 ; `metal-L1` | `the_reference_and_metal_test_images_open_side_by_side` (deux fois le même backend) ; `a_backend_absent_greys_its_row_with_the_reason` (ligne active sans backend) |
| `calibreur-apercu`, temps 3 et 4 (l'éditeur reste : A1.13 tranchée le 2026-12-03) | temps 3 : la liste lue par `test_scenes.list` au lieu de la table d'exemple, les enfants `t3dd-test-scenes --show` pilotés par le lien, les comptes en direct (lecture hors de la boucle), Pause, Un pas, Recommencer, Montrer le défaut, Juger, les envois de réglages de A1.2 E (2) et (3) ; temps 4 : les mires de la fenêtre lancées dans la fenêtre de leur programme | les mêmes | temps 3 : le temps 2, `mires-L3`, le second temps de `commandes-L3` ; temps 4 : `mires-L5`, puis `mires-L6`, `mires-L7` | `the_counts_of_a_scene_follow_a_setting_at_its_next_boundary` (un compte qui ne bouge pas) ; `reading_the_counts_allocates_nothing_in_the_editor_loop` (une allocation, ou une lecture sur la boucle) ; `a_module_setting_reloads_the_module_not_the_program` (une relance du programme pour un `reload(module)`) ; `a_window_test_scene_opens_in_the_window_of_its_program` (dans un volet) |
| ajouts à `mires-L1a` | le champ `concerns` ; la description élargie de `test_scenes.batch.max` | `crates/t3dd_test_scenes/src/{contract.rs,settings.rs}` (déjà à lui) | ce design validé | `every_scene_names_what_it_concerns` (une mire sans domaine) |
| ajouts à `mires-L3` | `mutant?` de `show`, `test_scenes.readings`, `--show` et `--mutant` de l'hôte, l'arrêt quand le lien de l'éditeur se ferme | `crates/t3dd_test_scenes/src/{commands/**,bin/t3dd-test-scenes.rs}`, `tests/module.rs` (déjà à lui) | comme `mires-L3` | `every_concerned_domain_is_one_the_registry_declares` (un domaine que le registre ignore) ; `show_with_a_mutant_shows_the_defect_and_never_judges` (verdict en mode regarder, ou mutant ignoré) ; `readings_cost_nothing_when_nobody_reads` (un compte tenu ou une allocation sans lecteur) ; `a_setting_set_on_a_showing_host_reaches_the_scene_at_its_boundary` (monde construit sur une copie figée) ; `show_from_the_command_line_opens_the_named_scene` (`--show` ignoré) ; `a_shown_scene_stops_when_its_link_closes` (l'hôte qui joue encore après la fermeture du lien de l'éditeur) |
| le calibreur de l'éditeur, temps 5 (les mires d'image dans des volets, par la surface partagée) | demandé à `editeur.md`, ci-dessous | nommés par `editeur.md` | P3b | nommés par `editeur.md` |

#### A1.13 La question qui restait au mainteneur, tranchée le 2026-12-03

Tout le reste est tranché par les règles écrites (DEC-275, DEC-277, DEC-265, DEC-131) et la demande. La seule
question de cet amendement était : **garder l'aperçu de l'éditeur jusqu'au vrai éditeur (P3b), ou le retirer
comme prévu à la première fenêtre (`exemple-L1`, DEC-259) ?** Elle est **tranchée** par la décision du
mainteneur du 2026-12-03 (accord du 2026-12-03, ci-dessous) : l'aperçu n'est plus jetable, il devient l'éditeur
du moteur et reste ; `exemple-L1` ne le retire plus. **Les temps 3 et 4 du lot `calibreur-apercu` existent**,
sans condition. Les deux réponses offertes et leurs coûts, qui supposaient un aperçu retiré ou remplacé en P3b,
sont retirés. Cet amendement n'a plus de question ouverte ; il attend toujours la validation du mainteneur
(capacité neuve).

#### A1.14 Ce qui n'est pas vérifié

- que `p2-image-d-essai` accepte `--set` et un chemin de sortie : l'exemple n'est pas encore écrit (R10 de
  `gpu-L3`) ; demandé à `gpu.md` (§15), à relire à sa fusion ;
- que l'éditeur peut inscrire les ensembles d'un module par sa seule déclaration, sans faire tourner le module ;
- que l'éditeur peut écrire les fichiers de l'utilisateur et du projet par les commandes `persist` du registre
  (sa fenêtre écrit aujourd'hui dans le registre en mémoire, sans fichier, lu dans `engine_settings.rs`) : c'est
  le travail du temps 1 ;
- que la bibliothèque des menus de l'éditeur (`muda`) montre une bulle sur une ligne de la barre de menus du
  système ; sinon la raison se lit dans l'onglet seulement ;
- qu'aucun composant de courbe ou de volets n'existe déjà sous un autre nom dans `widgets/` ;
- le coût en mémoire d'un enfant `t3dd-test-scenes` : à mesurer à `mires-L3`.

### Demandes aux autres designs

Ce design ne modifie aucun autre design. Ce qu'il leur demande, à trancher par un amendement de chacun
(aucune demande ne retire une promesse, DEC-264) :

| Design | Demande |
|--------|---------|
| `ecs.md` | **les statistiques de nœud** (§3.9, tableau des nœuds, ligne « statistiques de nœud (lignes vues, blocs sautés) », en `WorkerLocal<u64>`), aujourd'hui sans commande, sans lot et absentes de `WorldStatus` : (1) les définir, par système et par pas : exécutions, blocs lus, blocs sautés sur leur marque, lignes lues, lignes écrites (marquées) ; (2) les rendre lisibles depuis un essai d'une autre crate (une lecture du monde par système) et par commande (`system.list` ou une commande à part) ; (3) sans coût quand personne ne les lit, aucune allocation ; (4) nommer le lot qui les livre (proposition : `ecs-L8`, qui porte déjà `system.list` et `world.status`). `mires-L1b` en dépend |
| `frame.md` | le compte des lignes publiées vers le rendu par pas, lisible depuis un essai d'une autre crate et dans `frame.status` (seulement si `mires-L1a` trouve que les voies de publication ne se lisent pas) ; confirmer que `lockstep` rend la sortie fonction pure du numéro d'image pour une mire ; que `bench/scene-immobile-cpu` joue le monde d'`idle-core`, en gardant ses cas S1 à S4 |
| `gpu.md` | des comptes de travail par portée et par image (soumissions, groupes, sommets, arguments indirects relus, octets copiés), lisibles comme `gpu.timing.get` ; que `bench/scene-immobile-gpu` joue le monde d'`idle-host`, en gardant ses cas ; le nombre de soumissions par file et le nombre de réveils du fil de veille (`t3dd-gpu-watch-<n>`), lisibles comme `gpu.queue.list`, pour `idle-host` en comptes (`mires-L5`, §13.3) ; nommer le lot qui les livre |
| `presentation.md` | (1) un **crochet d'essai** de marque `test` qui retarde de k images la lecture de la caméra (`test_scenes.mutant.latency_hold_images`), pour le défaut volontaire de `latency` ; (2) la lecture des marqueurs depuis un module du même processus, sans passer par une commande ; (3) que `bench/pacing` joue le monde de `cadence-under-load` sans charge, en gardant ses cas de C-6 ; (4) avec le plan : `presentation-L2` ne fusionne qu'avec `idle-host` vert, et les lots qui touchent le rythme ou la présentation après `presentation-L3` avec `cadence-under-load` verte ; (5) le nombre de réveils du fil de présentation, dans `present.status`, pour `idle-host` en comptes (`mires-L5`, §13.3), et nommer le lot qui le livre. Le plein écran est déjà servi par `window.set` (`mode`) : rien à demander |
| `render-graph.md` (P2, à écrire) | les comptes par passe ; couper et rallumer une passe par commande (l'isolement), sans compiler de pipeline (C-3) |
| `shaders-et-pipelines.md` (P2, à écrire) | un noyau de calcul de durée réglée, de marque `development`, pour la charge GPU de `cadence-under-load` après P3 |
| `renderer.md`, `upscaling.md` (P3, à écrire) | le **mode de référence** (échelle 1, N échantillons, aucune histoire, aucun cache, déterministe) ; chaque passe qui garde une histoire **déclare** ses images d'histoire, ses images pour suivre un mobile et ses images d'oubli ; le recensement d'une image ; nommer `motion-reprojection`, `fine-detail-flicker`, `object-detail`, `scale-render` et leurs lots ; la partie loin de l'origine en image (D12) dans le premier lot de mire d'image |
| `eclairage.md` (P3) | le banc de calibration de T-RND-28 prend FLIP dans `t3dd_test_scenes::measure` (un seul endroit) ; nommer `direct-light` et son lot |
| `niveaux-de-rendu.md` (P3) | les niveaux nommés listables par commande ; aucune mire ne se joue en `auto` |
| `interface-de-jeu.md` (P3b) | écrire deux courtes lignes de texte sur l'image d'un hôte de développement qui n'est pas l'éditeur, pour les deux phrases d'une mire en mode regarder |
| `editeur.md` | le panneau des mires (§9, « Dans l'éditeur ») : **le calibreur de l'amendement 1** (validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315)) ; la part éditeur de ses temps 0 à 4 (lot `calibreur-apercu`, ses commandes `preview.*` d'aujourd'hui et ses fichiers), à reprendre sous les noms et à la place que `editeur.md` donne à l'éditeur (accord du 2026-12-03) ; et, pour le temps 5 et la forme définitive : le sous-menu `Outils › Débogage`, l'onglet Calibreur et ses volets, un programme par mire, son image renvoyée par la surface partagée de T-EDI-1, aucun programme de mire qui survive à l'éditeur, la règle de A1.2 E (tout réglage du moteur changé en direct depuis la fenêtre Réglages, qui écrit aussitôt), la lecture des comptes hors de la boucle de l'éditeur (abonnement ou requête) et son essai d'allocation, d'où viennent les lignes du sous-menu sans programme lancé quand le calibreur est fermé, ses commandes et ses lots ; `editor-cadence` en plein écran et son lot ; que `bench/editeur-au-repos` et `bench/editeur-vue-3d` jouent le monde d'`editor-cadence` |
| `gpu.md` (amendement 1) | que l'exemple `p2-image-d-essai` accepte `--set nom=valeur` (`reglages.md` §3.12) et le chemin de son fichier de sortie, pour qu'une image d'essai ouverte dans le calibreur suive les réglages de la carte ; à relire à la fusion de `gpu-L3`, qui écrit l'exemple |
| `ombres.md`, `lumiere-indirecte.md`, `ciel-et-atmosphere.md`, `image-finale.md` (P3c) | nommer leurs mires du §3.7 et leurs lots ; `image-finale.md` : sa mesure de stabilité (O-18) se range dans `measure` |
| `peau-et-yeux.md`, `cheveux-et-tissu.md` (P3d) | nommer les mires des personnages (peau, yeux, cheveux, tissu) et leurs lots, sur ce contrat |
| `assets.md`, `io-et-streaming.md` (P4), `monde.md` (P6) | nommer `object-detail` (fabrication des niveaux) et `world-detail` ; compter les cellules voulues non arrivées ; pour la bascule, la recommandation d'une seule règle d'erreur projetée (Q-3 de l'étude), que la mire départage ; EX-13 de l'étude (construction de chaque niveau à partir des objets d'origine, clé par contenu) |
| `particules.md` (P6b), `terrain.md`, `vegetation.md` (P6c) | nommer les mires des particules, de l'eau, du terrain et de la végétation, et leurs lots, sur ce contrat |
| designs de P10 | nommer leurs mires (`texture-detail`, et les mires de P3c qu'ils étendent) |
| `core.md` | une clé du manifeste qui borne la marque d'un module (`development` ou `test` au plus) : `test_scenes`, et les crates de mires des familles, ne doivent jamais pouvoir être `all` |
| `workspace.md` | (1) l'étape nommée `mires` de `tools/check.sh`, jouée par la CI aux portes sur ses backends logiciels, et la commande `dev.*` derrière elle (proposée : `dev.test_scenes.check`) ; dire quel lot écrit la commande dans `xtask` et les lignes de `tools/check.sh` et de `.github/workflows/ci.yml` (proposé : `mires-L3`) ; (2) admettre dans `dev.crate_graph.check` qu'une crate de couche 5 de marque `development` dépende de `bench-runner` ; (3) à peser : les essais par mutation automatique (`cargo-mutants`, §8) comme contrôle de la force des essais du moteur, programme lancé à part |
| le plan (`P1-lots.md`, `P2-lots.md`, `ETAT.md`) | inscrire `mires-L1a`, `mires-L1b`, `mires-L2`, `mires-L3`, `mires-L4` dans `P1-lots.md` (la place de l'optimisation du moteur déjà écrit, DEC-285 (1)), et `mires-L5`, `mires-L6`, `mires-L7` dans `P2-lots.md`, dans l'ordre de DEC-266 et de DEC-285 (1) ; l'ordre de `presentation-L2` après `mires-L5` (ligne de `presentation.md` ci-dessus) |

**L'amendement de vocabulaire** (§13.1), demandé à `gpu.md`, à `presentation.md` et au plan. Lignes lues au
commit `7f9f744f` (d'autres agents modifient en ce moment `gpu.md` et `presentation.md` : les numéros sont à
relire à l'amendement). Remplacer « mire » par « image d'essai » (et « sa mire » par « son image
d'essai ») :

- `gpu.md` : lignes 2856, 5822, 6641, 6723, 6729 et 6730 ; dans les amendements déjà validés (lignes
  7334 et 7344), rien n'est réécrit : l'amendement ajoute une ligne qui dit que « mire » s'y lit « image
  d'essai » ;
- `presentation.md` : lignes 3606, 3610 (« l'image de la mire » : « l'image d'essai »), 3872, 3875 (« la
  mire en bande panoramique » : « l'image d'essai en bande panoramique »), 4835, 4840 et 4879 ; et, pour
  le blanc de papier, lignes 80 et 2057 : « mire » devient « image de réglage » ; dans l'amendement déjà
  validé (ligne 5615), rien n'est réécrit : l'amendement ajoute une ligne qui dit que « mire » s'y lit
  « image d'essai » ;
- `docs/plan/P2-lots.md` : lignes 37, 41, 43 (« `exemple-L1` (la fenêtre qui montre l'image d'essai) »)
  et 45 ; la ligne 49 d'alors, compte rendu de l'aperçu, a été retirée du plan le 2026-12-03 (décision du
  mainteneur, accord du 2026-12-03 ci-dessous) : rien n'y reste à remplacer ;
- `docs/plan/ETAT.md` : les entrées neuves suivent le même mot ; les entrées passées et `decisions.md`
  restent telles quelles (ce sont des comptes rendus).

### Accord du 2026-12-03 — l'aperçu devient l'éditeur (décision du mainteneur, questionnaire du 2026-12-03)

> Écrit par l'architecte pour accorder ce design (en brouillon) à une décision du mainteneur ; aucun bloc
> « Validation » n'est touché. La décision, dans ses mots : « on le jete pas on a travailler dessus et il est
> en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont design, fini le moteur et
> place les mires apres (au plus vite) du moins la base du moteur, on fera les modules ensuite step by step »,
> puis « et vire les spec de l'apercu vu qu'on a remplacé l'apercu directement par l'interface editor ». Elle
> est écrite au plan (`P2-lots.md`, « L'éditeur » ; `P3b-premier-editeur.md`, « L'éditeur existe déjà » ;
> `plan-action.md` ; `ETAT.md`, entrée du 2026-12-03).

**Ce qui change.** `examples/p2-apercu` n'est plus un aperçu jetable, jamais fusionné et retiré à `exemple-L1` :
c'est l'éditeur du moteur, qui reçoit son design `editeur.md` et se fusionne par lots relus. Ce design en tire :

1. **§0, §1, §2 (`EX-15`), §3.11** : l'éditeur n'a pas de mire écrite ici parce que sa mire est
   `editor-cadence`, demandée à `editeur.md`, et non plus parce qu'il serait retiré ; le rejet de `EX-15`
   « pour l'aperçu provisoire » part (il ne tenait qu'à ce retrait) ; sa chute de cadence en plein écran reste
   un défaut ouvert de l'éditeur ; `editor-cadence` garde sa forme (la vue 3D qui tourne) et sa place (P3b, lot
   nommé par `editeur.md`).
2. **§9, « Dans l'éditeur »** : l'éditeur existe ; « il n'existe pas avant P3b » part ; ses temps 0 à 4 du
   calibreur vivent dans l'éditeur tel qu'il est.
3. **Amendement 1** : A1.13 est **tranchée** (l'éditeur reste ; les temps 3 et 4 existent, sans condition) ; la
   ligne « fin de l'aperçu » d'A1.3 part ; les temps 3 et 4 se jouent dans l'éditeur ; « l'aperçu » se lit
   « l'éditeur » dans A1.1 à A1.14 ; les commandes `preview.*` sont celles du code de l'éditeur aujourd'hui,
   `editeur.md` leur donne leurs noms ; ce que l'éditeur ouvre au terminal, à MCP et à UTCP n'est plus « dit, pas
   promis » : c'est la règle n°3, à tenir par `editeur.md` ; le point non vérifié « l'ordre réel d'`exemple-L1`
   et de `mires-L3` » part (il ne servait que la question tranchée) ; la demande à `editeur.md` reprend la part
   éditeur des temps 0 à 4.
4. **Rien d'autre n'est retiré** (DEC-264) : les mires, leurs lots, leurs essais, le temps 5 et ses
   dépendances (la surface partagée, P3b), les composants demandés et l'attente de la validation du mainteneur
   sur l'amendement 1 restent tels quels.

---

