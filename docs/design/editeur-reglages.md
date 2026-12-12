# Design — Régler le moteur depuis l'éditeur

| | |
|---|---|
| **Chantier** | P3b (la partie « réglages du moteur » de l'éditeur ; ses lots partent après l'entrée de l'éditeur dans `develop`, `editeur.md` §14.1, lot E2) |
| **Statut** | **VALIDÉ** le 2026-12-11 par le mainteneur (DEC-312) |
| **Validation par le mainteneur** | **Réponse du mainteneur au questionnaire du 2026-12-03** : « Je valide (Recommandé) » ; et pour la demande A (le niveau « Global ») : « Oui, ajoute-le (Recommandé) » (à écrire dans `reglages.md` par un architecte). Le bloc « Validation » du §16 reste à remplir par lui (règle : un agent ne l'écrit jamais). |
| **Date** | 2026-12-03 ; accordé le même jour avec `editeur.md` après sa conformité (`.claude/worktrees/comptes-rendus/conformite/editeur-reglages-conformite-2026-12-03.md` : 8 majeurs, 6 mineurs, tous versés) |
| **Specs d'entrée** | `docs/specs/editeur.md` (§14 : EX-5, EX-6, EX-24, EX-25, Q-12 ; §16 ; §17.2 ; §17.11 ; §18.1) ; `docs/specs/pilotage-et-automatisation.md` (EX-7, EX-21, EX-23, EX-24, INV-11, CL-28, CL-33, AUT-F19, AUT-F28, par `reglages.md` §2) ; `docs/regles/09-tout-pilotable.md` ; `docs/regles/10-tout-reglable.md` (REG-4, REG-7, REG-9, REG-14) |
| **Études et références** | `docs/references/trillion3d-interface.md` (§4.12, §7.6, §7.6bis) ; les écarts voulus au web (`.claude/worktrees/comptes-rendus/interface/ecarts-voulus-au-web.md`, hors de git) |
| **Décisions qui l'encadrent** | DEC-063, DEC-072, DEC-080, DEC-101, DEC-131, DEC-145, DEC-236, DEC-264, DEC-265, DEC-266, DEC-275, DEC-277, DEC-285 ; la demande du mainteneur du 2026-12-03 (ci-dessous) ; DEC-315 point 7 (la page « Développement », amendement 6, brouillon) |
| **Crates concernées** | `t3dd_editor` (la fenêtre Réglages, son lien à l'hôte du moteur) ; aucune crate neuve par ce design ; rien de neuf dans `t3dd_settings` sans les deux demandes d'amendement du §13.5 ; par l'amendement 6 (brouillon), la feature `dev-tools` de `t3dd_editor`, et, chacune par son design, `t3dd_settings` (demande O), `t3dd_command` (demande P), la crate que `core.md` choisira pour `project.*` et `t3dd_project` (demande S), la crate du transport par processus enfant que `core.md` crée (demande T ; l'éditeur ne la lie que dans sa construction `dev-tools`) et l'outillage `xtask` (demandes Q et T) |
| **Designs dont celui-ci dépend** | validés : `reglages.md` (amendements jusqu'au 25), `commandes.md`, `core.md`, `scene.md` ; en brouillon : `editeur.md` (l'éditeur tel qu'il est, ses pas du §14.2), `mires.md` amendement 1 (le calibreur, A1.2 E et F) |
| **Code d'où il part** | `examples/p2-apercu/src/engine_settings.rs`, `config.rs`, `sample_data.rs`, `command.rs`, `session.rs`, branche `apercu/relecture`, tête `e018a112` (lus le 2026-12-03) ; `crates/t3dd_settings`, `crates/t3dd_engine` sur `develop` (`2e51dc7b`) |

**La demande du mainteneur** (2026-12-03, ses mots) : « faire la partie reglage du moteur dans leditor, pour
ne pas a avoir a tout faire d'un coup, il doit y en avoir enormement deja, il faut une partie dédier, je veux
savoir comment ca fonctionne il y a un fichier de config par projet ? un fichier par defaut ? en gros comment
on regle le moteur ? et comment on le save. et comment on fait des modif de reglage pour tel ou tel projet ?
[…] il y a quoi comme bonne pratique optimiser, performante et robuste sur ce sujet ? ». Plus tôt, confirmé
par lui : l'éditeur modifie **tous** les réglages du moteur **en temps réel** (règles 09 et 10, REG-7) ; les
mires servent à en voir l'effet (`mires.md` amendement 1). Puis, transmis par l'agent qui conduit : « il
faudra aussi pouvoir regler les modules egalement hlod, lod..... par exemple les sonde pour la lumiere
reflets ..... tu vois de quoi je parle, on l'a pas encore mais on doit le prevoir ».

**Les choix du mainteneur** (2026-12-03, versés au corps le même jour ; ses mots) : « je veux des reglages
lissible avec une description..... en utilisant les components de forms.... reglage Default > global >
projet en hierachie tu vois la logique ? ». Et au questionnaire : une valeur changée sans rien choisir va
« **Dans ce projet** » ; les préférences de l'éditeur (thème, langue, disposition, raccourcis) vont « **En
global** », un projet pouvant en changer une pour lui. D'où, dans ce design :

- **la hiérarchie** : **Défaut** (le code) < **Global** (pour tous ses projets, sur ce poste) < **Projet**
  (`settings/project.toml`) ; le plus précis l'emporte ; **Essai** reste la séance, perdue à la fermeture
  (§3.4, §3.5) ; Global demande une source neuve au registre (demande A, §13.5), affichée « Global » et
  nommée `all_projects` dans le code et les commandes, parce que « global » nomme déjà une portée du
  registre (§3.4bis) ;
- **l'affichage** : chaque réglage lisible, son nom court traduit et une phrase de description, par les
  composants de formulaires existants (DEC-265), une marque qui dit d'où vient la valeur, un retour en un
  clic au niveau du dessus, une fenêtre à pages comme le web (§3.5, §3.6) ;
- les quatre questions du §13.4 sont fermées par ces choix.

Ce design ne touche à aucune promesse d'un design validé (DEC-264) : il dit comment la fenêtre Réglages de
l'éditeur devient un client complet du registre de réglages, par ses seules commandes `setting.*`, et en
quels petits pas.

## Résumé pour le mainteneur (une page)

**Comment on règle le moteur.** Chaque valeur du moteur est déclarée une fois dans le code, avec son
défaut, ses bornes, son unité, sa phrase d'aide et le moment où elle prend effet. Il n'y a **pas de
fichier « par défaut »** : le défaut est dans le code, et la commande `setting.describe` le dit avec sa
raison. Au-dessus du défaut, la hiérarchie que vous avez choisie, **Défaut < Global < Projet**, le plus
précis gagnant ; les autres niveaux n'apparaissent sur une ligne que lorsqu'ils donnent une valeur :

| Du plus faible au plus fort | Où | Pour qui |
|-----------------------------|----|----------|
| **Défaut** | dans le code | tout le monde |
| **Global** (neuf, demande A) | un fichier à vous, hors de tout projet, sur ce poste | vous, dans tous vos projets ; jamais dans un jeu livré |
| **Projet** | `settings/project.toml`, dans le dossier du projet, versionné avec lui | toute l'équipe de ce projet |
| une plateforme | `settings/platforms/<nom>.toml` du projet, quand la machine y correspond | ce projet sur telle sorte d'appareil |
| la scène | la table `[settings]` du document de scène d'un monde | ce monde-là |
| le joueur | le fichier du joueur : dans un jeu livré, ses choix ; dans l'éditeur, un fichier hors du projet, un par projet | le joueur (et vos préférences d'éditeur changées pour ce projet seul) |
| **Essai** (la séance) | en mémoire : la ligne de commande, les commandes, la fenêtre | jusqu'à la fermeture |

**Ce que fait l'éditeur aujourd'hui** (lu dans son code) : sa fenêtre Réglages montre plus de 300 réglages
du moteur et 59 lignes d'exemple, mais **sur une copie privée** du registre, construite à l'ouverture,
**sans lire aucun fichier** et sans que rien du moteur ne tourne dessus : changer une valeur n'a **aucun
effet**, et rien n'est enregistré. Le choix « Projet / Cette scène » de l'en-tête n'écrit nulle part.

**Ce que ce design décide.**

1. **La fenêtre devient un client du vrai moteur.** L'éditeur ouvre l'hôte du moteur (la même façade que
   le programme de réglages sans fenêtre, `t3dd_engine::start`), qui lit les fichiers du projet et le
   fichier global et celui du joueur ; la fenêtre ne parle qu'à lui, par les commandes `setting.*` : ce qu'elle montre est
   ce que le moteur prend, et un agent ou un terminal voit et fait exactement pareil.
2. **On choisit où ça va, et c'est toujours visible.** En haut de la fenêtre : « Enregistrer : Global ·
   Ce projet · Essai ». Sans rien choisir, un réglage du moteur ou d'un module va **dans ce projet**, une
   préférence de l'éditeur **en global** (vos choix). Comme l'éditeur étudié (`docs/specs/editeur.md`
   §17.11), une valeur changée est prise **aussitôt** ; à la fin du geste (curseur relâché, saisie
   validée), elle est écrite **une fois** dans le fichier choisi, la version d'avant gardée. Pendant qu'un
   curseur bouge, rien n'est écrit sur le disque.
3. **Chaque ligne est lisible et dit d'où vient sa valeur** : son nom court traduit, une phrase de
   description dessous, son contrôle de formulaire (les composants existants), une marque Défaut · Global
   · Projet (ou plateforme, scène, joueur, essai, niveau de qualité quand ils la donnent), et un bouton qui
   revient en un clic au niveau du dessus ; au survol, ce qui la cache, ce qui reviendrait, et si elle
   attend un rechargement.
4. **Les réglages des modules apparaissent sans code d'éditeur par module** : LOD, LOD hiérarchique,
   sondes de lumière et de reflets, et tout module à venir, lus dans le registre, rangés par module. Un
   module que le projet ne prend pas n'y est pas ; un module pris mais éteint y est, et se règle.
5. **Les valeurs propres à un objet** (le niveau de détail d'un maillage, le rayon d'une sonde posée dans
   la scène) **ne sont pas des réglages du moteur** : ce sont des propriétés de l'objet, réglées dans le
   panneau Détails, annulables, enregistrées avec la scène ou l'asset.

**Les pas** (§14) : douze petits lots, rangés dans la file unique de l'éditeur (`editeur.md` §14.2) : le
premier branche la fenêtre sur le vrai moteur, le deuxième fait la hiérarchie Défaut < Global < Projet et
l'enregistrement, puis les pièces de formulaire qui manquent, puis chaque ligne lisible qui dit d'où vient
sa valeur, puis les titres lisibles écrits dans chaque partie du moteur ; ensuite les pages des modules, la
recherche, les versions d'avant, la scène, les plateformes et niveaux, les demandes des agents, le banc.

**Ce qui vous revient** : la validation de ce design, et celle de la demande A (la source « Global » dans
`reglages.md`, une septième source, qui change une promesse d'un design validé). Vos quatre questions sont
tranchées (§13.4).

## 1. Objectifs et non-objectifs

**Objectifs.**

- Dire ce que la fenêtre Réglages de l'éditeur fait déjà face au système des réglages, vérifié dans le
  code (§3.1).
- Faire de la fenêtre un client complet du registre (`reglages.md`) : tout réglage déclaré se lit et se
  change en direct, sauf ceux de compilation, qui se lisent et disent comment ils se changent (§3.2,
  §3.3).
- Tenir la hiérarchie choisie par le mainteneur, Défaut < Global < Projet, et laisser la personne choisir
  où une valeur est gardée : en global (pour tous ses projets, sur son poste), dans ce projet (partagé), ou
  en essai (perdu à la fermeture) ; et le dire sur chaque ligne (§3.4, §3.5).
- Accorder Global avec la couche du joueur du moteur, sans les confondre (§3.4bis).
- Montrer la provenance complète d'une valeur, ce qui la masque, ce qui attend un rechargement (§3.5).
- Construire les pages des réglages **depuis les déclarations**, pour qu'un module, présent ou à venir,
  n'écrive aucune ligne d'interface (§3.6).
- Tracer la frontière entre réglage du moteur et propriété d'un objet (§3.7).
- Tenir les bonnes pratiques de robustesse et de vitesse : rien pendant les images, aucune allocation par
  image, aucun verrou, écritures sûres avec la version d'avant, fichiers texte comparables (§3.8, §5, §6).
- Découper en petits lots, chacun avec ses essais et la faute que chaque essai attrape (§14).

**Non-objectifs, et où ils sont traités.**

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Le registre, ses sources, ses fichiers, ses commandes | `reglages.md` (validé) : ce design n'en est qu'un client ; deux demandes d'amendement au §13.5 |
| Les réglages propres à l'éditeur (`editor.*`, `controls.look.*`) : leur liste et leurs défauts | `editeur.md` §9, déclarés aux lots E1 et E2 (DEC-236), la disposition au pas 5 (`editeur-disposition`) ; ils apparaissent ici d'eux-mêmes par §3.6 |
| Appliquer chaque valeur aussitôt, Annuler et OK au pied de la fenêtre | `mires.md` amendement 1, A1.2 F, lot `calibreur` temps 0 (`editeur.md` §14.2, pas 7) : ce design le reprend sans le refaire |
| Envoyer les valeurs aux mires qui tournent dans leur propre programme | `mires.md` A1.2 E (2) et (3) ; ce design ne change que E (1), A1.4 et la part « fichiers » du temps 1 du calibreur, par demande (§13.5, demande D) |
| Les niveaux de rendu eux-mêmes (leurs noms, leurs groupes, leurs valeurs) | `niveaux-de-rendu.md` (P3) ; la page « Niveaux » du lot L8 les montre par les commandes de profils |
| L'inspecteur des objets (panneau Détails) | `editeur.md` pas 11 (P3b) et T-EDI-5 ; ce design n'en fixe que la frontière (§3.7) |
| La surveillance des fichiers sur le disque | P4 (`io-et-streaming.md`), comme le dit `reglages.md` §1 ; ici, un contrôle quand la fenêtre reprend la main (§3.8) |

**En quoi la fenêtre fait mieux qu'Unreal.**

| Ce que la fenêtre fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Chaque ligne dit son niveau** (Défaut, Global, Projet ; et plateforme, scène, joueur, essai, niveau choisi quand ils la donnent), ce qui la masque et ce qui reviendrait ; une valeur écrite sous une source plus forte le dit **avant** d'être écrite | AUT-F19, AUT-F28 (priorités à trous, provenance illisible) ; CL-28 (le refus par priorité ne va qu'au journal) | essais `an_all_projects_value_under_a_project_value_says_so_before`, `each_line_names_the_source_that_gives_its_value` (L2, L3) |
| **Une valeur qui attend un rechargement montre les deux valeurs** (celle qui tourne, celle qui attend) et la cible ; l'éditeur étudié signale seulement « redémarrage nécessaire » (§17.11) et le perd au redémarrage | CL-33 ; `docs/specs/editeur.md` §17.11 | essai `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (L3) |
| **Un geste écrit le fichier une fois**, hors des images, sa version d'avant gardée ; l'effet se voit pendant le geste | §17.11 (écrit à chaque changement) | essai `a_drag_writes_the_project_file_once_with_one_previous_version` ; banc `bench/editeur-reglages`, scénario « glisser » (§12) |
| **Toute action de la fenêtre est une commande `setting.*`**, la même au terminal, par MCP, par UTCP ; aucune n'existe que par la fenêtre | EDT-F12 ; §16 de la spec (« pas de commande à chaud » pour la taille de l'historique) | parité des surfaces (C-8, T-PIL-3) ; garde `the_settings_window_calls_only_setting_commands` (L1) |
| **Aucune ligne d'interface écrite par un module** : ses pages viennent de ses déclarations | REG-9 ; EDT-F28 (valeurs figées sans réglage) | essai du module d'essai `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` ; garde `no_source_of_the_settings_window_names_a_domain` (L4) |

**C-10 et C-11.** La fenêtre ne dessine pas l'image du monde. Sa part de C-10 : **ne rien coûter aux
images**, fenêtre fermée ou ouverte au repos (aucune image demandée, aucun appel), et pendant un geste au
plus une écriture de séance par lot de service de l'hôte, jamais une écriture de fichier ; la mire
`editor-cadence` (`mires.md` §3.5, jouée dans l'éditeur au seul pas 3b d'`editeur.md`) jouée fenêtre ouverte, curseur tiré, ne doit montrer aucun écart d'image
au-delà de 1,5 période. Sa part de C-11 : laisser régler **toute** valeur qui touche l'image, en direct, à
côté de son effet (le calibreur, `mires.md` amendement 1) ; elle n'abaisse aucune valeur d'elle-même.

## 2. Exigences reprises des specs

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| EX-5 toute action est une commande | `editeur.md` (spec) §14 | §9 : la fenêtre n'appelle que `setting.*`, `scene.setting.*`, `backup.*`, `module.*`, `confirmation.*` ; les deux commandes `editor.setting.*` d'aujourd'hui disparaissent (L1) |
| EX-6 l'état se lit par commande (« réglages ») | spec §14 | §9 : `setting.list`, `setting.get`, `setting.source.list`, `setting.pending.list` ; la cible choisie de la fenêtre est le réglage `editor.settings.save_target`, lu par `setting.get` |
| EX-24 rien en dur | spec §17.9 | §9 « Réglages » : un réglage neuf, le reste repris de `reglages.md` ; aucune liste de domaines écrite dans l'éditeur (§3.6) |
| EX-25 ouvrir un réglage par commande | spec §17.9 | `editor.settings.open {name?}` ouvre la fenêtre sur la ligne nommée ; la commande reçoit tous ses arguments (`page?`, `search?`, `name?`) au pas 2 d'`editeur.md`, une seule extension (§9) |
| Q-12 persistance des réglages d'éditeur | spec §14 | en **Global** (choix du mainteneur) : le fichier Global, hors de tout projet (source `all_projects`, demande A, §13.5) ; changée pour un projet seul : le fichier du joueur de ce projet, hors du projet, jamais le projet versionné (T-EDI-6, §3.4bis) |
| §17.11 pas d'Appliquer ; « redémarrage nécessaire » signalé | spec §17.11 | §3.4 (écrit aussitôt, `mires.md` A1.2 F) ; §3.5 (mieux : les deux valeurs et la cible) |
| EX-7 sources hiérarchisées, tracées, retirables | `pilotage-et-automatisation.md` | §3.5 : la source de chaque ligne, retirer une source par ligne |
| EX-21 provenance, valeur qui reviendrait, refus expliqué | idem | §3.5 : `setting.source.list` en bulle et en volet |
| EX-23 choix de l'utilisateur distingué, retirable, enregistrable | idem | §3.4 : la cible « Global » pour les choix de l'auteur, la couche du joueur pour ceux du joueur (§3.4bis) ; retirer par ligne, en un clic |
| EX-24 (pilotage) liste, bornes, unité, attente de rechargement, schéma pour les formulaires | idem | §3.6 : formulaires tirés de `setting.get_schema` ; demande B (§13.5) pour les titres et catégories |
| REG-4 même registre pour fichier, ligne de commande, commande, éditeur | règle 10 | §3.2 : la copie privée disparaît ; une seule source de vérité (DEC-072) |
| REG-7 à chaud par défaut ; rechargement et build déclarés avec la raison | règle 10 | §3.4, §3.5 : effet aussitôt ; rechargement montré et proposé ; build lu, avec sa raison |
| REG-9 l'éditeur tire ses formulaires du schéma | règle 10 | §3.6 |
| REG-14 jamais sans effet en silence | règle 10 | §3.4 : l'essai à blanc nomme la source qui masquerait, avant l'écriture |
| « Dans l'éditeur » de `reglages.md` §9 : formulaires du schéma, validation par essai à blanc, source gagnante et accès à la provenance, masqué ou ramené par une limite montré, attente de rechargement dite | `reglages.md` | §3.4, §3.5, §3.6 : chacun de ces points a son lot (L2, L3, L4) |

**Questions de la spec.** Q-12 : ci-dessus. Les autres questions de `docs/specs/editeur.md` ne touchent
pas la fenêtre Réglages ; `editeur.md` (le design) y répond.

## 3. Architecture

### 3.1 Ce qui existe, vérifié dans le code (tête `e018a112` de `apercu/relecture`)

| Point | Ce que fait le code aujourd'hui | Où |
|-------|----------------------------------|----|
| **Le registre** | une **copie privée** : `EngineSettings::open` construit son propre `SettingsRegistry` à l'ouverture de l'éditeur (`SettingsBuilder::new(&[], HostKind::Editor, HostProfile::Development)`), y inscrit à la main une liste d'ensembles, puis le gèle | `engine_settings.rs` l. 45 à 106 |
| **Les ensembles montrés** | ceux de `t3dd_settings` (`setting.*`, `setting.user.*`), de l'ordonnanceur (`task.*`), de la façade (`memory.*`, la fondation : `engine.*`, `id.*`, `journal.*`, `module.*`, `name.*` ; la compilation : `math.*`, `profiling.*`, `reflect.*` ; les commandes : `command.*`, `confirmation.*`, `event.*`, `gesture.*`, `history.*`, `job.*`, `persist.*`, `script.*`, `session.*`), du monde (`ecs.*`), du conducteur (`frame.*`, tous ses ensembles, `t3dd_frame::SETTING_SETS` et `FAMILY_KEYS`, depuis `f427d54b`), du projet (`project.*`) et de la scène (`scene.*`) : plus de 300 réglages (l'essai le vérifie) | `engine_settings.rs` l. 48 à 91, essai l. 266 |
| **Ce qui manque**, faute d'inscription | (corrigé par l'amendement 1, point 10 : ce qui suit était vrai à `e018a112`) depuis E2, l'éditeur inscrit `gpu.*`, `input.*`, `window.*`, `link.*`, `present.*`, `mcp.*`, `editor.*` et `controls.*` ; seuls restent dehors les ensembles de l'outil `t3dd_project`, que nul hôte ne lie (`LEFT_OUT`), et tout module à venir | `engine_settings.rs` à `f11b11537` |
| **Les fichiers** | **aucun n'est lu** : ni `settings/project.toml`, ni les plateformes, ni les profils, ni le fichier personnel, ni la ligne de commande ; aucun fait de la machine n'est donné au registre (pas d'`add_facts`) : un défaut qui suit la machine y est calculé sans elle | `engine_settings.rs` l. 47, 93 |
| **L'effet d'une valeur** | **aucun** : rien dans l'éditeur ne lit ces valeurs (seules la fenêtre et ses deux commandes les touchent) ; le moteur ne tourne pas dans l'éditeur | recherche de `settings.` hors de `config.rs` et `engine_settings.rs` |
| **Où elle écrit** | dans la **séance** de la copie privée, sinon dans sa source « utilisateur » si la séance est refusée (essai à blanc à l'ouverture, `writable`) ; **rien n'est enregistré** : tout est perdu à la fermeture | `engine_settings.rs` l. 208 à 259 |
| **Ce qu'elle ne peut pas changer** | un réglage qui n'admet ni la séance ni l'utilisateur (projet seul, ou compilation) est grisé, avec la bulle « Seuls les fichiers du projet fixent ce réglage » — **fausse pour un réglage de compilation**, qu'aucun fichier ne fixe | `config.rs` l. 851 à 855, l. 552 ; `labels.rs` l. 2139 |
| **Les commandes** | `preview.setting.set {name, value}` (la valeur en mots, un choix par son rang) et `preview.setting.clear {name}` ; `preview.settings.open`, `.close` ; aucune commande `setting.*` du moteur n'est dans le registre de l'éditeur | `command.rs` l. 1245 à 1380 |
| **Appliquer** | la fenêtre attend **Appliquer** ou **OK** (Annuler oublie) : `mires.md` A1.2 F le change en « aussitôt » au lot `calibreur` temps 0 | `config.rs` l. 1 à 6, l. 1539 à 1560 |
| **Le bouton de fin de ligne** | rend le défaut (`preview.setting.clear`) | `config.rs` |
| **« Projet / Cette scène »** | deux boutons en tête des pages « Qualité » et « Monde » ; le choix est une **valeur d'exemple** (`settings.scope`) : il **n'oriente aucune écriture**, alors que sa bulle promet « Écrit dans les paramètres du projet » | `config.rs` l. 40, 887 à 890, 1608 à 1616 ; `labels.rs` l. 2136 |
| **Les pages** | quinze pages écrites à la main (`PAGES`), chacune avec la liste des **premiers mots** des réglages qu'elle range ; un domaine que nulle page ne nomme va à la page « Débogage » ; une section par domaine | `config.rs` l. 63 à 84, 781 à 881 |
| **Le titre d'une ligne** | le **nom technique** (`history.max_steps`) ; l'aide est la phrase anglaise de la déclaration | `config.rs` l. 857 à 863 |
| **Les contrôles** | interrupteur (booléen), liste (choix), champ de nombre (entier, décimal, bornes du schéma), champ de texte ; une liste, un vecteur ou une valeur facultative se lisent sans se changer | `config.rs` l. 810 à 850 |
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
  dédié **listé** ici, le seul que ce design ajoute (règle 07, « Concurrence ») ; `editeur.md` le liste à
  son §5 et l'excepte du critère de son pas 8 (demande accordée, §13.5) ; **demande H à `core.md`** : une
  forme de la façade qui ouvre la boucle de service sur un fil dédié de son propre ordonnanceur et rend la
  main à l'appelant ; elle tenue, l'éditeur ne crée plus ce fil.
- **Les ensembles que l'hôte porte** : tout ensemble que déclare une crate ou un module que l'éditeur lie,
  inscrit comme le moteur l'inscrit à son démarrage, jamais une liste choisie crate par crate (la règle de
  `mires.md` A1.4, qui passe à ce lot par la demande D) : `gpu.*`, `input.*`, `link.*`, `mcp.*`,
  `keeper.*` y entrent avec leurs crates ; essai `the_settings_window_shows_every_set_its_modules_declare`
  (L1).
- **La fenêtre n'emploie que des commandes.** Elle appelle `Registry::call` avec une source d'appels à
  elle (origine `Local`, auteur `Person` : la personne devant l'éditeur, qui écrit sans confirmation même
  un réglage marqué `admin`, comme le dit `docs/manual/settings.md`) ; la réponse revient par la file de
  sortie de cette source, comme pour le serveur du lien, et réveille la boucle de la fenêtre ; elle
  s'abonne aux sujets `setting.changed`, `setting.pending.changed`, `setting.file.changed` pour suivre ce
  qu'un agent, un terminal ou une relecture de fichier change pendant qu'elle est ouverte.
- **Elle ne lit pas la mémoire du registre.** Pas de référence partagée, donc pas de verrou : ce qu'un
  agent voit par MCP est exactement ce que voit la fenêtre (même commande, même réponse).
- **Ce que l'éditeur passe à l'hôte** : ses propres ensembles (`editor.*`, `controls.look.*`, déclarés aux
  lots E1 et E2 d'`editeur.md`) par `HostLaunch::sets`, qui existe pour cela (« les ensembles des crates que la
  façade ne lie pas »). Les modules arrivent par l'hôte des modules (`t3dd_module`,
  `ModuleDeclarations::settings`) quand l'hôte de l'éditeur les porte (§3.6).
- **Un seul hôte par processus** (la façade le garde) : l'éditeur en porte un ; chaque mire du calibreur
  tourne dans son propre programme, avec son propre hôte (`mires.md` A1.2 D).
- **Un seul registre de commandes, celui de l'hôte** (demande C, accordée par `editeur.md` et portée à
  `core.md`). Les commandes `editor.*` y entrent au pas 3 d'`editeur.md` (`editeur-lien`), qui ouvre le
  lien de l'hôte : `editor.*` et `setting.*` sont atteints par **le même** lien, au terminal, par MCP et
  par UTCP (parité, C-8, T-PIL-3). Entre L1 et le pas 3, l'éditeur garde son registre pour `editor.*` et
  la fenêtre appelle celui de l'hôte pour `setting.*` : deux registres dans le processus, aucun ouvert au
  dehors, écart déclaré (§13.1) qui se ferme au pas 3.

### 3.3 La valeur changée : aussitôt, puis gardée une fois

