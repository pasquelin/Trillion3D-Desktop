# mires — 3.14 Le calibreur de mires dans l'éditeur (partie 1/2)
Index : [mires](001-mires-sommaire-et-validation.md) · suite : [008](008-mires-calibreur-commandes-couts-et-verifications.md)

### 3.14 Le calibreur de mires dans l'éditeur

**D'où il vient.** Le mainteneur l'a demandé le 2026-12-03, dans ses mots : « je veux voir les mire dans
un menu debug de l'editeur pour les jouer une sorte de qualibrateur. en gros pouvoir ouvrir une ou plusieur
mires dans l'editeur et comme on peut tout parametrer sans exceptions on pourra faire des ajustement en
temps réel ». Il a confirmé le même jour : « l'editeur doit pouvoir modifier tous les reglages du moteurs
en temps reel ». Il a validé le calibreur par le questionnaire du 2026-12-12 (DEC-315). Deux précisions
tiennent depuis : **le calibreur n'écrit aucun réglage neuf** (la règle n°4 est déjà tenue) ; les réglages se
changent **dans la fenêtre Réglages qui existe** (`crates/t3dd_editor/src/config.rs`,
`crates/t3dd_editor/src/engine_settings.rs`, qui lisent le vrai registre `t3dd_settings`).

**Pourquoi dans cette spec.** Cette spec possède les mires, leur mode « regarder » (`test_scenes.show`,
§3.8) et le panneau des mires de l'éditeur (§9, « Dans l'éditeur ») : le calibreur en est la forme. La
présentation ne possède que la fenêtre et ce qu'elle montre à l'écran. **Le code du calibreur dans
l'éditeur** (fichiers, noms des commandes `editor.calibrator.*`, ordre de ses temps) est tenu par la spec
de l'éditeur ([editeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md),
pas 7, et [018](../../P3-rendu-3d-editeur-et-personnages/009-editeur/018-editeur-calibreur-et-document-de-scene.md)).
Cette spec tient ce que le calibreur promet et la part moteur qu'il emploie.

**L'éditeur reste** (décision du mainteneur du 2026-12-03, questionnaire du 2026-12-03, dans ses mots :
« on le jete pas on a travailler dessus et il est en review logiquement on a remplacé l'etat apercu par
l'editeur directement et sont design, fini le moteur et place les mires apres (au plus vite) du moins la
base du moteur, on fera les modules ensuite step by step »). L'ancien aperçu est devenu l'éditeur du
moteur, `crates/t3dd_editor`. Les temps 3 et 4 du calibreur existent donc sans condition.

#### 3.14.1 En mots de tous les jours

- Dans la barre de menus du système, le menu **Outils** a un sous-menu **Débogage**. Il liste chaque mire
  du moteur, rangée par famille, puis l'image d'essai de la carte graphique. Une mire que le moteur ne sait
  pas encore jouer est grisée, et dit ce qu'elle attend.
- Un clic ouvre la mire dans un onglet **Calibreur**, au centre de l'éditeur. Un second clic ouvre une
  seconde mire **à côté** de la première ; jusqu'à quatre côte à côte. Chacune peut partir dans sa propre
  fenêtre. La même mire peut s'ouvrir deux fois.
- Chaque mire tourne **dans son propre petit programme du moteur**, lancé par l'éditeur. Si elle plante,
  l'éditeur reste ouvert et le volet le dit. Si l'éditeur s'arrête ou plante, ses mires s'arrêtent avec lui.
- **Tout réglage du moteur se change depuis la fenêtre Réglages, et les mires ouvertes le suivent en
  direct** : la valeur part à la mire pendant que vous tirez le curseur. Un réglage qui demande un
  rechargement (une ressource, le monde, un module, le programme) s'applique au curseur relâché, en
  rechargeant juste ce qu'il faut dans la mire. Seule exception : un réglage de **compilation** demande un
  nouveau build ; la fenêtre le dit.
- La fenêtre Réglages applique chaque valeur **dès qu'elle change**. **Annuler** remet tout comme à
  l'ouverture de la fenêtre. **OK** garde.
