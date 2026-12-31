# editeur-reglages — 3. Architecture … 3.11 Table des chemins (DEC-142, DEC-148)
Index : [001-editeur-reglages-sommaire-et-validation.md](001-editeur-reglages-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Ce qui existe, vérifié dans le code (tête `e018a112` de `apercu/relecture`)

| Point | Ce que fait le code aujourd'hui | Où |
|-------|----------------------------------|----|
| **Le registre** | une **copie privée** : `EngineSettings::open` construit son propre `SettingsRegistry` à l'ouverture de l'éditeur (`SettingsBuilder::new(&[], HostKind::Editor, HostProfile::Development)`), y inscrit à la main une liste d'ensembles, puis le gèle | `engine_settings.rs` l. 45 à 106 |
| **Les ensembles montrés** | ceux de `t3dd_settings` (`setting.*`, `setting.user.*`), de l'ordonnanceur (`task.*`), de la façade (`memory.*`, la fondation : `engine.*`, `id.*`, `journal.*`, `module.*`, `name.*` ; la compilation : `math.*`, `profiling.*`, `reflect.*` ; les commandes : `command.*`, `confirmation.*`, `event.*`, `gesture.*`, `history.*`, `job.*`, `persist.*`, `script.*`, `session.*`), du monde (`ecs.*`), du conducteur (`frame.*`, tous ses ensembles, `t3dd_frame::SETTING_SETS` et `FAMILY_KEYS`, depuis `f427d54b`), du projet (`project.*`) et de la scène (`scene.*`) : plus de 300 réglages (l'essai le vérifie) | `engine_settings.rs` l. 48 à 91, essai l. 266 |
| **Ce qui manque**, faute d'inscription | (corrigé par la décision intégrée 1, point 10 : ce qui suit était vrai à `e018a112`) depuis E2, l'éditeur inscrit `gpu.*`, `input.*`, `window.*`, `link.*`, `present.*`, `mcp.*`, `editor.*` et `controls.*` ; seuls restent dehors les ensembles de l'outil `t3dd_project`, que nul hôte ne lie (`LEFT_OUT`), et tout module à venir | `engine_settings.rs` à `f11b11537` |
| **Les fichiers** | **aucun n'est lu** : ni `settings/project.toml`, ni les plateformes, ni les profils, ni le fichier personnel, ni la ligne de commande ; aucun fait de la machine n'est donné au registre (pas d'`add_facts`) : un défaut qui suit la machine y est calculé sans elle | `engine_settings.rs` l. 47, 93 |
| **L'effet d'une valeur** | **aucun** : rien dans l'éditeur ne lit ces valeurs (seules la fenêtre et ses deux commandes les touchent) ; le moteur ne tourne pas dans l'éditeur | recherche de `settings.` hors de `config.rs` et `engine_settings.rs` |
| **Où elle écrit** | dans la **séance** de la copie privée, sinon dans sa source « utilisateur » si la séance est refusée (essai à blanc à l'ouverture, `writable`) ; **rien n'est enregistré** : tout est perdu à la fermeture | `engine_settings.rs` l. 208 à 259 |
| **Ce qu'elle ne peut pas changer** | un réglage qui n'admet ni la séance ni l'utilisateur (projet seul, ou compilation) est grisé, avec la bulle « Seuls les fichiers du projet fixent ce réglage » — **fausse pour un réglage de compilation**, qu'aucun fichier ne fixe | `config.rs` l. 851 à 855, l. 552 ; `labels.rs` l. 2139 |
| **Les commandes** | `preview.setting.set {name, value}` (la valeur en mots, un choix par son rang) et `preview.setting.clear {name}` ; `preview.settings.open`, `.close` ; aucune commande `setting.*` du moteur n'est dans le registre de l'éditeur | `command.rs` l. 1245 à 1380 |
| **Appliquer** | la fenêtre attend **Appliquer** ou **OK** (Annuler oublie) : `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.2 F le change en « aussitôt » au lot `calibreur` temps 0 | `config.rs` l. 1 à 6, l. 1539 à 1560 |
| **Le bouton de fin de ligne** | rend le défaut (`preview.setting.clear`) | `config.rs` |
| **« Projet / Cette scène »** | deux boutons en tête des pages « Qualité » et « Monde » ; le choix est une **valeur d'exemple** (`settings.scope`) : il **n'oriente aucune écriture**, alors que sa bulle promet « Écrit dans les paramètres du projet » | `config.rs` l. 40, 887 à 890, 1608 à 1616 ; `labels.rs` l. 2136 |
| **Les pages** | quinze pages écrites à la main (`PAGES`), chacune avec la liste des **premiers mots** des réglages qu'elle range ; un domaine que nulle page ne nomme va à la page « Débogage » ; une section par domaine | `config.rs` l. 63 à 84, 781 à 881 |
| **Le titre d'une ligne** | le **nom technique** (`history.max_steps`) ; l'aide est la phrase anglaise de la déclaration | `config.rs` l. 857 à 863 |
| **Les contrôles** | interrupteur (booléen), liste (choix), champ de nombre (entier, décimal, bornes du schéma), champ de texte (un texte, ou un entier de 64 bits dont les bornes dépassent 2^53 : lu comme nombre ou comme texte, écrit en entier, sans perdre un chiffre) ; une liste, une cadence, une couleur ou une valeur facultative ont chacune leur champ (§3.5, demande 369) | `config.rs` l. 810 à 850 |
| **La recherche** | une sous-chaîne du nom, en minuscules ; ni l'aide, ni l'unité, ni un filtre | `config.rs` l. 919 à 927 |
| **La provenance** | seulement « modifié » (une source autre que le défaut gagne) ; ni la source, ni ce qui masque, ni l'attente d'un rechargement, ni une limite | `engine_settings.rs` l. 148 à 154 |
| **Plateformes, niveaux, scène, versions d'avant, export** | rien | — |
| **Les lignes d'exemple** | 59 lignes de `sample_data.rs` (langue, thème, audio, compilateur…), plus les groupes du rendu, en mémoire, écrites par les mêmes commandes : elles restent jusqu'à ce que leur réglage existe (DEC-266) | `sample_data.rs` |
| **Ce qui est bien et se garde** | la fenêtre est une fenêtre du système (DEC-275) ; tout y est composant (DEC-265) ; elle n'alloue qu'à l'ouverture, au changement de recherche et de page, jamais pour dessiner | `config.rs` l. 14 à 16 |

**Ce qui existe dans le moteur et que la fenêtre n'emploie pas encore** : les cinquante commandes `setting.*`
(`crates/t3dd_settings/src/commands/set.rs`), dont l'enregistrement dans le projet (`setting.project.set`,
`setting.save {to: project}`), dans le fichier personnel (`setting.user.set`, `setting.save {to: user}`,
écrit `setting.user_save_delay_ms` après le dernier changement), la provenance (`setting.source.list`),
l'attente (`setting.pending.list`), les plateformes et profils (`setting.platform.*`, `setting.profile.*`),
l'export et la comparaison ; la version d'avant de chaque fichier écrit (`backup.list`, `backup.restore`,
`crates/t3dd_command`) ; et la façade qui démarre un hôte complet, lit les fichiers et sert ces commandes
(`t3dd_engine::start`, utilisée par `examples/p1-settings-host`).

### 3.2 La fenêtre, client de l'hôte du moteur

```text
 fil de la fenêtre (boucle winit)            fil de l'hôte (boucle de service sans piste)
 ┌──────────────────────────────┐   appel    ┌──────────────────────────────────────────┐
 │ fenêtre Réglages             │──────────▶ │ registre de commandes de l'hôte           │
 │  lignes faites à l'ouverture │ setting.*  │  setting.* ▸ tâche de réglages (S1)        │
 │  une valeur en vol par ligne │            │  fichiers écrits en tâche de fond,         │
 │  rien par image              │ ◀──────────│   version d'avant gardée (persist)         │
 └──────────────────────────────┘ réponses,  └──────────────────────────────────────────┘
                                   setting.changed (abonnement)
```

- **Un seul registre, celui de l'hôte.** L'éditeur démarre l'hôte du moteur par la façade
  (`t3dd_engine::start`, `HostLaunch { kind: editor, profile: development, arguments: --project <dossier
  ouvert>, sets: les ensembles de l'éditeur }`) : faits de la machine lus une fois, fichiers du projet, des
  plateformes, des profils, fichier Global (source `all_projects`, demande A) et fichier du joueur de ce
  projet lus, ligne de commande, gel, service. La boucle de service
  tourne sur un fil à elle, nommé, l'interface restant sur le fil principal (macOS l'exige) ; le serveur
  qu'attend `serve_without_track` est le pont de l'éditeur, qui rend à la fenêtre le registre de commandes
  et rend la main à l'arrêt de l'éditeur, ce qui arrête l'hôte dans son ordre (fichiers personnels en
  attente écrits dans `engine.stop.user_files_budget_ms`). `EngineSettings` (la copie privée) disparaît.
  **Ce fil est créé par l'éditeur**, avant que l'ordonnanceur de l'hôte n'existe (`serve_without_track`
  fait tourner la boucle de service sur le fil qui l'appelle, `host/serve.rs` l. 53 à 101) : c'est un fil
  dédié **listé** ici, le seul que ce design ajoute (règle 07, « Concurrence ») ; `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` le liste à
  son §5 et l'excepte du critère de son pas 8 (demande accordée, §13.5) ; **demande H à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** : une
  forme de la façade qui ouvre la boucle de service sur un fil dédié de son propre ordonnanceur et rend la
  main à l'appelant ; elle tenue, l'éditeur ne crée plus ce fil.
- **Les ensembles que l'hôte porte** : tout ensemble que déclare une crate ou un module que l'éditeur lie,
  inscrit comme le moteur l'inscrit à son démarrage, jamais une liste choisie crate par crate (la règle de
  `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.4, qui passe à ce lot par la demande D) : `gpu.*`, `input.*`, `link.*`, `mcp.*`,
  `keeper.*` y entrent avec leurs crates ; essai `the_settings_window_shows_every_set_its_modules_declare`
  (L1).
- **La fenêtre n'emploie que des commandes.** Elle appelle `Registry::call` avec une source d'appels à
  elle (origine `Local`, auteur `Person` : la personne devant l'éditeur, qui écrit sans confirmation même
  un réglage marqué `admin`, comme le dit `docs/help/en/settings/settings.md`) ; la réponse revient par la file de
  sortie de cette source, comme pour le serveur du lien, et réveille la boucle de la fenêtre ; elle
  s'abonne aux sujets `setting.changed`, `setting.origin.changed`, `setting.pending.changed`,
  `setting.file.changed` pour suivre ce qu'un agent, un terminal ou une relecture de fichier change
  pendant qu'elle est ouverte. `setting.origin.changed` dit une origine qui change seule, la valeur
  restée (une valeur écrite égale au défaut, un niveau retiré qui la tenait) : `setting.changed` ne
  part pas alors, et la ligne garderait sa marque de niveau d'avant (demande 22). La fenêtre relit la
  ligne par un `setting.get` et oublie la provenance gardée pour l'origine d'avant. Elle laisse
  seulement la ligne qu'un de ses appels a écrite, retirée ou gardée à un niveau : la réponse de
  cet appel tient son état ou la fait relire. Une autre ligne que cet appel déplace (un sélecteur
  de profil écrit) est relue. La version que tient la ligne ne bouge pas : aucune valeur d'un
  autre auteur n'est venue, et ce que la fenêtre garde à la fin d'un geste n'est pas dit changé
  par un autre (essai `the_same_value_applied_again_is_kept_as_written`) ; essais
  `an_origin_moved_alone_by_another_caller_shows_in_the_open_window` et
  `an_origin_moved_alone_reads_the_line_again_unless_the_window_wrote_it`. Le sujet est un choix
  fait en l'absence du mainteneur : sa raison est dans la spec 170 (`170-reglages-api-publique.md`).
- **Une ligne ne dit jamais la source d'un sélecteur pour celle de sa valeur** (demande 91).
  L'événement `setting.changed` porte la source, pas la position entière. Sa marque `told_by_source`
  dit si la source suffit à nommer ce qui donne la valeur (spec 170). Si elle suffit, la fenêtre
  prend la valeur de l'événement. Sinon (profil, plateforme, valeur imposée), elle relit la ligne
  par `setting.get`, même quand la position ne change pas. Essai
  `a_value_of_a_profile_is_never_said_to_be_of_the_source_of_its_selector`.
- **Elle ne lit pas la mémoire du registre.** Pas de référence partagée, donc pas de verrou : ce qu'un
  agent voit par MCP est exactement ce que voit la fenêtre (même commande, même réponse).
- **Ce que l'éditeur passe à l'hôte** : ses propres ensembles (`editor.*`, `controls.look.*`, déclarés aux
  lots E1 et E2 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`) par `HostLaunch::sets`, qui existe pour cela (« les ensembles des crates que la
  façade ne lie pas »). Les modules arrivent par l'hôte des modules (`t3dd_module`,
  `ModuleDeclarations::settings`) quand l'hôte de l'éditeur les porte (§3.6).