Le pied de la fenêtre et « aussitôt » viennent de `mires.md` A1.2 F (Annuler rejoue pour chaque ligne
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
**la commande prévue pour cela** (`reglages.md` §9 : « valeurs déplacées de la session vers le fichier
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
  source projet à la famille `editor.*` (`reglages.md` §3.20).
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
  (un plancher, un plafond) se dit autrement : voir `reglages.md` amendement 45, ligne 17.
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

Le registre a déjà une source « utilisateur » (`reglages.md` §3.4, rang 5) : **la couche du joueur**. Global
n'est pas elle, et ne peut pas l'être.

**Son nom.** « Global » est le mot affiché, celui du mainteneur. Dans le code, les commandes, les fichiers
et les essais, la source s'appelle **`all_projects`** (`Source::AllProjects`, `setting.all_projects.set`,
`setting.save {to: all_projects}`, `@source:all_projects`, le réglage `setting.all_projects_file`, le
fichier `<dossier de configuration>/t3dd/all-projects.toml`) : `global` nomme déjà une **portée** du même
registre (`scope = global`, `x-t3dd-scope`, « un réglage global ne peut pas venir d'une scène »,
`reglages.md` §3.4), et un schéma qui porterait `"x-t3dd-scope": "global"` et `"x-t3dd-sources":
["global", …]` dirait deux choses sous un mot. Dans ce design, « Global » (majuscule) nomme la source ;
« portée globale » nomme la portée.

| | Global (`all_projects`, neuf, demande A) | La couche du joueur (existe) |
|---|---------------------------|------------------------------|
| **qui la remplit** | l'auteur, dans l'éditeur ou l'outil | le joueur, dans le menu du jeu ; dans l'éditeur, ce qu'un joueur aurait choisi, et les préférences d'éditeur changées pour un projet |
| **sa place** | **sous** le projet : le projet l'emporte (le choix du mainteneur) | **au-dessus** du projet, de la plateforme et de la scène : le choix du joueur bat celui de l'auteur, pour ce que l'auteur lui laisse (`writer = player`, DEC-108) |
| **où elle vit** | un fichier Global, hors de tout projet, sur le poste : `<dossier de configuration>/t3dd/all-projects.toml` (TOML de l'auteur, commentaires gardés, une clé par ligne) | dans un jeu livré : `<studio>/<jeu>/settings.json` ; dans l'éditeur : `<dossier de configuration>/t3dd/projects/<projet>/settings.json` (JSON, `reglages.md` §3.11) |
| **dans un jeu livré** | **n'existe pas** : jamais lu, jamais cuit dans la table du jeu (lecture derrière `setting.author_files`, comme les fichiers de l'auteur) | la seule source qu'un jeu livré lit et écrit comme texte |
| **ce qu'elle admet** | un réglage qui admet le projet, et les préférences de l'éditeur ; **jamais** un réglage `simulation` (deux auteurs d'une même partie en réseau verraient deux mondes différents) | les réglages `writer = player`, et `editor.*` dans un hôte de développement |
| **pourquoi pas l'autre** | mettre Global dans la couche du joueur le placerait au-dessus du projet, contre la hiérarchie choisie ; et les choix d'un auteur pour tous ses projets se mêleraient à ceux d'un joueur d'un seul jeu | — |

**Ce que Global ne doit jamais faire** : changer en silence ce que fait le projet. Une valeur globale d'un
réglage du moteur vaut sur ce poste seulement : un coéquipier qui ouvre le projet ne l'a pas, et le jeu
livré non plus. D'où : la marque « Global » sur la ligne (§3.5) ; le filtre `@source:all_projects` (L5) ;
« Mettre dans le projet » d'un clic ; et une demande à `application-native.md` (P7, demande F, §13.5) : la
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
| la **description** | une phrase, sous le nom, toujours visible (pas seulement en bulle) ; le nom technique en petit après elle, copiable, pour le terminal | la documentation de la déclaration, traduite de même |
| la **marque de niveau** | Défaut · Global · Projet, et quand ils donnent la valeur : Plateforme « nom » · Scène · Joueur · Essai · Niveau « nom » ; la marque « modifié » d'aujourd'hui devient cette marque | `position` de `setting.list` et `setting.get` |
| le **contrôle** | un composant de formulaire existant, choisi par le type et l'indice d'affichage : interrupteur (booléen), curseur (`display = slider`, ou un décimal borné), liste (choix), champ de nombre (entier, décimal) **avec son unité**, champ de texte, couleur, vecteur ; jamais un champ dessiné par la fenêtre (DEC-265, garde des composants) | le schéma |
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
| la **marque de niveau** (ci-dessus) | `position` de `setting.list` et `setting.get` | à l'ouverture, puis à chaque `setting.changed` qui nomme la ligne |
| au survol de la marque, la **provenance entière** : chaque source qui donne une valeur, de la plus forte à la plus faible, les masquées marquées, le fichier et la ligne, la valeur qui reviendrait, les limites de l'appareil qui ont ramené la valeur, la règle d'un défaut qui suit la machine et les faits qu'elle lit | `setting.source.list {name}` | au survol, une fois (gardée tant qu'aucun `setting.changed` ne la touche) |
| **attend un rechargement** : « 4 maintenant · 8 après le rechargement de *module X* » ; pour un module, un bouton « Recharger le module » (`module.disable` puis `module.enable`, quand le module le permet) ; pour l'hôte : « au prochain lancement de l'éditeur » | `setting.pending.list`, sujet `setting.pending.changed` | à l'ouverture, puis aux sujets |
| **ramené par une limite** : la valeur demandée, la valeur prise, la limite et son origine (fichier de plateforme ou fait de la machine) | avertissement `setting.clamped`, `setting.source.list` | à l'écriture, au survol |
| **module éteint** : un bandeau en tête de sa page « Module éteint : vos valeurs prendront effet quand il sera allumé » et un bouton « Allumer » (`module.enable`) | `module_state` de `setting.list` ; avertissement `setting.module_off` | à l'ouverture, aux sujets `module.*` |
| **compilation** : contrôle inactif, raison de la déclaration | `x-t3dd-takes-effect` du schéma | à l'ouverture |
| **la note** (`presentation.md` amendement 17, 17.14) : une phrase d'état sous la phrase de la ligne, sur toute sa largeur, et au plus un bouton qui joue une commande ou une courte suite de commandes, sous le bouton de fin de ligne, qui garde sa place ; le composant est la ligne qui agit (`ActionLine`, amendement 3 point 5). Sans note, la ligne est celle d'aujourd'hui. **Le mécanisme, commun à tout réglage** (17.14 (2)) : la déclaration d'un réglage nomme sa commande d'état et le sujet qui la fait relire (`x-t3dd-note` du schéma, demande I) ; la commande rend la phrase, ou rien, et le bouton : ses mots et ses appels, avec leurs arguments. Pour la langue : `language.status` et `language.changed`, sous leurs noms du moment. Aucun cas écrit pour un réglage dans la fenêtre | `x-t3dd-note` du schéma ; la commande d'état qu'il nomme | à l'ouverture, puis à chaque événement du sujet nommé |
| **valeur propre à un monde, une sortie, une personne** (une entrée `nom@piste`, `nom@output:…`, `nom@user:…`) | les lignes par adresse de `setting.get` | à l'ouverture ; la fenêtre règle la valeur commune, l'adresse se règle par commande (§9) |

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
| **la famille** : « Préférences » (ce qui est à la personne : `editor.*`, `controls.look.*`, et tout réglage `writer = player` de portée `user`), « Moteur » (le socle : ce que la façade inscrit), puis « Modules » ; enfin, sous toutes les autres, la page « Développement » (amendement 6, brouillon) : les réglages de l'outillage du dépôt du moteur, lus de l'outil lui-même, jamais de l'hôte | la portée, le `writer` et le module de chaque réglage (`x-t3dd-scope`, `x-t3dd-writer`, `x-t3dd-module`) ; pour « Développement », le fournisseur d'où viennent les lignes (amendement 6, points 3 et 10), jamais un nom de domaine |
| **la page** : une par module que le projet prend, dans l'ordre du projet, sous le nom et la phrase du module ; pour le socle, une par crate qui déclare ; pour la famille Préférences, la page du web que nomme la catégorie | `x-t3dd-module` ; `module.list`, `module.describe` ; la catégorie (demande B) |
| **la section** : le titre de l'ensemble de réglages (le type), sinon son domaine | demande B (§13.5) : le titre et la catégorie de la réflexion dans le schéma |
| **la ligne** : le titre court du réglage, son nom technique en petit dessous (copiable, pour le terminal), son unité, son contrôle | demande B ; `x-t3dd-unit` ; le type et les bornes du schéma |
| **le contrôle** | le type du schéma et l'indice d'affichage de la réflexion (`display` : curseur, couleur, angle, longueur, caché) ; un seul composant par sorte de champ, le même que le panneau Détails (DEC-265) |

**Les trois états d'un module** (DEC-101, `reglages.md` §3.2) :

| État du module | Dans la fenêtre |
|----------------|-----------------|
| **absent du projet** | **rien** : ses réglages n'existent pas dans le registre, donc ni page, ni ligne, ni résultat de recherche. Une ligne d'un fichier du projet qui le nomme est gardée par le moteur et se lit dans le volet des fichiers (L6, `setting.file.list`) |
| **pris, éteint** | sa page, avec le bandeau du §3.5 ; chaque ligne se lit et s'écrit, la réponse `setting.module_off` le dit |
| **pris, allumé** | sa page, en direct |

**Ce qu'un module doit déclarer pour que sa page se fasse seule** — le contrat, sans rien de neuf hors de
la demande B :

| Il déclare | Par quoi | Ce que la fenêtre en fait |
|------------|----------|---------------------------|
| chaque ensemble | `ModuleDeclarations::settings(&ENSEMBLE)` (`core.md` §4) ; les clés d'un réglage à clés par `setting_keys` | une section de sa page |
| le nom et la phrase du module | son manifeste (`module.describe`) | le titre et la phrase de la page |
| le titre de l'ensemble | `#[reflect(editor(title = "…"))]` sur le type | le titre de la section |
| pour chaque réglage : sa phrase (ce qu'il fait), son défaut et sa raison | la documentation du champ ; `origin` (`reglages.md` §3.3) | la bulle de la ligne ; « pourquoi ce défaut » dans la provenance |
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
| **Réglé dans** | la fenêtre Réglages | le **panneau Détails**, tiré de la réflexion (`editeur.md` pas 11, T-EDI-5) |
| **Écrit par** | `setting.*` (et `scene.setting.*` pour la table d'une scène) | `scene.component.set` (classe `edit`, `scene.md` §9) ; les commandes de l'asset (P4) |
| **Annuler** | Annuler de la fenêtre ; la version d'avant du fichier (L6) ; la table d'une scène, elle, s'annule (`scene.setting.set` est un pas) | toujours : un pas par geste, gestes fusionnés (T-EDI-4) |
| **Interface écrite par le module** | aucune (§3.6) | aucune : l'inspecteur lit la réflexion |

**Le cas courant, « une règle générale, une exception par objet »** : le réglage donne la valeur de tout le
projet ; la propriété de l'objet est facultative (`Option<…>` : vide = « suit le réglage ») et le panneau
Détails le dit (« suit le projet : 1,0 ») avec un lien vers la ligne de la fenêtre Réglages. Aucun réglage
ne s'écrit par objet : un réglage à clés n'a que des clés connues au démarrage (`reglages.md` §3.3), et un
réglage n'entre ni dans l'annulation ni dans le document.

### 3.8 Les bonnes pratiques retenues

| Pratique | Comment elle est tenue | Essai ou mesure |
|----------|------------------------|-----------------|
| **Une seule vérité** | le registre de l'hôte ; la fenêtre, un agent, un terminal passent par les mêmes commandes (DEC-072, REG-4) | garde `the_settings_window_calls_only_setting_commands` (L1) |
| **Rien pendant les images** | la fenêtre ne travaille qu'à un événement (entrée, réponse, sujet) ; aucune lecture de valeur par image ; fermée, elle ne coûte rien | `the_open_settings_window_at_rest_asks_no_image_and_no_call` (L1) |
| **Aucune allocation par image** | les lignes sont faites à l'ouverture (et à un changement de page ou de recherche, comme aujourd'hui) ; une réponse met à jour une ligne en place ; dessiner n'alloue rien | essais d'allocation existants de la fenêtre, plus `a_value_answered_updates_its_line_without_allocating` (L1) |
| **Aucun verrou** | la fenêtre ne partage aucune mémoire avec le registre ; le registre est à un seul propriétaire (`reglages.md` §3.10) | revue ; aucun `Mutex` dans les fichiers de la fenêtre |
| **Un geste, une écriture** | séance pendant le geste, `setting.save` à la fin (§3.3) | `a_drag_writes_the_project_file_once_with_one_previous_version` (L2) |
| **Écriture sûre** | `persist` du moteur : fichier temporaire, synchronisation, renommage, version d'avant gardée (`commandes.md` §3.4.1) ; un fichier changé sur le disque depuis sa lecture n'est jamais écrasé (`command.conflict`) | `a_project_file_changed_on_disk_is_never_overwritten` (L2) |
| **Rien de perdu** | une ligne que le moteur n'applique pas (nom inconnu, module absent, valeur refusée) reste dans le fichier (`reglages.md` §3.11) ; la fenêtre la montre dans le volet des fichiers (L6) | `a_line_of_an_absent_module_stays_in_the_project_file` (L4) |
| **Fichiers texte comparables** | TOML de l'auteur, une clé par ligne, triée, commentaires gardés ; une valeur changée est un diff d'une ligne ; fusion par clé (`setting.file.merge`, pilote de fusion de git) ; JSON personnel une clé par ligne | `a_value_changed_in_the_window_is_a_one_line_diff` (L2) |
| **Rien en silence** | masqué, ramené, refusé, en attente : toujours dit sur la ligne (REG-14) | essais de L2 et L3 |
| **Un fichier modifié à la main** | quand la fenêtre reprend la main (activation de sa fenêtre du système), un seul `setting.file.list` ; un fichier changé sur le disque montre un bandeau « Le fichier du projet a changé — Relire » (`setting.file.reload`) ; jamais de relecture automatique en plein geste | `a_file_changed_by_hand_is_offered_again_when_the_window_comes_back` (L6) |
| **Rejouable** | chaque geste est une suite de commandes au journal et dans la session (rejouée par script) | essai du rejeu d'une session de réglages (L2) |

### 3.9 Module au choix ou socle (DEC-101)

La fenêtre Réglages fait partie de l'éditeur (`t3dd_editor`), qui n'entre jamais dans un jeu livré
(T-EDI-2). Elle n'est pas un module à part : sans elle, l'éditeur n'a plus de moyen de régler, ce qui
contredirait la règle 10. Fermée, elle ne coûte rien (aucun fil, aucun abonnement : elle s'abonne à son
ouverture et se désabonne à sa fermeture). Le registre et ses commandes sont du socle (`reglages.md` §3.2).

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
| le fichier Global et le fichier du joueur, hors du projet | le dossier connu des données de l'application (`%APPDATA%`) | `$XDG_CONFIG_HOME` (Linux) ; sans objet sur Android (pas d'éditeur) | Application Support (macOS) ; sans objet sur iOS et iPadOS | sans objet (pas d'éditeur) | — | pas de dossier de configuration : rien de personnel n'est écrit et la fenêtre le dit (`setting.user_file` vide) | conçu sans être mesuré, sauf macOS (lu par `reglages.md` §3.11) |
| écrire un fichier sans le perdre | `persist` du moteur (renommage par-dessus, version d'avant gardée) | idem | idem | — | — | — (écrit par `commandes.md`) | mesuré ici (macOS), conçu sans être mesuré ailleurs |
| boîtes du système pour exporter et importer | `rfd` | `rfd` (portail) | `rfd` | — | — | le chemin tapé dans la commande | macOS ici ; l'éditeur ne tourne que sous macOS (`editeur.md` §3.16) |
| arrêter tout l'arbre d'un processus lancé (amendement 6, point 6 ; la crate du transport, demande T) | Windows : un objet de tâche qui tue tous ses processus à la fermeture de sa dernière poignée, l'enfant créé suspendu, mis dans la tâche puis repris (`process-wrap`) ; la fin attendue est celle de toute la tâche (`JobObjectChild::wait`) ; l'arrêt par `JobObjectHandle::terminate`, sûre, depuis le fil du transport ; Xbox : sans objet (pas d'éditeur) | Linux : un groupe à l'enfant (`process_group(0)`), la fin attendue sans récolte (`waitid`, `EXITED` et `NOWAIT`), `SIGKILL` au groupe (`rustix::process::kill_process_group`) avant la récolte ; Android : sans objet | macOS : comme Linux, une fin comptée seulement si `exited`, `killed` ou `dumped`, une pause déclarée pendant un gel venu du dehors ; iOS et iPadOS : sans objet | sans objet (pas d'éditeur) | — | aucun : sans groupe ni tâche, l'appel n'est pas lancé et rend `command.provider_failed` | macOS : essayé ici (`a_stopped_call_leaves_no_process_of_its_tree`) ; Linux et Windows : conçus sans être essayés, la CI les compile |

## 4. API publique

Aucune API publique entre crates : tout est dans `t3dd_editor`, et la fenêtre n'emploie que des
commandes. Esquisses internes (pour dire la forme, pas pour la figer) :

```rust
// crates/t3dd_editor/src/engine_host.rs (L1)
pub(crate) struct EngineHostLink { /* the host's command registry, the window's call source, the topics */ }
impl EngineHostLink {
    pub(crate) fn open(project: &Path, sets: &'static [&'static SettingSetDecl]) -> Result<Self, EngineError>;
    pub(crate) fn call(&mut self, name: &str, args_json: &str) -> CallTicket;   // never blocks
    pub(crate) fn take_answers(&mut self, out: &mut Vec<Answer>);              // filled again in place
    pub(crate) fn stop(self) -> StopReport;                                     // at the editor's close
}

// crates/t3dd_editor/src/settings_target.rs (L2)
pub(crate) enum SaveTarget { AllProjects, Project, Trial, Scene }   // AllProjects is shown "Global"
pub(crate) struct LineGesture { /* one value in flight, the last value waiting, the target */ }
```

## 5. Modèle d'exécution

| Travail | Fil | Quand |
|---------|-----|-------|
| boucle de service de l'hôte (tâche de réglages S1, commandes, modules S3) | le fil de l'hôte, nommé, créé par l'éditeur à son démarrage (L1) avant que l'ordonnanceur de l'hôte n'existe : un fil dédié listé (§3.2), le seul que ce design ajoute, retiré quand la demande H à `core.md` est tenue | à chaque appel, réponse de travail ou échéance ; il dort au repos (`docs/manual/settings-host.md`, « What it costs ») |
| écriture des fichiers | tâches de fond de l'ordonnanceur de l'hôte (`persist`) | après la pose dans la source |
| la fenêtre : lignes, contrôles, dessin | le fil principal de l'éditeur | à un événement ; le dessin, seulement quand une ligne change |
| la boucle de l'éditeur, réveillée par une réponse | le fil principal | quand la file de sortie de la source de la fenêtre reçoit une réponse ou un sujet |

Aucun point de synchronisation sur le chemin d'une image : la fenêtre envoie et lit des messages. La vue 3D
de l'éditeur, quand elle lira des réglages (pas 10 d'`editeur.md`), les lira dans les copies publiées de
son monde (`reglages.md` §3.9), jamais dans la fenêtre.

## 6. Mémoire

- Les lignes (une par réglage) sont faites à l'ouverture : nom, titre, mots de recherche, contrôle,
  marque de niveau, valeur en mots. Pour 10 000 réglages, de l'ordre de quelques mégaoctets `[à mesurer :
  bench/editeur-reglages, scénario « ouverture »]` ; rendues à la fermeture.
- Une réponse met à jour sa ligne en place (le texte de la valeur réécrit dans la place réservée de son
  champ, `TEXT_BYTES`) : **0 allocation** pour un nombre, un booléen, un choix ; un texte plus long que la
  place réservée alloue une fois, hors image.
- La provenance d'une ligne est lue au survol et gardée jusqu'à la fermeture ou au prochain
  `setting.changed` qui la touche.
- La file des réponses est vidée dans un tableau gardé (`take_answers`), jamais refait.
- **Un envoi pendant un geste n'alloue rien** : les arguments s'écrivent dans un tampon gardé par la ligne,
  et l'enveloppe est réemployée par le registre (`editeur.md` pas 1b, et l'amendement de `commandes.md`
  qu'il attend : l'enveloppe, la boîte des arguments et celle de la réponse rendues à la source et
  réemployées ; la copie JSON des arguments écrite dans la réserve du journal de la séance). **D'ici le pas
  1b**, chaque envoi alloue (`Registry::call` fait un `Box<Envelope>`, `gate.rs` l. 660 ; la copie JSON
  des arguments, l. 883 à 899 ; la boîte de la réponse, l. 902), au plus une fois par réponse revenue
  (une seule valeur en vol par ligne) : écart déclaré (§13.1), comme celui de la caméra d'`editeur.md`.
  L1 ne l'attend pas : sinon toute la suite des réglages, et le pas 3 derrière elle, attendraient un
  amendement d'un design validé. L'essai `a_settings_drag_allocates_nothing_per_value` entre avec celui
  des deux lots, L1 ou le pas 1b, qui est fusionné le second.
- Quand rien ne change : aucun appel, aucune réponse, aucune image.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | non | sans objet : la fenêtre ne tient aucune donnée de jeu ; ses lignes sont des valeurs simples, sans `Rc` ni `Arc` | revue |
| D2 | oui | la fenêtre ne fait pas attendre le fil principal : chaque appel rend aussitôt, la réponse revient plus tard ; l'hôte sert sur son propre fil | essai `the_window_never_waits_for_an_answer` (L1) : un hôte qui répond en 200 ms n'allonge aucune image de l'éditeur |
| D3 | non | sans objet : aucune simulation ni rendu ici | — |
| D4 | oui | aucune allocation par image ; une réponse scalaire n'alloue rien ; un envoi pendant un geste n'alloue rien dès le pas 1b d'`editeur.md` (d'ici là, au plus une allocation par réponse revenue, écart déclaré, §6) | `a_value_answered_updates_its_line_without_allocating` (L1) ; `a_settings_drag_allocates_nothing_per_value` (L1 ou pas 1b, le second fusionné) |
| D5 | oui | les formulaires viennent du schéma construit une fois au gel ; les textes de la réflexion seulement là où l'éditeur les lit (option `descriptions`) | essai du module d'essai (L4) |
| D6 | non | sans objet | — |
| D7 | non | sans objet | — |
| D8 | non | sans objet | — |
| D9 | non | sans objet | — |
| D10 | oui | changer un réglage ne demande ni compilation ni relance (sauf un réglage de build, dit) ; un rechargement de module se fait d'un bouton | essai `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (L3) |
| D11 | oui | une mire qui plante ne touche pas la fenêtre (elle tourne dans son programme, `mires.md` A1.2 D) ; un hôte qui refuse de démarrer laisse l'éditeur ouvert, la fenêtre disant pourquoi | essai `a_host_that_cannot_start_leaves_the_window_saying_why` (L1) |
| D12 | non | sans objet | — |
| D13 | oui | aucune lecture ni écriture de fichier sur le fil de la fenêtre : tout passe par l'hôte, en tâche de fond | revue ; essai `a_drag_writes_the_project_file_once_with_one_previous_version` (L2) |
| D14 | oui | tout reste dans `t3dd_editor` ; aucune API publique neuve ; aucun générique entre crates | revue ; C-1 de l'éditeur |
| D15 | oui | une valeur prend effet au lot de service suivant (sous une image en régime ordinaire, `reglages.md` §3.10) ; une seule valeur en vol par ligne : la dernière valeur n'attend jamais derrière une file | banc `bench/editeur-reglages`, scénario « glisser » : délai entre la valeur affichée et la valeur prise, p50 et p99 |
| D16 | oui | fenêtre ouverte au repos : ni image, ni appel, ni réveil ; une ligne n'est redessinée que si sa valeur ou sa marque change | `the_open_settings_window_at_rest_asks_no_image_and_no_call` (L1) |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| AUT-F19, AUT-F28 (provenance illisible, priorités à trous) | la marque de niveau et la provenance de chaque ligne (§3.5) | `each_line_names_the_source_that_gives_its_value` (L3) |
| CL-28 (refus par priorité au journal seulement) | l'essai à blanc nomme la source qui masquerait, avant l'écriture (§3.4) | `an_all_projects_value_under_a_project_value_says_so_before` (L2) |
| CL-33 (redémarrage attendu illisible) | les deux valeurs et la cible (§3.5) | essai de L3 |
| EDT-F12 (commandes d'interface sans nom) | la fenêtre n'appelle que des commandes nommées | garde de L1 |
| EDT-F28 (valeurs figées) | aucune liste de domaines ni de pages en dur ; un seul réglage neuf | garde `no_source_of_the_settings_window_names_a_domain` (L4) |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-REG-1` registre unique, lu sans coût | MUST | oui | la copie privée disparaît ; la fenêtre est un client du registre de l'hôte | mesuré ici après L1 |
| `T-REG-2` niveaux de rendu | MUST | plus tard (L8, après `niveaux-de-rendu.md`) | la page « Niveaux » par `setting.selector.list`, `setting.profile.*` | conçu sans être mesuré |
| `T-REG-3` couverture des réglages en CI | MUST | oui | C-9 inchangé (défaut, bornes, description) ; un réglage sans titre est compté et publié par `setting.coverage.check` (avertissement, jamais un échec ; demande B), visé à zéro après L4b | mesuré ici |
| `T-REG-4` schéma écrit dans le projet | SHOULD | oui (inchangé) | la fenêtre écrit par les commandes qui gardent la ligne `#:schema` | mesuré ici |
| `T-REG-5` lecture d'un réglage sans coût | MUST | sans objet ici | la fenêtre ne lit pas dans un système chaud | — |
| `T-PIL-1` registre de commandes unique | MUST | oui | la fenêtre n'emploie que des commandes `setting.*` | mesuré ici |
| `T-PIL-2` mode sans fenêtre | MUST | oui | tout ce que fait la fenêtre se fait sans elle, par les mêmes commandes | mesuré ici |
| `T-PIL-3` parité des surfaces | MUST | oui | aucune commande propre à la fenêtre pour un réglage | au pas 3 d'`editeur.md` |
| `T-PIL-5` texte non fiable marqué | MUST | oui | les valeurs venues d'un fichier sont montrées comme du texte, jamais jouées | mesuré ici |
| `T-EDI-3` toute action est une commande, l'auteur inscrit | MUST | oui | source d'appels de la fenêtre : auteur `Person`, origine `Local` | mesuré ici |
| `T-EDI-5` inspecteur par réflexion | MUST | frontière seulement (§3.7) | l'inspecteur est au pas 11 d'`editeur.md` | conçu sans être mesuré |
| `T-EDI-6` disposition, raccourcis, échelles : réglages de la personne ou du poste, jamais du projet | MUST | oui | les préférences de l'éditeur vont « En global » par défaut (choix du mainteneur ; source `all_projects`), une exception par projet dans le fichier du joueur de ce projet, hors du projet ; jamais `settings/project.toml` (§3.4) ; demande A | conçu sans être mesuré |
| `T-EDI-8` recherche par la même surface que `command.search` | SHOULD | en partie (L5) | la recherche de la fenêtre filtre ses lignes sur place ; `setting.search` reste la recherche des agents ; leurs résultats sont comparés par un essai | conçu sans être mesuré |

### État de l'art

Recherche faite le 2026-12-03.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Deux portées visibles (personne, espace de travail), un filtre « modifiés », une marque sur chaque réglage changé et une marque « modifié ailleurs » | éditeur de code de Microsoft, documentation « User and workspace settings » (https://code.visualstudio.com/docs/configure/settings, lue le 2026-12-03) ; notes de version 1.69 (https://code.visualstudio.com/updates/v1_69) | aucun en images par seconde ; la personne sait où va sa valeur et ce qui la cache | oui, dépassé : la hiérarchie Défaut < Global < Projet, la cible toujours visible, la marque de niveau et la provenance entière (§3.4, §3.5), les filtres `@modifié` et `@masqué` (L5) | essais de L2, L3, L5 |
| Réglages du projet écrits aussitôt dans le fichier de configuration par défaut du projet, à chaque changement ; certaines pages ne s'écrivent qu'au bouton « définir comme défaut » ; un fichier en lecture seule (gestion de versions) n'est pas écrit | documentation d'Epic « Project Settings » (https://dev.epicgames.com/documentation/unreal-engine/project-settings-in-unreal-engine, lue le 2026-12-03) ; « Configuration Files » (https://dev.epicgames.com/documentation/unreal-engine/configuration-files-in-unreal-engine) ; rapport UE-97273 (https://issues.unrealengine.com/issue/UE-97273) | aucun | oui, dépassé : une seule règle pour toutes les pages (aucune page à bouton), une écriture par geste au lieu d'une par changement, et un fichier qu'on ne peut pas écrire le dit sur la ligne (`command.conflict`, erreur de `persist`) | `a_drag_writes_the_project_file_once_with_one_previous_version` ; `a_project_file_that_cannot_be_written_says_so_on_the_line` (L2) |
| Réglages avancés cachés derrière un interrupteur ; flèche de retour au défaut par réglage ; valeurs par plateforme et par sorte de build par étiquettes | Godot, « Project Settings » (https://docs.godotengine.org/en/stable/tutorials/editor/project_settings.html) et « Feature tags » (https://docs.godotengine.org/en/stable/tutorials/export/feature_tags.html), lues le 2026-12-03 | aucun | flèche de retour : oui (existe) ; valeurs par plateforme : oui, par les fichiers de plateforme du moteur (L8) ; interrupteur « avancé » : **non** (rien n'est caché : la recherche et les filtres le remplacent, et cacher une valeur qui change l'image contredirait « tous les réglages en temps réel ») | — |
| Remplacer un fichier sans le perdre : fichier temporaire à côté, synchronisation, renommage, synchronisation du dossier | fil « How to write/replace files atomically? » (https://users.rust-lang.org/t/how-to-write-replace-files-atomically/42821), lu le 2026-12-03 | aucun en images ; aucune perte à une coupure | oui, déjà tenu par `persist` (`persist.sync`, `File::sync_all`, `crates/t3dd_command/src/persist.rs`) | essais de `persist` (existants) |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| une seule fenêtre Réglages à pages (Apparence, Navigation, Raccourcis, Rendu, Moteur, Compte, MCP), navigation à gauche, lignes à droite (`trillion3d-interface.md` §4.12, §7.6bis) | retenu : une fenêtre, l'aspect du web (DEC-081) ; les pages du moteur et des modules viennent des déclarations | essai du module d'essai (L4) |
| un module éteint fait disparaître ses pages de réglages (`trillion3d-interface.md` §7.6) | dépassé : pris mais éteint, il reste visible et réglable (`reglages.md` §3.2, demande du mainteneur) ; seul un module absent n'a pas de page | essai du module d'essai, état « éteint » (L4) |
| le piège « réglage sans effet » et la table des écritures par niveau (étude des niveaux de rendu, citée par `reglages.md` §3.4 et §3.14) | dépassé : la marque « Niveau X » et la provenance disent quel niveau donne la valeur ; une valeur à la main bat le niveau | `each_line_names_the_source_that_gives_its_value` (L3) |
| l'aide qui dérive du code (même étude, citée par `reglages.md` §3.14) | retenu : la bulle d'une ligne est la phrase de la déclaration, lue dans le schéma | essai du module d'essai |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| la fenêtre Réglages de l'éditeur | perdue | elle n'entre dans aucun jeu (T-EDI-2) |
| les fichiers qu'elle écrit (projet, plateformes) | gardés | leur conversion est à `export-web.md` (P8b), comme pour tout fichier de réglages |
| le fichier Global et le fichier du joueur de l'éditeur | perdus | ils ne quittent pas le poste ; Global n'entre jamais dans un jeu (§3.4bis) |

## 9. Surface de commande

La fenêtre n'a **aucune commande à elle pour écrire un réglage** : les deux commandes d'aujourd'hui
(`preview.setting.set`, `preview.setting.clear`, nommées `editor.setting.*` au pas 2 d'`editeur.md`)
disparaissent au lot L1, qui fait appeler à la fenêtre les seules `setting.*` dans la cible choisie (demande
E, versée dans `editeur.md` §9). Ce qu'elle appelle :

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `editor.settings.open` (existe ; tous ses arguments au pas 2 d'`editeur.md`, une seule extension) | `page?`, `search?`, `name?` (ouvrir sur cette ligne) | — | ouvre la fenêtre ou la ramène devant ; dès L4, `page` nomme une page tirée du schéma | non | — |
| `editor.settings.close` (existe) | — | — | ferme (comme OK, `mires.md` A1.2 F) | non | — |
| `setting.get_schema` | `format: index` | schéma et empreinte | les pages, les lignes, les contrôles | non | — |
| `setting.list` | `cursor?`, `limit?` | valeurs, source gagnante, unité, état du module | les valeurs à l'ouverture | non | — |
| `setting.get`, `setting.source.list`, `setting.pending.list` | `names` ; `name` | état, provenance, attentes | marque, bulle, attente | non | — |
| `setting.set`, `setting.clear` | `name`, `value`, `dry_run?` ; `names` pour `setting.clear` | état relu | la valeur pendant le geste (séance) ; la cible « Essai » | oui, retour par le résultat | `setting.changed` |
| `setting.save` | `names`, `to: all_projects \| project \| user`, `keep_in_session: false` | fichiers écrits | la fin d'un geste vers « Global » ou « Ce projet » ; « Mettre dans le projet » et « Mettre en global » d'une valeur d'essai | oui, retour par le résultat (`backup.restore`, puis `setting.import` des valeurs rendues) | `setting.file.changed` |
| `setting.project.set`, `setting.all_projects.set`, `setting.user.set` | `name`, `value`, `dry_run` | verdict, `setting.masked` | l'essai à blanc du début de geste (`dry_run: true`, rien d'écrit) ; « Mettre dans le projet » d'une valeur Global (`setting.project.set`) | oui, retour `backup.restore` (copie gardée) | `setting.changed`, `setting.file.changed` (hors essai à blanc) |
| `setting.project.clear`, `setting.all_projects.clear`, `setting.user.clear` | `names` | ce qui reparaît | « Revenir au niveau du dessus », « Retirer de… » | oui, retour `backup.restore` (copie gardée) | `setting.changed`, `setting.file.changed` |
| `scene.setting.set`, `scene.setting.clear` (L7) | `name`, `value` / `name` | valeur et source | la cible « Cette scène » ; un pas d'annulation | oui : un pas (`history.undo`), `scene.md` | `scene.changed`, `setting.changed` |
| `setting.platform.list`, `.set`, `.clear`, `.create` (L8) | `platform`, … | | « Pour une plateforme… » | `.list` : non ; les autres : oui, retour `backup.restore` (copie gardée) | idem |
| `setting.selector.list`, `setting.profile.list`, `.describe`, `.diff`, `.set` (L8) | | | la page « Niveaux » | `.set` : oui, retour `backup.restore` (copie gardée) ; les lectures : non | idem |
| `setting.machine.check` (L8) | `machines?`, `prefix?` | valeurs par machine synthétique | « Voir sur d'autres machines » | non | — |
| `setting.file.list`, `setting.file.reload`, `setting.file.check` (L6) | `path?` | fichiers, lignes gardées, changés sur le disque | le volet des fichiers, « Relire » | `.reload` : oui, retour par le résultat (`backup.restore` de la copie gardée quand le fichier avait changé) ; les lectures : non | `setting.file.changed` |
| `backup.list`, `backup.restore` (L6) | `path` ; la version choisie | versions d'avant ; fichier remis | « Versions précédentes… », suivi de `setting.file.reload {path}` | `.list` : non ; `.restore` : oui, les versions remplacées gardées à leur tour, `backup.restore {group}` de nouveau (`commandes.md`) | `setting.file.changed`, `setting.changed` |
| `setting.export`, `setting.import`, `setting.diff` (L6) | `path` (boîte du système) | fichier écrit ; valeurs posées dans la séance ; différences | le menu de la fenêtre | `export` sans `path` et `diff` : non ; `export {path}` sur un fichier qui existe : oui, retour `backup.restore` ; `import` : oui, retour par le résultat | `setting.changed` |
| `module.enable`, `module.disable` (L3) | `module` | | « Allumer », « Recharger le module » | `enable` : non ; `disable` : oui, retour `module.enable` (`core.md`) | `module.*` |
| `confirmation.list`, `confirmation.approve`, `confirmation.reject` (L9) | `token` | | les demandes d'un agent sur un réglage `admin` | `list` : non ; `approve` : selon la commande confirmée ; `reject` : oui, retour par le résultat (`commandes.md`) | `confirmation.resolved` |

La colonne reprend `reglages.md` amendement 23, `commandes.md`, `scene.md` et `core.md` ; la personne
devant l'éditeur n'a pas d'accord à donner pour une commande dont le retour est gardé.

**États lisibles sans la fenêtre** : la cible choisie (`setting.get {names: ["editor.settings.save_target"]}`),
les valeurs et leur provenance (les commandes ci-dessus) ; l'état de la fenêtre elle-même (ouverte, page,
ligne) entre dans `editor.state.get` au pas 3 d'`editeur.md`. Rien n'est accessible par la seule fenêtre :
la garde de L1 le tient.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `editor.settings.save_target` | choix : `auto`, `all_projects` (affiché « Global »), `project`, `trial` | `auto` ; le choix du mainteneur (questionnaire du 2026-12-03) : un réglage du moteur ou d'un module « Dans ce projet », une préférence de l'éditeur « En global » | — | — | utilisateur ; sources Global (`all_projects`, dès la demande A), joueur, séance ; un choix fait dans la fenêtre vit en séance et part à sa fermeture (§3.4) | immédiat | — |
| `editor.engine_host.start_wait_ms` (amendement 1, point 5) | entier, ms | 10 000 ; raisonnement : un démarrage de l'hôte lit la machine et les fichiers du projet, en parallèle de l'ouverture de la fenêtre ; la borne garde l'éditeur ouvrable sur une machine lente ou un disque qui ne répond pas ; à fixer par le banc `bench/editeur-reglages`, scénario « ouverture » | 100 à 120 000 | ms | globale ; sources ligne de commande et séance (lu avant que l'hôte ne réponde) | au prochain lancement | — |
| `editor.engine_host.stop_margin_ms` (amendement 2, point 15) | entier, ms | 2 000 ; à mesurer : dix fois ce que prend un arrêt de l'hôte dans les essais de la façade, sur une machine chargée ; ce que l'arrêt prend en plus du budget des fichiers de la personne (modules, ordonnanceur, journal) | 0 à 60 000 | ms | globale ; sources fichier du joueur et séance (`--host-stop-margin` l'écrit en séance, et passe donc devant le fichier) | lu au moment d'attendre (la fermeture, un hôte redémarré), tel que l'hôte le tient ; avant que l'hôte ne réponde, la ligne de commande sinon le défaut | — |
| `editor.engine_host.restart_wait_factor` (amendement 2, point 15) | entier, rapport | 4 ; raisonnement : la décision de l'agent qui conduit (revue du tour 4), quatre fois l'attente d'une fermeture | 1 à 100 | rapport | globale ; sources fichier du joueur et séance (`--host-restart-factor` l'écrit en séance) | lu au moment d'attendre, tel que l'hôte le tient | — |
| `editor.engine_host.events_per_read` (amendement 2, point 19) | entier, compte | 64 ; raisonnement : une page d'une rafale d'écritures, de l'ordre d'une page de `setting.list` | 1 à 4 096 | événements | globale ; sources fichier du joueur et séance | à la lecture suivante | — |
| `editor.dev_tools.repository` (amendement 6, point 5, brouillon ; construction `dev-tools` seulement) | chemin ou `auto` | `auto` : un mot du réglage, comme `dev.check.shell` ; le fournisseur `dev` applique la règle, jamais le registre : le premier dossier au-dessus du programme de l'éditeur qui tient l'outillage du dépôt (un `Cargo.toml` à côté de `xtask/Cargo.toml`) ; raisonnement : un éditeur construit dans le dépôt ou dans un de ses arbres de travail trouve le sien | **bornes** : `auto`, ou un chemin absolu d'un octet à la longueur d'un chemin du moteur, sans caractère de contrôle ; **vérifié par le fournisseur, hors des bornes** : le dossier existe et tient l'outillage | octets | globale ; sources Global, fichier du joueur, séance (la famille `editor.*`) ; **`admin`** : il choisit où un programme est lancé ; un agent l'écrit après l'accord d'une personne | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` (« Réessayer ») | — |
| `editor.dev_tools.call_wait_ms` (amendement 6, point 4, brouillon ; construction `dev-tools` seulement) | entier, ms | 600 000 ; raisonnement : le premier appel après un changement de l'outillage le reconstruit, ce qui prend des minutes sur une machine chargée ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, premier appel » (L10), son p99 avec la marge que sa fiche justifie | 1 000 à 3 600 000 (la borne haute sert aussi au nettoyage du dossier temporaire, point 4) | ms | globale ; sources Global, fichier du joueur, séance | à l'appel suivant | — |
| `editor.dev_tools.queue_capacity` (amendement 6, point 4, brouillon ; construction `dev-tools` seulement) | entier | 64 ; raisonnement : la page a trente-trois lignes, chacune au plus un essai à blanc en vol, plus ses lectures ; le double laisse la place à un agent qui appelle en même temps ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, appel » (L10), la plus longue liste d'attente vue sous une rafale d'un agent ; au-delà, `command.busy` | 1 à 4 096 | appels | globale ; sources Global, fichier du joueur, séance | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` | — |
| `editor.dev_tools.stopped_look_ms` (amendement 6, point 6, brouillon ; construction `dev-tools` seulement) | entier, ms | 100 ; raisonnement : un gel ne vient que du dehors et dure le temps d'une main (un `SIGSTOP` puis un `SIGCONT`) ; une pause courte ne prend presque rien à un cœur pendant le gel, et la fin d'un enfant dégelé se voit en moins d'un dixième de seconde ; sans gel, cette pause n'existe pas | 10 à 10 000 ; le minimum garde un enfant gelé longtemps de faire tourner le fil d'attente à vide | ms | globale ; sources Global, fichier du joueur, séance | à la prochaine pause | — |
| `editor.dev_tools.error_tail_bytes` (amendement 6, point 4, brouillon ; construction `dev-tools` seulement) | entier, octets | 4 096 ; raisonnement : la fin d'une erreur de compilation, une cinquantaine de lignes de quatre-vingts caractères, assez pour dire pourquoi l'outil n'a pas été construit, sans faire d'une réponse un journal | 0 à 65 536 | octets | globale ; sources Global, fichier du joueur, séance | à l'appel suivant | — |

Repris tels quels, sans nouveau nom : `setting.user_save_delay_ms` (la fin d'un geste au clavier ou à la
molette), `setting.list_page_size` (la taille des pages lues à l'ouverture), `persist.backups_kept` (le
nombre de versions d'avant), `engine.stop.user_files_budget_ms` (l'attente des fichiers personnels à la
fermeture). Les tailles de la fenêtre et de ses champs sont des réglages `editor.*` et `controls.look.*`
d'`editeur.md`, déclarés aux lots E1 et E2.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| une valeur en vol par ligne | 1 | une règle de forme : la dernière valeur remplace celle qui attend ; deux en vol pourraient arriver dans le désordre |
| les quatre cibles | Global, Ce projet, Essai, Cette scène | elles nomment des sources de `reglages.md` §3.4 (Global par la demande A), dont le nombre et l'ordre sont une constante de ce design-là |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| la fenêtre Réglages branchée sur le moteur | fenêtre du système | `t3dd_editor` | L1 | `setting.get_schema`, `setting.list`, `setting.set`, `setting.clear` |
| la hiérarchie et la cible « Global · Ce projet · Essai », l'écriture une fois par geste, le retour d'un niveau | en-tête de la fenêtre | `t3dd_editor` | L2 | `setting.save`, `setting.*.set` à blanc, `setting.*.clear` |
| l'unité, la place de la marque, du nom technique et du cadenas dans la ligne, l'étiquette | composants | `t3dd_controls` | L2b | — |
| la ligne lisible (nom traduit, description, contrôle de formulaire, unité), la marque de niveau, la provenance, l'attente, le module éteint | lignes, bulles, bandeau | `t3dd_editor` | L3 | `setting.source.list`, `setting.pending.list`, `module.*` |
| les titres courts et les catégories de chaque réglage | déclarations des crates | les crates qui déclarent | L4b | — |
| les pages des modules | liste de pages | `t3dd_editor` | L4 | `setting.get_schema`, `module.list`, `module.describe` |
| la recherche et ses filtres | champ de recherche | `t3dd_editor` | L5 | — (sur les lignes) |
| versions d'avant, fichiers, export | menu de la fenêtre, volet, alerte du système | `t3dd_editor` | L6 | `backup.*`, `setting.file.*`, `setting.export`, `.import`, `.diff` |
| « Cette scène » | cible | `t3dd_editor` | L7 | `scene.setting.*` |
| plateformes, niveaux, autres machines | pages et menu de ligne | `t3dd_editor` | L8 | `setting.platform.*`, `setting.profile.*`, `setting.machine.check` |
| demandes des agents | ligne et notification du système | `t3dd_editor` | L9 | `confirmation.*` |
| la page « Développement » : les réglages de l'outillage du dépôt (amendement 6, brouillon ; construction `dev-tools` seulement) | page de la fenêtre, la dernière de la liste | `t3dd_editor` | L3c | `command.provider.enable`, `.list` (demande P (4)) ; puis les commandes fédérées de l'outillage, par le registre de l'hôte : `dev.setting.describe`, `.list`, `.source.list`, `.set` (et son essai à blanc), `.clear`, `.save` (demande Q), nommées par le catalogue lu |

Composants : la ligne est un `SettingLine`, la cible un choix existant, la provenance une bulle et un volet
faits des composants de la liste (`editeur.md` §3.5). Se demandent à l'agent des composants, jamais dessinés
sur place (DEC-265) : **l'unité** derrière un nombre et un curseur (`NumberSpec`, curseur) ; **dans
`SettingLine`**, la place d'une marque de niveau après le nom, d'une seconde ligne en petit pour le nom
technique, et d'un glyphe (le cadenas) ; **une étiquette** qui ne se joue pas (le `Chip` est un bouton de
filtre). Ils sont le lot L2b (§14).

## 10. Stack et dépendances

Une dépendance neuve pour la crate, déjà dans son arbre : `serde_json` (amendement 1, point 3). La fenêtre emploie aussi ce que l'éditeur et le moteur ont déjà : `t3dd_engine` (la
façade, déjà une dépendance de l'éditeur pour ses ensembles), `t3dd_command`, `t3dd_settings`, `rfd` pour
les boîtes du système (déjà retenue par `editeur.md` §10).

| Besoin du moteur (et le chantier où il arrive) | Candidate retenue | Autre candidate | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|-----------------|-----------------------------------------------|
| un hôte du moteur dans l'éditeur (P3b) | la façade `t3dd_engine::start_declaring` (amendement 1, point 1 ; `core.md` amendement 63) | refaire le démarrage dans l'éditeur | la façade fait tout (faits, fichiers, déclarations des modules, gel, service) |
| lire le schéma JSON de `setting.get_schema` (P3b) | `serde_json` (amendement 1, point 3) | une forme typée de l'index, demandée à `reglages.md` | — |
| boîtes « exporter » et « importer » (P3b) | `rfd` (déjà là) | — | — |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `serde_json` (amendement 1, point 3) | 1.0.154 (`[workspace.dependencies]`) | `preserve_order`, `float_roundtrip` (celles du workspace) | MIT OR Apache-2.0 | `foldhash`, `indexmap`, `itoa`, `memchr`, `serde`, `serde_core`, `zmij` (`Cargo.lock`) : permissives, déjà admises par `cargo deny` dans l'arbre du workspace (liste blanche de `deny.toml`) | retenue ; déjà dans l'arbre de l'éditeur par `t3dd_command` et `t3dd_reflect` |
| `process-wrap` (amendement 6, point 6 ; la crate du transport, demande T, sous Windows seulement) | `=11.1.0`, épinglé dans `[workspace.dependencies]` | `default-features = false`, `std`, `job-object`, `kill-on-drop` ; dépendance de la seule cible `cfg(windows)` | MIT OR Apache-2.0 | sous Windows : `windows` 0.101 et ses crates (`windows-core`, `windows-link`, `windows-result`, `windows-strings`, et deux macros procédurales, `windows-implement`, `windows-interface`), `indexmap` (déjà dans l'arbre) : MIT OR Apache-2.0 ; `nix`, tiré par `std` sous Unix seulement, n'entre pas (la crate ne prend `process-wrap` que sous Windows) | retenue ; le relecteur de la troisième conformité de l'amendement 6 a fait tourner `cargo deny` dans un projet d'essai jetable, avec le `deny.toml` du dépôt, en tirant `process-wrap` 11.1.0 (`std`, `job-object`, `kill-on-drop`) sous Windows : `bans ok, licenses ok, sources ok`, puis a effacé le projet et le cache ; téléchargement soumis à l'accord du mainteneur (condition de départ de L3c) ; coût de construction (D5) au point 14 |
| `rustix`, option `process` (amendement 6, point 6 ; la crate du transport, sous Unix seulement) | la clé de l'espace de travail (1.1.6) | l'option `process` ajoutée dans la ligne de la crate (les options s'ajoutent à celles de la clé : `thread`, `std`, `time`) ; dépendance de la cible `cfg(unix)` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | aucune crate de plus : l'option ne tire que du code de `rustix` | retenue ; déjà admise par `cargo deny` dans l'arbre |

### Frontières non Rust

Aucune. La fenêtre est du Rust sûr ; ce qui touche au système passe par `rfd` et `winit`, déjà retenus par
`editeur.md`.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Garder la copie privée du registre dans l'éditeur | elle existe, elle marche pour montrer | elle montre des valeurs que le moteur ne prend pas, ne lit aucun fichier, n'enregistre rien : deux vérités (DEC-072, REG-4) |
| Écrire le fichier à chaque valeur d'un geste | le plus simple ; l'éditeur étudié écrit à chaque changement | des dizaines d'écritures et de versions d'avant par geste, `persist.backups_kept` vidé de ses vraies versions ; rien de plus pour la personne |
| Tout en séance, avec un bouton « Enregistrer » (ou Appliquer) | aucune écriture involontaire | contraire à `mires.md` A1.2 F et à la logique de l'éditeur étudié (§17.11) ; une valeur perdue à la fermeture surprend |
| La source la plus forte admise par défaut (`mires.md` A1.2 E (1) : séance d'abord) | tout réglage se change, sans question de cible | presque tout irait en séance et serait perdu à la fermeture : la question du mainteneur (« comment on le save ») resterait sans réponse ; remplacée par la cible (demande D, §13.5) |
| Global dans la couche du joueur (un second fichier du joueur, commun à tous les projets) | la source existe ; aucune constante du registre ne bouge | elle est au-dessus du projet : une valeur globale battrait le projet, contre la hiérarchie choisie (« Default > global > projet ») ; et un jeu livré lit cette couche |
| Global comme la part la plus basse de la couche du projet | aucune source neuve | la couche du projet refuse `editor.*` (T-EDI-6), or les préférences de l'éditeur sont le premier usage de Global ; et ce qui est rangé « projet » se cuit dans le jeu livré, alors que Global ne doit jamais y entrer |
| Nommer la source `global` dans le code et les commandes, comme le mot affiché | le mot du mainteneur, partout le même | `global` nomme déjà une portée du même registre (`scope = global`, `x-t3dd-scope`) : un schéma dirait deux choses sous un mot ; le mot affiché reste « Global », le code dit `all_projects` (§3.4bis) |
| Faire attendre L1 au pas 1b (aucune allocation par envoi dès le premier jour) | aucun écart d'allocation, même déclaré | le pas 1b attend un amendement de `commandes.md`, design validé : toute la suite des réglages et le pas 3 derrière elle attendraient ; l'écart est borné (au plus une allocation par réponse revenue, hors des images), déclaré et fermé au pas 1b, comme celui de la caméra (§6) |
| Global comme une part du défaut (des « défauts du poste ») | aucune source neuve | « la valeur déclarée est celle qui tourne » (CL-31) ne serait plus vraie ; la provenance ne distinguerait plus le code d'un fichier de la personne |
| Deux fenêtres, « Réglages du projet » et « Préférences », comme l'éditeur étudié | sa logique sépare les deux | l'apparence est celle du web, une fenêtre à pages (DEC-081) ; la séparation se garde par les deux familles de pages et la cible visible ; tranché par le mainteneur (une fenêtre à pages comme le web, §13.4) |
| Une interface de réglages écrite par chaque module | chaque module saurait au mieux se montrer | des centaines de panneaux à écrire et à tenir ; contraire à REG-9 et à DEC-265 ; la demande du mainteneur |
| Cacher les réglages d'un module éteint, comme le web | moins de lignes | `reglages.md` §3.2 : un module éteint a ses réglages et ils s'écrivent ; on prépare un module avant de l'allumer |
| Lire le registre directement depuis la fenêtre (une référence partagée) | une réponse sans attendre un lot | un verrou ou une copie de plus ; ce qu'un agent voit différerait de la fenêtre |
| Relire les valeurs à chaque image | toujours à jour | travail quand rien ne change (D16) ; les sujets `setting.changed` disent exactement quoi relire |
| Surveiller les fichiers sur le disque | un changement à la main se verrait seul | c'est P4 (`reglages.md` §1) ; un contrôle à la reprise de la fenêtre suffit, sans fil ni réveil |
| Des réglages par objet (une clé par maillage, par sonde) | une seule fenêtre pour tout | les clés d'un réglage sont connues au démarrage ; un objet a sa place dans la scène, avec l'annulation (§3.7) |
| Un interrupteur « réglages avancés » qui cache des lignes | moins de lignes au premier regard | « tous les réglages en temps réel » ; la recherche et les filtres trouvent sans rien cacher |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5, la fenêtre au repos | fenêtre ouverte 60 s sans entrée : images demandées, appels envoyés, réveils | `the_open_settings_window_at_rest_asks_no_image_and_no_call` (L1) | 0 image, 0 appel |
| C-2, zéro allocation | dessiner la fenêtre déjà vue ; une réponse scalaire appliquée à sa ligne ; une valeur envoyée pendant un geste | essais d'allocation existants ; `a_value_answered_updates_its_line_without_allocating` (L1) ; `a_settings_drag_allocates_nothing_per_value` (L1 ou pas 1b d'`editeur.md`, le second fusionné) | 0 |
| C-10, aucune image perdue | la mire `editor-cadence` en plein écran, fenêtre Réglages ouverte, un curseur tiré 10 s | `bench/editeur-reglages`, scénario « glisser sous la mire » | aucun écart entre deux images au-delà de 1,5 période |
| délai d'effet | entre la valeur affichée par le curseur et la valeur prise par l'hôte (`setting.changed`) | `bench/editeur-reglages`, scénario « glisser » | p50 et p99 publiés ; p99 sous une période de l'écran proposé, à confirmer par la mesure |
| une écriture par geste | glisser 2 s, puis relâcher : écritures du fichier et versions d'avant | `a_drag_writes_the_project_file_once_with_one_previous_version` (L2) | 1 écriture, 1 version d'avant |
| ouverture | temps de la première page affichée et de toutes les pages, pour 1 000 et 10 000 réglages (un module d'essai qui en déclare autant) | `bench/editeur-reglages`, scénario « ouverture » | publié ; aucune image de l'éditeur allongée pendant l'ouverture |
| l'outillage dans l'éditeur (amendement 6, brouillon ; construction `dev-tools` ; après L3c) | le temps du premier appel d'une commande fédérée après un changement de `xtask` (il le recompile), machine au calme puis chargée ; le p50 et le p99 d'un appel chaud ; la plus longue liste d'attente du transport sous une rafale d'un agent | `bench/editeur-reglages`, scénarios « outillage, premier appel » et « outillage, appel » | publiés dans le résultat du banc et sa fiche ; fixent `editor.dev_tools.call_wait_ms` (p99 du premier appel, avec sa marge) et `editor.dev_tools.queue_capacity` ; disent si le départ de `cargo` à chaque appel domine (amendement 6, point 4) |
| C-8, couverture de commande | chaque geste de la fenêtre est un appel nommé ; aucune commande propre à la fenêtre pour un réglage | garde `the_settings_window_calls_only_setting_commands` (L1) ; parité du pas 3 | 100 % |
| C-9, couverture des réglages | chaque réglage a un défaut, des bornes et une description (C-9 inchangé) ; un réglage sans titre est compté et publié par `setting.coverage.check` (avertissement, jamais un échec) | `setting.coverage.check` | 100 % pour C-9 ; le nombre sans titre publié, visé à zéro après L4b |
| module au choix (DEC-101) | module d'essai absent, éteint, allumé | `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` (L4) | absent : aucune ligne ; éteint : page et bandeau, écriture faite avec `setting.module_off` ; allumé : page |

Toute mesure de cadence se fait en plein écran, à la définition de l'écran, machine au calme, sa charge
écrite avec le chiffre (DEC-285). Le banc `bench/editeur-reglages` est écrit par un agent de mesures après
L2 ; sa fiche dit la machine, la commande et le commit.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Règle | Se ferme au |
|-------|-------|-------------|
| la fenêtre lit une copie privée qui ne prend aucun fichier, et ses valeurs ne font rien | REG-4, DEC-072 | L1 |
| le choix « Projet / Cette scène » ne change pas où l'on écrit, et sa bulle le promet | REG-14 | L2 (et L7 pour la scène) |
| la bulle d'une ligne de compilation dit « fixé par les fichiers du projet » | REG-7 | L3 |
| les pages rangent les domaines par une liste écrite à la main | EX-24, REG-9 | L4 |
| les titres sont les noms techniques, en anglais ; aucun réglage du dépôt ne déclare de titre | REG-9 | L3 (la ligne les montre), L4b (les titres écrits), avec les demandes B et G (§13.4, question 3 tranchée) |
| les commandes `setting.*` de l'éditeur n'atteignent pas encore le terminal ni MCP | règle 09 | pas 3 d'`editeur.md` |
| entre L1 et le pas 3, deux registres de commandes dans le processus (celui de l'éditeur pour `editor.*`, celui de l'hôte pour `setting.*`), aucun ouvert au dehors | T-PIL-1, DEC-072 | pas 3 d'`editeur.md` (demande C tenue) |
| un envoi pendant un geste alloue (l'enveloppe, la copie JSON, la réponse), au plus une fois par réponse revenue | D4, C-2 | pas 1b d'`editeur.md` (§6) |
| le fil de l'hôte est créé par l'éditeur, hors de l'ordonnanceur (listé, §3.2) | règle 07, « Concurrence » | demande H à `core.md` tenue |

### 13.2 Ce qui n'est pas mesuré

Le délai d'effet, le coût d'ouverture et le comportement sous la mire : rien n'est encore écrit. Rien sous
Windows ni Linux (l'éditeur ne tourne que sous macOS).

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| l'hôte du moteur dans l'éditeur se dispute la fenêtre ou le fil principal (macOS veut l'interface sur le fil principal) | la boucle de service sur un fil à elle, le serveur de l'hôte étant le pont de l'éditeur ; essai `a_host_that_cannot_start_leaves_the_window_saying_why` et l'auto-essai en fenêtre |
| deux registres de commandes dans un processus (celui de l'éditeur, celui de l'hôte) brouillent la parité | demande C (§13.5), accordée par `editeur.md` : le pas 3 ne part qu'elle tenue, y fait entrer `editor.*` dans le registre de l'hôte et ouvre le lien de l'hôte, son critère étant « `editor.*` et `setting.*` atteints par le même lien » ; d'ici là, aucun des deux n'est ouvert au dehors |
| le registre de l'hôte n'accepte pas une piste servie par un autre fil que sa boucle de service (la session de l'éditeur, sur le fil de la fenêtre) | `[à vérifier au départ du lot de la demande C]` ; la demande C le nomme ; à défaut, l'éditeur passe ses commandes par la file de son pont et les applique à sa frontière, sans second registre |
| le pas 1b tarde (il attend un amendement de `commandes.md`) | L1 ne l'attend pas ; l'allocation par envoi est bornée et déclarée (§6, §13.1) |
| la réponse d'un appel arrive tard sur un hôte chargé (une page de 10 000 lignes) | les pages s'affichent au fil des réponses ; banc « ouverture » ; un seul appel en vol par ligne |
| un fichier du projet tenu en lecture seule par un outil de versions | `persist` refuse, la ligne le dit, la valeur reste en séance (rien n'est perdu) |
| le mainteneur veut une autre cible par défaut | un seul réglage (`editor.settings.save_target`) |

### 13.4 Questions pour le mainteneur : tranchées le 2026-12-03

Les quatre questions du brouillon sont fermées par les choix du mainteneur (ses mots en tête du design) :

| Question | Sa réponse | Où elle est versée |
|----------|------------|--------------------|
| 1. Où va une valeur changée, sans rien choisir ? | « **Dans ce projet** » pour un réglage du moteur ou d'un module | §3.4 ; défaut `auto` de `editor.settings.save_target` |
| 2. Les préférences de l'éditeur (thème, langue, disposition, raccourcis) : tous les projets ou par projet ? | « **En global** », un projet pouvant en changer une pour lui ; la hiérarchie « Default > global > projet » | §3.4, §3.4bis ; demande A |
| 3. Les noms des réglages | lisibles, « avec une description », traduits | §3.5 ; demandes B et G |
| 4. Une fenêtre ou deux ? | une fenêtre à pages, comme le web, « en utilisant les components de forms » | §3.5, §3.6 |

Plus aucune question ne reste ouverte dans ce design. Un point à dire au mainteneur, sans question : une
préférence d'éditeur changée « pour ce projet » reste chez la personne (le fichier du joueur de ce projet,
hors du projet), parce que T-EDI-6 (MUST) interdit qu'une disposition, des raccourcis ou une échelle entrent
dans le projet versionné ; s'il voulait une préférence imposée à toute l'équipe d'un projet, ce serait un
changement de T-EDI-6, à décider par lui.

### 13.5 Ce que ce design demande aux autres designs

Écrit comme demandes ; aucun design validé n'est modifié ici. `editeur.md`, brouillon comme celui-ci, a été
accordé le même jour : sa part des demandes C, E et H y est versée (son §5, son §9, son §13.5, son §14.2).

| Design | Demande |
|--------|---------|
| `reglages.md` (**demande A**, rendue nécessaire par le choix du mainteneur « Default > global > projet » ; **à valider par le mainteneur** : elle change une promesse d'un design validé, « six sources ») | **une source neuve, affichée « Global », nommée `all_projects` dans le code et les commandes** (`global` nomme déjà une portée, §3.4bis), au rang 2, entre le défaut déclaré et le projet : la hiérarchie devient défaut < Global (`all_projects`) < projet < plateforme < scène < utilisateur (le joueur) < séance. (1) **Ce qu'elle est** : les choix d'un auteur pour tous ses projets, sur son poste ; un fichier TOML de l'auteur, `<dossier de configuration de l'utilisateur>/t3dd/all-projects.toml` (racine logique `user:`), lu et édité comme les fichiers de l'auteur (`toml_edit`, commentaires et ordre gardés, une clé par ligne, version d'avant gardée) ; son chemin est le réglage `setting.all_projects_file` (dérivé de `os.user_config_dir`, vide = pas de source Global, marqué `admin` comme `setting.user_file`, puisqu'il décide d'où viennent des valeurs) ; dans le code, `Source::AllProjects`. (2) **Où elle existe** : dans un hôte de développement seulement (éditeur, outil, jeu lancé par l'outil, programmes des mires) ; derrière `setting.author_files` ; **jamais lue par un jeu livré, jamais cuite dans sa table** (`reglages.md` §3.11). (3) **Ce qu'elle admet** : la déclaration ajoute `all_projects` à ses sources ; règle par défaut de la macro : un réglage qui admet `project`, et la famille `editor.*` et `controls.look.*` (qui n'admettent pas `project`), l'admettent ; **un réglage `simulation` ne l'admet jamais** (deux auteurs d'une même partie verraient deux mondes ; `setting.source_not_allowed`), ni un réglage de compilation. (4) **Commandes** : `setting.all_projects.set`, `setting.all_projects.clear` (classe `persist`, essai à blanc, retour `backup.restore`, comme `setting.project.*`) ; `setting.save {to: all_projects}` ; `setting.source.list` et `position` nomment `all_projects` avec son fichier et sa ligne ; `setting.export` le montre ; le filtre `@source:all_projects`. (5) **Pourquoi ni dans la couche du joueur ni dans celle du projet** : la couche du joueur est au-dessus du projet, contre la hiérarchie choisie, et un jeu livré la lit ; la couche du projet est partagée et versionnée, et refuse `editor.*` (§3.4bis). (6) **Ce que touche cette constante** : le nombre et l'ordre des sources (`reglages.md` §9, « Constantes gardées en dur ») ; l'insertion sous le projet ne change le sens d'aucun fichier existant, puisque l'ordre relatif des six sources reste le même ; les douze positions de §3.4 en deviennent quatorze (`all_projects` : directes, puis profils choisis). (7) **Essais demandés** : `all_projects_is_under_project_and_over_default`, `all_projects_never_read_by_a_shipped_game`, `simulation_setting_refuses_all_projects`, `all_projects_file_keeps_comments`, `a_project_value_beats_the_all_projects_one`. |
| `reglages.md` (**demande B**) | §3.14 : le schéma porte, pour chaque réglage, son **titre**, sa **catégorie**, son **ordre** et son **indice d'affichage** (les textes de la réflexion, `editor(title, category, order, display)`), et pour chaque ensemble son titre, dans la forme `index` ; `setting.coverage.check` compte et publie un réglage sans titre (avertissement, jamais un échec : C-9 ne change pas). La réflexion a la place de ces textes (`FieldTexts::title`, `category`, `order`, `display`) ; aucun réglage n'en déclare aujourd'hui : chaque crate qui déclare des réglages ajoute leurs titres et catégories, par une demande à son design (lots listés au §14, ligne L4b) |
| `core.md` (**demande C**, accordée par `editeur.md`, qui la porte aussi à son §13.5) | un seul registre de commandes par processus, celui de la façade : (1) `HostLaunch` prend les ensembles de commandes du programme (un champ, comme `sets` pour les réglages), et les commandes `editor.*` s'y inscrivent ; (2) le programme y a sa piste, dont il appelle lui-même la frontière sur son fil (l'éditeur : la session, sur le fil de sa fenêtre), la boucle de service de l'hôte servant le reste ; (3) le lien de l'hôte sert l'une et l'autre : un appel du terminal, de MCP ou d'UTCP atteint `editor.*` et `setting.*` par le même lien. `[à vérifier au départ de son lot : que le registre accepte une piste servie par un autre fil que la boucle de service]`. Jusque-là, l'éditeur garde son registre pour `editor.*`, la fenêtre appelle celui de l'hôte pour `setting.*`, et aucun des deux n'est ouvert au dehors ; le pas 3 d'`editeur.md` part la demande tenue |
| `mires.md` amendement 1 (**demande D**) | A1.2 E (1) : la fenêtre écrit dans la **cible choisie** (§3.4 de ce design), pendant le geste par la séance, à la fin par `setting.save` ; E (2) et E (3) inchangés, l'éditeur envoyant aux enfants `setting.file.reload {path}` puis `setting.clear {names}` quand une valeur passe de la séance au fichier. **A1.4 et la part « écriture des fichiers » du temps 1 passent à L1 et L2 de ce design** : le temps 1 ne garde que l'enfant `p2-image-d-essai`, sa relance et son image ; ses essais `the_settings_window_shows_every_set_its_modules_declare` et `every_setting_but_a_build_one_is_written_by_the_window` deviennent ceux de L1 et L2. A1.2 I et la table des commandes : `preview.setting.clear` devient `setting.clear` et la commande de la cible (L1 retire les deux commandes de l'éditeur). Le temps 0 n'écrit aucun fichier (la séance de la copie privée, comme aujourd'hui) ; le temps 1 part après L1 (`editeur.md` §14.2) |
| `editeur.md` (**demande E**, versée le 2026-12-03) | §9 : `editor.setting.set` et `editor.setting.clear` retirées au lot L1, la fenêtre n'appelant plus que `setting.*` dans la cible choisie ; §14.2 : les lots de ce design ont leur place dans la file unique de l'éditeur, calibreur compris |
| `application-native.md`, à écrire en P7 (**demande F**) | la préparation d'un jeu livré liste les réglages dont la valeur effective, dans l'hôte de développement de la personne qui prépare, vient de la source Global (`all_projects`) : le jeu livré ne les aura pas ; elle propose de les mettre dans le projet (`setting.project.set`) ou de partir sans eux |
| `interface-de-jeu.md` (**demande G**) | le titre court et la phrase d'un réglage ont des clés de message tirées de son nom (par exemple `setting.<nom>.title`, `setting.<nom>.help`), le texte anglais de la déclaration servant de source ; un module livre leurs traductions dans ses fichiers de messages (§3.8 de ce design-là) ; l'éditeur les lit par `t3dd_ui_text`, sans table de mots par module dans `t3dd_editor` ; d'ici là, le titre anglais du code |
| `reglages.md` (**demande I**, amendement 3 de ce design ; la note de `presentation.md` 17.14 la rend nécessaire) | §3.14 : la déclaration d'un réglage peut nommer **sa note** : le nom d'une commande d'état de son module et le sujet qui la fait relire ; le schéma les porte (`x-t3dd-note: {status, topic}`). La commande rend `{sentence, action: {words, calls: [{name, args}]}}` ou rien. Sans note déclarée, rien ne change |
| `reglages.md` (**demande K**, amendement 4 de ce design, brouillon) | le plan de l'essai à blanc d'une écriture d'un fichier (`setting.project.set`, `setting.all_projects.set`) porte le masque en forme typée (un champ `masked_by` : le code `setting.masked`, la position qui masque et sa valeur) ; `setting.save {to: user}` rend les états relus comme les autres écritures ; `Cleared`, `setting.save` et `setting.get` portent une version ; un enregistrement se conditionne à une version (`if_version`) ; d'ici là, la fenêtre lit la ligne du plan qui commence par `MASKED_PLAN` (exportée par le registre) et relit la ligne par `setting.get` |
| `core.md` et `editeur.md` (**demande H**) | `editeur.md` (versée) : son §5 liste le fil de l'hôte, et le critère de son pas 8 se lit « hors du journal et du fil de l'hôte du moteur (`editeur-reglages.md` §3.2) ». `core.md` : une forme de la façade qui ouvre la boucle de service sur un fil dédié de son propre ordonnanceur et rend la main à l'appelant ; elle tenue, l'éditeur ne crée plus ce fil |
| `reglages.md` (**demande O**, amendement 6 de ce design, brouillon ; lot `reglages-reponses-publiques`) | **une seule fonction publique par réponse, sur un registre gelé, que les commandes de l'hôte appellent aussi** : la page de `setting.list` (sa taille passée en argument), la provenance de `setting.source.list`, le plan d'une écriture d'un fichier de l'auteur ; `observe::list` et `observe::source_list` n'emploient du service que son registre. Et **une fonction neuve**, `write_author_values` : plusieurs valeurs posées ou retirées dans un fichier de l'auteur, en une écriture, commentaires et ordre gardés, que **l'hôte prend aussi** pour l'étape « fichier » de `setting.save {to: project}`, `setting.project.set` et `.clear` (`commands/edit.rs`). `SettingsCatalog::freeze(…).schema()` est déjà public. Fichiers : `crates/t3dd_settings/src/commands/observe.rs`, `commands/edit.rs`, `commands/mod.rs`, `file/author.rs` et leurs essais. Raison : `xtask` (demande Q) répond ce que répond l'hôte, par les mêmes fonctions |
| `commandes.md` (**demande P**, amendement 6 de ce design, brouillon ; lots `commandes-outillage-appel` pour (1) et (2), `commandes-federation` pour (3) à (5)) | (1) **déplacer** de `xtask/src/commands/mod.rs` vers `t3dd_command`, à côté de `DEV_DOMAIN`, ce qui existe : `TOOL_ALIAS`, `CALL_ENTRY`, `ARGS_OPTION`, `ARG_OPTION`, et la lecture d'une enveloppe écrite par un autre processus, `result_field` et `error_message` ; `xtask` les lit de là. (2) **Neuf** : le point d'entrée `call` prend l'essai à blanc comme option de l'appel (`--dry-run`, sa constante avec les autres, que l'outil `t3dd` prend aussi) ; la requête porte `dry_run` et la commande répond par sa fonction `#[plan]`, comme dans un hôte ; quelles commandes en ont une se déduit de leur classe, déjà dans le catalogue (aucun champ neuf, `t3dd.catalog.v1` inchangé). (3) **La fédération dans `t3dd_command`, sous une option `federation` éteinte par défaut**, prise par `t3dd_cli` et par l'éditeur ; un essai prouve qu'un jeu livré n'en a rien (`a_shipped_game_holds_nothing_of_the_federation`). Un programme déclare un fournisseur externe et son transport ; l'inscription, après le gel, des commandes lues dans son catalogue, en une nouvelle génération ; chaque commande fédérée est un travail de fond de la fédération, quelle que soit sa classe : la porte le crée, `job.status` le suit, la réponse va à la source de l'appelant ; **`job.cancel`** passe au transport par sa voie des arrêts : un appel pas encore parti est sauté (`cancelled`, rien fait), un appel en vol voit son arbre arrêté (`cancelled`, avec `written: unknown` pour une commande `persist`, l'appelant relisant). Les codes rendus par un transport : `command.busy` (existant ; le fournisseur dans `details`), `command.provider_timed_out` et `command.provider_failed` (neufs ; leur sens et leur orthographe : amendement 6, point 4). **`commandes-L6` possède `crates/t3dd_cli/**`** : la fédération n'est donc pas écrite dans son lot mais dans `commandes-federation`, que `commandes-L6` prend ensuite pour fédérer `xtask` dans l'outil `t3dd`. (4) **Trois commandes neuves** du domaine `command` : `command.provider.enable {provider}` (`control` : le transport relit ses réglages, la fédération lit le catalogue du fournisseur, inscrit ses commandes, rend la liste ; rejouée, elle relit), `command.provider.disable {provider}` (`control` : retire ses commandes en une nouvelle génération, arrête son transport ; retour : `command.provider.enable`), `command.provider.list` (`observe` : chaque fournisseur, son état, sa génération, sa dernière erreur). (5) **Amender §3.7.1** (« le travail tourne sur l'ordonnanceur du moteur, jamais sur un thread à lui ») : une exception pour le transport d'un fournisseur externe, qui attend un processus enfant sur un fil à lui ; raison : un processus enfant attendu (des minutes pour un `cargo` qui construit) ne doit pas tenir une place de service de l'ordonnanceur, qui sert les commandes de l'hôte. Fichiers de `commandes-federation` : `crates/t3dd_command/src/federation.rs` (neuf), l'option du `Cargo.toml` de la crate, les codes, les trois commandes et la ligne qui inscrit la fédération au registre (leurs fichiers à fixer par l'amendement de `commandes.md`) ; **sans dépendance** (le catalogue porte déjà le nom et la classe de chaque commande, `CatalogCommand`) |
| `workspace.md` (**demande Q**, amendement 6 de ce design, brouillon ; lot `outils-reglages-dev`, après `commandes-outillage-appel`, qui touche le même `xtask/src/commands/mod.rs`, et après `reglages-reponses-publiques`) | §15.12 : six commandes de l'outillage, domaine `dev`, sur le registre que `xtask` résout déjà (`settings::resolve`, le dépôt pour projet, aucune séance), aux formes de l'hôte (amendement 6, point 7) : `dev.setting.describe` (`observe` ; forme de `setting.get_schema {format: index}`), `dev.setting.list {cursor?, limit?}` (`observe` ; `setting.list`), `dev.setting.source.list {name}` (`observe` ; `setting.source.list`), `dev.setting.set {name, value}` et `dev.setting.clear {names}` (`persist` ; `setting.project.set` et `.clear`, l'essai à blanc par leur `#[plan]`), `dev.setting.save {values}` (`persist` ; plusieurs valeurs en une écriture, l'écart du point 7). Toutes par les fonctions de la demande O ; le fichier `settings/project.toml` du dépôt, fait s'il manque, copie gardée par `replace_file`. Destructrice : non, copie gardée et fichier versionné. Fichiers : `xtask/src/commands/settings.rs` (neuf), la ligne d'inscription dans `xtask/src/commands/mod.rs`, la table du manuel de l'outillage ; essais `dev_setting_list_answers_what_a_call_without_arguments_takes`, `dev_setting_describe_covers_every_set_of_the_tooling` (« tout réglage paraît dans l'éditeur »), `dev_setting_answers_are_the_forms_of_the_host`, `dev_setting_save_writes_the_file_once_and_keeps_its_comments`, `dev_setting_set_dry_run_plans_and_writes_nothing`, `dev_setting_set_refused_writes_nothing`, `dev_setting_set_never_writes_all_projects` |
| `editeur.md` (**demande R**, amendement 6 de ce design, brouillon) | (1) §14.2 : L3c **juste après L3, ou juste après L3b une fois l'amendement 5 versé, et avant L4b**. (2) §5 et le critère du pas 8 : les fils `provider-transport` et `provider-wait` de la crate du transport (demande T ; amendement 6, points 4 et 6), présents seulement dans la construction `dev-tools`, sont listés avec le journal et le fil de l'hôte. (3) La fédération de l'outil `t3dd` par l'éditeur (`commandes.md` §3.2.2) passe par `commandes-federation` et la même crate du transport, jamais un second transport |
| `core.md` (**demande S**, amendement 6 de ce design, brouillon ; lot `core-reglages-projet-lies`) | l'ensemble `project.cargo_settings` (et avec lui les autres ensembles `project.*` de `t3dd_project`, la demande (1) d'`editeur.md` §13.5 qu'elle précise) déclaré dans **une crate légère qu'un hôte lie, au choix de `core.md`**, et lu de là par `t3dd_project` ; l'éditeur le porte alors dans son hôte, et `LEFT_OUT` perd ses lignes `project.*`. Fichiers : à fixer par l'amendement de `core.md`. Raison : le transport de l'outillage relit `project.cargo.program` (`admin`) à l'hôte, comme l'outil `t3dd` le lit chez lui |
| `core.md` (**demande T**, amendement 6 de ce design, brouillon ; lot `core-transport-par-processus`) | **une crate neuve, d'outillage : le transport d'un fournisseur de commandes par processus enfant**, que prennent l'outil `t3dd` (`commandes-L6`, pour fédérer `xtask`), l'éditeur (sa seule construction `dev-tools`) et `xtask` (son attente), et que ne lie aucun jeu livré. Elle tient **tout le transport**, une seule fois : le lancement d'un appel (la description du lancement donnée par le programme, relue à chaque naissance du fil et à chaque `command.provider.enable`), ses sorties dans deux fichiers du dossier temporaire du système et leur nettoyage, la liste d'attente bornée, les deux voies (appels, arrêts), l'échéance, les codes (`command.busy`, `command.provider_timed_out`, `command.provider_failed` et la fin bornée de la sortie d'erreur), la lecture de l'enveloppe (par `t3dd_command`, demande P (1)), l'interface de transport de la fédération (demande P (3)) ; **l'arbre de processus** : un groupe à l'enfant (Unix, `process_group(0)`) ou un objet de tâche (Windows, `process-wrap`) ; **l'attente sans récolte** : sous Unix `rustix::process::waitid` avec `EXITED` et `NOWAIT`, une fin comptée seulement si `exited`, `killed` ou `dumped` (macOS répondant aussi pour un enfant gelé ; un gel venu du dehors : une pause déclarée, puis l'attente reprise), sous Windows le `wait` de `JobObjectChild`, qui attend toute la tâche ; **l'arrêt** : `SIGKILL` au groupe avant la récolte, ou `JobObjectHandle::terminate` ; puis la récolte. Les réglages (échéance, capacité, pause d'un gel, longueur de la fin d'erreur) sont donnés par le programme qui la prend (`editor.dev_tools.*` pour l'éditeur, les siens pour l'outil `t3dd`). **L'attente vit aujourd'hui sur la branche `lot/outils-arret-par-heure-de-depart`** (`xtask/src/build_time/builder.rs`, `wait_for_the_end_holding_the_number`, `workspace.md` amendement 43), pas encore fusionnée, hors de `crates/`, que le moteur ne peut pas lier [4. m2]. **Pourquoi une crate neuve** : une crate du socle refuse `std::process` et les fils (T-NON-64) et entre dans les jeux livrés ; `t3dd_platform` entre aussi dans les jeux livrés ; `t3dd_project` n'est lié par aucun hôte. Sa couche et son nom : à fixer par `core.md` (`tools/crates.tsv`). Dépendances : `t3dd_command` (option `federation`), `rustix` (clé de l'espace de travail, option `process`) sous Unix, `process-wrap = "=11.1.0"` sous Windows (§10) ; aucun `unsafe`. Fichiers : `crates/<nom>/Cargo.toml`, `crates/<nom>/src/lib.rs`, et trois modules, `tree.rs` (groupe, tâche, dernier signal, récolte), `wait.rs` (l'attente sans récolte et la pause d'un gel), `transport.rs` (le fil, les deux voies, la liste, l'échéance, les sorties, les codes, l'enveloppe), avec leurs essais (amendement 6, point 6) ; sa ligne de `tools/crates.tsv`, `docs/architecture/crates.md` régénéré, les membres du `Cargo.toml` racine, la clé `process-wrap` de `[workspace.dependencies]`. Après `commandes-outillage-appel`, `commandes-federation` et `outils-arret-par-heure-de-depart` ; puis `outils-attente-commune` (par un amendement de `workspace.md`, fichier `xtask/src/build_time/builder.rs`) fait passer `xtask` sur son attente : une seule écriture |

## 14. Découpage en lots

Les lots vivent dans `crates/t3dd_editor/src/`, sauf L2b (dans `t3dd_controls`), L4b (dans les crates qui
déclarent des réglages) et L10 (le banc). Ils partent **après l'entrée de l'éditeur dans `develop`**
(`editeur.md` §14.1, E2). Chaque essai est nommé avec **la faute qu'il attrape**.

**Place dans l'ordre de départ d'`editeur.md` §14.2** (la file unique de l'éditeur, qui fait foi ; un lot à
la fois, DEC-266) : L1 part après le pas 2 et le temps 0 du calibreur, **avant son temps 1** ; puis viennent
le pas 3 (le lien, qui fait entrer `editor.*` dans le registre de l'hôte) et le pas 3b ; puis L2, L2b, L3 et
L4b ; puis les pas 4, 5 et 6 ; puis L4 à L9 ; L10 dès L2 et le pas 3b. Un temps du calibreur qui touche
`config.rs`, `engine_settings.rs` ou `command.rs` attend la fusion du lot de ce design en cours. L2, L2b, L3
et L4b passent devant les pas 4 à 6 parce que le mainteneur a demandé des réglages lisibles, rangés Défaut <
Global < Projet et enregistrés (ses choix du 2026-12-03), et parce que le pas 5 écrit la disposition par la
cible que L2 pose.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| **L1 `reglages-hote`** | l'éditeur ouvre l'hôte du moteur sur le projet ouvert (§3.2), sur le fil de l'hôte qu'il crée (listé), et l'arrête à sa fermeture ; l'hôte porte les ensembles de chaque crate et module que l'éditeur lie (la règle de `mires.md` A1.4, par la demande D) ; `engine_settings.rs` devient le client des commandes (`setting.get_schema`, `setting.list`, `setting.set`, `setting.clear`) ; abonnement aux sujets ; `editor.setting.set` et `.clear` retirés | `engine_host.rs` (neuf), `engine_settings.rs`, le branchement dans `config.rs`, `session.rs` (le champ), les deux commandes dans `command.rs`, le démarrage dans `main.rs` | E2 ; le pas 2 d'`editeur.md` (les noms) ; le temps 0 du `calibreur` | essais verts ; contrôle complet ; relecture complète ; conformité |
| | **Essais et leur faute** : `the_window_reads_the_value_of_the_project_file` (la copie privée qui ignore les fichiers) ; `a_value_set_in_the_window_is_the_value_the_host_runs` (deux registres de réglages) ; `the_settings_window_shows_every_set_its_modules_declare` (un ensemble de `gpu`, d'`input` ou de `link` oublié ; repris du temps 1 du calibreur) ; `an_agent_write_shows_in_the_open_window` (une fenêtre qui ne suit pas les autres écrivains) ; `the_open_settings_window_at_rest_asks_no_image_and_no_call` (un travail par image) ; `a_value_answered_updates_its_line_without_allocating` (une allocation par réponse) ; `a_settings_drag_allocates_nothing_per_value` (une allocation par valeur envoyée ; ici si le pas 1b est déjà fusionné, sinon au pas 1b) ; `the_window_never_waits_for_an_answer` (un appel bloquant sur le fil principal) ; `a_host_that_cannot_start_leaves_the_window_saying_why` (un éditeur qui tombe avec l'hôte) ; `the_editor_close_writes_the_waiting_player_file` (une valeur perdue à la fermeture) ; garde `the_settings_window_calls_only_setting_commands` (une écriture hors commande) | | | |
| **L2 `reglages-cible`** | la hiérarchie Défaut < Global < Projet et la cible « Global · Ce projet · Essai » (§3.4), le réglage `editor.settings.save_target`, la séance pendant le geste et `setting.save` à la fin (§3.3), l'essai à blanc et l'avertissement de masque, le retour en un clic au niveau du dessus, « Mettre dans le projet », « Mettre en global », « Retirer de… » ; l'écriture de chaque réglage dans un fichier (la part « fichiers » du temps 1 du calibreur, par la demande D) ; la cible « Global » n'apparaît qu'avec la demande A codée dans `t3dd_settings` (d'ici là, les préférences de l'éditeur vont au fichier du joueur de ce projet, et la ligne le dit) | `settings_target.rs` (neuf), le branchement dans `config.rs`, la déclaration du réglage avec ceux de l'éditeur | L1 ; pour « Global » : la demande A validée et son lot de `reglages.md` fusionné | idem ; un geste écrit une fois |
| | **Essais et leur faute** : `a_drag_writes_the_project_file_once_with_one_previous_version` (une écriture par valeur) ; `every_setting_but_a_build_one_is_written_by_the_window` (un réglage qui n'admet ni la séance ni l'utilisateur, laissé sans écriture ; repris du temps 1 du calibreur) ; `a_project_value_beats_the_all_projects_one` (une hiérarchie à l'envers) ; `an_all_projects_value_under_a_project_value_says_so_before` (un réglage sans effet en silence) ; `an_editor_preference_goes_to_all_projects_and_follows_every_project` (une préférence à refaire dans chaque projet) ; `an_editor_preference_for_one_project_never_enters_the_versioned_project` (T-EDI-6 rompue) ; `an_engine_setting_goes_to_this_project_without_choosing` (un défaut de cible autre que celui du mainteneur) ; `the_chosen_target_is_gone_when_the_window_closes` (un choix de cible qui survit à la fenêtre) ; `trial_values_are_gone_after_a_restart` (un essai qui fuit dans un fichier) ; `one_click_goes_back_to_the_level_below_and_says_which` (un retour qui saute un niveau ou ne dit pas lequel) ; `moving_an_all_projects_value_to_the_project_writes_two_files_each_with_its_previous_version` (une valeur globale qui reste aussi en Global, ou une version d'avant perdue) ; `a_value_changed_in_the_window_is_a_one_line_diff` (un fichier réécrit en entier ou réordonné) ; `a_project_file_changed_on_disk_is_never_overwritten` (le travail d'un coéquipier écrasé) ; `a_project_file_that_cannot_be_written_says_so_on_the_line` (un échec muet) ; `a_session_of_settings_replays_the_same_files` (un geste qui ne se rejoue pas) | | | |
| **L2b `composants-reglages`** (l'agent des composants) | les pièces de formulaire qui manquent (§3.5) : l'unité derrière un nombre et un curseur (`NumberSpec`, curseur) ; dans `SettingLine`, la place d'une marque de niveau après le nom, d'une seconde ligne en petit pour le nom technique et d'un glyphe (le cadenas) ; une étiquette qui ne se joue pas (dans `widgets/marks.rs`) ; dans la table des composants de `widgets.rs` ; **la note d'une ligne** (`presentation.md` 17.14), par la ligne qui agit, une avec l'alerte d'un raccourci (amendement 3) | `crates/t3dd_controls/src/widgets/{number.rs, slider.rs, setting.rs, marks.rs}`, la ligne de `widgets.rs` et leurs essais ; par l'amendement 3 : `widgets/{property.rs, chip.rs, test_kit.rs, tests.rs, composed_tests.rs, chart_tests.rs, web_tests.rs}` de `t3dd_controls`, `config.rs` et `app.rs` de `t3dd_editor` | E2 ; la place dans la file (`editeur.md` §14.2) | idem ; la garde des composants verte |
| | **Essais et leur faute** : `a_number_and_a_slider_show_their_unit_and_draw_again_without_allocating` (une unité dessinée par la fenêtre, ou une allocation par image) ; `a_setting_line_places_its_level_mark_its_technical_name_and_its_glyph` (une ligne mise en page à la main) ; `a_tag_takes_no_event` (une étiquette qui se joue comme un filtre) ; `a_setting_line_places_its_note_and_its_button_under_its_help` (la note dessinée par la fenêtre ; le bouton de la note à la place du bouton de fin de ligne ; une allocation à chaque image) ; `a_note_drawn_or_played_lays_no_word_but_what_it_writes` (une note repliée à chaque événement, ou deux fois par dessin) ; `a_readout_keeps_its_value_and_its_unit_within_its_row` (une lecture qui déborde sur la piste du curseur) | | | |
| **L3 `reglages-provenance`** | la ligne lisible (nom traduit, phrase de description, nom technique en petit, contrôle de formulaire choisi par le type et l'indice d'affichage, unité), la marque de niveau, la provenance au survol, l'attente d'un rechargement et son bouton, la limite, le module éteint et « Allumer », la ligne de compilation et sa vraie raison, le cadenas `admin` (§3.5) ; le branchement des pièces de L2b (amendement 3 point 8) : les unités du schéma en mots de la langue, données à `NumberSpec::unit` et `SliderSpec::unit`, la lecture du curseur par `Slider::draw_readout`, à la largeur que fixe l'amendement 3 point 9, `SettingWords` (nom technique, glyphe : le cadenas `Icon::Padlock`, marque de niveau par `Tag`, note par `ActionLine`) ; **la note** (§3.5, 17.14 (2)) : la fenêtre lit `x-t3dd-note` du schéma à l'ouverture, appelle la commande d'état qu'il nomme à l'ouverture puis à chaque événement du sujet qu'il nomme, montre la phrase et le bouton qu'elle rend, joue ses appels au bouton ; une ligne dont la note change de mots reçoit un nouveau `said::Said`, reposé (la demande I codée) | `settings_origin.rs` (neuf), le branchement dans `config.rs`, les mots dans `labels.rs` | L2 ; L2b | idem |
| | **Essais et leur faute** : `a_note_follows_its_state_command` (une note écrite pour un réglage dans la fenêtre, ou qui ne suit pas son sujet) ; `each_line_names_the_source_that_gives_its_value` (une source invisible) ; `each_line_shows_its_description_under_its_name` (une aide cachée dans une bulle) ; `each_control_is_a_form_component_of_its_kind` (un champ dessiné à la main, un mauvais contrôle pour le type) ; `the_origin_lists_every_source_and_what_would_come_back` (une provenance partielle) ; `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (un rechargement oublié) ; `a_build_setting_says_how_it_changes` (la bulle fausse d'aujourd'hui) ; `a_clamped_value_names_its_limit` (une valeur changée par la machine sans le dire) ; `an_admin_setting_is_marked` (un réglage de droits pris pour un autre) | | | |
| **L4b `reglages-titres`** | un titre court et une catégorie pour chaque réglage déclaré dans `develop` (`setting`, `task`, `memory`, la fondation, la compilation, les commandes, `ecs`, `frame`, `project`, `scene`, `gpu`, `input`, `link`, `mcp`, `keeper`), dans les fichiers de déclaration de chaque crate, par une demande à son design (une ligne chacun) ; les crates `t3dd_controls` et `t3dd_editor` écrivent les leurs à leur entrée (E1, E2) | les fichiers de déclaration de chaque crate, par exception de fichiers accordée par l'agent qui conduit (aucun tenu par un lot ouvert) | la demande B validée et codée dans `t3dd_settings` (lot de `reglages.md`) ; L3 | idem ; le nombre de réglages sans titre publié par `setting.coverage.check` est zéro |
| | **Essais et leur faute** : `every_declared_setting_has_a_title` (un réglage montré sous son nom technique) | | | |
| **L4 `reglages-pages-des-modules`** | les pages tirées du schéma et des modules (§3.6) ; le champ `engine` de `PAGES` et la page de repli retirés, les pages « Préférences » du web gardées ; les trois états d'un module ; le module d'essai | `settings_pages.rs` (neuf), `config.rs` (le champ retiré), un module d'essai dans les essais de `t3dd_editor` | L3 et L4b (dans la file) ; la demande B validée et codée dans `t3dd_settings` (lot de `reglages.md`) ; l'hôte des modules dans l'hôte de l'éditeur pour l'essai des trois états | idem ; aucune liste de domaines dans l'éditeur |
| | **Essais et leur faute** : `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` (un module qui devrait écrire son interface) ; `an_absent_module_has_no_page_and_no_line` (un module non choisi qui pèse) ; `an_off_module_is_shown_and_its_settings_written` (un module éteint caché ou figé) ; `a_line_of_an_absent_module_stays_in_the_project_file` (une ligne perdue) ; `a_setting_without_a_title_shows_its_name_and_is_reported` (une ligne qui manque) ; `an_editor_preference_goes_to_the_web_page_its_category_names` (une préférence rangée par une liste de l'éditeur) ; garde `no_source_of_the_settings_window_names_a_domain` (une liste écrite à la main qui revient) | | | |
| **L5 `reglages-recherche`** | la recherche sur le nom, le titre, la phrase et l'unité ; les filtres `@modifié`, `@masqué`, `@attente`, `@source:…` (`@source:all_projects` pour Global), `@module:…` ; `editor.settings.open {search}` (pas 2 d'`editeur.md`) l'emploie | `settings_search.rs` (neuf), le branchement dans `config.rs` | L4 | idem |
| | **Essais et leur faute** : `search_finds_a_setting_by_a_word_of_its_help` (une recherche par nom seul) ; `the_modified_filter_lists_what_a_source_sets` (un filtre faux) ; `searching_allocates_only_when_the_words_change` (une allocation par image pendant la recherche) ; l'essai `open_by_name_scrolls_to_the_line_and_focuses_it` est au pas 2 d'`editeur.md`, qui donne à la commande tous ses arguments | | | |
| **L6 `reglages-fichiers`** | le volet des fichiers (lignes gardées, conflits de fusion, changé sur le disque, « Relire ») ; les versions d'avant du fichier du projet, du fichier Global et du fichier du joueur (alerte du système, puis relecture) ; exporter, importer, comparer | `settings_files.rs` (neuf), le branchement dans `config.rs` | L5 | idem |
| | **Essais et leur faute** : `a_file_changed_by_hand_is_offered_again_when_the_window_comes_back` (un fichier relu en plein geste, ou jamais) ; `restoring_a_previous_version_reloads_the_values` (une version remise sans effet) ; `the_restored_version_is_kept_too` (une remise qui perd la version remplacée) ; `export_then_import_gives_the_same_values` (un export incomplet) | | | |
| **L7 `reglages-scene`** | la cible « Cette scène » pour les réglages d'un monde, par `scene.setting.*`, annulable, enregistrée avec la scène | `settings_scene.rs` (neuf), le branchement dans `config.rs` | L6 ; le document de scène dans l'éditeur (pas 11 d'`editeur.md`) | idem |
| | **Essais et leur faute** : `a_scene_value_is_one_undo_step` (une valeur de scène sans annulation) ; `a_host_wide_setting_offers_no_scene_target` (un réglage de portée globale écrit dans une scène) ; `a_scene_value_is_saved_with_the_scene` (une valeur perdue à l'enregistrement) | | | |
| **L8 `reglages-plateformes-et-niveaux`** | « Pour une plateforme… » sur chaque ligne ; la page « Plateformes » (fichiers, conditions, ordre, ce qui s'applique ici) ; la page « Niveaux » (sélecteurs, profils, différences) ; « Voir sur d'autres machines » | `settings_platforms.rs`, `settings_levels.rs` (neufs), le branchement dans `config.rs` | L7 (pour l'ordre des fichiers ; peut partir après L6 si L7 attend le pas 11) ; `niveaux-de-rendu.md` pour la page « Niveaux » | idem |
| | **Essais et leur faute** : `a_platform_value_applies_only_where_its_conditions_hold` (une valeur de plateforme qui fuit) ; `a_level_value_is_shown_as_coming_from_its_level` (un niveau invisible) ; `the_machine_check_shows_a_small_and_a_big_machine` (une règle de machine jamais vue) | | | |
| **L9 `reglages-demandes-des-agents`** | une demande d'agent d'écrire un réglage `admin` (un jeton en attente) montrée sur sa ligne et en notification du système, « Accepter » ou « Refuser » | `settings_requests.rs` (neuf), le branchement dans `config.rs` | L8 ; le lien de l'éditeur ouvert (pas 3) | idem |
| | **Essais et leur faute** : `an_agent_admin_write_waits_for_the_person` (un agent qui accorde ses propres droits) ; `refusing_leaves_the_value_unchanged` (un refus qui écrit quand même) | | | |
| **L10 `reglages-banc`** | `bench/editeur-reglages` : ouverture, glisser, glisser sous la mire `editor-cadence` ; et, par l'amendement 6 (brouillon), « outillage, premier appel » et « outillage, appel », dans la construction `dev-tools`, **après L3c** | `bench/editeur-reglages/` (le pas 1 d'`editeur.md` possède `bench/editeur-au-repos/` et `bench/editeur-interface-locale/`, nommés) | L2 ; le pas 3b d'`editeur.md` et `mires-L6` fusionnés ; L3c pour les scénarios « outillage » (amendement 6) | chiffres publiés, fiche du banc ; un agent de mesures l'écrit |
| **L3c `reglages-page-developpement`** (amendement 6, brouillon ; dans la file d'`editeur.md` §14.2, juste après L3, ou juste après L3b une fois l'amendement 5 versé, et avant L4b) | la feature `dev-tools` et son essai de construction livrée (point 2) ; le fournisseur `dev` déclaré à l'hôte avec le transport de la crate de la demande T et sa description du lancement, `command.provider.enable` à la première vue de la page, les noms tirés du catalogue lu (point 3) ; la recherche du dépôt et `editor.dev_tools.repository` (`admin`) (point 5) ; les cinq réglages passés au transport (point 11) ; le programme de Cargo lu dans `project.cargo.program`, les lignes `project.*` de `LEFT_OUT` retirées une fois `core-reglages-projet-lies` fusionné ; les lignes servies par ce fournisseur avec les pièces de toutes les autres (marque « Défaut » ou « Dépôt », provenance, retour, essai à blanc par l'option de l'appel, note) ; l'enregistrement des lignes appliquées ensemble ; la marque d'en-tête ; les bandeaux et « Réessayer » par `ActionLine` ; les mots dans `labels.rs`, en quinze langues | `dev_tools.rs` (neuf, sous la feature : le fournisseur `dev`, sa description du lancement, la recherche du dépôt), `settings_development.rs` (neuf, sous la feature : la page) ; la page dans `config.rs` (une `PageDecl` de plus, la dernière) ; le choix des commandes par fournisseur et les lignes `project.*` de `LEFT_OUT` dans `engine_settings.rs` ; le fournisseur déclaré au démarrage de l'hôte dans `engine_host.rs` ; le mot « Dépôt » dans `settings_origin::level_mark` ; `app.rs` (jouer les réponses) ; les cinq réglages avec ceux de l'éditeur (`settings.rs`) ; `labels.rs` ; `guard.rs` (les fichiers de la feature) ; le `Cargo.toml` de la crate (la feature ; la crate du transport et l'option `federation` de `t3dd_command`, optionnelles) ; `docs/manual/editor.md` | L3 (et L3b) ; `reglages-reponses-publiques`, `commandes-outillage-appel`, `outils-reglages-dev`, `commandes-federation`, `core-reglages-projet-lies` et `core-transport-par-processus` fusionnés (point 16) ; la demande R versée ; **l'accord du mainteneur pour télécharger `process-wrap` 11.1.0 et `windows` 0.101** | essais verts ; contrôle complet ; relecture complète ; conformité ; `cargo deny` repassé ; essayé en fenêtre, page ouverte et valeur écrite, une fois à la fin |
| | **Essais et leur faute** (ceux du transport, de l'arbre et de l'attente sont dans la crate de la demande T, point 6) : `a_shipped_build_holds_nothing_of_the_development_page` (la page, le fournisseur ou la recherche du dépôt dans un éditeur livré) ; `a_shipped_editor_keeps_a_dev_tools_line_of_a_file_unapplied` ; `the_development_page_comes_last` ; `the_tool_commands_enter_the_registry_from_its_catalogue_at_the_first_view` (un chemin à côté du registre, ou un catalogue lu à l'ouverture de l'éditeur) ; `the_page_finds_its_commands_by_their_forms_in_the_catalogue` (un nom `dev.…` écrit dans l'éditeur) ; `a_dry_run_is_offered_by_the_class_of_the_command` ; `retry_enables_the_provider_again_and_reads_its_settings_again` (« Réessayer » qui garde un réglage d'avant) ; `a_tool_call_goes_through_the_gate_and_the_calls_log` ; `a_tool_answer_goes_to_the_source_of_its_caller` ; `the_editor_passes_its_settings_to_the_transport` (un réglage de l'éditeur que le transport ne prend pas) ; `the_cargo_program_comes_from_its_setting` ; `the_repository_rule_finds_the_tree_the_editor_was_built_in` ; `the_repository_search_runs_on_the_transport_thread` ; `a_repository_without_the_tooling_is_said_and_its_setting_offered` ; `an_agent_write_of_the_repository_waits_for_a_person` ; `the_tool_is_read_when_the_page_is_first_shown_not_at_the_window_opening` ; `no_tool_call_holds_the_window_thread_nor_a_service_place` (D2) ; `the_host_stop_stops_the_call_in_flight` ; `each_development_line_names_default_or_repository` ; `the_development_page_offers_neither_global_nor_trial` ; `lines_applied_together_are_one_save` ; `one_click_takes_a_development_value_back_to_its_default` ; `a_value_the_tool_refuses_is_said_on_its_line_and_nothing_is_written` ; `an_argument_only_setting_is_greyed_with_its_command` ; `each_code_of_the_transport_is_said_by_the_banner` ; `the_development_page_at_rest_calls_nothing_and_wakes_nothing` (D16) ; `the_window_coming_back_reads_the_tool_once` ; `no_line_reaches_the_development_page_by_its_domain`. **Dans la crate de la demande T** : `a_full_queue_answers_busy_naming_the_provider`, `a_stop_never_waits_behind_calls`, `cancelling_a_waiting_call_writes_nothing`, `cancelling_a_running_save_stops_its_tree_and_says_written_unknown`, `a_call_past_its_wait_answers_provider_timed_out_and_its_tree_is_stopped`, `a_tool_that_does_not_build_answers_provider_failed_with_the_tail_of_its_errors`, `a_dead_transport_thread_is_born_again_at_the_next_call`, `the_outputs_of_a_call_are_removed_at_its_end`, `only_outputs_older_than_the_upper_bound_of_the_wait_are_removed_at_birth` (un fichier d'un appel vivant effacé), et les essais de l'arbre et de l'attente du point 6 | | | |

Aucun lot de ce design ni du calibreur ne possède le même fichier en même temps : ils passent dans la file
unique de l'éditeur (`editeur.md` §14.2), un à la fois ; `config.rs` et `command.rs` passent d'un lot au
suivant dans l'ordre de cette file. Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062).

## 15. Amendements

(Corrigé par l'amendement 1, point 10 : « Aucun : ce design est un brouillon » datait d'avant sa validation du 2026-12-11.) Les choix du mainteneur du 2026-12-03 (la hiérarchie Défaut < Global <
Projet, « Dans ce projet » et « En global », des lignes lisibles avec leur description par les composants
de formulaires) sont versés au corps le même jour, après le commit `f8c107d9` : en tête, §3.4, §3.4bis,
§3.5, §9, §11, §13.4, §13.5 (demandes A réécrite, F et G neuves), §14 (L2, L3).

Le même jour, après `13886f7c`, sa conformité (8 majeurs, 6 mineurs) est versée au corps et le design est
accordé avec `editeur.md` (une seule vérité entre les deux) : les titres lisibles, qu'aucun réglage ne
déclare encore, ont leur lot (L4b) et C-9 reste tel que le mainteneur l'a fixé (M1) ; les lots ont leur
place dans la file unique d'`editeur.md` §14.2, calibreur compris (M2, demande D réécrite) ; l'envoi
pendant un geste n'alloue plus rien dès le pas 1b (M3, §6) ; la colonne « Destructrice ? » suit
`reglages.md` amendement 23 (M4) ; les pièces de formulaire manquantes sont le lot L2b (M5) ; la table
`PAGES` garde les pages « Préférences » du web (M6) ; le fil de l'hôte est listé et demandé à `core.md`
(M7, demande H) ; la source Global s'appelle `all_projects` dans le code (M8) ; les mineurs m1 à m6 ; le
registre de commandes unique (demande C, accordée) ; `editor.settings.open` reçoit tous ses arguments au
pas 2 d'`editeur.md`. Aucune promesse n'est retirée (DEC-264) ; le bloc « Validation » reste vide.

### Amendement 1 — ce que le départ de L1 a trouvé : deux trous de la façade, une dépendance, des précisions (2026-12-11, validé le 2026-12-11 par l'agent qui conduit, DEC-233)

**Statut : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après la conformité de l'amendement 1 d'`editeur-reglages.md` et sa reprise** : aucune promesse n'est retirée
(DEC-264), aucun `unsafe`, un réglage neuf (`editor.engine_host.start_wait_ms`, point 5). Écrit par
l'implémenteur de L1 (branche `lot/editeur-reglages-L1`, partie de `develop` à `f11b11537`), qui s'est
arrêté avant d'écrire du code ; repris après la conformité du même jour (M1 à M5, m1 à m9). Les deux
trous de la façade passent par trois amendements jumeaux, écrits en brouillon dans la même branche :
`core.md` 63 (demande I), `core.md` 64 et `commandes.md` 71 (demande J). L'ordre de la file passe par
`editeur.md` amendement 12, brouillon lui aussi.

| # | Point | Raison, vue dans le code de `develop` (`f11b11537`) |
|---|-------|------------------------------------------------------|
| 1 | **Bloquant. Demande I, `core.md` amendement 63 : un hôte sans piste reçoit les déclarations des modules que le programme lie, sans les faire tourner.** Forme : `start_declaring(launch, present: &'static [&'static PresentModule], directory: &'static [KnownModule])`, sur le modèle d'`EngineBuilder::modules`. Elle réemploie `born_before_freeze` et `inscribe_modules`, dans la même suite d'étapes que `start` : ensembles, jeux de clés (`setting_keys`), `ModuleStateSettings` et ses clés `module.*.initial_state` (le défaut du manifeste), canaux du journal. Aucun module n'est préparé ni servi ; leurs jeux de commandes ne sont pas inscrits. `HostLaunch` garde ses quatre champs (`core.md` amendement 28 point 2 (a)). | Le §3.2 veut que l'hôte porte « les ensembles de chaque crate et module que l'éditeur lie », « inscrits comme le moteur les inscrit ». Or la façade n'inscrit les modules que dans un hôte à conducteur (`ConductorLaunch`, `boot/mod.rs` l. 590 à 617). Les passer par `HostLaunch::sets` ne suffit pas : un ensemble dont un réglage a des clés (`gpu.path.force`, clés `gpu_path_capabilities` ; `module.*.initial_state`) fait refuser le démarrage par `SettingsError::UnknownKeySet` (`t3dd_settings`, `registry/build.rs` l. 384 à 390). Sans la demande, ces deux ensembles, montrés aujourd'hui, perdraient leurs lignes : un retrait. Voie écartée : l'éditeur gèle lui-même les canaux du journal avant `start` ; elle ne tient que `journal.level.gpu`, pas les clés. |
| 2 | **Bloquant. Demande J, `core.md` amendement 64 et `commandes.md` amendement 71 : un défaut d'une promesse qui existe déjà.** `commandes.md` §3.7.3 (l. 1097 à 1101) promet « un seul rangeur par hôte » qui range les événements dans les anneaux de leurs sujets, et EX-10 des « événements abonnables numérotés sur tous les transports ». **Aucun hôte de production ne range** : les deux appels d'`event_sorter` sont dans des essais (`t3dd_frame/src/conductor/cycle.rs` l. 7239, sous `cfg(test)` ; `t3dd_platform/src/module.rs` l. 1170, dans `mod tests`). Un `event.read` ne rend donc jamais rien, quel que soit l'hôte, `p1-settings-host` compris. **La règle vaut pour tout hôte** ; l'hôte sans piste se code d'abord, l'hôte à conducteur suit dans un lot nommé `conducteur-rangeur`. **Où se place le tri** : à chaque lot de service, après le dernier émetteur du lot, donc après `close_pass` et `put_changes_in_force` (`service_only/mod.rs` l. 381 à 391). Une lecture atomique par sujet suffit pour savoir s'il y a quelque chose à ranger (m6). Le point d'entrée est ensuite réveillé, par la règle existante de `sort_events` (l. 1011 à 1017). | Sans rangeur, la fenêtre ne verrait jamais ce qu'un agent, un terminal ou une relecture de fichier change (§3.2). Et `setting.changed` part à `close_pass`, **après** que les réponses de S2 ont réveillé le point d'entrée (`boundary.rs` l. 2430) : un rangement fait par la fenêtre à son réveil pourrait passer avant l'événement, puis rien ne la réveillerait. Ranger dans la boucle, après le dernier émetteur, ferme les deux. Voies écartées : (a) l'éditeur prend le rangeur et envoie un appel « barrière » après chaque réponse d'un autre écrivain ; c'est un appel de plus par écriture étrangère, et une relecture de fichier, qui ne répond à personne, resterait muette. (b) Un `event.read` gardé en attente prolongée par la fenêtre (m7) : sans rangeur, l'attente ne voit rien jusqu'à son échéance ; avec lui, elle n'apporte rien de plus que l'abonnement lu au réveil, et elle tient une place d'attente pour rien. |
| 3 | **Dépendance. `t3dd_editor` prend `serde_json`** (ligne neuve au §10, qui ne dit plus « aucune dépendance neuve »), pour lire le schéma de `setting.get_schema`, une fois à l'ouverture de la fenêtre, gardé avec son empreinte (§3.6). | `setting.get_schema` rend un texte JSON Schema 2020-12 (`SchemaResult::schema`, `commands/forms.rs`) : les bornes, les choix et la phrase d'aide d'une ligne n'existent que là. `setting.list` ne donne que le nom, la sorte, la valeur en mots, la source et l'unité (`SettingRow`). Autre voie, plus coûteuse : une forme typée de l'index, demandée à `reglages.md`. |
| 4 | **Précision. L'éditeur suit ses propres ensembles par la façade.** `editor.*` et `controls.*` passent par `HostLaunch::sets`. Ce que l'éditeur lit en tournant (thème, texte, navigation…) vient de `ServedBy::resolved` au démarrage, puis de `ServedBy::follow` : le suiveur, appelé sur le fil de l'hôte, poste une copie au fil principal et le réveille. Une allocation par changement, jamais par image. La fenêtre, elle, n'emploie toujours que des commandes. | Le §3.2 dit comment la fenêtre lit, pas comment le reste de l'éditeur lit ses réglages, que la copie privée lui donnait d'un appel. C'est la voie que la façade offre pour cela (`host/mod.rs`, `follow`), sans verrou ni référence partagée. |
| 5 | **Précision. L'hôte démarre au début de `main`, en parallèle** de l'ouverture de la fenêtre du système, du chargement des polices et de l'ouverture de la carte graphique, et il est rejoint avant la première image. L'attente est bornée par un réglage neuf, `editor.engine_host.start_wait_ms` (défaut 10 000 ms, bornes 100 à 120 000, portée globale, sources ligne de commande et séance : il se lit avant que l'hôte ne réponde). Passé ce temps, ou si le démarrage est refusé, l'éditeur s'ouvre sur les défauts déclarés de ses ensembles, et la fenêtre Réglages dit pourquoi (D11). L'ouverture se mesure : temps du démarrage de l'hôte et temps jusqu'à la première image, au banc `bench/editeur-reglages` (L10), scénario « ouverture ». | Sans les valeurs résolues, la première image se ferait sur les défauts, puis changerait (thème, taille du texte) : un éclair visible. Rejoindre l'hôte avant toute image ne fait attendre aucune image ; le mener en parallèle évite d'ajouter son temps à celui de l'ouverture. La borne : une machine lente ou un disque qui ne répond pas ne gardent pas l'éditeur fermé. Le défaut est une estimation, à fixer par la mesure. |
| 6 | **Précision. Le projet de l'hôte** est celui de `--project` de la ligne de commande de l'éditeur, sinon l'exemple. Ouvrir un autre projet (pas 2, `editor.project.open`) arrête l'hôte et en démarre un autre sur le nouveau dossier : un hôte à la fois dans le processus, l'un après l'autre. Le second hôte garde les canaux du journal du premier (`t3dd_journal::freeze_channels` une fois par processus ; `freeze`, dans `boot/mod.rs`, accepte `ChannelsAlreadyFrozen`) (m8). | `editor.project.path` est un réglage, lu dans les fichiers que l'hôte lit lui-même : l'éditeur ne peut pas le connaître avant d'avoir démarré l'hôte. La copie privée ne lisait aucun fichier, d'où l'absence de la question. |
| 7 | **Précision. Les essais de l'éditeur et l'hôte unique** (m5). Un seul hôte par processus (`engine.host_already_running`) : chaque binaire d'essais a **un hôte**, démarré à la première demande par une aide de `test_kit.rs`. Les essais qui l'emploient passent l'un après l'autre, et chacun vide sa séance en sortant (`setting.clear` de ce qu'il a écrit), pour que le suivant parte des mêmes valeurs. Les autres essais tournent sans hôte, dans l'état du point 5. Les essais qui écrivaient un réglage d'un appel (`Session::set_setting`, une vingtaine) passent par l'hôte, la réponse attendue dans l'essai. L'auto-essai (`selftest.rs`) joue `setting.set` par l'hôte et attend sa réponse, au lieu de `preview.setting.set`. | Rien dans le design ne dit comment des centaines d'essais parallèles partagent l'hôte unique du processus. |
| 8 | **Ordre.** L1 part juste après `editeur-vitesse`, avant le pas 2 et avant le temps 0 du calibreur : c'est le questionnaire du mainteneur du 2026-12-11, consigné dans `docs/plan/ETAT.md` (l'entrée de DEC-312, l. 39 : « son lot L1 […] part sur la place unique de l'éditeur dès la fin de `editeur-vitesse` »). Les commandes retirées s'appellent donc encore `preview.setting.set` et `preview.setting.clear`. Le temps 0 du calibreur, qui part après L1, emploie les commandes de l'hôte (`setting.set`, `setting.clear`), jamais une commande propre à l'éditeur. `editeur.md` amendement 12 (brouillon) accorde les rangs 3 et 5 de sa file (§14.2) et le « Dépend de » de L1. | Le §14 (« Dépend de : le pas 2 ; le temps 0 ») et `editeur.md` §14.2 disaient l'ordre inverse. |
| 9 | **Le réveil du pont de l'éditeur garde un permis** (M5). `OutboundWaker::wake` ne promet pas qu'un réveil reçu pendant que le pont travaille sera revu. Le pont garde donc un permis : `EventLoopProxy::send_event` met un événement dans la file de la boucle, qui le rend même s'il arrive pendant qu'elle travaille, comme le jeton d'`unpark`. Le pont lit la file de sortie et l'abonnement jusqu'à les trouver vides, puis rend la main. Essai prévu : `a_wake_during_the_work_of_the_bridge_is_not_lost` (un réveil donné pendant que le pont lit sa dernière réponse ; faute posée : un drapeau effacé après la lecture, qui perd ce réveil). | Un réveil perdu laisserait une réponse ou un événement en file jusqu'au réveil suivant, qui peut ne jamais venir. |
| 10 | **Le texte périmé du design** (m9). La première phrase du §15 (« Aucun : ce design est un brouillon ») et la ligne « Ce qui manque » du §3.1 sont corrigées en place, marquées par cet amendement. | Depuis E2, l'éditeur inscrit `gpu.*`, `input.*`, `window.*`, `link.*`, `present.*`, `mcp.*`, `editor.*` et `controls.*` ; seuls les ensembles de l'outil `t3dd_project` restent dehors (`engine_settings.rs`, `LEFT_OUT`). |

**État de l'art, vérifié (DEC-313 ; versé ici à la demande de la conformité, M3).** Le réveil d'un
consommateur après une publication, sans perte ni réveil inutile :

| Source | Ce qu'elle fait | Ce qu'on en retient |
|--------|-----------------|---------------------|
| `tokio::sync::Notify` (documentation de `notify_one`) | un permis est gardé quand personne n'attend ; le prochain qui attend le prend aussitôt | le réveillé garde un permis : le réveil donné avant l'attente n'est pas perdu |
| `std::thread::park` et `unpark` (bibliothèque standard de Rust) | un jeton par fil : un `unpark` avant le `park` fait revenir le `park` aussitôt | même règle, sans `unsafe` ; c'est celle du fil de l'hôte |
| `event-listener` (crate de smol, d'après le compteur d'événements, *eventcount*, de Dmitry Vyukov) | l'auditeur s'inscrit, relit l'état, puis dort : un avis donné entre la lecture et le sommeil le réveille | le protocole qu'emploient déjà `register_wait`, `events_unseen_up_to` et `sort_events` (l. 1011 à 1017) : un ordre séquentiel entre le niveau rangé et le compte des attentes |
| `parking_lot_core::park` | le même motif, sur une table de files de fils, au prix d'`unsafe` dans la crate | écarté : rien ici ne demande de `unsafe` |

**Verdict.** Le protocole sans perte existe déjà dans `t3dd_command` : il ne manquait que celui qui
range. Aucune primitive neuve n'est demandée. Côté éditeur, le permis est l'événement que
`EventLoopProxy::send_event` met dans la file de la boucle de la fenêtre. Pour le point 3, `serde_json`
suffit : le schéma (quelques centaines de kilo-octets) est lu une fois à l'ouverture, et `simd-json` ne
vaut que pour des lectures répétées.

**Ce qui part dès l'accord, et dans quel ordre.** Les lots de `core.md` 63, puis de `core.md` 64 et
`commandes.md` 71 dans le moteur (l'hôte sans piste d'abord, `conducteur-rangeur` ensuite), puis L1 tel
que le §14 le dit, avec les points 3 à 10.

### Amendement 2 — ce que le code de L1 a fixé (2026-12-11)

**Validé par l'agent qui conduit le 2026-12-11 (DEC-233), après cinq tours de la relecture complète, la conformité et le contrôle complet.** Écrit par l'implémenteur de L1
(branche `lot/editeur-reglages-L1`, `develop` fusionné à `e37d86900`). Aucune promesse n'est retirée
(DEC-264), aucun `unsafe`. Trois réglages neufs, en plus de celui de l'amendement 1 point 5
(`editor.engine_host.start_wait_ms`) : `editor.engine_host.stop_margin_ms` et
`editor.engine_host.restart_wait_factor` (point 15), `editor.engine_host.events_per_read` (point 19) ;
chacun a sa ligne au §9 « Réglages » et se montre dans la fenêtre, à la page de l'éditeur.

| # | Point | Raison |
|---|-------|--------|
| 1 | **Les lignes d'exemple gardent une commande, à elles seules : `preview.sample.set` et `preview.sample.clear`** (renommées `editor.sample.*` au pas 2). Elles refusent le nom d'un réglage du moteur (`preview.setting_unknown`, avec l'aide « écrit par `setting.set` ») et celui d'une ligne qui montre un réglage. Le code `preview.setting_fixed` et ses mots disparaissent : aucune commande de l'éditeur n'écrit plus un réglage. | Le §9 retire `preview.setting.set` et `.clear`, mais les 59 lignes d'exemple (DEC-266, §3.1) s'écrivaient par elles. Sans commande, ces lignes n'auraient plus d'action nommée (EX-5). |
| 2 | **Le lien de la fenêtre vit à côté de la session**, dans la boucle de l'éditeur (`Running::host_link`), jamais dans la session. `EngineSettings` garde les appels à envoyer, puis les envoie au prochain regard du lien, dans le même tour de boucle (`serve`). | Une source d'appels (`CallSource`) n'est pas `Sync`, et la session doit l'être (`WorldRead`). |
| 3 | **Les noms des choix d'une liste viennent des déclarations des ensembles que l'éditeur lie** (`static_choices`) : ceux de chaque variante (`VariantDesc::name`), statiques, comme la catégorie (point 7). Une table, faite une fois à la première lecture du schéma, donne pour chaque réglage à choix ses variantes ; un réglage par clé (`nom.*.champ`) les prend à l'élément de son conteneur. La ligne garde les noms du schéma s'ils sont ceux de la déclaration, dans le même ordre. Aucune copie n'est gardée pour la vie du programme (plus de `Box::leak`). Un choix dont l'éditeur ne lie pas la déclaration se lit sans s'écrire ; l'essai `every_choice_of_the_schema_is_a_choice_of_the_window_by_its_declared_names` tient qu'il n'y en a aucun (il a trouvé l'ensemble propre du registre, `setting.profile_limit_policy`, que la liste des ensembles liés oubliait). | Le composant `Select` prend des `&'static str`. |
| 4 | **La fenêtre s'ouvre cachée en parallèle de l'hôte** (décision de l'agent qui conduit, revue du tour 1). Pendant que l'hôte démarre, s'ouvrent, en plus de la boucle, du journal et du lancement de l'application du système : les polices (sur la police de la ligne de commande et les valeurs déclarées, refaites seulement quand l'hôte en donne d'autres) ; la fenêtre du système, cachée (`with_visible(false)`), à la taille de la ligne de commande sinon déclarée ; et le choix de la carte graphique. Après la jonction : le titre dans la langue lue, la taille (`request_inner_size`) et l'état (agrandie) lus, puis la carte, la surface, la session ; la fenêtre ne se montre qu'ensuite : rien ne bouge à l'écran. | La carte et la surface s'ouvrent après la jonction : elles lisent `editor.present.*` (images en vol, marges), qui prennent effet au lancement. Sources (DEC-313, données par l'agent qui conduit) : `bevy_window_manager`, `freya-winit` (`window_state.rs`) ; Godot lit ses réglages avant de créer sa fenêtre. **Mesure à faire** au banc L10, scénario « ouverture » : temps jusqu'à la jonction, temps jusqu'à la première image, avec et sans hôte. |
| 5 | **Un réglage de l'éditeur `reload(host)`** (`editor.present.*`, la fenêtre, la police) : la ligne montre la valeur écrite ; l'éditeur garde celle de son démarrage jusqu'au prochain lancement. | La copie privée l'appliquait aussitôt, contre sa propre déclaration. L3 montre les deux valeurs (§3.5). |
| 6 | **Ce que l'hôte de l'éditeur met en vigueur** : les réglages des modules `setting`, `task` et `engine` (le socle, la mémoire, les commandes), plus ceux de l'éditeur et des contrôles, et ceux du plein écran de l'éditeur (`system_ui.full_screen.*` : un ensemble que l'éditeur passe à son hôte et suit, que l'hôte range sous le premier mot de son domaine, `system_ui`). Ceux du monde, du conducteur, de la scène et des modules déclarés restent grisés, avec la phrase « pas encore appliqué ». | L'hôte sans piste n'a ni monde, ni conducteur, ni module en marche. |
| 7 | **La catégorie d'un réglage de l'éditeur ou des contrôles** se lit dans leurs propres déclarations, pas dans le registre. | Le schéma ne porte pas encore les catégories (demande B). |
| 8 | **Les essais.** Un hôte par programme d'essais (`test_kit.rs`), pris par un essai à la fois. L'essai rend sa séance propre en sortant : son lien efface ce qu'il a écrit, puis attend une lecture de garde. Les réponses d'une seconde fenêtre (l'agent) lui sont gardées. Un délai d'essai du suiveur (`FOLLOW_DELAY_MS`) fait un hôte lent pour `the_window_never_waits_for_an_answer`. | Un seul hôte par processus ; une seule file de sortie. |
| 9 | **`a_settings_drag_allocates_nothing_per_value` part avec le pas 1b.** Celui-ci n'est pas fusionné (§6). | §14 : « ici si le pas 1b est déjà fusionné, sinon au pas 1b ». |
| 10 | **Le coût de l'ouverture de la fenêtre** : le schéma, sous sa forme entière (toutes les phrases), environ 880 Ko pour 1 021 réglages, est lu et ses lignes faites **sur le fil de l'hôte, après qu'il a dit qu'il sert** ; elles viennent à la fenêtre à un réveil, jamais sur le chemin de la première image. Puis les pages de `setting.list`. Une lecture d'événements alloue sa page (`EventsRead`), à un réveil, jamais à une image. Une réponse scalaire n'alloue rien (essai). La phrase d'une ligne est partagée (`Arc<str>`), jamais recopiée à l'ouverture de la fenêtre. | Chiffres lus sur l'hôte des essais, le 2026-12-11. Ce ne sont pas des mesures de banc. Un schéma illisible ne dit pas « le moteur n'a pas démarré », il dit « les réglages du moteur n'ont pas pu être lus ». |
| 11 | **Où la fenêtre écrit (revue du tour 1, C ; DEC-264).** Un réglage que la séance admet s'écrit dans la séance (`setting.set`, `setting.clear`). Un réglage que la séance n'admet pas mais que le fichier du joueur admet (`user`, ou `project, user` : ceux de MCP, par exemple) s'écrit dans le fichier du joueur de ce projet (`setting.user.set`, `setting.user.clear`), comme la copie privée l'écrivait avant. Les autres sont grisés, chacun avec une phrase vraie : « Seuls les fichiers du projet fixent ce réglage », ou « Fixé au build » pour un réglage du build. | Aucun réglage que la fenêtre écrivait avant ne cesse de s'écrire. La cible choisie (Global, Ce projet, Essai) reste à L2. |
| 12 | **Un refus se dit.** Un refus avant l'envoi (nom inconnu, réglage fixé, valeur qui ne va pas, pas d'hôte) et un refus de l'hôte vont au journal de la fenêtre : le nom du réglage, l'étiquette (`RefusedSetting`…) et, pour l'hôte, sa raison. Sur la ligne même, c'est pour L2 ou L3. | REG-14 : jamais sans effet en silence. |
| 13 | **Un seul projet pour l'éditeur et pour l'hôte (accorde l'amendement 1 point 6).** Le projet de `--project`, sinon `editor.project.path` tel que l'hôte l'a lu, sinon l'exemple. Quand `editor.project.path` désigne un autre projet que celui du lancement, le premier hôte est arrêté et attendu jusqu'à sa fin (dans la borne du point 15), puis un second est démarré sur ce projet, une fois, avant la première image ; l'éditeur reprend alors ses valeurs (taille, langue, zoom, police, plein écran) de ce second hôte, le projet gardé. Ce redémarrage n'arrive que si `editor.project.path` est écrit dans le fichier du joueur hors de la fenêtre (décision de l'agent qui conduit : il reste pour ce lot). **Suite à donner, chacune par un design** : (a) une fonction publique du moteur qui lit une valeur du fichier du joueur d'un projet sans démarrer d'hôte ; (b) la place juste du « projet à ouvrir » : un fichier de l'éditeur, propre à la personne et commun à tous les projets. Elles tenues, plus de second démarrage. | Le projet de l'hôte doit être connu pour le démarrer ; `editor.project.path` ne se lit qu'une fois l'hôte démarré. |
| 14 | **Sans hôte, la ligne de commande vaut quand même.** Les valeurs qu'elle donne (`--width`, `--height`, `--language`, `--history`, `--zoom`, `--swarm`, les options du plein écran…) sont écrites dans les ensembles que l'éditeur suit, sur leurs défauts déclarés. Les textes qu'elle donne passent à l'hôte en JSON : un `--font 2024`, ou un chemin qui contient des guillemets, ne le cassent plus. | D11. |
| 15 | **Le fil de l'hôte est toujours rejoint** : à la fermeture, à un départ abandonné de l'éditeur, au redémarrage et après une attente dépassée. À la fermeture, l'attente de sa fin est bornée par le budget d'arrêt de l'hôte pour les fichiers de la personne (`engine.stop.user_files_budget_ms`, tel que l'hôte le résout : la valeur de sa ligne que la fenêtre tient à jour, par sa page et ses événements ; si la fenêtre ne l'a pas encore lue, son schéma et sa page sont attendus, endormi, au plus l'attente du démarrage ; au-delà, son défaut déclaré. L'attente endormie suit le patron de la documentation de `std::thread::park` (https://doc.rust-lang.org/std/thread/fn.park.html, lue le 2026-12-11) : le fil qui attend se publie, puis se met en sommeil en boucle sur un drapeau ; un réveil donné avant le sommeil est gardé (le jeton), et les réveils parasites sont admis par la boucle. Une `Condvar` aurait mis un verrou sur chaque réponse de l'hôte, puisque chaque réveil aurait dû le prendre), plus une marge, réglage neuf `editor.engine_host.stop_margin_ms` (défaut 2 000 ms, bornes 0 à 60 000, sources fichier du joueur et séance, lue au moment d'attendre dans l'ensemble que l'éditeur suit ; `--host-stop-margin` l'écrit en séance). La même borne vaut pour tout chemin qui laisse partir le lien (sa chute comprise) : elle suit les valeurs de l'hôte à chaque regard du lien. Avant que l'hôte ne réponde, un départ abandonné ou une attente dépassée attendent sa fin dans la borne que donnent la marge de la ligne de commande (sinon son défaut) et le budget déclaré. Un hôte encore en démarrage quand l'attente a expiré est gardé, puis rejoint à la fermeture dans la même borne que l'hôte qui sert : l'attente du démarrage, épuisée, ne s'y ajoute pas. **Au redémarrage sur un autre projet (point 13), décision de l'agent qui conduit (revue du tour 4)** : pas d'attente sans borne. L'éditeur écrit d'abord qu'il attend la fin de l'hôte précédent, puis l'attend au plus `editor.engine_host.restart_wait_factor` fois la borne d'arrêt (réglage neuf, défaut 4, bornes 1 à 100, sources fichier du joueur et séance, lu au moment d'attendre ; `--host-restart-factor` l'écrit en séance). Au-delà, il ne lance pas le nouvel hôte : il dit que l'hôte précédent ne s'arrête pas, par le même chemin qu'un démarrage refusé, et s'ouvre sans hôte. Au-delà d'une borne, le fil est laissé à la fin du programme, et c'est dit, sur la sortie d'erreur et dans le journal de l'éditeur. | Aucun fil laissé tourner en silence, et une écriture du fichier du joueur jamais coupée. |
| 16 | **Un schéma venu après l'ouverture de la fenêtre** (`--settings`, un clic rapide) : la fenêtre retient la version du schéma de ses lignes ; quand elle change, la fenêtre est refaite, ce qui y attend gardé, et un schéma illisible le dit. Une copie résolue au démarrage ne remplace jamais une copie plus récente qu'un suiveur a postée (un échange sur une case vide). La lecture des événements va jusqu'à une page vide : une page plus courte que la limite ne dit pas que rien n'attend (les marques de perte comptent dans la limite). Une ligne que `--open` nomme avant le schéma est gardée, puis pressée quand la fenêtre est refaite ; la fenêtre n'est pas refaite sous un texte en cours de saisie. | Une fenêtre ouverte tôt n'est jamais vide en silence. |
| 17 | **La taille de la fenêtre** : la taille réglée est posée d'abord, puis l'état (agrandie). La taille reste le cadre ordinaire que la fenêtre reprend quand elle sort de l'état agrandi, et la surface prend la taille qu'a la fenêtre. Poser la taille après l'état le déferait : sous winit 0.30, `request_inner_size` pose la taille du contenu sous macOS et efface l'état agrandi sous Windows (relevé au tour 3 de la relecture). L'auto-essai ne couvre pas l'agrandissement (il s'ouvre à une taille donnée) : l'ouverture agrandie, et la taille réglée rendue en sortie de l'état agrandi, se vérifient à la passe en fenêtre. | Rien ne bouge à l'écran, rien ne se perd. |
| 18 | **Le geste ne coûte que son envoi (DEC-080).** Une valeur donnée se lit en valeur de la ligne (`SettingValue`), sans texte ; elle attend, si un appel de sa ligne est en vol, dans la place de la ligne, la dernière remplaçant la précédente, sans allocation pour un scalaire (essai `a_value_given_while_another_is_in_flight_waits_without_allocating`). Les arguments JSON de l'appel ne s'écrivent qu'à l'envoi. Le geste envoie ce qui attend, et rien d'autre : les réponses et les événements se lisent au réveil qui suit. Un nombre entier se compare à ses bornes en entier, lues entières dans le schéma : un nombre qu'un décimal ne tient pas exactement n'est jamais arrondi sur sa borne (essai `a_whole_number_past_its_bound_is_refused_exactly`). | La fenêtre ne travaille pas à chaque valeur d'un glissé. |
| 19 | **La fenêtre ne bouge que quand quelque chose a bougé (D16).** La réponse d'une écriture ne compte comme changement que si la valeur ou la marque de la ligne a changé, ou si l'hôte l'a refusée (essai `a_write_that_moves_nothing_leaves_the_window_still`). Les événements se lisent au plus `editor.engine_host.events_per_read` à la fois (réglage neuf, point d'en-tête). Le schéma se lit, sur le fil de l'hôte, par une source qui a le droit de lire (`observe`) : sans lui, l'hôte refusait `setting.get_schema` et la fenêtre de l'éditeur lancé ne montrait aucune ligne du moteur (relevé à la conformité, tenu par `the_end_of_the_host_is_waited_for_as_long_as_the_host_holds`). | REG-14, D16. |
| 20 | **Fichiers possédés par L1, au-delà de ceux du §14** : `app.rs` (le départ, la jonction, le redémarrage, la fermeture), `args.rs` (la ligne de commande), `settings.rs` (les réglages `editor.engine_host.*`), `labels.rs` (les mots des états de l'hôte), `selftest.rs` (l'auto-essai des lignes d'exemple), `test_kit.rs` (l'hôte des essais), `guard.rs` (la garde des ensembles), `opening.rs` (les polices comparées), `sample_data.rs` (un commentaire), `lib.rs` (le module neuf), `Cargo.toml` et `Cargo.lock` (`serde_json`), `docs/manual/editor.md` (l'hôte et ses options). | Ce que le code de L1 a dû toucher. |

**Technique de démarrage et de jonction (DEC-313 ; vérifiée sur le web par l'agent qui conduit le 2026-12-11).** Retenu :
- un fil nommé de la bibliothèque standard (`std::thread::Builder::name`), démarré avant la boucle ;
- une jonction par canal, `mpsc::Receiver::recv_timeout`, bornée par le réglage ;
- le réveil par `EventLoopProxy::send_event`, sous un permis atomique (amendement 1 point 9).

Écartés :
- `std::thread::scope` : l'hôte vit plus longtemps que la fonction qui le démarre ;
- `OnceLock::wait` : il n'a pas de borne de temps ;
- une tâche asynchrone : aucun exécuteur dans l'éditeur.

Sources connues : la documentation de la bibliothèque standard de Rust (`std::thread`,
`std::sync::mpsc`, `std::sync::OnceLock`) et celle de `winit` 0.30 (`EventLoopProxy`).
Vérification du 2026-12-11 : la jonction bornée d'un fil par un canal dont l'émetteur part avec le fil
(`recv_timeout`, `Disconnected` lu comme « fini ») est la forme commune en Rust stable, la bibliothèque
standard n'ayant pas de `join` borné : <https://docs.rs/crate/rstest/latest/source/src/timeout.rs>,
<https://docs.rs/crate/humthreads/0.1.3/source/src/handles/mod.rs>,
<https://doc.rust-lang.org/nightly/std/sync/mpsc/enum.RecvTimeoutError.html>. Un fil laissé au-delà
de la borne ne peut pas être tué : il est dit, comme le point 15 le prévoit.

### Amendement 3 — ce que le code de L2b a fixé (2026-12-12)

**Validé par l'agent qui conduit le 2026-12-12 (DEC-233), après deux tours de la relecture complète, la conformité finale (retouches relues) et le contrôle complet du lot.** Écrit par l'implémenteur de L2b
(branche `lot/composants-reglages`, partie de `develop` à `7d0175f4d`). Aucune promesse n'est retirée
(DEC-264), aucun `unsafe`, **aucun réglage neuf** : chaque mesure reprend une valeur de `controls.look.*`
qui existe (liste au point 6). À la demande de l'agent qui conduit, les doublons et la dette relevés au
nettoyage sont résorbés dans ce lot, hors de sa ligne de fichiers quand il le faut : `widgets/property.rs`,
`widgets/chip.rs`, `chart_tests.rs`, `web_tests.rs`, `test_kit.rs` de `t3dd_controls`, et `config.rs`,
`app.rs` de `t3dd_editor` (points 3, 4, 5, 7), et `tests.rs`, `composed_tests.rs` de `t3dd_controls` (les littéraux de `SliderSpec`, point 2). **Sections touchées** : §3.5 (la ligne de la note, son mécanisme), §13.5 (la demande I), §14 (les lignes de L2b, ses fichiers et ses essais, et de L3, le mécanisme de la note et le branchement des pièces de L2b), et `editeur.md` par son amendement 17.

| # | Ce qui est fixé | Pourquoi |
|---|-----------------|----------|
| 1 | **L'unité d'un nombre** : `NumberSpec::unit` (`&'static str`, vide sans unité ; constructeur `NumberSpec::unit(…)`, comme la lettre d'un axe). Le champ l'écrit lui-même, `muted`, dans le style d'une valeur, **au bout du champ**, au repos, en boîte de curseur et pendant la saisie ; la place du texte s'arrête au moins une espace avant elle (l'espace du Système international entre un nombre et son unité, mesurée dans la police, constante `Fixed (format)`). | Au bout du champ, l'unité ne bouge pas quand la valeur change ni quand on tape : pas de saut pendant un glisser. Les mots de l'unité sont ceux de la langue de l'éditeur, que la fenêtre tient (L3 : tirés de l'unité du schéma, qui est une liste fermée, `t3dd_reflect::Unit`) ; d'où une chaîne statique, sans copie ni allocation à l'image. Une seule fonction, `unit_split` (`widgets/number.rs`), rend la place de la valeur et celle de l'unité, avec la même borne (jamais moins que rien de large) : la place du texte du champ (`inner`), son dessin (`write_unit`) et la lecture d'un curseur l'emploient (DEC-265). |
| 2 | **L'unité d'un curseur** : `SliderSpec::unit`, avec `SliderSpec::new(min, max, step)` ; le curseur l'écrit dans **sa lecture**, `Slider::draw_readout` (la valeur écrite par l'appelant, puis une espace, puis l'unité, finissant au bout de la place, par le `draw_readout` commun). | Aujourd'hui la fenêtre écrit la valeur du curseur à côté de lui (`config.rs`) : l'unité y serait dessinée par la fenêtre, la faute que l'essai attrape. Pour l'unité du curseur, `config.rs` ne change que la construction de sa `SliderSpec` (`SliderSpec::new`), comme les littéraux des essais de `t3dd_controls` ; les autres changements de `config.rs` et d'`app.rs` dans ce lot viennent de la ligne de réglage gardée et de la ligne qui agit (points 3 et 5) ; L3 remplace l'appel de `draw_readout` de la fenêtre par `Slider::draw_readout`. |
| 3 | **La ligne de réglage, une seule forme** : `SettingWords` (nom, phrase, nom technique, glyphe, marque de niveau et son encre, note) ; `SettingLine::lay(text, look, largeur, &mots)`, **le seul appel qui mesure** : il rend les parts d'une ligne posée en (0, 0) et sa hauteur, la hauteur de `row` ; `SettingLine::at((x, y))` déplace ces parts sans rien mesurer ; `draw(canvas, (text, look), &mots, modifié)` ; `alert_row(haut)`. Plus de drapeau « expliquée », plus de forme en `_with`. Parts : `label`, `name`, `glyph`, `level`, `help`, `technical`, `note`, `control`, `reset`, `row` ; `help` n'a pas de hauteur sans phrase ; le glyphe n'est posé que s'il tient entier dans la colonne du nom. Sur la tête : le nom, aussi large que ses mots dans la place que laissent le glyphe et la marque (un long nom se coupe, la marque reste entière dans la colonne), le glyphe `muted`, la marque, chacun au milieu de la tête. Sous la phrase, sans écart, le nom technique en petit (10 points à chasse fixe). **La fenêtre garde la ligne posée** avec ses mots : `said::Said` (`config.rs`, champ `Row::said`) tient le titre, la phrase, les parts posées et la largeur de leur pose ; ses mots se donnent une fois, à la création de la ligne, et ne se lisent qu'ensuite : **de nouveaux mots viennent avec un nouveau `Said`**, qui part sans pose. `Said::laid` ne repose que si la largeur change ou si la pose a été oubliée (`Said::forget`, par `Config::forget_measures`, quand l'aspect ou le texte change) ; la ligne est déplacée à chaque place (`Config::line_at`). La mise en page de la note n'est donc jamais refaite à l'image ; son dessin coupe la phrase en lignes une fois, en l'écrivant, comme tout texte replié, et l'essai de budget du point 5 le borne (DEC-080). Tous les appels de `config.rs`, de `chart_tests.rs` et de `web_tests.rs` passent par elle ; les paramètres `text` devenus inutiles sont retirés (`cursor_at`, `control_of`, `own_control`, `follow_tip`, `bring_into_view`, `start_field`). | La fenêtre ne pose rien à la main (garde des composants) ; une ligne avec ces mots garde la tête d'une ligne simple, ce que l'essai vérifie. Un seul calcul de mise en page, gardé tant que la largeur et les mots ne changent pas : ni doublon (DEC-265), ni travail par image. VS Code marque de même, sur la ligne d'un réglage, qu'il est changé, et donne son identifiant à copier. |
| 4 | **L'étiquette** : `Tag` dans `widgets/marks.rs`, sans état, sans événement, sans curseur. Son fond, sa marge et son style sont **ceux de `Chip`, écrits une fois** dans `widgets/chip.rs` (`short_width`, `draw_short` : fond facultatif aux petits coins, `chip_padding` à chaque bout, `chip_style`) ; le fond du `Tag` est `surface`, celui d'une puce allumée `elevated` ; sa hauteur, une ligne de mots et `row_padding` dessus et dessous. Un filtre qui se joue reste `Chip`. | L'étiquette `Tag` du web (`surface`, `px-2 py-1`, rayon 4, `muted` ou teinté) ; ses mots prennent les 12 points de la puce plutôt que les 11 du web, pour une seule écriture (DEC-265). Carbon distingue de même l'étiquette en lecture seule (ni survol, ni focus, ni clavier) de celles qui se jouent. La marque est un texte qui décrit la ligne, pas un contrôle : elle n'entre pas dans le parcours de Tab. `editeur.md` amendement 17 l'ajoute à la liste des composants. |
| 5 | **Une seule « ligne qui agit » : `ActionLine`** (avec `ActionWords` : les mots, ceux du bouton, vides sans bouton, l'encre, pliés ou coupés), dans `widgets/property.rs`, qui remplace `AlertLine`. Elle tient l'état de son bouton et prend ses événements (`event` → `Pressed`), `parts`, `height`, `draw` ; **`parts` et `height` sont pour la mise en page seule** (elles plient les mots) ; `draw` et `event` ne mesurent que les mots du bouton (`button_at`), et `draw` plie la phrase une fois, en l'écrivant (essai `a_note_drawn_or_played_lays_no_word_but_what_it_writes`, vu rouge quand `draw` passe par `parts` : 118 textes mesurés au lieu de 61) ; ses mots dans le style d'un menu, la première ligne au milieu d'un contrôle ; son bouton, aussi large que ses mots, un contrôle de haut, finit avec sa rangée. **Deux usages** : l'alerte d'un raccourci déjà pris (encre du danger, coupée, rangée de `SettingLine::alert_row`, bouton sous la fin du contrôle ; sans bouton quand un menu du système tient la combinaison) et **la note d'une ligne** (`presentation.md` amendement 17, 17.14, versée ici ; `AlertLine` devient `ActionLine` dans la liste des composants d'`editeur.md` par son amendement 17 : `SettingWords::note`, encre du texte, pliée, rangée `SettingLine::note`, un écart sous la phrase et le nom technique, du début de la ligne à la fin du bouton de fin de ligne, qui garde sa place). La fenêtre garde une `ActionLine` par note, comme le bouton de fin de ligne. Essai `a_setting_line_places_its_note_and_its_button_under_its_help`. | 17.14 (4) donne la note au lot du composant, et elle est la même pièce que l'alerte (DEC-265, demande de l'agent qui conduit) : une seule écriture de la mise en page, de l'état du bouton et de son événement. Le mécanisme qui dit à une ligne la commande d'état qui la nourrit est décidé au §3.5 (`x-t3dd-note`, demande I du §13.5) et codé par L3 (17.14 (2)). |
| 6 | **Mesures reprises**, aucune neuve : `gap`, `label_glyph_gap`, `glyph_small`, `modified_mark`, `chip_padding`, `chip_style`, `row_padding`, `radius_small`, `surface`, `elevated`, `muted`, `text`, `danger`, `caption`, `menu_style`, `value_style`, `legend_width`, `control`, `input_padding`, `readout_width`. Le style du nom technique est une constante de la charte (`Fixed (chart)`, comme le titre d'une page). | Règle 10 : rien en dur, sans réglage neuf à montrer dans la fenêtre. |
| 7 | **La lecture d'un curseur tient dans sa rangée** : `draw_readout` (`widgets/property.rs`) coupait la valeur à `readout_width`, pas à la place qui reste dans la rangée, et l'unité (« 0.25 ms » dans 40 pixels) débordait sur la piste. La valeur est coupée à la plus petite des deux ; l'unité, écrite d'abord au bout, est coupée elle aussi si la rangée est plus étroite qu'elle (`write_unit` reçoit la rangée). Essai `a_readout_keeps_its_value_and_its_unit_within_its_row`, vu rouge sur l'ancienne coupe. | Un défaut réel relevé par la relecture : une lecture ne dessine jamais hors de sa place. |
| 8 | **Les pièces sans appelant hors des essais aujourd'hui, et le lot qui les branche** : `NumberSpec::unit`, `SliderSpec::unit`, `Slider::draw_readout` (qui remplace l'appel de `draw_readout` de `config.rs` au curseur), `SettingWords::technical`, `glyph`, `level` et `note`, `Tag`, la rangée `SettingLine::note` et la note par `ActionLine` : **L3** (`reglages-provenance`), écrit dans sa ligne du §14. Le cadenas est déjà au jeu d'icônes : `Icon::Padlock` (`icons.rs`, le `mdiLock` du jeu du web, `icons/glyphs.rs`), dessiné dans son carré à chaque taille par l'essai de toutes les icônes (`every_icon_draws_inside_its_square_at_every_size_of_the_chart`) ; l'essai du point 3 pose ce glyphe. Rien n'est à ajouter à L3. Pas de page du manuel : ce sont des pièces internes de l'interface. | Ni code mort ni dette : chaque pièce publique a son lot qui l'appelle, nommé ici et dans le §14. |
| 9 | **La largeur de la lecture d'un curseur**, promesse ajoutée à la ligne de L3 du §14 (`reglages-provenance`) : la place de la lecture est aussi large que la plus large valeur possible du réglage, son maximum écrit avec ses décimales, une espace et son unité, mesurée une fois, à la pose de la ligne (`SettingLine::lay`), jamais à l'image ; la lecture n'est plus coupée tant que la valeur reste dans ses bornes. Aujourd'hui `config.rs` lui donne `setting_controls.slider.1`, une largeur fixe de l'aspect. | La lecture tient dans sa rangée (point 7) ; il reste à ce que la rangée tienne la lecture : une valeur coupée d'une ellipse ne se lit plus. |
| 10 | **Un lot qui touche les mêmes fichiers** : `lot/doublons-28-petits` (session des doublons, pas encore fusionné) touche aussi `widgets/chip.rs`, `widgets/property.rs`, `widgets/tests.rs` et `config.rs`, et rend `ButtonState::disabled` privé (lu par `disabled()`). **L2b est fusionné le premier** ; le lot fusionné en second reprend les fichiers de l'autre et passe à `disabled()` partout où L2b lit ou écrit `disabled` (`Chip::draw` dans `widgets/chip.rs`, par `state.disabled`). L'agent qui conduit prévient la session des doublons. | Deux lots ouverts sur les mêmes fichiers : l'ordre de fusion et la reprise se disent avant, pas à la fusion. |

Sources, vérifiées le 2026-12-12 (DEC-313) : l'unité, option du champ de nombre et écrite avec la valeur,
<https://react-spectrum.adobe.com/react-spectrum/NumberField.html> (« Units ») et
<https://docs.blender.org/manual/en/latest/interface/controls/buttons/fields.html> (« Number fields store
values and units ») ; l'espace entre un nombre et son unité, brochure du Système international (BIPM,
§5.4.3, <https://www.bipm.org/en/publications/si-brochure>) ; l'étiquette en lecture seule, sans état ni événement,
<https://carbondesignsystem.com/components/tag/usage/> (« Read-only tags … can not be interacted with ») ;
la marque d'un réglage changé sur sa ligne et son identifiant à copier,
<https://code.visualstudio.com/docs/configure/settings> ; la description d'un contrôle par un texte visible
plutôt que par une bulle, <https://www.w3.org/WAI/ARIA/apg/practices/names-and-descriptions/>.

### Amendement 4 — ce que le code de L2 a fixé (2026-12-12)

**Validé par l'agent qui conduit le 2026-12-12 (DEC-233), après cinq tours de la relecture complète, la conformité finale (retouches relues) et le contrôle complet du lot.** Écrit par l'implémenteur de L2
(branche `lot/reglages-cible`, partie de `develop` à `c49de8f4f`). Aucune promesse n'est retirée
(DEC-264), aucun `unsafe`, un réglage neuf, celui que le §9 prévoit (`editor.settings.save_target`),
déclaré avec ceux de l'éditeur et montré dans la fenêtre, page « Général ». **Sections touchées** :
§3.3, §3.4, §3.8, §9 (« Dans l'éditeur »), §13.5 (demande K, neuve), §14 (ligne de L2 : fichiers et
essais).

| # | Ce qui est fixé | Pourquoi |
|---|-----------------|----------|
| 1 | **La fin du geste est Appliquer ou OK, jusqu'au temps 0 du calibreur.** Seuls OK, Appliquer, le bouton de fin de ligne, la note et le menu d'une ligne passent par la cible ; une valeur que le programme donne (le projet ouvert, `editor.project.path`, une liste d'un panneau, l'auto-essai) reste en séance (`EngineSettings::give_from_program`), jamais dans un fichier. La fenêtre de `develop` attend encore Appliquer (`mires.md` A1.2 F n'est pas codé : le calibreur attend l'accord du mainteneur). À Appliquer, **toutes les lignes appliquées ensemble** (`EngineSettings::apply`) : chaque valeur part dans la séance (`setting.set`, l'effet aussitôt) ; une fois les écritures de séance de toutes les lignes d'un niveau répondues, la séance est relue (`setting.get`), puis **un seul `setting.save` par niveau, avec tous les noms** : une écriture du fichier, une version d'avant, quel que soit le nombre de lignes (corrige la relecture du tour 1, G3). Une écriture refusée oublie ce que le geste devait garder et ce qui la suivait (`LineGesture::refused`, G5) ; une valeur d'essai donnée après un geste en commence un autre (`LineGesture::restart`, appelé par `set` et par une écriture d'essai) et n'hérite jamais de l'enregistrement du geste d'avant (G1). Le temps 0 n'aura qu'à appeler `set` à chaque valeur et `apply` au relâcher. | Le §3.3 suppose « aussitôt » (§1, non-objectifs : il vient du calibreur) ; L2 ne le refait pas, il le rend possible sans rien réécrire. |
| 2 | **L'en-tête montre quatre puces : « Auto · Global · Ce projet · Essai »**, à la fin de la ligne du titre, sur toutes les pages quand un hôte sert la fenêtre (les deux puces d'exemple « Projet / Cette scène », la valeur d'exemple `settings.scope` et le champ `scoped` des pages disparaissent ; « Cette scène » revient avec L7, par la portée `track` des lignes et non par une liste de pages). « Auto » est la valeur par défaut du réglage : la montrer dit d'un coup d'œil que rien n'est choisi, et la rend d'un clic. **Global paraît dès qu'une ligne du schéma l'admet** (`x-t3dd-sources` contient `all_projects`). **Le report de Global est levé** : `reglages-source-global` (`reglages.md` amendements 26 et 49) est fusionné ; aucune ligne de l'éditeur n'a changé pour lui, la macro donnant `all_projects` aux ensembles `editor.*` et `controls.look*` (essai `every_preference_of_the_editor_and_of_the_look_takes_all_projects`). Auto place une préférence en Global (`setting.save {to: all_projects}`), le bouton de fin de ligne la retire (`setting.all_projects.clear`), « Mettre dans le projet » la déplace de Global au projet, deux fichiers écrits, chacun sa version d'avant. | §3.4 « toujours visible » ; le brief du lot : Global s'ajoute sans réécrire la fenêtre. |
| 3 | **La règle de placement** (`settings_target::place`) : la cible choisie donne un niveau voulu (Auto : le projet pour un réglage du moteur, Global pour une préférence ; Ce projet : le fichier du joueur de ce projet pour une préférence) ; si la ligne ne l'admet pas, le niveau admis le plus proche, **les plus forts d'abord** (la valeur prend effet), puis les plus faibles. **« Essai » ne se replie jamais vers un fichier** (décision de l'agent qui conduit, DEC-090, après la conformité) : une ligne que la séance ne tient pas est grisée tant que l'essai est choisi, avec sa raison (« L'essai ne tient pas ce réglage : il ne s'écrit que dans un fichier… »), et rien n'est écrit ; une autre cible la rend. Le type de la cible de la fenêtre s'appelle `WindowTarget` (le registre a déjà un `SaveTarget`, le `to` de `setting.save`). Une préférence se reconnaît par ses sources (le fichier du joueur sans le projet), jamais par une liste de domaines. Quand le niveau n'est pas le voulu, **la bulle de la ligne le dit** (« Ce réglage n'admet pas ce choix : la valeur va … »), pas une note : avant Global, plus de cent cinquante lignes de préférences porteraient la même note. | §3.4 « jamais une autre en silence » ; la lisibilité de la fenêtre. |
| 4 | **L'essai à blanc** : quand une ligne prend une valeur en attente, par le pointeur, les touches ou une liste ouverte, et de nouveau quand ses mots changent, la fenêtre appelle la commande de son niveau en essai à blanc (`setting.project.set`, `setting.all_projects.set`, `dry_run`), **un seul en vol par ligne**, le dernier demandé gardé avec ses mots pour la suite ; chaque ligne numérote ses essais à blanc (une génération, avancée par un nouveau geste et par ce qui oublie la valeur en attente) et laisse la réponse d'une génération passée ; un changement de cible les redemande tous. Le moteur répond par **un plan**, pas par l'avertissement `setting.masked` : la fenêtre lit la ligne du plan qui commence par `t3dd_settings::commands::MASKED_PLAN` (la constante du registre, exportée par ce lot, jamais recopiée), ignore la séance (la fin du geste la vide), puis lit `setting.source.list` pour la valeur qui masque. La ligne dit alors, sous sa phrase, « Joueur fixe 12 ici : la valeur écrite ne s'appliquera pas », et son bouton « La retirer » retire cette valeur de son niveau ; sous une valeur du projet qui masque Global, « Écrire pour ce projet » écrit la valeur dans le projet (`setting.project.set`). Une note d'une valeur jamais appliquée part avec elle : son bouton de fin de ligne, Annuler, la fermeture. **Demande K (neuve, à `reglages.md`)** : que le plan d'un essai à blanc d'une écriture de fichier porte le masque en forme typée (un champ `masked_by` : le code `setting.masked`, la position et sa valeur), que `setting.save {to: user}` rende les états relus comme les autres écritures, que `Cleared`, `setting.save` et `setting.get` portent la version de leur changement ou de leur lecture, et qu'un enregistrement puisse être conditionné à une version (`setting.save {if_version}` : refusé si la ligne a changé depuis), ce qui remplace la relecture d'avant l'enregistrement ; elle tenue, la fenêtre ne lit plus aucun mot de l'hôte et ne relit plus une ligne après un retrait. | Le §3.4 attendait `setting.masked` d'un essai à blanc, que seule une écriture réelle donne. |
| 5 | **La note d'une ligne** (les mots de l'hôte qu'elle cite, la raison d'un refus, une position de profil, restent en anglais jusqu'à la demande G) porte ce que l'hôte dit d'une écriture de la fenêtre : la valeur masquée (ci-dessus), l'écriture refusée (« Pas écrit : <raison de l'hôte> », à l'encre du danger, et au journal), le fichier changé sur le disque. Elle est la pièce de L2b (`SettingWords::note`, `ActionLine`), posée une fois par mots (`said::Said::set_note`), jamais à l'image. Quand L3 ajoutera la note déclarée (`x-t3dd-note`), la note de la fenêtre passe devant tant qu'elle dure (elle naît d'un geste et s'efface au suivant). | REG-14 ; DEC-265 (une seule écriture de la note). |
| 6 | **Un fichier du projet changé sur le disque** : le moteur n'écrit pas depuis la copie lue ; il écrit dans le fichier tel qu'il est et avertit `setting.file_changed_on_disk`. Les autres lignes du coéquipier sont gardées ; **la clé écrite, si le coéquipier l'a changée aussi, prend la valeur de la fenêtre** : la sienne est écrasée, et la ligne le dit (essais `a_project_file_changed_on_disk_is_never_overwritten` pour les autres clés, `a_key_a_teammate_changed_on_disk_is_written_over_and_said` pour la même). Le §3.8 disait « refusé (`command.conflict`) » : le travail du coéquipier n'est jamais écrasé depuis la copie lue : ses autres lignes restent ; seule la clé que la personne écrit prend sa valeur, et la ligne le dit. | Ce que fait `persist` de `develop`, lu par l'essai. |
| 7 | **Le retour d'un clic** retire la valeur du niveau qui la donne (`setting.clear`, `setting.project.clear`, `setting.user.clear`, `setting.all_projects.clear`) ; sa bulle nomme ce niveau, et, l'hôte interrogé **une fois au survol** (`setting.source.list`), la valeur qui reviendrait (« Revient : Projet (50) »). Une valeur d'une plateforme, d'une scène ou d'un profil n'a pas ce bouton : « Retirer de settings/platforms/<nom>.toml » est au menu de la ligne (scène : L7 ; profil : L8). | §3.4. |
| 8 | **Le menu d'une ligne**, au clic droit : « Mettre dans le projet » (une valeur d'essai ou Global ; pour une préférence, le fichier du joueur de ce projet), « Mettre en global » (une valeur d'essai, Global présent), « Retirer de la plateforme <nom> » (une plateforme, nommée par la position que l'hôte donne, jamais un chemin écrit par la fenêtre). **`setting.save {to: all_projects}`** n'existe pas dans l'hôte de `develop` : il vient avec le lot `reglages-source-global` (en relecture) ; la fenêtre ne l'envoie qu'à une ligne qui admet Global, donc jamais d'ici là, et l'essai qui l'exerce est gardé pour Global (point 12). C'est le menu des contrôles (`Menu`), dans la surface où s'ouvrent déjà les listes de la fenêtre, une fenêtre du système (DEC-275), joué aux touches comme à la souris. Une valeur d'essai monte par un `setting.save` (un fichier écrit) ; une valeur Global par une écriture dans le projet puis, **seulement si elle a réussi**, son retrait de Global (deux fichiers, chacun sa version d'avant ; `LineGesture::give_then`). | §3.4. |
| 9 | **Ce que la fenêtre ne grise plus** : un réglage que seul le projet admet s'écrit dans le projet ; ne restent grisés qu'un réglage du build, un réglage que seules une plateforme ou une scène règlent (avec ses mots : « Seule une plateforme ou une scène règle ce réglage »), et, pour l'essai, une ligne que la séance ne tient pas (point 3). Les réglages qu'aucun hôte de l'éditeur n'applique restent grisés, comme l'amendement 2, point 6, l'a validé (décision de l'agent qui conduit, DEC-090). **Question ouverte pour le mainteneur** : les laisser écrire dans un fichier, puisqu'une valeur de fichier vaut pour le jeu même quand l'éditeur ne l'applique pas. | L'essai `every_setting_but_a_build_one_is_written_by_the_window`. |
| 10 | **Les versions.** L'hôte donne un seul numéro à toute une passe (`reserve_number`, `close_pass`), pas à chaque changement. Chaque ligne garde la version de la valeur qu'elle montre et l'appel qui la lui a donnée (`invocation_word`). Un événement plus ancien est laissé ; un événement de la même version venu du même appel aussi (c'est le changement qu'elle tient) ; un événement de la même version venu d'un autre appel fait relire la ligne (`setting.get`). Une réponse de la fenêtre est prise sauf si la ligne tient plus récent (`settings_target::newer`). Les événements des appels de la fenêtre restent lus : un profil, un défaut dérivé, un réglage emporté par un autre changent avec eux. Un retrait (`Cleared`, sans version) et une écriture qui ne relit rien (`setting.save {to: user}`) font relire leur ligne, en un seul `setting.get` pour toutes les lignes d'un enregistrement. **Avant l'enregistrement**, la séance relue (cette relecture est prise après les événements lus avec elle) : « un autre a écrit » quand un changement de la ligne plus récent que l'écriture d'essai de la fenêtre est arrivé depuis, ou quand un autre appel a changé la ligne dans la passe même de cette écriture (un drapeau de la ligne, posé dans les deux ordres d'arrivée : réponse puis événement, événement puis réponse) ; jamais par une comparaison de valeurs, la valeur lue étant l'effective, ramenée dans sa limite. La version de l'écriture d'essai repart à chaque geste ; elle vient de l'écriture elle-même : la version de sa réponse, même plus ancienne qu'un événement lu avant elle, sinon, pour une écriture sans changement donc sans version, celle que la ligne tenait quand l'appel est parti ; « Mettre dans le projet » d'une valeur d'essai prend celle de la valeur montrée. Quand un autre a écrit, la valeur de la fenêtre est écrite directement au niveau voulu, et la ligne le dit. Une ligne appliquée de nouveau entre-temps, ou dont une étape attend, sort de cet enregistrement et attend le suivant ; une relecture refusée est dite sur chaque autre ligne, et rien n'est gardé ni écrit. La cible choisie dans la fenêtre tient tant que l'appel de son choix est en vol (lectures et événements ne la font pas céder) ; à la réponse, elle ne cède à celle de l'hôte que si aucun choix plus récent n'attend, ou si l'hôte tient déjà ce choix. Une note de masque reprise à Appliquer ou à OK garde la génération de son essai à blanc, pour que la valeur qui masque lui parvienne. **Forme plus simple écartée** (tour 4 de la relecture) : écrire à Appliquer directement au niveau visé, sans la séance, supprimerait la détection, mais l'hôte n'a d'écriture d'un fichier que nom par nom (`setting.project.set`, `setting.user.set`) : N lignes feraient N écritures et N versions d'avant ; seul `setting.save` écrit plusieurs noms en une fois, et il part de la séance. Elle deviendra possible avec l'enregistrement conditionné de la demande K. **Écart ouvert, fermé par la demande K** : une réponse sans version (le `FileWritten` d'un `setting.save`, une lecture `setting.get`) ne peut pas être ordonnée contre un événement. Une relecture lue avant des événements plus anciens qu'elle peut montrer un instant une valeur plus ancienne, jusqu'aux événements suivants ; un changement d'un autre écrivain arrivé après la relecture d'avant l'enregistrement, et avant l'enregistrement lui-même, part dans l'enregistrement. Le traitement de la relecture après les événements de la même lecture réduit cette fenêtre sans la fermer. | D16 ; une ligne ne montre jamais une valeur plus ancienne que la sienne. |
| 11 | **Un schéma venu après l'ouverture de la fenêtre** (défaut venu de L1) ne refait plus les lignes à neuf : chaque ligne qu'il déclare encore garde sa valeur, sa version, son geste, sa note et ce qui attendait, sous sa nouvelle clé ; les appels en vol, les lignes à garder et à relire suivent ; une ligne disparue laisse les siens. La fenêtre refaite retrouve ses valeurs en attente par le nom des lignes. **Fichiers touchés au-delà du §14** : `engine_settings.rs` (le client des commandes : niveaux, geste, enregistrement par niveau, versions, essai à blanc, note, provenance), `engine_host.rs` (l'appel en essai à blanc, l'enregistrement des appels des essais), `app.rs` (jouer ce que demande la fenêtre, les lignes appliquées ensemble, la cible et les notes d'essai oubliées à sa fermeture, la réponse de la surface), `labels.rs` (les mots, quinze langues), `sample_data.rs` et `selftest.rs` (la valeur d'exemple `settings.scope` et ses deux pas retirés), `guard.rs` (le fichier des essais mis à part), `lib.rs`, `docs/manual/editor.md` ; **dans `t3dd_settings`, une ligne** : la constante `MASKED_PLAN` du plan rendue publique (`commands/session.rs`, `commands/mod.rs`), à la demande de l'agent qui conduit, pour que l'éditeur ne la recopie pas. | Ce que le code de L2 a dû toucher. |
| 12 | **Les essais.** Faits, chacun vu rouge avec sa faute : `a_drag_writes_the_project_file_once_with_one_previous_version`, `every_setting_but_a_build_one_is_written_by_the_window`, `an_editor_preference_for_one_project_never_enters_the_versioned_project`, `an_engine_setting_goes_to_this_project_without_choosing`, `the_chosen_target_is_gone_when_the_window_closes`, `trial_values_are_gone_after_a_restart`, `one_click_goes_back_to_the_level_below_and_says_which`, `a_value_changed_in_the_window_is_a_one_line_diff`, `a_project_file_changed_on_disk_is_never_overwritten`, `a_project_file_that_cannot_be_written_says_so_on_the_line`, `a_session_of_settings_replays_the_same_files` ; et, en plus : `a_project_value_under_a_player_value_says_so_before` (l'essai à blanc et sa note, le niveau du joueur au-dessus du projet), `a_trial_value_put_in_the_project_leaves_the_session`, `a_choice_the_line_does_not_take_goes_to_the_nearest_level_and_says_it`, `a_gesture_keeps_one_value_in_flight_and_its_end_after_the_last`, et dans `config.rs` `a_line_of_the_trial_offers_the_project_and_its_button_says_what_comes_back` ; après le tour 1 de la relecture : `a_trial_value_after_a_gesture_never_inherits_its_save` (G1), `an_older_event_of_the_window_leaves_the_newer_answer`, `an_older_event_of_another_writer_leaves_the_newer_answer`, `an_older_answer_leaves_the_newer_event`, `an_event_of_the_window_on_another_line_is_taken` (G2), `two_lines_applied_together_write_the_project_once` (G3), `a_value_typed_at_the_keys_is_foreseen_once_a_word` (G4), `a_refused_step_lets_nothing_that_followed_it_go` (G5) ; après le tour 2 : `an_event_of_the_same_pass_from_another_call_is_read_again`, `a_value_the_host_brought_within_a_limit_is_kept_as_written`, `a_line_applied_again_before_its_save_leaves_it`, `a_reading_refused_before_a_save_is_said_and_keeps_nothing`, `a_dry_run_answered_after_cancel_says_nothing`, `a_schema_come_late_keeps_the_gestures_and_the_values_waiting` ; après le tour 3 : `a_value_applied_before_the_provenance_keeps_its_warning`, `a_trial_value_a_teammate_changed_is_put_in_the_project_as_shown`, `the_same_value_applied_again_is_kept_as_written`, `a_target_chosen_after_another_holds_while_the_first_answers` ; après le tour 4 : `a_teammate_read_before_an_answer_with_a_version_is_another_writer`, `a_teammate_read_before_an_answer_without_a_version_is_another_writer`, `a_value_kept_by_ok_before_the_provenance_keeps_its_warning` ; après le tour 5 : `a_teammate_of_the_same_pass_after_the_answer_is_another_writer`, `a_teammate_of_the_same_pass_before_the_answer_is_another_writer`. **Gardés pour Global, livrés après la fusion de `reglages-source-global`** : `a_project_value_beats_the_all_projects_one` (et le retour d'un niveau par `setting.all_projects.clear`), `an_all_projects_value_under_a_project_value_says_so_before` (et le bouton « Écrire pour ce projet »), `an_editor_preference_goes_to_all_projects_and_follows_every_project` (Auto vers Global, `setting.save {to: all_projects}`, un autre projet de la même personne), `moving_an_all_projects_value_to_the_project_writes_two_files_each_with_its_previous_version` ; et `every_preference_of_the_editor_and_of_the_look_takes_all_projects`. | §14, ligne de L2. |

Sources, vérifiées le 2026-12-12 (DEC-313) : la hiérarchie des niveaux, le plus précis l'emportant, et
la remise d'un réglage par le menu de sa ligne, <https://code.visualstudio.com/docs/configure/settings>
(« Settings precedence » : Default < User < Remote < Workspace ; « Reset Setting » au menu de la
roue) ; des préférences de l'outil, à la personne, enregistrées hors du projet, et le retour à
l'enregistré, <https://docs.blender.org/manual/en/latest/editors/preferences/introduction.html>
(« Auto-Save Preferences », « Revert to Saved Preferences ») ; deux fenêtres séparées, les préférences
de l'éditeur et les réglages du projet, <https://docs.unity3d.com/Manual/Preferences.html> et
<https://docs.unity3d.com/Manual/comp-ManagerGroup.html> ; JetBrains range de même les réglages de
l'IDE hors du projet et ceux du projet dans son dossier `.idea` (sa page d'aide se rend par
JavaScript et n'a pas pu être relue ici : non vérifié) ; l'écriture sûre d'un fichier (fichier
temporaire, synchronisation, renommage), <https://lwn.net/Articles/457667/> et
<https://danluu.com/file-consistency/> (« rename isn't atomic on crash » sans synchronisation) :
c'est `persist` du moteur, que la fenêtre emploie sans le refaire ; la modification d'un fichier TOML
en gardant sa forme, <https://docs.rs/toml_edit/latest/toml_edit/> (ce que les fichiers de l'auteur
emploient, d'où le diff d'une ligne). **Verdict** : la fenêtre n'écrit aucun fichier elle-même ;
l'état de l'art de l'écriture est dans le moteur, et la fenêtre suit la logique de VS Code (niveaux
superposés, retour par ligne), en mieux : chaque ligne dit son niveau, ce qui la masque avant
l'écriture, et le retour se fait un niveau à la fois.

### Amendement 6 — la page « Développement » : les réglages de l'outillage du dépôt dans la fenêtre (2026-12-12, repris quatre fois le même jour après ses conformités)

**Brouillon, à valider.** Écrit par l'architecte (branche `design/reglages-page-developpement`, partie de
`develop` à `0d939dd8c`), à la décision du mainteneur du 2026-12-12 (**DEC-315**, point 7 : « Page
Développement » — une page à part de la fenêtre Réglages, sous les autres ; règle : tout réglage du moteur
apparaît dans l'éditeur). **Repris** sur les décisions de l'agent qui conduit (DEC-090) après quatre
lectures de conformité ; chaque point dit entre crochets l'écart qu'il ferme : « 1. » pour la première
lecture (M1 à M9, m1 à m4 ; m5 laissé), « 2. » pour la seconde (A à E, m1 à m9), « 3. » pour la troisième
(M1 à M9, m1 à m10), « 4. » pour la quatrième (A, B, C, m1 à m9) [3. m1]. Il suit l'amendement 5 (L3, sur
`lot/reglages-provenance`, pas encore fusionné) sans en dépendre pour le texte, et en dépend pour le code.
Aucune promesse n'est retirée (DEC-264), **aucun `unsafe`**, **cinq réglages neufs** (point 11), **aucune
crate neuve par ce design** [4. m1] : la crate du transport par processus enfant est demandée à `core.md`
(demande T), avec ses deux dépendances, l'option `process` de `rustix` (clé de l'espace de travail) sous
Unix et `process-wrap` sous Windows (point 6, §10) ; l'éditeur ne la lie que dans sa construction
`dev-tools`. **Crates touchées** [1. m4] : `t3dd_editor` (L3c) ; `t3dd_settings` (demande O),
`t3dd_command` (demande P), la crate que `core.md` choisira pour `project.*` (demande S), la crate du
transport (demande T), l'outillage `xtask` (demandes Q et T) et `t3dd_cli` (qui prend la crate du transport,
`commandes-L6`), chacune par son design et son lot. **Sections touchées** : l'en-tête ; §3.6 ; §3.11 (une
ligne) ; §9, « Réglages » (cinq lignes) et « Dans l'éditeur » (une ligne) ; §10 (deux lignes) ; §12 (une
ligne) ; §13.5 (demandes O à T, neuves) ; §14 (L3c neuve, L10 complétée) ; ce §15.

**Ce que la personne verra.** Tout en bas de la liste des pages de la fenêtre Réglages, une page
« Développement » : les réglages des outils du dépôt du moteur (les bancs, la mesure du temps de build, les
contrôles), chacun avec son nom, sa phrase, sa valeur, sa marque « Défaut » ou « Dépôt » et son bouton de
retour au défaut ; en tête, une phrase qui dit qu'ils s'écrivent dans le fichier `settings/project.toml` du
dépôt et que chaque outil le lit à son prochain appel. La page n'existe que dans l'éditeur construit pour
développer le moteur (la feature `dev-tools`) : un éditeur livré n'en contient rien.

| # | Ce qui est fixé | Pourquoi |
|---|-----------------|----------|
| 1 | **Ce qu'il y a à montrer, lu dans le code de `develop` (`0d939dd8c`).** Trente-trois réglages en sept ensembles, déclarés par l'outillage `xtask` avec la dérivation du registre (`xtask/src/settings.rs`, `SETS`) : `dev.hardcoded.*`, `dev.settings_coverage.*`, `dev.crate_graph.*`, `dev.build_time.*`, `dev.bench.*`, `dev.conformity.*`, `dev.check.*` (`workspace.md` §15.4, §15.12). Ils sont résolus par `t3dd_settings`, dans un registre d'hôte de sorte « outil » que `xtask` fait à chaque appel (`settings::resolve`) : le défaut, puis **le projet, qui est le dépôt du moteur** (`settings/project.toml` à sa racine ; il n'existe pas encore), puis la séance, **qui est les arguments de l'appel**. Jamais Global (`NEVER_ALL_PROJECTS`, `crates/t3dd_settings/src/registry/build.rs`), jamais le joueur. Le côté machine des bancs (`bench-runner`) lit les mêmes réglages `dev.bench.*` par ses variables `T3DD_BENCH_*`, que `dev.bench.run` remplit depuis la valeur résolue (`machine_values`). **Aucun de ces réglages n'est dans l'hôte de l'éditeur, et aucun ne peut y être** : le moteur ne dépend jamais de `xtask` (`commandes.md` §3.14), et leur projet est le dépôt, pas le projet ouvert. | DEC-315 point 7 ; l'écart suivi depuis `workspace.md` amendements 39 et 41. |
| 2 | **Hors du livré : la feature `dev-tools` de `t3dd_editor`** [1. M1], sur le modèle de la feature `self-test` du pas 4b d'`editeur.md`. La page, le fournisseur `dev` et la recherche du dépôt (points 3 et 5), les cinq réglages `editor.dev_tools.*` (point 11), leurs mots, et le lien à la crate du transport (demande T) n'existent que dans une construction qui la demande ; coupée par défaut, allumée par le lancement de l'éditeur pour développer le moteur (la commande que donne `docs/manual/editor.md`). Un essai prouve qu'une construction livrée n'en contient rien (`a_shipped_build_holds_nothing_of_the_development_page`), et la garde des sources refuse un de leurs fichiers compilé hors de `cfg(feature = "dev-tools")`. **La fédération** est de même une option de `t3dd_command`, éteinte par défaut (demande P (3)) [3. M7]. **Un éditeur livré qui lit `editor.dev_tools.*` dans un fichier** [2. m9] : ces noms n'y sont pas déclarés ; la ligne est gardée dans le fichier sans être appliquée ni réécrite, comme toute ligne d'un module absent (§3.8, « Rien de perdu »), et se lit dans le volet des fichiers (L6). | L'outillage n'entre jamais dans un éditeur ni dans un jeu livrés (`workspace.md` §15.14). |
| 3 | **Les commandes de l'outil passent par la fédération** [1. M7 ; 2. A, E, m5, m6 ; 3. M2, M7], le modèle validé de `commandes.md` (§3.2.2, §3.14), sous l'option `federation` de `t3dd_command`, éteinte par défaut, que prennent `t3dd_cli` et l'éditeur ; un essai prouve qu'un jeu livré n'en a rien (`a_shipped_game_holds_nothing_of_the_federation`, demande P (3)). **Le fournisseur** : la construction `dev-tools` déclare à l'hôte, à son démarrage, un fournisseur externe nommé `dev`, éteint, avec le transport de la crate de la demande T et sa description du lancement (le dossier du dépôt, point 5 ; le programme de Cargo ; les mots de l'appel) ; rien n'est lancé. **Les gestes et leurs commandes** (demande P (4)) : à la première vue de la page, ou à la première recherche, la page appelle `command.provider.enable {provider: "dev"}` (`control`) : le transport relit la description du lancement et ses réglages (point 4), la fédération lit le catalogue de l'outillage (`cargo xtask catalog`, `t3dd.catalog.v1`), inscrit ses commandes au registre de l'hôte en une nouvelle génération du catalogue (`command.catalog_changed`) et rend la liste inscrite ; **« Réessayer »** du bandeau rejoue la même commande ; `command.provider.disable {provider}` retire les commandes en une nouvelle génération et arrête le transport ; `command.provider.list` dit chaque fournisseur, son état, sa génération et sa dernière erreur. Sur MCP, une connexion ouverte avant l'inscription demande l'accord d'une personne au premier appel. Toute commande `dev.*` passe ensuite par `Registry::call` : porte unique, essai à blanc, relevé des appels, journal, et, dès le pas 3 d'`editeur.md`, terminal, MCP et UTCP par le même lien ; **la réponse va à la source de l'appelant**. **Les noms que la page appelle viennent du catalogue lu** [2. m5] : la commande dont le résultat est la forme du schéma de l'hôte (`setting.schema_result`), celle de la liste (`setting.list_result`), celle de la provenance (`setting.provenance`) ; parmi celles qui rendent `setting.file_written`, le verbe de la grammaire (`set`, `clear`, `save`, `commandes.md` §9.3) choisit ; aucun nom `dev.…` n'est écrit dans l'éditeur, et la garde de L4 reste vraie. **L'essai à blanc se déduit de la classe** déjà portée par chaque entrée du catalogue (`effect`) ; aucun champ n'est ajouté au catalogue [3. M2]. | Une seule porte, un seul relevé, la parité (T-PIL-1, T-PIL-3, C-8) ; chaque geste est une commande (EX-5). |
| 4 | **Le transport, écrit une fois, dans la crate de la demande T** [1. M5 ; 2. A, B, m2, m8 ; 3. M1, M3, M4, M5, M6, m2, m7, m8 ; 4. C, B, m5, m7]. Le transport d'un fournisseur par processus enfant — le lancement, les sorties dans des fichiers, la liste d'attente, les deux voies, l'échéance, les codes, la lecture de l'enveloppe, l'arbre de processus et l'attente sans récolte — vit dans cette crate, que prennent **l'outil `t3dd`** (`commandes-L6`, pour fédérer `xtask`) **et l'éditeur** ; l'éditeur ne garde, dans sa construction `dev-tools`, que le fournisseur `dev`, la recherche du dépôt et la page. **Son fil** (`provider-transport`) naît au premier appel d'une commande du fournisseur, d'où qu'il vienne, et vit jusqu'à `command.provider.disable` ou l'arrêt de l'hôte ; il ne tient **aucune place de service** de l'ordonnanceur (`commandes.md` §3.7.1 amendé, demande P (5)). **Il relit sa description du lancement et ses réglages à chaque naissance et à chaque `command.provider.enable`** [3. M3] : pour l'éditeur, `editor.dev_tools.repository`, `editor.dev_tools.queue_capacity` et **`project.cargo.program`** [3. m8], que le programme lui passe ; « Réessayer » prend donc un réglage changé entre-temps. **Deux voies séparées** [3. M5] : les appels entrent par une file bornée par la capacité (un appel de plus est refusé par **`command.busy`**, le fournisseur dans `details` [3. M1]) ; les arrêts (une annulation, la fin d'un appel en vol, l'échéance, `disable`, l'arrêt de l'hôte) par une seconde voie, sur laquelle le fil attend ; un appel arrivé y dépose un signe, et le fil vide alors la file des appels dans sa liste d'attente, bornée par la même capacité ; un appel annulé y est marqué et sauté. **Un appel** : le fil lance `<programme de Cargo> xtask call <nom> --args <json>` (et `--dry-run` pour un essai à blanc) depuis le dossier du fournisseur, ses deux sorties écrites dans deux fichiers du **dossier temporaire du système** (`std::env::temp_dir()`, lu, jamais supposé), sous-dossier `t3dd-provider`, chaque nom portant le numéro du processus de l'éditeur et celui de l'appel, effacés à la fin de l'appel. **À sa naissance, le fil efface les fichiers de ce sous-dossier plus vieux que la borne haute du réglage de l'échéance** (`editor.dev_tools.call_wait_ms`, une heure) [4. m5] : aucun appel, d'aucun éditeur, ne vit plus longtemps que son échéance, elle-même sous cette borne ; un fichier plus vieux n'appartient donc à aucun appel vivant, quel que soit son éditeur, sans lire la liste des processus ni dépendre d'un numéro redonné. C'est la forme la plus sûre : la règle d'heure de départ de l'amendement 43 demanderait une lecture des processus par plateforme pour un nettoyage. **L'attente** : un petit fil d'attente (`provider-wait`), né avec le transport, attend la fin et prévient le fil du transport par sa voie des arrêts (point 6). **Après la fin** : sous Unix, le fil du transport envoie un dernier `SIGKILL` au groupe, qui arrête les petits-enfants encore en vie, **puis seulement** récolte le chef et oublie le groupe ; sous Windows, la fin attendue est déjà celle de toute la tâche (point 6). Il lit l'enveloppe (la lecture déplacée de `xtask` à `t3dd_command`, demande P (1)) et la rend à la fédération, qui la rend à la source de l'appelant. **Les codes** : **`command.busy`** (code général existant) ; **`command.provider_timed_out`** (l'appel a dépassé son échéance : **son arbre est arrêté**) ; **`command.provider_failed`** (aucune enveloppe : `cargo` n'a pas construit l'outil, le programme manque ; la fin de sa sortie d'erreur dans `details`, au plus `editor.dev_tools.error_tail_bytes` octets [4. m7]). **Pourquoi pas `command.timeout`** [3. M1] : ce code dit « une attente bornée est dépassée ; le travail continue » ; ici le travail est arrêté. **Son orthographe** : `timeout` est le nom de l'attente dépassée pendant que le travail vit ; `timed_out` est le participe d'un fait accompli ; la différence d'écriture porte la différence de sens, et le préfixe `provider_` range le code avec `command.provider_failed`. **L'échéance** : le fil la tient (départ de l'appel plus `call_wait_ms`) comme le temps maximal de son attente sur la voie des arrêts ; elle n'existe que pendant qu'un appel est en vol. **Le programme de Cargo** [1. M3] est `project.cargo.program` (`admin`, sources utilisateur et séance), lu à l'hôte ; son ensemble est aujourd'hui hors de l'hôte : demande S. **Les mots** `xtask`, `call`, `--args`, `--arg` sont déplacés de `xtask` vers `t3dd_command` ; `--dry-run` est neuf, et l'outil `t3dd` prend la même constante [2. m5 ; 3. m10]. **Si le fil tombe** : les commandes restent inscrites, et le fil renaît au prochain appel ; l'appel en vol finit en `command.provider_failed`. Raison : le catalogue n'a pas changé ; le retirer ferait une génération de plus, et chaque connexion MCP redemanderait l'accord d'une personne. **L'appel direct du programme `xtask` déjà construit** [2. m8] est écarté : seul `cargo` sait si ce programme est à jour avec les sources de l'outillage et où il est ; le coût de `cargo` à chaque appel est mesuré (scénario « outillage, appel », point 11) ; s'il dominait, la voie à étudier est ce que `cargo build --message-format json` rend, une fois par génération du catalogue. | Le transport sert toute la surface, et il n'est écrit qu'une fois pour l'outil `t3dd` et pour l'éditeur (DEC-072). |
| 5 | **Où est le dépôt** : le réglage `editor.dev_tools.repository` [1. M2 ; 1. m1 ; 2. m3 ; 3. M3]. **`admin`** : il dit dans quel dossier un programme est lancé. L'écrivent la personne devant l'éditeur (auteur `Person`, sans confirmation, §3.2), la ligne de commande et la séance ; un agent, par MCP, seulement après l'accord d'une personne (`confirmation.*`, L9). **La forme de son défaut** : le texte `auto`, un mot du réglage, comme `dev.check.shell` (`workspace.md` §15.12), qui dit « la règle » ; le fournisseur `dev` de l'éditeur l'applique quand le transport lui demande sa description du lancement, jamais le registre (qui ne lit aucun fichier au gel) : le premier dossier au-dessus du programme de l'éditeur qui tient l'outillage (un `Cargo.toml` à côté de `xtask/Cargo.toml`). **Ses bornes**, que le registre vérifie à l'écriture : `auto`, ou un chemin absolu d'un octet à la longueur d'un chemin du moteur, sans caractère de contrôle. **Ce que le fournisseur vérifie**, qui n'est pas une borne : que le dossier existe et tient l'outillage ; sinon `command.provider.enable` échoue par `command.provider_failed`, et la page dit « Aucun dépôt du moteur trouvé », avec la ligne de ce réglage à remplir. **Quand et où** : à chaque naissance du fil du transport et à chaque `command.provider.enable`, sur le fil du transport, jamais sur celui de la fenêtre ; un `metadata` par dossier remonté (une dizaine d'appels au système, sous la milliseconde, chronométré par l'essai `the_repository_search_runs_on_the_transport_thread`). | Rien n'est supposé de la machine (DEC-105) ; un réglage qui choisit où un programme tourne est `admin`. |
| 6 | **L'arbre, l'attente, l'arrêt, plateforme par plateforme** [1. M4 ; 2. B ; 3. M4, m7 ; 4. A, B]. `cargo` lance `xtask`, qui peut lancer `cargo` et le compilateur : arrêter le seul enfant laisserait les autres. **Unix** (macOS, Linux) : l'enfant part dans un groupe à lui (`std::os::unix::process::CommandExt::process_group(0)`, Rust 1.64 : le numéro du groupe est celui de l'enfant). **L'attente** : le fil d'attente appelle `rustix::process::waitid(WaitId::Pid, EXITED \| NOWAIT)`, qui ne récolte pas ; **une fin ne compte que si elle est `exited`, `killed` ou `dumped`**, parce que macOS répond aussi pour un enfant gelé (la leçon d'`outils-arret-par-heure-de-depart`, `workspace.md` amendement 43, `wait_for_the_end_holding_the_number`). **Un enfant gelé** [4. B] : le transport ne gèle jamais son enfant ; un gel ne vient que du dehors (un `SIGSTOP` d'une autre main). Devant une réponse qui n'est ni `exited` ni `killed` ni `dumped`, le fil d'attente fait une pause de `editor.dev_tools.stopped_look_ms`, puis réattend : **écart dit, « sondage seulement pendant un gel venu du dehors »** ; sans gel, aucune pause, aucun sondage. **L'arrêt** : le fil du transport envoie `SIGKILL` au groupe (`rustix::process::kill_process_group`, interface sûre, option `process`), **seulement tant que le chef n'est pas récolté** : un enfant fini mais non récolté garde son numéro, que le système ne redonne pas tant que son parent ne l'a pas récolté, donc le numéro du groupe ne peut viser personne d'autre ; seul le fil du transport récolte, après le dernier signal, puis oublie le groupe. Tuer sans délai de grâce ne perd rien : l'outillage écrit par fichier temporaire puis renommage (`replace_file`). **Windows** : l'enfant part dans un objet de tâche qui tue tous ses processus quand sa dernière poignée se ferme (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), ses enfants y entrant d'eux-mêmes, par **`process-wrap`** (§10), qui crée l'enfant suspendu, le met dans la tâche, puis le reprend. **L'attente** : le fil d'attente tient l'enfant enveloppé (`JobObjectChild`) et appelle son `wait`, qui attend le chef puis **la fin de toute la tâche** (`process-wrap` 11.1.0, `src/std/job_object.rs` l. 199 à 209 : « Wait for the leader first », puis `wait_on_job` sur le port de la tâche) : l'appel est fini quand plus rien de son arbre ne vit ; aucun sondage. **L'arrêt** : le fil du transport tient une copie de la poignée de la tâche (`JobObjectChild::job_handle()`, un `JobObjectHandle`, `Clone`, `Send` et `Sync`, « can be cloned and used from other threads, for example to terminate the job ») et appelle **`JobObjectHandle::terminate(&self, exit_code: u32) -> io::Result<()>`**, une fonction sûre (`src/process_wrap/windows.rs` l. 105 à 108, « Terminate every process in the job », par `TerminateJobObject`), lue le 2026-12-12 ; le `wait` du fil d'attente rend alors la main. La différence entre les deux systèmes est dite : sous Windows l'appel attend la fin de toute la tâche, sous Unix le dernier signal arrête ce qui vit encore après le chef (on ne peut pas attendre un groupe sans en récolter les membres). **Aucun `unsafe`** (DEC-083 : une interface sûre existe des deux côtés). **Limite dite** : sous Unix, si l'éditeur lui-même meurt, le groupe lui survit jusqu'à sa fin (aucune interface sûre ne lie la vie d'un groupe à son parent sous macOS ; `PR_SET_PDEATHSIG` de Linux demande un appel fait dans l'enfant, donc `unsafe`) ; sous Windows, la fermeture des poignées par le système l'arrête. Les mires du calibreur tournent dans leurs propres programmes, lancés et arrêtés comme le dit `mires.md` A1.2 D [4. m4]. **Les essais** (dans la crate de la demande T) : `a_stopped_call_leaves_no_process_of_its_tree` (un programme d'essai qui lance un petit-enfant ; après l'arrêt, aucun des deux ne vit ; un par plateforme), `a_grandchild_alive_after_its_leader_ends_is_stopped_before_the_reaping` (Unix), `a_call_ends_when_its_whole_job_ends` (Windows), `a_reaped_call_is_never_signalled` (Unix), `the_end_of_a_call_is_seen_without_polling` (sans gel ; les deux systèmes), `a_frozen_child_is_not_taken_for_ended_and_is_looked_at_again_after_its_pause` (Unix, un enfant gelé du dehors puis dégelé). | Rien ne traîne sur la machine (DEC-131) ; un `cargo` laissé en vie fausserait un banc (`dev.bench.tools`) ; un signal ne vise jamais un numéro redonné. |
| 7 | **Les formes des commandes** [1. M6, M8]. Celles de l'hôte, une à une : `dev.setting.describe` (`setting.get_schema {format: index}`), `dev.setting.list {cursor?, limit?}` (`setting.list`), `dev.setting.source.list {name}` (`setting.source.list`), `dev.setting.set {name, value}` (`setting.project.set`), `dev.setting.clear {names}` (`setting.project.clear`). **L'essai à blanc** passe par l'option de l'appel (`dry_run`, `--dry-run` au point d'entrée `call`) et par la fonction `#[plan]` de la commande, jamais par un argument. **Un écart, écrit** : les lignes appliquées ensemble s'écrivent en un fichier par **`dev.setting.save {values}`** (une écriture, une copie, amendement 4 point 1) ; l'hôte enregistre depuis sa séance (`setting.save {names, to}`), l'outil n'en a pas d'un appel à l'autre ; le code que l'écart ajoute à l'éditeur : une fonction de `settings_development.rs`, qui donne les valeurs au lieu des noms. **Une seule fonction publique par réponse**, que l'hôte appelle aussi, et **une fonction neuve**, `write_author_values`, que l'hôte prend aussi (demande O). **Une commande `persist` fédérée** est un travail de fond de la fédération (demande P (3)) : la porte le crée, `job.status` le suit, sa fin rend l'enveloppe de l'outil ; **`job.cancel`** passe par la voie des arrêts : un appel encore dans la liste d'attente y est marqué et sauté (`cancelled`, rien d'écrit) ; un appel en vol voit son arbre arrêté (point 6) et finit `cancelled` avec `written: unknown` (l'écriture de l'outil est entière ou absente) : l'appelant relit la liste, ce que fait la page. | Une seule écriture de chaque réponse et de chaque écriture de fichier (DEC-072). |
| 8 | **Quand la page lit l'outil.** Jamais à l'ouverture de la fenêtre : à la première vue de la page, ou à la première recherche : `command.provider.enable`, puis le schéma et la liste, l'un après l'autre. Ensuite, **un** appel de la liste quand la fenêtre reprend la main (la règle du §3.8 pour un fichier changé à la main), et la réponse de chaque écriture met sa ligne à jour. Aucune minuterie au repos, aucun travail par image ; fenêtre fermée, ou page jamais vue : aucun appel de la page. Pendant la lecture, la page dit « Lecture des réglages de l'outillage… » et ne bloque rien. | D16 ; l'ouverture de la fenêtre n'attend jamais un `cargo`. |
| 9 | **Où la page écrit : le seul fichier que l'outil lit**, `settings/project.toml` à la racine du dépôt, versionné, fait s'il manque (`new_settings_file`, la directive selon `setting.schema_directive`), commentaires et ordre gardés (`edit_settings_file` : un diff d'une ligne), version d'avant gardée (`replace_file`). Les lignes appliquées ensemble (Appliquer ou OK aujourd'hui, le relâcher après le temps 0 du calibreur) partent en **un** enregistrement (point 7). L'essai à blanc d'une valeur en attente est l'écriture de cette valeur appelée en essai à blanc, un seul en vol par ligne (`LineGesture`, amendement 4 point 4) ; un refus va à la note de la ligne (amendement 4 point 5), rien n'est écrit. Le retour d'un clic est le retrait. Annuler rejoue la valeur d'avant de chaque ligne écrite depuis l'ouverture. **Ni Essai ni Global** : une valeur de la séance de l'éditeur n'atteint jamais l'outil, et le registre refuse Global aux réglages `dev.*`. Les puces « Auto · Global · Ce projet · Essai » ne paraissent donc pas sur cette page ; à leur place, une marque d'en-tête (`Words`) : « Enregistré dans le dépôt du moteur, settings/project.toml : chaque outil le lit à son prochain appel. » La cible de la fenêtre (`editor.settings.save_target`) ne touche pas cette page. Un réglage que seule la séance donne (`dev.conformity.header_stem_chars`) est grisé, avec sa raison et la commande qui le donne (amendement 4 point 9). | §3.3, §3.4 ; amendement 4 point 3. |
| 10 | **La marque, la provenance, la place, le tri, les mots** [3. m3]. La marque : « Défaut » (et, pour un défaut qui suit la machine, ce que L3 écrit pour sa règle) ou **« Dépôt »**, un mot à lui pour la position « projet » d'une ligne du fournisseur (le projet de l'outil est le dépôt, et « Projet » tromperait) ; une seule écriture, `settings_origin::level_mark`, qui prend le fournisseur d'où vient la ligne. Au survol, la provenance entière (amendement 5 point 3) : positions, fichier du dépôt et sa ligne, valeur qui reviendrait, règle d'un défaut et faits lus ; jamais « séance », ni attente de rechargement, ni module éteint. **La page est la dernière de la liste** (DEC-315) : une `PageDecl` de plus à la fin de `PAGES` (nom `development`, `Label::PageDevelopment`, `Label::PageDevelopmentAbout`, aucun domaine du moteur) ; après L4, la dernière famille. Ses lignes y vont **par le fournisseur d'où elles viennent**, jamais par le mot `dev` ; `editor.settings.open {page: "development"}` l'ouvre. Une section par ensemble, sous son titre (demande B) ou son domaine, dans l'ordre des noms de la liste ; les lignes par `order` puis nom. La recherche (L5) les trouve ; `@module:dev` les isole. **Les bandeaux** (« Aucun dépôt du moteur trouvé », un outil qui ne répond pas, avec la raison que dit son code, et son bouton « Réessayer ») sont la ligne qui agit, **`ActionLine`** (amendement 3 point 5). **Les mots**, tous dans `labels.rs`, en quinze langues : le titre (« Développement », « Development »…), sa phrase, « Dépôt », la marque d'en-tête, « Lecture des réglages de l'outillage… », « Aucun dépôt du moteur trouvé », « L'outillage ne sert pas ses réglages », les raisons de `command.busy`, `command.provider_timed_out` et `command.provider_failed`, « Réessayer », la raison d'un réglage de séance seule. | §3.5, §3.6 ; DEC-265 ; DEC-315. |
| 11 | **Cinq réglages neufs** (§9), tous `editor.dev_tools.*`, de la seule construction `dev-tools`, que l'éditeur passe au transport : `repository` (`admin`, point 5), `call_wait_ms`, `queue_capacity` et `error_tail_bytes` (point 4), `stopped_look_ms` (point 6) [2. A ; 3. M4 ; 4. B, m7]. L'outil `t3dd` passe au même transport ses propres réglages (`commandes-L6`). **Les mesures qui les fixeront** [1. m2 ; 2. m7 ; 3. m6, m9] : le banc `bench/editeur-reglages` (lot L10, ses scénarios « outillage » après L3c), scénarios « outillage, premier appel » (le temps du premier appel après un changement de `xtask`, qui le recompile, machine au calme puis chargée : `call_wait_ms` devient son p99 avec la marge que sa fiche justifie) et « outillage, appel » (le p50 et le p99 d'un appel chaud, d'où le coût de `cargo` à chaque appel ; et la plus longue liste d'attente vue sous une rafale d'un agent, qui fixe `queue_capacity`) ; leurs chiffres s'écrivent dans le résultat du banc et sa fiche, et au §12. Rien d'autre n'est en dur que des noms de structure : les mots du point d'entrée (dans `t3dd_command`), le nom du sous-dossier temporaire et le nom du fichier qui marque l'outillage (`Fixed (structure)`). | Règle 10. |
| 12 | **Les listes.** Huit des trente-trois réglages sont des listes. La fenêtre lit aujourd'hui une liste sans la changer, sur toutes ses pages (§3.1) ; la page suit la même règle, et la bulle d'une telle ligne dit comment la changer d'ici là (`dev.setting.set` au terminal). Elles s'écriront avec le composant de liste, le même pour toutes les pages (DEC-265), à demander à l'agent des composants ; ce n'est pas le travail de L3c. | Ne pas écrire un champ de liste pour une seule page. |
| 13 | **Ce qui n'entre pas dans la page.** (a) **Les paramètres propres à chaque banc** (`ParamsReader` de `bench/shared`) : la définition de la mesure, versionnée avec le banc et écrite dans son résultat ; les changer dans une fenêtre changerait ce qu'un chiffre publié veut dire. **Ce choix de l'architecte sera dit au mainteneur**, qui peut demander qu'ils entrent. (b) **Les listes des règles du mainteneur** (`tools/conformity/src/maintainer_rules.rs`) : pas des réglages, par décision (`workspace.md` §15.12). (c) **Les autres ensembles de l'outil `t3dd_project`** (seul `project.cargo.program` est lu, point 4). | DEC-315 nomme les réglages `dev.*`. |
| 14 | **Ce que la page coûte, et les défauts touchés.** C-10 et C-11 : rien ; une construction livrée n'en a rien (point 2). D2 : aucun processus attendu sur le fil de la fenêtre ni sur une place de service (point 4). D4 : le catalogue, les enveloppes et les lignes allouent, à la première vue et à une réponse, jamais par image. **D5, le coût de construction** [2. C] : sous Windows, `process-wrap` tire une seconde version de `windows` (0.101, à côté de la 0.62 de l'espace de travail) et ses deux macros procédurales (`windows-implement`, `windows-interface`), dans les seules constructions pour Windows qui prennent la crate du transport (l'éditeur `dev-tools`, l'outil `t3dd`, `xtask`) ; aucune construction livrée d'un jeu, aucune construction pour Unix n'en paie rien. D11 : un outil qui ne compile pas, qui pend ou qui refuse laisse la page ouverte, avec son code et sa raison, et son arbre arrêté. D13 : l'éditeur ne lit ni n'écrit le fichier des réglages ; les sorties d'un appel et la recherche du dépôt, sur le fil du transport. D16 : au repos, aucun appel, aucun réveil ; pendant un appel, aucun sondage, sauf la pause d'un enfant gelé du dehors (point 6). Les autres défauts : inchangés (§7). | §7. |
| 15 | **Un risque, et ce qui le lève.** Un appel à l'outillage pendant un banc : le banc voit un processus `xtask` (`dev.bench.tools`) et refuse de partir, ou met son résultat de côté ; c'est le banc qui se protège. La page n'appelle l'outil que sur un geste de la personne ; un agent qui appelle `dev.*` pendant un banc est dans le même cas qu'au terminal. | DEC-285 ; `workspace.md` §15.5. |
| 16 | **Les lots, leurs fichiers, leur ordre** [2. D ; 3. M8, m4, m5 ; 4. C, m3, m6]. (1) **`reglages-reponses-publiques`** (demande O) : `crates/t3dd_settings/src/commands/observe.rs`, `commands/edit.rs`, `commands/mod.rs`, `file/author.rs` et leurs essais. (2) **`commandes-outillage-appel`** (demande P (1), (2)) : `crates/t3dd_command/src/grammar.rs` (les mots), le fichier de `t3dd_command` qui reçoit `result_field` et `error_message` (à fixer par l'amendement de `commandes.md`), `xtask/src/commands/mod.rs` (les constantes et les deux fonctions retirées, l'option `--dry-run`). (3) **`outils-reglages-dev`** (demande Q) : `xtask/src/commands/settings.rs` (neuf), la ligne d'inscription de `xtask/src/commands/mod.rs`, la table du manuel de l'outillage ; **après (1) et (2)**, qui touche le même `mod.rs`. (4) **`commandes-federation`** (demande P (3) à (5)) : `crates/t3dd_command/src/federation.rs` (neuf), l'option `federation` du `Cargo.toml` de la crate, les codes, les trois commandes `command.provider.*` et la ligne qui inscrit la fédération au registre (leurs fichiers à fixer par l'amendement de `commandes.md`), et `commandes.md` §3.7.1 ; sans dépendance (le catalogue porte déjà le nom et la classe de chaque commande, `CatalogCommand`). (5) **`core-reglages-projet-lies`** (demande S) : fichiers à fixer par l'amendement de `core.md`. (6) **`core-transport-par-processus`** (demande T) : la crate neuve et ses fichiers (demande T), sa ligne de `tools/crates.tsv`, `docs/architecture/crates.md` régénéré, les membres du `Cargo.toml` racine, la clé `process-wrap = "=11.1.0"` de `[workspace.dependencies]` ; **après (2), (4) et `outils-arret-par-heure-de-depart`** (elle lit l'enveloppe par (2), sert l'interface de transport de (4), reprend l'attente de l'amendement 43). (7) **`outils-attente-commune`** (par un amendement de `workspace.md`, `xtask/src/build_time/builder.rs`) : `xtask` passe sur l'attente de (6), après (6). **(1), (2), (4) et (5) peuvent partir ensemble** ; (3) après (1) et (2) ; (6) après (2) et (4) ; aucun ne possède un fichier d'un autre ; `commandes-L6` (l'outil `t3dd`, `crates/t3dd_cli/**`) prend (4) et (6) ensuite. Puis **L3c**, dans la file d'`editeur.md` §14.2, **juste après L3, ou juste après L3b une fois l'amendement 5 versé, et avant L4b** (demande R) [3. m4] ; **sa condition de départ comprend l'accord du mainteneur pour télécharger `process-wrap` 11.1.0 et `windows` 0.101** [3. M9]. **L3c prend elle-même** [4. m6] les lignes `project.*` de `LEFT_OUT` (`engine_settings.rs`), retirées une fois (5) fusionné, le fournisseur `dev` déclaré à l'hôte (`engine_host.rs`) et les fichiers de la feature dans `guard.rs` : ce sont des fichiers de l'éditeur, que (5) ne touche pas. | Un fichier, un lot à la fois (DEC-062). |

**Comment fait l'éditeur étudié** (DEC-277 : ce que la personne voit, lu dans la documentation publique,
rien lancé). Ses préférences d'éditeur ont une rubrique de fonctions « expérimentales », rangée sous
« Général ». Les réglages de son outil de compilation **n'ont aucune page dans l'éditeur** : ils vivent dans
des fichiers XML (dans le moteur, chez la personne, dans un dossier du projet), édités à la main, sans défaut
montré ni provenance. **Ce que fait mieux la page** : les réglages des outils sont dans la fenêtre de tous
les autres, chacun avec son défaut, sa phrase, sa marque, sa provenance et son retour au défaut ; ils
s'écrivent dans le seul fichier que l'outil lit, une ligne par valeur, la version d'avant gardée ; et ils
se lisent et s'écrivent aussi au terminal, par MCP et par UTCP, par les mêmes commandes fédérées.

**Alternatives rejetées.**

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Lier les déclarations `dev.*` à l'éditeur et les passer à son hôte | aucune commande neuve | le moteur ne dépend jamais de l'outillage ; l'hôte écrirait le fichier **du projet ouvert**, que l'outil ne lit pas ; ces déclarations entreraient dans un éditeur livré |
| Déplacer les déclarations dans une crate du moteur, liée par `xtask` et par l'éditeur | une déclaration liée des deux côtés | la même erreur de fichier ; les déclarations nomment des constantes de `bench-runner`, hors de `crates/` |
| Un schéma écrit par l'outil, l'éditeur écrivant lui-même le fichier | pas de processus à chaque appel | deux vérités (DEC-072) |
| Un lien qui appelle l'outil à côté du registre (le premier brouillon) | plus simple à écrire | ni porte unique, ni relevé, ni parité (`commandes.md` §3.2.2) |
| Un transport né avec la fenêtre Réglages | il ne servirait que la page | un terminal ou un agent qui appelle `dev.*` fenêtre fermée n'aurait pas de transport |
| Un transport dans l'éditeur, un autre dans l'outil `t3dd` (le troisième brouillon) | chacun le sien, sans crate de plus | deux écritures du lancement, de l'attente, de l'arrêt et des codes (DEC-072) |
| Retirer les commandes inscrites quand le fil tombe | le catalogue dit toujours ce qui marche | une génération de plus et l'accord à redonner sur MCP pour des commandes identiques |
| Les appels dans une tâche bloquante de la famille de service de l'hôte | aucun fil de plus | un `cargo` (des minutes au premier appel) tiendrait une place que l'hôte garde pour ses commandes |
| Regarder l'enfant à intervalle (`try_wait` puis une pause) (le second brouillon) | une seule attente, sans second fil | un réveil par intervalle pendant tout l'appel, et une fin vue en retard ; l'attente sans récolte prévient au moment de la fin ; seul un gel venu du dehors demande une pause (point 6) |
| Sous Windows, regarder l'enfant à intervalle, faute d'arrêt depuis un autre fil | aucune poignée partagée | `JobObjectHandle::terminate` est sûre et se partage entre fils (point 6) |
| Une seule voie pour les appels et les arrêts | un seul canal | un arrêt attendrait derrière des appels ; une annulation ne trouverait pas son appel |
| Lire les sorties de l'enfant par des tubes | aucun fichier | un enfant qui écrit plus que le tube ne tient attend qu'on le lise, pendant que le fil attend sa fin |
| Les sorties dans le dossier de build du dépôt | un dossier ignoré par git | le dossier de build se règle (`CARGO_TARGET_DIR`) : le supposer serait faux ; le dossier temporaire du système se lit |
| Nettoyer le dossier temporaire par les processus vivants (numéro et heure de départ, la règle de l'amendement 43) | il effacerait plus tôt | une lecture des processus par plateforme pour un nettoyage ; la borne haute de l'échéance suffit, sans rien lire |
| Arrêter depuis un autre fil sous Unix, avec le numéro du groupe | l'échéance sans réveiller le fil du transport | un autre fil ne sait pas si l'enfant a déjà été récolté ; seul le fil qui récolte signale |
| `command.timeout` pour l'échéance | un code existant | il dit que le travail continue ; ici il est arrêté |
| Un champ `plans` dans le catalogue (le second brouillon) | l'essai à blanc dit par commande | la classe, déjà portée, le dit |
| L'attente commune dans `xtask` | elle y est déjà écrite (sur la branche `lot/outils-arret-par-heure-de-depart`) | hors de `crates/` : le moteur ne peut pas la lier |
| L'attente commune dans une crate du socle | une crate de plus évitée | les crates centrales refusent `std::process` et les fils (T-NON-64), et un jeu livré les lie |
| L'attente commune dans `t3dd_platform` | une crate des services du système existe | elle entre dans les jeux livrés ; le contrôle d'un arbre de processus n'a rien à y faire |
| L'attente commune dans `t3dd_project` [4. m8] | un outil, que les jeux ne lient pas | aucun hôte ne la lie (`tools/crates.tsv`, `kind = "tool"`, `core.md` §3.2) : l'éditeur ne pourrait pas la prendre |
| Appeler directement le programme `xtask` construit | pas de départ de `cargo` à chaque appel | seul `cargo` sait si le programme est à jour, et où il est (point 4) |
| Arrêter le seul enfant (`Child::kill`) | une ligne | `cargo` lance `xtask`, qui lance d'autres programmes |
| Sous Windows, `win32job` (sur `windows` 0.62, déjà dans l'arbre) | sûre, sans seconde version de `windows` | l'enfant n'entre dans la tâche qu'une fois lancé : ce qu'il lance avant y échappe |
| Sous Windows, les objets de tâche par la crate `windows` directement | aucune crate de plus | ses fonctions sont `unsafe`, alors qu'une interface sûre existe (DEC-083) |
| Sous Unix, `process-wrap` aussi | une crate pour les deux | elle tire `nix`, une seconde liaison au système à côté de `rustix` ; la bibliothèque standard fait le groupe |
| Mêler les lignes `dev.*` aux pages existantes | moins de pages | DEC-315 ; une valeur du dépôt mêlée à celles du projet ouvert tromperait sur le fichier écrit |
| Cacher la page derrière un interrupteur « développeur » | moins de pages | le §11 rejette l'interrupteur qui cache des lignes ; la page n'existe que dans la construction qui la demande |
| Trouver le dépôt par un chemin gardé au build | aucune règle | le chemin de la machine qui a construit, faux ailleurs, et personnel |
| Écrire chaque ligne appliquée par son propre `dev.setting.set` | aucune forme à part | N écritures et N copies, la copie ne gardant que l'état d'avant la dernière |

Sources, vérifiées le 2026-12-12 (DEC-313). **Les pages de réglages réservés** : l'éditeur de code de
Microsoft cache ses réglages « avancés » de la recherche, sauf avec `@tag:advanced` ou
`workbench.settings.alwaysShowAdvancedSettings`, et marque « Experimental » ou « Preview » les réglages de
fonctions en essai (<https://code.visualstudio.com/docs/configure/settings>) ; JetBrains range les réglages
fins dans une page à part, « Advanced Settings », groupés par domaine avec une description chacun, que la
recherche atteint, clés internes comprises (<https://www.jetbrains.com/help/idea/advanced-settings.html>) ;
Blender montre une page « Developer Tools », cachée tant que « Developer Extras » n'est pas cochée, et une
rubrique « Experimental » de même (<https://docs.blender.org/manual/en/5.0/editors/preferences/interface.html>,
<https://docs.blender.org/manual/de/5.0/editors/preferences/developer_tools.html>,
<https://docs.blender.org/manual/en/4.4/editors/preferences/experimental.html> ; ces pages refusent la
lecture directe, lues par les extraits du moteur de recherche) ; l'éditeur étudié : les réglages de son outil
de compilation dans des fichiers XML, sans page dans l'éditeur
(<https://dev.epicgames.com/documentation/en-us/unreal-engine/build-configuration-for-unreal-engine>), et une
rubrique expérimentale sous « Général », que dit une réponse de son forum
(<https://forums.unrealengine.com/t/cannot-find-the-procedural-foliage-spawner-node/326568/7>). **L'arbre de
processus** : le groupe d'un enfant, « Process groups determine which processes receive signals », un groupe
0 prenant le numéro de l'enfant (<https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html>,
Rust 1.64) ; le signal à un groupe par une fonction sûre, option `process`
(<https://docs.rs/rustix/latest/rustix/process/fn.kill_process_group.html>) ; l'attente sans récolte et la
réponse de macOS pour un enfant gelé, écrites sur la branche `lot/outils-arret-par-heure-de-depart`
(`workspace.md` amendement 43) ; l'objet de tâche de Windows : les enfants d'un processus de la tâche y
entrent par défaut, et avec `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` « closing the last job object handle
terminates all associated processes » (<https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects>) ;
`process-wrap` 11.1.0, du projet `watchexec` : un groupe (Unix) ou un objet de tâche (Windows, l'enfant créé
suspendu puis repris), MIT OR Apache-2.0 (<https://docs.rs/process-wrap/latest/process_wrap/>,
<https://crates.io/crates/process-wrap>) ; son attente du chef puis de toute la tâche
(<https://docs.rs/process-wrap/11.1.0/x86_64-pc-windows-msvc/src/process_wrap/std/job_object.rs.html>, l. 199
à 209) ; sa poignée de tâche partageable et sa fonction sûre `terminate`
(<https://docs.rs/process-wrap/11.1.0/x86_64-pc-windows-msvc/process_wrap/std/struct.JobObjectChild.html>,
<https://docs.rs/process-wrap/11.1.0/x86_64-pc-windows-msvc/process_wrap/std/struct.JobObjectHandle.html>,
`src/process_wrap/windows.rs` l. 105 à 108) ; `win32job` 2.1.0, sûre, mais qui met un processus déjà lancé
dans la tâche (<https://docs.rs/win32job/latest/win32job/struct.Job.html>). **La chaîne de `process-wrap`**
[2. m2 ; 3. M9] : le relecteur de la troisième conformité a fait tourner `cargo deny` dans un projet d'essai
jetable, avec le `deny.toml` du dépôt, en tirant `process-wrap` 11.1.0 (`std`, `job-object`, `kill-on-drop`)
sous Windows : `bans ok, licenses ok, sources ok` ; il a ensuite effacé le projet et le cache. **Non
vérifié** : la place de la page de JetBrains dans l'arbre de sa fenêtre ; la rubrique expérimentale de
l'éditeur étudié dans sa documentation (une réponse de forum seulement) ; le corps de `wait_on_job` de
`process-wrap` (lu par son appel et son commentaire, l. 204 à 206), à relire au départ du lot (6).
**Verdict** : une page à part, à la fin de la liste, comme JetBrains et Blender, présente seulement dans
l'éditeur construit pour développer ; des commandes fédérées, par un seul transport pour l'outil `t3dd` et
l'éditeur ; l'arrêt d'un arbre par le groupe et l'objet de tâche, la voie des outils qui lancent des
programmes en surveillance (`watchexec`), avec une attente qui prévient sans sonder ; et, mieux que chacun,
chaque ligne dit son défaut, sa marque, sa provenance et le fichier que l'outil lira.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-11
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-12-11 (« Validé, on code (Recommandé) ») (DEC-312) ; lignes écrites à sa demande par l'agent qui conduit, comme pour `editeur.md` (DEC-289).