- Chaque volet a un bouton **Réglages qu'elle juge**. Il ouvre la fenêtre Réglages à la page des systèmes
  que la mire juge. Détails donne aussi le lien vers les réglages de la mire elle-même. Aucune liste de
  réglages n'est écrite à la main.
- Fermé, le calibreur ne coûte rien : aucun programme, aucun fil, aucune image.
- **L'image d'essai n'est pas une mire** : elle ne juge rien (§13.1).

#### 3.14.2 Les décisions, et pourquoi

| # | Décision | Pourquoi |
|---|----------|----------|
| A | **Le menu : un sous-menu `Outils › Débogage`**, lu par `editor.calibrator.menu.get`. Ses lignes, dans l'ordre : « Calibreur de mires » (ouvre l'onglet) ; une règle ; un titre par famille du §3.2 (`optimisation`, `motion`, `ghosting`…), et sous lui une ligne par mire du catalogue ; un titre « Images d'essai », et sous lui une ligne par backend que le binaire tient (« Image d'essai — référence », « Image d'essai — Metal »…) ; une règle ; « Fermer toutes les mires ». Un seul niveau de sous-menu, comme les menus de l'éditeur web. Les titres de famille sont des lignes inertes. La ligne « Débogage » du menu Outils est un **écart voulu au web**, écrit dans la table du web de l'essai de `crates/t3dd_editor/src/sysmenu.rs` | **DEC-277** : l'éditeur de l'app de référence range ses outils de débogage et d'essai dans un sous-menu « Débogage » de son menu Outils, en deux groupes (débogage, essais). Constat lu dans son source le 2026-12-03 et recopié ici. Les mots du mainteneur (« un menu debug ») s'y lisent. La barre de menus garde l'ordre du web. Un menu « Débogage » en tête de barre (Godot, Xcode) s'écarterait de la référence de DEC-277 sans raison |
| B | **Une ligne grisée dit pourquoi.** Une mire que le moteur ne sait pas encore jouer, ou que cet hôte n'a pas (module `test_scenes` non pris, backend absent), reste dans la liste, grisée. Sa raison s'écrit **dans les mots de la ligne** (« idle-core — attend mires-L1a ») : la bibliothèque des menus de l'éditeur, `muda` 0.21.2, n'offre aucune bulle sur une ligne de menu (vérifié dans sa source le 2026-12-14). La raison se lit aussi dans la liste de l'onglet Calibreur et dans `editor.calibrator.menu.get`. Une ligne grisée ne s'ouvre pas depuis le menu ; dans la liste de l'onglet, la choisir place un **volet vide qui décrit la mire**, sans lancer de programme | la règle de l'éditeur web : « une ligne sans effet sur cet onglet est grisée en disant pourquoi » (charte de l'interface web, §7.1, relevée dans [028](../../P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md)) ; le guide d'Apple : une ligne qui ne peut pas agir se grise plutôt que de disparaître ; le volet vide qui décrit rend le temps 0 utile et essayable |
| C | **Où la mire s'ouvre : un onglet de document « Calibreur »**, au centre, parmi les documents. Il se partage en volets : un, deux côte à côte, deux l'un sur l'autre, trois, quatre (« jusqu'à quatre volets », comme la vue de scène du web). Une mire ouverte va dans le volet libre suivant ; l'onglet passe à la disposition qui la loge. Au-delà de quatre, ou à la demande, une mire part dans **une fenêtre du système** à elle, avec l'en-tête de l'éditeur, et revient par « Ramener dans un volet » (`editor.calibrator.view.move`). **Les mires qui chronomètrent** (`cadence-under-load`, `latency`, la part chronométrée d'`idle-host`) ne s'ouvrent jamais dans un volet : toujours dans la fenêtre de leur propre programme, en plein écran sans bord, à la définition et à la cadence lues de l'écran (R5, §3.6) ; le volet dit « jouée dans sa fenêtre » | un document au centre est la place d'un sujet qu'on regarde (DEC-081) ; plusieurs volets d'un même onglet donnent « côte à côte » sans glisser d'onglets ; la fenêtre du système à part est la logique d'une application de bureau (DEC-275) ; R5 interdit de chronométrer dans une petite fenêtre partagée |
| D | **Chaque mire ouverte tourne dans son propre programme du moteur**, enfant de l'éditeur : l'hôte `t3dd-test-scenes` en mode regarder (`--show <mire>`, §3.8) pour une mire ; l'exemple `p2-image-d-essai` pour l'image d'essai. L'éditeur le lance, **le pilote en direct par le lien du moteur** (`t3dd_link`) quand l'enfant en ouvre un (l'hôte `t3dd-test-scenes`), et l'arrête à la fermeture du volet. L'exemple `p2-image-d-essai` fait une image et s'arrête : il n'est que relancé. **Un enfant s'arrête seul quand son lien avec l'éditeur se ferme**, que l'éditeur ait fermé le volet, se soit arrêté ou ait planté (le système ferme le lien d'un processus mort) : **aucun enfant ne survit à l'éditeur**. L'exemple, sans lien, finit seul à la fin de son image. À partir de P3b, l'image d'une mire revient à l'éditeur par la surface partagée entre processus de T-EDI-1 ; avant, seule l'image d'essai s'affiche, par le fichier PNG que l'exemple écrit, décodé hors de la boucle de l'éditeur | **D11** : un plantage ne coûte qu'une mire, jamais l'éditeur (la règle de `test_scenes.batch.run`, §3.8, et de T-EDI-1 pour le jeu) ; **chaque mire a son propre registre de réglages**, ce qui permet de comparer deux valeurs côte à côte ; l'éditeur n'a pas à porter la façade du moteur pour jouer une mire. **DEC-131, D16** : rien ne reste sur la machine après l'éditeur |
| E | **Tout réglage du moteur se change en direct depuis l'éditeur.** La règle a trois parts. **(1) Où la fenêtre écrit** : chaque valeur va dans la source la plus forte que le réglage admet ([reglages](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md) §3.4), dans cet ordre : la **séance** (`setting.set`) ; sinon le **fichier de l'utilisateur** (`setting.user.set`) ; sinon le **fichier du projet** (`setting.project.set`). Écrire un fichier passe par la commande `persist` du registre, sa copie d'avant gardée. Tout réglage déclaré se change ainsi, sauf un réglage de **compilation** (`build`, reglages §3.10), que seul un nouveau build change, ce que la ligne dit. Les valeurs posées « pour cette scène » vont à la scène de l'éditeur, pas aux mires. **(2) Comment la valeur atteint chaque mire** : une valeur de séance part à chaque enfant vivant par `setting.set` (ou `setting.clear`), à chaque changement, même pendant qu'un curseur bouge (une commande du lien, sans relance) ; une valeur écrite dans un fichier atteint l'enfant par `setting.file.reload {path}`, une fois le fichier écrit (fin du geste, `setting.user_save_delay_ms`) ; à l'ouverture d'une mire, l'éditeur passe à l'enfant ses entrées de séance (`--set nom=valeur`, reglages §3.12), et l'enfant lit lui-même les fichiers de l'utilisateur et du projet. **(3) Quand la mire la prend**, selon la prise d'effet déclarée (reglages §3.10) : `next_boundary` à la prochaine frontière de l'enfant ; `reload(module)` par `module.disable` puis `module.enable` sur l'enfant ; `reload(scène)` en rejouant `test_scenes.show` ; `reload(hôte)` ou `reload(ressource)` en relançant l'enfant avec les valeurs du moment. **Un rechargement ne part jamais à chaque valeur** : tant que la valeur bouge, l'éditeur attend ; il recharge une fois, avec la dernière valeur, quand elle ne bouge plus ou quand le rechargement en cours a fini. L'image d'essai suit de même, par une relance de l'exemple, tout réglage d'un domaine qu'elle déclare (`gpu`), une fois la valeur arrêtée. Un réglage que l'enfant ne connaît pas lui est refusé par `setting.unknown` : rien ne casse | la demande : « l'editeur doit pouvoir modifier tous les reglages du moteurs en temps reel » ; un réglage n'a qu'une source de vérité, le registre, et un seul chemin d'écriture, ses commandes (DEC-072) ; aucun réglage neuf ; une relance par pas de curseur serait un défaut de performance (DEC-080) |
| F | **La fenêtre Réglages applique chaque valeur dès qu'elle change, toujours**, qu'une mire soit ouverte ou non. Le bouton Appliquer disparaît. Le pied garde **Annuler**, qui rejoue pour chaque ligne changée depuis l'ouverture la valeur d'avant, dans la même source (ou l'en retire si elle n'y était pas), et la renvoie aux mires selon E ; et **OK**, qui garde et ferme. Le bouton de fin de ligne rend toujours le défaut | **DEC-275** prend l'éditeur de l'app de référence pour référence du comportement des fenêtres, le web ne donnant que l'apparence ; cet éditeur écrit chaque valeur de sa fenêtre de réglages dès qu'elle change, sans Appliquer (constat lu dans son source le 2026-12-03) ; DEC-277 ; une même fenêtre ne se conduit pas de deux façons. Le pied garde l'apparence du web moins un bouton : un **écart voulu au web**, inscrit comme tel. Lot : `calibreur-temps-0b` (§14) |
| G | **Le lien entre une mire et ses réglages : le champ `concerns` du contrat** (§3.2), la liste des **domaines** de réglages des systèmes que la mire juge (le premier mot du nom d'un réglage : `task`, `frame`, `ecs`, `gpu`, `present`, `window`, puis ceux du rendu). Elle reprend en domaines la colonne « Se code contre elle » (§3.5, §3.7) : `ordonnanceur` s'y écrit `task`. Le bouton « Réglages qu'elle juge » ouvre la fenêtre Réglages à la page du premier de ces domaines (la fenêtre range ses sections par premier mot du nom, `config.rs`, `config::domain_page`) ; Détails donne un lien par domaine, plus le lien vers `test_scenes`. Les réglages viennent du registre, jamais d'une liste | « sans liste écrite à la main » ; un domaine que le registre ne déclare pas est refusé par l'essai `every_concerned_domain_is_one_the_registry_declares` |
| H | **Ce que montre un volet** : l'image de la mire (quand elle en a une) ou ses **comptes en direct** (une mire de la famille de l'optimisation n'a pas d'image : `idle-core` et `scale-core` montrent les pas joués et endormis, les réveils, les tâches lancées, les lignes reçues, les allocations, en chiffres et en courbe sur la durée du volet) ; ses deux phrases au pied ; une barre : Pause, Reprendre, Un pas (`frame.pause`, `frame.resume`, `frame.step` de l'enfant), Recommencer (`test_scenes.show` rejoué), **Montrer le défaut** (la mire jouée avec un de ses mutants, pour voir la mauvaise image à côté de la bonne), **Juger** (l'enfant joue `test_scenes.run` avec ses réglages du moment ; le verdict et ses chiffres s'affichent ; une partie rouge montre ses images fautives jusqu'à leur effacement, §3.10), Réglages qu'elle juge, Détacher, Fermer | les comptes sont lus, jamais jugés, en mode regarder : **R1 tient** (seul Juger rend un verdict, par la commande qui le fait déjà) ; le panneau des mires garde ainsi le dernier verdict, ses chiffres et ses images fautives |
| I | **Rien ne se défait par l'historique d'édition** : `setting.set` est de classe `control` ([commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) §3.4 : aucun pas). Les voies de retour sont celles qui existent : Annuler de la fenêtre (F), le bouton de fin de ligne, `setting.clear` au terminal, la copie gardée d'un fichier (`backup.restore`). Commande-Z dans la fenêtre Réglages ne change pas de sens | une règle écrite passe avant une habitude ; mêler des réglages à l'historique d'un document ferait défaire un changement de scène par un réglage, et l'inverse |
| J | **Combien à la fois** : au plus `test_scenes.batch.max` mires jouées ensemble (réglage existant, défaut 5). Une série et le calibreur se comptent ensemble. Le défaut 5 se remesure à `mires-L3`, avec la mémoire d'un enfant (§3.14.7). Au-delà, refus nommé `test_scenes.too_many_shown`, qui dit le réglage à changer | aucun réglage neuf ; c'est le même sens (combien de programmes de mire la machine porte à la fois) |