- **Un seul hôte par processus** (la façade le garde) : l'éditeur en porte un ; chaque mire du calibreur
  tourne dans son propre programme, avec son propre hôte (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.2 D).
- **Un seul registre de commandes, celui de l'hôte** (demande C, accordée par `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` et portée à
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Les commandes `editor.*` y entrent au pas 3 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (`editeur-lien`), qui ouvre le
  lien de l'hôte : `editor.*` et `setting.*` sont atteints par **le même** lien, au terminal, par MCP et
  par UTCP (parité, C-8, T-PIL-3). Entre L1 et le pas 3, l'éditeur garde son registre pour `editor.*` et
  la fenêtre appelle celui de l'hôte pour `setting.*` : deux registres dans le processus, aucun ouvert au
  dehors, écart déclaré (§13.1) qui se ferme au pas 3.

### 3.3 La valeur changée : aussitôt, puis gardée une fois

Le pied de la fenêtre et « aussitôt » viennent de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.2 F (Annuler rejoue pour chaque ligne
changée depuis l'ouverture la valeur d'avant, dans la même source ; OK garde et ferme). Ce design dit
comment une valeur va de la ligne au fichier sans rien coûter aux images :

| Moment | Ce que la fenêtre envoie | Ce que fait l'hôte |
|--------|--------------------------|--------------------|
| la personne touche la valeur (curseur tiré, flèche, molette, case) | `setting.set {name, value}` : la **séance**, l'effet tout de suite ; **une seule valeur en vol par ligne** : tant que la réponse n'est pas revenue, la fenêtre ne garde que la dernière valeur et l'envoie à la réponse (les valeurs intermédiaires sont remplacées, jamais empilées) | tâche de réglages, au lot de service qui suit ; `unchanged` pour une valeur identique : personne n'est prévenu |
| le geste finit (curseur relâché, saisie validée par Entrée ou en quittant le champ, case cochée, choix fait ; flèches et molette : quand la valeur n'a pas bougé pendant `setting.user_save_delay_ms`) | selon la cible (§3.4) : `setting.save {names: [name], to: all_projects \| project \| user, keep_in_session: false}` (`to: all_projects`, la cible « Global », par la demande A ; `to: user` pour une préférence d'éditeur changée pour ce projet seul) ; « Essai » : rien | le fichier est écrit **une fois**, en tâche de fond, par `persist` : fichier temporaire puis renommage, synchronisé (`persist.sync`), sa version d'avant gardée (`backup.list`) ; la valeur quitte la séance sans changer la valeur effective (`unchanged`) |
| un réglage `reload(…)` | comme ci-dessus ; **aucun rechargement pendant le geste** | la ligne montre la valeur qui tourne et celle qui attend (§3.5) |
| la valeur est refusée (bornes, combinaison, compilation) | — | la réponse `failed` et son code ; la ligne revient à la valeur effective et dit pourquoi, dans sa bulle et au journal |

Pourquoi la séance pendant le geste, et non le fichier : un curseur tiré deux secondes donne des dizaines
de valeurs ; les écrire chacune dans le fichier ferait autant d'écritures, de copies de sauvegarde
(`persist.backups_kept` en serait vidé de ses vraies versions) et de lignes de journal. `setting.save` est
**la commande prévue pour cela** (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9 : « valeurs déplacées de la session vers le fichier
visé ») : aucune fonction neuve dans le moteur.

### 3.4 Où une valeur est gardée : la hiérarchie et la cible

**La hiérarchie choisie par le mainteneur** (« reglage Default > global > projet en hierachie ») :
**Défaut < Global < Projet**, le plus précis l'emporte. Rangée dans l'ordre des sources du registre (avec
la demande A, §13.5), elle donne, du plus faible au plus fort :

```text
 Défaut  <  Global  <  Projet  <  Plateforme  <  Scène  <  Joueur  <  Essai
 (code)     (ce poste,  (settings/   (fichier de    (table      (fichier     (séance,
            tous vos    project.toml, plateforme     [settings]  du joueur)   perdue à la
            projets)    l'équipe)     du projet)     du monde)                fermeture)
```

Défaut, Global, Projet et Essai sont les niveaux que la personne règle depuis la fenêtre ; plateforme,
scène, joueur et niveau de qualité n'apparaissent sur une ligne que quand ils donnent ou masquent sa valeur
(§3.5), et se règlent par leurs lots (L7, L8) ou leurs commandes.

**La cible**, en tête de la fenêtre, à la place des deux boutons d'exemple « Projet / Cette scène », toujours
visible, avec sa bulle :