#### 3.14.3 Ce que le mainteneur voit, et quand

| Temps | Ce que la personne voit | Où | Ce qu'il attend | État au 2026-12-19 |
|-------|-------------------------|----|-----------------|--------------------|
| **0** | le sous-menu `Outils › Débogage` avec toutes les mires du catalogue, **toutes grisées**, chacune avec ce qu'elle attend ; l'onglet Calibreur et ses dispositions ; choisir une mire dans la liste de l'onglet place un **volet vide qui la décrit** (ses deux phrases, sa famille, ce qu'elle mesure, quand elle arrivera) ; Détails décrit la mire choisie. **Rien ne joue** : l'éditeur lit une table d'exemple tirée des §3.5 et §3.7 (`crates/t3dd_editor/src/sample_data.rs`, DEC-266) | l'éditeur | la validation du calibreur (DEC-315) ; les trois composants (`crates/t3dd_controls/src/widgets/panes.rs`, `image_pane.rs`, `count_curve.rs`) | **fait** (lot `calibreur-apercu`) |
| **0b** | la fenêtre Réglages qui applique aussitôt (décision F) | l'éditeur | le temps 0 ; avant le temps 3 | **à faire** : `calibreur-temps-0b` |
| **1** | **l'image d'essai du moteur**, rendue par le backend de référence, dans un volet. Cette image est fixe et peu de réglages en changent le dessin : ce temps montre surtout que le chemin marche, du menu à l'image du moteur ; **ce n'est pas une mire**. Les ensembles de réglages `gpu.*`, `input.*`, `link.*` entrent dans la fenêtre (§3.14.4). Changer un réglage `gpu.*` relance l'exemple, une fois la valeur arrêtée | l'éditeur, qui lance `p2-image-d-essai` et lit le PNG qu'il écrit (`crates/t3dd_editor/src/child.rs`) | `gpu-L3` (fusionné) ; l'option `--set` de l'exemple (exigence E-GPU-3, fichier 009) | **en partie** : l'image s'affiche ; elle ne suit pas encore les réglages (le volet dit « ne suit pas encore les réglages ») |
| **2** | la même image **rendue par la carte (Metal)**, dans un volet à côté de la référence : deux backends comparés d'un regard | l'éditeur | `metal-L1` (fusionné) | **fait** |
| **2b** | la fenêtre du système d'une vue détachée | l'éditeur | le temps 2 | **à faire** (spec de l'éditeur, point 10 de 018) |
| **3** | **les premières vraies mires** : `idle-core` et `scale-core`, leurs comptes en direct ; elles suivent les réglages `task.*`, `frame.*`, `ecs.*` (changer le nombre de workers, la cadence de la simulation, et voir que le repos reste à zéro) ; Juger rend leur verdict | **au terminal** (`t3dd-test-scenes --show idle-core`, lectures par `test_scenes.readings`) ; **et dans l'éditeur** | `mires-L1a`, puis `mires-L3` ; le lien du moteur (`commandes-L3`, fusionné) ; `calibreur-temps-0b` | à faire |
| **4** | les mires de la fenêtre : `idle-host`, `cadence-under-load`, `latency`, chacune dans la fenêtre de son programme, en plein écran pour celles qui chronomètrent ; les réglages `present.*` et `window.*` entrent dans la fenêtre Réglages | l'hôte `t3dd-test-scenes` lancé au terminal, ou depuis l'éditeur, qui ne fait que lancer et piloter | `mires-L5` ; `mires-L6` ; `mires-L7` | à faire |
| **5** | les mires d'image (§3.7) dans des volets, leur image renvoyée par la surface partagée ; les réglages du rendu dans la fenêtre | l'éditeur, avec sa vue 3D sur le rendu du moteur | P3 (le rendu et les lots de mire que ses specs nomment, R7) ; P3b (la surface partagée de T-EDI-1) | à faire |

#### 3.14.4 Les ensembles de réglages de la fenêtre Réglages

**La règle** : la fenêtre inscrit **chaque ensemble que déclare une crate ou un module que l'éditeur lie**,
comme le moteur les inscrit au démarrage (`ModuleDefinition::declare`, puis
`ModuleDeclarations::setting_sets`, `crates/t3dd_module/src/declarations.rs`), jamais une liste choisie
crate par crate. L'essai `the_settings_window_shows_every_set_its_modules_declare` la garde.

| Domaine | Déclaré par | Entre dans la fenêtre |
|---------|-------------|-----------------------|
| `setting.*`, `task.*`, la façade (mémoire, fondations, build, commandes), `ecs.*`, le conducteur, le projet, la scène | `t3dd_settings`, `t3dd_tasks`, `t3dd_engine`, `t3dd_ecs`, `t3dd_frame` | déjà dedans |
| `gpu.*` | le module `gpu` (`crates/t3dd_gpu/src/module.rs`) | par la règle, page « Rendu » (tenu par la spec de l'éditeur, L1 et L2) |
| `input.*` | le module `input` (`crates/t3dd_input/src/module.rs`) | par la règle, page « Entrées » |
| `link.*` | `crates/t3dd_link/src/settings.rs` | par la règle, page « MCP » |
| `frame.*` hors du conducteur (publication, historique) | `t3dd_frame` (`PUBLISH_SETS`, `settings/history.rs`) | par la règle |
| `window.*`, `present.*` | `t3dd_platform`, `t3dd_present` | par la règle, à mesure que leurs lots fusionnent |
| `test_scenes.*` | `t3dd_test_scenes` | déclarés par `mires-L1a`, inscrits par `mires-L3` ; dans la fenêtre quand l'éditeur prend le module |
| les domaines du rendu (`render`, `upscale`, `shadow`…) | les specs de P3, P3c, P10 | à leurs lots, par la même règle |

Un réglage absent de la fenêtre se change au terminal, sur l'enfant (`setting.set` par le lien), en
attendant.

#### 3.14.5 Ce que le calibreur ajoute au moteur

Chaque ligne vit dans les fichiers que son lot possède déjà (§14) :

1. **Le contrat (§3.2)** a le champ `concerns: &'static [&'static str]`, les domaines de réglages des
   systèmes que la mire juge. Écrit par `mires-L1a` (`src/contract.rs`). Rendu par `test_scenes.describe` et
   `test_scenes.list` (`mires-L3`).
2. **`test_scenes.show`** (§9) a l'argument `mutant?` : la mire jouée avec son défaut volontaire, pour le
   voir ; jamais de verdict (R1). `mires-L3`.
3. **La requête `test_scenes.readings`** (`observe`) : les comptes de la mire chargée depuis le début du mode
   regarder (ceux du §3.5 que l'hôte tient déjà), sans seuil ni couleur de verdict ; rien n'est compté de plus
   quand personne ne lit. `mires-L3`.
4. **L'hôte `t3dd-test-scenes` accepte `--show <mire>` et `--mutant <nom>`** : il ouvre la mire en mode
   regarder au démarrage, sans fenêtre (`mires-L3`) ou dans sa fenêtre (`mires-L5`). **Lancé par un éditeur, il
   s'arrête seul quand le lien de celui-ci se ferme** (`mires-L3`). À partir de P3b, il remet son image à
   l'éditeur par la surface partagée de T-EDI-1 (exigence E-EDI-2, fichier 009).
5. **`test_scenes.batch.max`** : sa description dit « mires jouées en même temps, en série comme dans le
   calibreur » ; son nom, son défaut et ses bornes ne changent pas. Écrit par `mires-L1a` (`src/settings.rs`).

```rust
pub struct TestScene {
    // … the fields of §3.2 …
    pub concerns: &'static [&'static str], // setting domains of the judged systems, e.g. ["task", "frame", "ecs"]
}
pub struct Readings { pub since_show: SimDuration, pub values: Vec<ReadValue> } // read, never judged (R1)
```