| Choix affiché | Source | Fichier | Ce que dit la bulle |
|---------------|--------|---------|---------------------|
| **Global** | `all_projects` (demande A) | le fichier Global de la personne, hors de tout projet, sur ce poste (`setting.all_projects_file`) | « Pour vous, dans tous vos projets, sur ce poste ; jamais dans un projet ni dans un jeu livré. » |
| **Ce projet** | projet, pour un réglage du moteur ou d'un module | `settings/project.toml` du projet (fait s'il manque) | « Pour toute l'équipe : écrit dans le projet, versionné avec lui. » |
| **Ce projet** | joueur, pour une préférence de l'éditeur (`editor.*`, `controls.look.*`) | le fichier du joueur de ce projet, hors du projet (`setting.dev_user_dir`, un par projet) | « Pour ce projet, chez vous seulement : une préférence d'éditeur n'entre jamais dans le projet versionné. » |
| **Essai** | séance | aucun | « Pour essayer : perdu à la fermeture de l'éditeur. » |
| **Cette scène** (pages qui portent des réglages d'un monde, et une scène ouverte ; L7) | scène | la table `[settings]` du document de scène, enregistrée avec lui | « Pour ce monde seulement ; annulable, enregistré avec la scène. » |

- **La cible par défaut** (réglage `editor.settings.save_target`, `auto`) suit les choix du mainteneur
  (questionnaire du 2026-12-03) : un réglage du moteur ou d'un module va « **Dans ce projet** » ; une
  préférence de l'éditeur (thème, langue, disposition, raccourcis) va « **En global** ». La personne peut
  changer de cible ; le choix est écrit en séance (`setting.set editor.settings.save_target`) et la fenêtre
  le retire à sa fermeture (`setting.clear`) : rouverte, elle repart de `auto`.
- **Une préférence d'éditeur changée pour un projet** (« un projet peut en changer une pour lui ») va dans
  le fichier du joueur de ce projet, hors du projet : elle bat Global pour ce projet seul et ne part jamais
  dans git, comme le veulent T-EDI-6 (« la disposition, les raccourcis et les échelles par écran sont des
  réglages de l'utilisateur ou du poste, jamais du projet versionné ») et DEC-145 ; la macro refuse déjà la
  source projet à la famille `editor.*` (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.20).
- **Une cible que le réglage n'admet pas** (un réglage de projet seul et « Global », un réglage
  `simulation` et « Global », §3.4bis) : la ligne le dit dans sa bulle et son contrôle propose la source
  admise la plus proche du choix, jamais une autre en silence. Un réglage de **compilation** se lit, son
  contrôle inactif, avec sa raison (« fixé au build : se change par la configuration du build,
  `project.build_setting.set` »).
- **Avant d'écrire, un essai à blanc** : à la première valeur d'un geste, la fenêtre appelle la commande
  de la cible en essai à blanc (`dry_run`). Si un niveau plus fort masquerait la valeur (`setting.masked`),
  la ligne le dit **avant** que la personne ne cherche pourquoi rien ne change : écrire en Global sous une
  valeur du projet donne « Le projet fixe 8 : votre valeur globale ne s'appliquera pas ici — Écrire pour
  ce projet » ; écrire pour le projet sous une valeur du joueur donne « Caché par la valeur du joueur (12)
  — La retirer ». Pendant le geste, l'effet se voit quand même (la séance est la plus forte) ; à la fin du
  geste, la valeur gardée reste masquée, comme annoncé. Une valeur **emportée par un autre réglage**
  (un plancher, un plafond) se dit autrement : voir `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`, ligne 17.
- **Revenir en un clic au niveau du dessus** (le bouton de fin de ligne, `ResetButton`, absent quand la
  valeur est le défaut) : il retire la valeur **du niveau qui la donne** (`setting.clear` pour l'essai,
  `setting.project.clear`, `setting.all_projects.clear`, `setting.user.clear`), et la valeur du niveau plus
  général reparaît ; sa bulle dit laquelle avant le clic (« Revenir au global : 12 », « Revenir au défaut :
  4 », lu dans `would_return` de la provenance). Une valeur de plateforme, de scène ou de niveau de qualité
  se retire par le menu de la ligne (« Retirer de… »), qui nomme le fichier touché.
- **Monter d'un niveau** : le menu de la ligne offre « Mettre dans le projet » pour une valeur globale ou
  d'essai, et « Mettre en global » pour une valeur d'essai : la valeur passe au niveau choisi et quitte
  l'autre (une valeur d'essai : `setting.save` vers le niveau choisi, une écriture ; une valeur globale vers
  le projet : `setting.project.set` puis `setting.all_projects.clear`, deux fichiers écrits, chacun sa
  version d'avant).
- **Un réglage marqué `admin`** (il décide de ce qu'un agent peut faire, ou d'où viennent les fichiers) :
  un cadenas et sa bulle ; la personne l'écrit sans confirmation, comme le prévoit le moteur.

### 3.4bis Global et la couche du joueur : deux choses différentes

Le registre a déjà une source « utilisateur » (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.4, rang 5) : **la couche du joueur**. Global
n'est pas elle, et ne peut pas l'être.

**Son nom.** « Global » est le mot affiché, celui du mainteneur. Dans le code, les commandes, les fichiers
et les essais, la source s'appelle **`all_projects`** (`Source::AllProjects`, `setting.all_projects.set`,
`setting.save {to: all_projects}`, `@source:all_projects`, le réglage `setting.all_projects_file`, le
fichier `<dossier de configuration>/t3dd/all-projects.toml`) : `global` nomme déjà une **portée** du même
registre (`scope = global`, `x-t3dd-scope`, « un réglage global ne peut pas venir d'une scène »,
`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.4), et un schéma qui porterait `"x-t3dd-scope": "global"` et `"x-t3dd-sources":
["global", …]` dirait deux choses sous un mot. Dans ce design, « Global » (majuscule) nomme la source ;
« portée globale » nomme la portée.

| | Global (`all_projects`, neuf, demande A) | La couche du joueur (existe) |
|---|---------------------------|------------------------------|
| **qui la remplit** | l'auteur, dans l'éditeur ou l'outil | le joueur, dans le menu du jeu ; dans l'éditeur, ce qu'un joueur aurait choisi, et les préférences d'éditeur changées pour un projet |
| **sa place** | **sous** le projet : le projet l'emporte (le choix du mainteneur) | **au-dessus** du projet, de la plateforme et de la scène : le choix du joueur bat celui de l'auteur, pour ce que l'auteur lui laisse (`writer = player`, DEC-108) |
| **où elle vit** | un fichier Global, hors de tout projet, sur le poste : `<dossier de configuration>/t3dd/all-projects.toml` (TOML de l'auteur, commentaires gardés, une clé par ligne) | dans un jeu livré : `<studio>/<jeu>/settings.json` ; dans l'éditeur : `<dossier de configuration>/t3dd/projects/<projet>/settings.json` (JSON, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11) |
| **dans un jeu livré** | **n'existe pas** : jamais lu, jamais cuit dans la table du jeu (lecture derrière `setting.author_files`, comme les fichiers de l'auteur) | la seule source qu'un jeu livré lit et écrit comme texte |
| **ce qu'elle admet** | un réglage qui admet le projet, et les préférences de l'éditeur ; **jamais** un réglage `simulation` (deux auteurs d'une même partie en réseau verraient deux mondes différents) | les réglages `writer = player`, et `editor.*` dans un hôte de développement |
| **pourquoi pas l'autre** | mettre Global dans la couche du joueur le placerait au-dessus du projet, contre la hiérarchie choisie ; et les choix d'un auteur pour tous ses projets se mêleraient à ceux d'un joueur d'un seul jeu | — |

**Ce que Global ne doit jamais faire** : changer en silence ce que fait le projet. Une valeur globale d'un
réglage du moteur vaut sur ce poste seulement : un coéquipier qui ouvre le projet ne l'a pas, et le jeu
livré non plus. D'où : la marque « Global » sur la ligne (§3.5) ; le filtre `@source:all_projects` (L5) ;
« Mettre dans le projet » d'un clic ; et une demande à `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7, demande F, §13.5) : la
préparation d'un jeu livré liste les réglages dont la valeur, dans l'éditeur de cette personne, vient de
Global, puisque le jeu ne les aura pas. Pour les préférences de l'éditeur, Global est exactement ce qu'on
veut : un thème, une langue, des raccourcis qui vous suivent dans tous vos projets.

### 3.5 Chaque ligne est lisible et dit d'où vient sa valeur

**Une ligne, de gauche à droite** (le choix du mainteneur : « des reglages lissible avec une description
..... en utilisant les components de forms »), faite du composant `SettingLine` qui existe (nom en tête,
contrôle, bouton de fin de ligne, phrase qui explique sous le nom, sur toute la largeur) :

| Partie | Ce qu'elle montre | D'où |
|--------|-------------------|------|
| le **nom** | le titre court du réglage, traduit dans la langue de l'éditeur ; à défaut de traduction, le titre anglais du code ; à défaut de titre, le nom technique (signalé par la couverture) | demande B (titre dans le schéma) ; demande G (traductions, §13.5) |
| la **description** | une phrase, sous le nom, toujours visible (pas seulement en bulle) ; le nom technique en petit après elle (sous une ligne qui a un titre ; une ligne sans titre le porte dans sa tête), copiable par « Copier le nom » du menu de la ligne, dans le presse-papiers du système, pour le terminal (décision intégrée 5) | la documentation de la déclaration, traduite de même |
| la **marque de niveau** | Défaut · Global · Projet, et quand ils donnent la valeur : Plateforme « nom » · Scène · Joueur · Essai · Niveau « nom » ; la marque « modifié » d'aujourd'hui devient cette marque | `position` de `setting.list` et `setting.get` |
| le **contrôle** | un composant de formulaire existant, choisi par le type et l'indice d'affichage : interrupteur (booléen), **un curseur et le champ de son nombre** (`SliderField` : un décimal aux deux bornes finies, ou `display = slider` ; glissé sur son pas, compté depuis zéro et tiré de sa plage, §9 ; tapé exactement dans le champ, qui écrit l'unité), liste (choix), champ de nombre (entier, décimal) **avec son unité**, champ de texte, couleur, vecteur ; jamais un champ dessiné par la fenêtre (DEC-265, garde des composants). **L'unité d'une valeur glissée** s'écrit par le champ de la paire, non par la lecture du curseur (décision de l'agent qui conduit, décision intégrée 5) : la personne voit toujours l'unité ; un curseur d'exemple seul, sans saisie, n'en porte pas | le schéma |
| le **contrôle d'une valeur composée** (demande 369) | `ValueField`, un seul composant, choisi par la forme du schéma. Une **liste** (`ListField`) : un champ par ligne, trois boutons pour monter, descendre et retirer, un bouton « Ajouter » ; un nombre fixe de lignes n'a pas de bouton. Une **liste de choix connus** (`CheckList`) : une case par choix, l'ordre de la valeur gardé. Une **cadence** : un nombre entier ou une fraction (`24000/1001`), l'unité Hz au bout. Une **couleur** (`display = color`) : la pastille et son sélecteur ; une lumière linéaire de plus de 1 a aussi un champ d'intensité. Une **valeur facultative** : une case « Aucune » avant son champ ; un choix ou un interrupteur facultatif a « Aucune » pour premier choix. Une liste ou des cases sont sous les mots de la ligne, sur sa largeur | le schéma |
| les **bornes** et le **refus** | les bornes sont écrites en petit sous le contrôle (« 1 à 16 », « 1 à 8 valeurs ») ; une borne qui est seulement celle du stockage n'est pas écrite. Une valeur composée que l'hôte refuserait le dit sous la ligne avant d'être écrite, par l'essai à blanc | le schéma ; `dry_run` |
| **aucun réglage lu seulement** | un essai refuse tout réglage dont la fenêtre n'a pas le champ (`no_setting_a_command_changes_is_only_read_by_the_window`). Une liste qui donne des droits garde ses protections : le cadenas, les niveaux admis, la confirmation de l'hôte | le schéma |
| le **retour d'un niveau** | le bouton de fin de ligne (§3.4) : « Revenir au global : 12 » | `would_return` de la provenance |

**Ce qui manque aux composants** (lu : `widgets/number.rs`, `widgets/slider.rs`, `widgets/setting.rs`,
`widgets/chip.rs` ; `SettingLine` n'a de place que pour le nom, une ligne d'aide, le contrôle et le bouton
du défaut ; `Chip` est un bouton de filtre, qui se joue) : **l'unité** derrière un nombre et un curseur
(une option de `NumberSpec` et du curseur) ; **dans `SettingLine`**, la place d'une marque de niveau après
le nom, d'une seconde ligne en petit pour le nom technique, et d'un glyphe (le cadenas `admin`) ; **une
étiquette** qui ne se joue pas, pour la marque de niveau (une marque de plus dans `widgets/marks.rs`, à côté
de `Words`, `Glyph` et `Tagged`). Ils se **demandent à l'agent des composants**
(lot L2b, §14), jamais dessinés par la fenêtre (DEC-265, écart voulu 6 au web, essai
`no_file_outside_the_components_draws_anything_itself`).

| Ce que montre la ligne | Ce qu'elle lit | Quand elle le lit |
|------------------------|----------------|-------------------|
| la **marque de niveau** (ci-dessus) | `position` de `setting.list` et `setting.get` | à l'ouverture, puis à chaque `setting.changed` ou `setting.origin.changed` qui nomme la ligne |
| au survol de la marque, la **provenance entière** : chaque source qui donne une valeur, de la plus forte à la plus faible, les masquées marquées, le fichier et la ligne, la valeur qui reviendrait, les limites de l'appareil qui ont ramené la valeur, la règle d'un défaut qui suit la machine et les faits qu'elle lit | `setting.source.list {name}` | au survol, une fois (gardée tant qu'aucun `setting.changed` ni `setting.origin.changed` ne la touche) |
| **attend un rechargement** : « 4 maintenant · 8 après le rechargement de *module X* » ; pour un module, un bouton « Recharger le module » (`module.disable` avec `cascade`, à blanc puis en vrai, puis `module.enable` de chaque module éteint, quand le module le permet : `reloadable` de `module.describe`, lu une fois par module ; sinon pas de bouton) ; pour l'hôte : « au prochain lancement de l'éditeur » | `setting.pending.list`, sujet `setting.pending.changed` ; `module.describe` | à l'ouverture, puis aux sujets |
| **ramené par une limite** : la valeur demandée (la dernière que la fenêtre a écrite, oubliée dès qu'un autre écrivain donne la valeur ou qu'elle est retirée), la valeur prise, la limite et son origine (fichier de plateforme ou fait de la machine : l'origine attend la demande L, §13.5) | avertissement `setting.clamped`, `setting.source.list` | à l'écriture, au survol |
| **module éteint** : un bandeau en tête de sa page « Module éteint : vos valeurs prendront effet quand il sera allumé » et un bouton « Allumer » (`module.enable`) ; d'ici les pages par module (L4), la note et le bouton sont sur chaque ligne du module (décision intégrée 5) | `module_state` de `setting.list` ; avertissement `setting.module_off` | à l'ouverture, aux sujets `module.started`, `module.stopped` |
| **compilation** : contrôle inactif, raison de la déclaration | `x-t3dd-takes-effect` du schéma | à l'ouverture |
| **la note** (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `017-les-textes-que-le-systeme-dessine-pour-nous-parlent` (archive), 17.14) : une phrase d'état sous la phrase de la ligne, sur toute sa largeur, et au plus un bouton qui joue une commande ou une courte suite de commandes, sous le bouton de fin de ligne, qui garde sa place ; le composant est la ligne qui agit (`ActionLine`, décision intégrée 3, point 5). Sans note, la ligne est celle d'aujourd'hui. **Le mécanisme, commun à tout réglage** (17.14 (2)) : la déclaration d'un réglage nomme sa commande d'état et le sujet qui la fait relire (`x-t3dd-note` du schéma, demande I) ; la commande rend la phrase, ou rien, et le bouton : ses mots et ses appels, avec leurs arguments. Pour la langue : `language.status` et `language.changed`, sous leurs noms du moment. Aucun cas écrit pour un réglage dans la fenêtre | `x-t3dd-note` du schéma ; la commande d'état qu'il nomme | à l'ouverture, puis à chaque événement du sujet nommé |
| **valeur propre à un monde, une sortie, une personne** (une entrée `nom@piste`, `nom@output:…`, `nom@user:…`) | les lignes par adresse de `setting.get` | à l'ouverture ; la fenêtre règle la valeur commune, l'adresse se règle par commande (§9) ; les lignes par adresse dans la fenêtre sont livrées avec la scène, lot L7 (décision intégrée 5) |

Les mots de la marque et des bulles sont dans la table des mots de l'éditeur (`labels.rs`), en ses
quinze langues ; les valeurs viennent du moteur, marquées « non fiables » quand elles viennent d'un
fichier (T-PIL-5), et la fenêtre les montre comme du texte, jamais comme une commande.

### 3.6 Les pages : tirées des déclarations, sans code par module

**La règle.** La fenêtre ne contient **aucune liste de domaines, de modules ou de réglages**. Elle construit
ses pages à l'ouverture depuis deux lectures : le schéma (`setting.get_schema {format: index}`, gardé avec
son empreinte tant qu'elle ne change pas) et la page des valeurs (`setting.list`, autant de pages que
`setting.list_page_size` en demande). Le champ `engine` de la table `PAGES` (les premiers mots écrits à la
main) et la page de repli disparaissent (L4). Les pages de la famille « Préférences » restent celles du
web (Apparence, Navigation, Raccourcis, Compte, MCP), et leurs lignes d'exemple y restent jusqu'à ce que
leur réglage existe (DEC-266) ; un réglage `editor.*` ou `controls.look.*` y va par sa catégorie
(`editor(category = "appearance")`…), lue dans le schéma, jamais par une liste de l'éditeur. Les familles
« Moteur » et « Modules » ont une page par module, comme dit ci-dessous.

| Niveau de la liste | D'où il vient |
|--------------------|---------------|
| **la famille** : « Préférences » (ce qui est à la personne : `editor.*`, `controls.look.*`, et tout réglage `writer = player` de portée `user`), « Moteur » (le socle : ce que la façade inscrit), puis « Modules » ; enfin, sous toutes les autres, la page « Développement » (décision intégrée 6, brouillon) : les réglages de l'outillage du dépôt du moteur, lus de l'outil lui-même, jamais de l'hôte | la portée, le `writer` et le module de chaque réglage (`x-t3dd-scope`, `x-t3dd-writer`, `x-t3dd-module`) ; pour « Développement », le fournisseur d'où viennent les lignes (décision intégrée 6, points 3 et 10), jamais un nom de domaine |
| **la page** : une par module que le projet prend, dans l'ordre du projet, sous le nom et la phrase du module ; pour le socle, une par crate qui déclare ; pour la famille Préférences, la page du web que nomme la catégorie | `x-t3dd-module` ; `module.list`, `module.describe` ; la catégorie (demande B) |
| **la section** : le titre de l'ensemble de réglages (le type), sinon son domaine | demande B (§13.5) : le titre et la catégorie de la réflexion dans le schéma |
| **la ligne** : le titre court du réglage, son nom technique en petit dessous (copiable, pour le terminal), son unité, son contrôle | demande B ; `x-t3dd-unit` ; le type et les bornes du schéma |
| **le contrôle** | le type du schéma et l'indice d'affichage de la réflexion (`display` : curseur, couleur, angle, longueur, caché) ; un seul composant par sorte de champ, le même que le panneau Détails (DEC-265) |

**Les trois états d'un module** (DEC-101, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.2) :

| État du module | Dans la fenêtre |
|----------------|-----------------|
| **absent du projet** | **rien** : ses réglages n'existent pas dans le registre, donc ni page, ni ligne, ni résultat de recherche. Une ligne d'un fichier du projet qui le nomme est gardée par le moteur et se lit dans le volet des fichiers (L6, `setting.file.list`) |
| **pris, éteint** | sa page, avec le bandeau du §3.5 ; chaque ligne se lit et s'écrit, la réponse `setting.module_off` le dit |
| **pris, allumé** | sa page, en direct |

**Ce qu'un module doit déclarer pour que sa page se fasse seule** — le contrat, sans rien de neuf hors de
la demande B :

| Il déclare | Par quoi | Ce que la fenêtre en fait |
|------------|----------|---------------------------|
| chaque ensemble | `ModuleDeclarations::settings(&ENSEMBLE)` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §4) ; les clés d'un réglage à clés par `setting_keys` | une section de sa page |
| le nom et la phrase du module | son manifeste (`module.describe`) | le titre et la phrase de la page |
| le titre de l'ensemble | `#[reflect(editor(title = "…"))]` sur le type | le titre de la section |
| pour chaque réglage : sa phrase (ce qu'il fait), son défaut et sa raison | la documentation du champ ; `origin` (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3) | la bulle de la ligne ; « pourquoi ce défaut » dans la provenance |
| son titre court, sa sous-section, son ordre | `editor(title = "…", category = "…", order = n)` | la ligne, rangée |
| son unité, ses bornes, ses choix (chaque variante avec sa phrase) | `unit`, `range`, `length`, `SettingChoice` | le champ, sa plage, sa liste |
| comment le montrer | `editor(display = "slider" \| "color" \| "angle" \| "length" \| "hidden")` | le composant |
| quand la valeur prend effet, et pourquoi | `takes_effect` (immédiat, rechargement de sa cible, build) avec sa raison | la marque d'attente, le bouton de rechargement |
| qui l'écrit, d'où elle peut venir, sa portée | `writer`, `sources`, `scope` | la famille, la cible admise |
| son groupe de niveau de rendu, ce qu'un changement refait | `group`, `rebuilds` | « Niveau » dans la provenance ; « refait : l'atlas des ombres » dans la bulle |

Un module qui oublie un titre a sa ligne sous son nom technique (comme aujourd'hui) et le contrôle de
couverture (`setting.coverage.check`) le compte et le publie, en avertissement, jamais en échec (C-9, que le
mainteneur a fixé — défaut, bornes, description —, ne change pas) ; il ne manque jamais une ligne.
**Aujourd'hui, aucun réglage du dépôt ne déclare de titre ni de catégorie** (recherche de `editor(title`
et `category` dans `crates/`, essais exclus : zéro) : la réflexion en a la place (`FieldTexts::title`,
`category`, `order`, `display`), personne ne l'a remplie. Le lot L4b les écrit dans chaque crate qui
déclare des réglages ; les crates de l'éditeur les écrivent à leur entrée (E1, E2).

**Exemples de ce qui viendra** (noms à fixer par le design de chaque module, jamais ici) : le module des
niveaux de détail (distance de bascule globale, biais, nombre de niveaux gardés en mémoire), celui des
niveaux de détail hiérarchiques (taille des cellules, distance de remplacement par l'ensemble fusionné),
celui des sondes de lumière et de reflets (nombre de sondes mises à jour par image, résolution des
cartes, budget de mémoire). Chacun aura sa page sans une ligne de code dans `t3dd_editor`.

### 3.7 Réglage du moteur ou propriété d'un objet : la frontière

| | Réglage du moteur | Propriété d'un objet |
|---|-------------------|----------------------|
| **La question qui tranche** | une seule valeur vaut-elle pour tout le programme, un monde, un écran ou une personne ? | deux objets d'une même scène peuvent-ils vouloir deux valeurs ? |
| **Exemples** | la distance de bascule des niveaux de détail pour tout le projet ; le nombre de sondes mises à jour par image ; la résolution des cartes de reflets | les distances de niveaux de détail **d'un maillage** ; **une sonde posée** dans la scène, sa place, son rayon, son influence |
| **Déclaré par** | `#[derive(Settings)]`, un ensemble du module | un composant ou un asset, `#[derive(Reflect)]`, avec les mêmes indices d'affichage (`editor(title, unit, range, display…)`) |
| **Gardé dans** | le registre ; défaut, Global, projet, plateforme, scène, joueur, séance | le document de la scène, ou celui de l'asset |
| **Réglé dans** | la fenêtre Réglages | le **panneau Détails**, tiré de la réflexion (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` pas 11, T-EDI-5) |
| **Écrit par** | `setting.*` (et `scene.setting.*` pour la table d'une scène) | `scene.component.set` (classe `edit`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §9) ; les commandes de l'asset (P4) |
| **Annuler** | Annuler de la fenêtre ; la version d'avant du fichier (L6) ; la table d'une scène, elle, s'annule (`scene.setting.set` est un pas) | toujours : un pas par geste, gestes fusionnés (T-EDI-4) |
| **Interface écrite par le module** | aucune (§3.6) | aucune : l'inspecteur lit la réflexion |

**Le cas courant, « une règle générale, une exception par objet »** : le réglage donne la valeur de tout le
projet ; la propriété de l'objet est facultative (`Option<…>` : vide = « suit le réglage ») et le panneau
Détails le dit (« suit le projet : 1,0 ») avec un lien vers la ligne de la fenêtre Réglages. Aucun réglage
ne s'écrit par objet : un réglage à clés n'a que des clés connues au démarrage (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3), et un
réglage n'entre ni dans l'annulation ni dans le document.

### 3.8 Les bonnes pratiques retenues

| Pratique | Comment elle est tenue | Essai ou mesure |
|----------|------------------------|-----------------|
| **Une seule vérité** | le registre de l'hôte ; la fenêtre, un agent, un terminal passent par les mêmes commandes (DEC-072, REG-4) | garde `the_settings_window_calls_only_setting_commands` (L1) |
| **Rien pendant les images** | la fenêtre ne travaille qu'à un événement (entrée, réponse, sujet) ; aucune lecture de valeur par image ; fermée, elle ne coûte rien | `the_open_settings_window_at_rest_asks_no_image_and_no_call` (L1) |
| **Aucune allocation par image** | les lignes sont faites à l'ouverture (et à un changement de page ou de recherche, comme aujourd'hui) ; une réponse met à jour une ligne en place ; dessiner n'alloue rien | essais d'allocation existants de la fenêtre, plus `a_value_answered_updates_its_line_without_allocating` (L1) |
| **Aucun verrou** | la fenêtre ne partage aucune mémoire avec le registre ; le registre est à un seul propriétaire (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.10) | revue ; aucun `Mutex` dans les fichiers de la fenêtre |
| **Un geste, une écriture** | séance pendant le geste, `setting.save` à la fin (§3.3) | `a_drag_writes_the_project_file_once_with_one_previous_version` (L2) |
| **Écriture sûre** | `persist` du moteur : fichier temporaire, synchronisation, renommage, version d'avant gardée (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.4.1) ; un fichier changé sur le disque depuis sa lecture n'est jamais écrasé (`command.conflict`) | `a_project_file_changed_on_disk_is_never_overwritten` (L2) |
| **Rien de perdu** | une ligne que le moteur n'applique pas (nom inconnu, module absent, valeur refusée) reste dans le fichier (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11) ; la fenêtre la montre dans le volet des fichiers (L6) | `a_line_of_an_absent_module_stays_in_the_project_file` (L4) |
| **Fichiers texte comparables** | TOML de l'auteur, une clé par ligne, triée, commentaires gardés ; une valeur changée est un diff d'une ligne ; fusion par clé (`setting.file.merge`, pilote de fusion de git) ; JSON personnel une clé par ligne | `a_value_changed_in_the_window_is_a_one_line_diff` (L2) |
| **Rien en silence** | masqué, ramené, refusé, en attente : toujours dit sur la ligne (REG-14) | essais de L2 et L3 |
| **Un fichier modifié à la main** | quand la fenêtre reprend la main (activation de sa fenêtre du système), un seul `setting.file.list` ; un fichier changé sur le disque montre un bandeau « Le fichier du projet a changé — Relire » (`setting.file.reload`) ; jamais de relecture automatique en plein geste | `a_file_changed_by_hand_is_offered_again_when_the_window_comes_back` (L6) |
| **Rejouable** | chaque geste est une suite de commandes au journal et dans la session (rejouée par script) | essai du rejeu d'une session de réglages (L2) |

### 3.9 Module au choix ou socle (DEC-101)

La fenêtre Réglages fait partie de l'éditeur (`t3dd_editor`), qui n'entre jamais dans un jeu livré
(T-EDI-2). Elle n'est pas un module à part : sans elle, l'éditeur n'a plus de moyen de régler, ce qui
contredirait la règle 10. Fermée, elle ne coûte rien (aucun fil, aucun abonnement : elle s'abonne à son
ouverture et se désabonne à sa fermeture). Le registre et ses commandes sont du socle (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.2).

### 3.10 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien ne dépend du matériel : le coût de la fenêtre suit le **nombre de réglages**, pas les cœurs. À
l'ouverture, il est proportionnel au nombre de lignes (quelques centaines aujourd'hui, des milliers à la fin
de P3) ; une page de `setting.list` coûte un lot de service de l'hôte. Sur une petite machine à un cœur,
l'ouverture prend plus longtemps mais n'arrête jamais une image (les réponses arrivent au fil des lots) ;
la fenêtre montre ses pages au fur et à mesure. Sur une très grosse, rien ne change. Le banc
`bench/editeur-reglages` publie le temps d'ouverture pour 1 000 et 10 000 réglages (§12).

### 3.11 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| le fichier Global et le fichier du joueur, hors du projet | le dossier connu des données de l'application (`%APPDATA%`) | `$XDG_CONFIG_HOME` (Linux) ; sans objet sur Android (pas d'éditeur) | Application Support (macOS) ; sans objet sur iOS et iPadOS | sans objet (pas d'éditeur) | — | pas de dossier de configuration : rien de personnel n'est écrit et la fenêtre le dit (`setting.user_file` vide) | conçu sans être mesuré, sauf macOS (lu par `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11) |
| écrire un fichier sans le perdre | `persist` du moteur (renommage par-dessus, version d'avant gardée) | idem | idem | — | — | — (écrit par `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | mesuré ici (macOS), conçu sans être mesuré ailleurs |
| boîtes du système pour exporter et importer | `system_ui` | `system_ui` (portail) | `system_ui` | — | — | le chemin tapé dans la commande | macOS ici ; l'éditeur ne tourne que sous macOS (`009-editeur-sommaire-et-validation.md` §3.16) |
| arrêter tout l'arbre d'un processus lancé (décision intégrée 6, point 6 ; la crate du transport, demande T) | Windows : un objet de tâche qui tue tous ses processus à la fermeture de sa dernière poignée, l'enfant créé suspendu, mis dans la tâche puis repris (`process-wrap`) ; la fin du chef attendue par l'attente de la bibliothèque standard (`inner_mut().wait()`, sans sondage ; jamais le `wait` de la tâche entière, qui sonde), puis `JobObjectHandle::terminate`, sûre, comme dernier signal, depuis le fil du transport, qui rend ensuite sa copie de la poignée ; Xbox : sans objet (pas d'éditeur) | Linux : un groupe à l'enfant (`process_group(0)`), la fin attendue sans récolte (`waitid`, `EXITED` et `NOWAIT`), `SIGKILL` au groupe (`rustix::process::kill_process_group`) avant la récolte ; Android : sans objet | macOS : comme Linux, une fin comptée seulement si `exited`, `killed` ou `dumped`, une pause déclarée pendant un gel venu du dehors ; iOS et iPadOS : sans objet | sans objet (pas d'éditeur) | — | aucun : sans groupe ni tâche, l'appel n'est pas lancé et rend `command.provider_failed` | macOS : essayé ici (`a_stopped_call_leaves_no_process_of_its_tree`) ; Linux et Windows : conçus sans être essayés, la CI les compile |

