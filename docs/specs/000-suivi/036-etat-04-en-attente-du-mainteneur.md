# État du projet — En attente du mainteneur
Index : [ETAT.md](032-etat.md)

## En attente du mainteneur

Le 2026-11-19, le mainteneur a pris quatre décisions (DEC-219 à DEC-222). Ce qui suit ne
bloque pas les bancs préparatoires ; ce qui bloque un design ou un lot est dit avec lui.
Toute question nouvelle lui est posée par un questionnaire (DEC-088).

- Remplir le bloc « Validation » de `docs/specs/000-suivi/RAPPORT-P0.md` : son accord est donné
  et consigné (DEC-091), mais un agent n'écrit pas dans ce bloc.

- Les 27 choix faits en son absence : relus le 2026-11-17, 25 gardés, deux changés (règle
  des features écrite, DEC-117 ; passage à Rust 1.100, DEC-118).

- Quand il le veut : ouvrir `tracy-profiler`, lancer l'exemple
  (`cargo run -p p0-profilage --profile profiling --features instrumentation --
  --wait-for-profiler-ms 20000`), connecter le profileur, et constater que les zones et
  le marqueur de frame s'affichent. La marche à suivre, avec ce qu'on doit voir, est
  dans `docs/help/en/tools/profiling.md`.

- **Question à lui poser par questionnaire (DEC-088), 2026-12-05** : retirer ou non la promesse
  de `commandes.md` amendement 35 point 9 (a), « une piste jamais ouverte réveille le service tel
  quel ». Sa branche (`wake_service_on`, branche `None`) n'a plus de chemin réel par une fin de
  piste depuis l'amendement 45 ; elle est gardée et tenue par un essai par appel direct
  (`commandes.md` amendement 46 point 4). Recommandation : la garder (elle ne coûte rien et
  protège un appel futur) ; autre option : la retirer avec son essai. Aucun agent ne la retire
  seul (DEC-264).

- **À relire et valider, 2026-12-05 : la section 16 de `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-sommaire-et-validation.md`.** Cette section
  n'est pas un contenu à rédiger : c'est le bloc « Validation » du design (« Statut : », « Date : »,
  « Décision et remarques : »), que seul le mainteneur remplit (`AGENTS.md`, « Les portes »). Le
  design entier (§1 à §15, amendement 1 compris) est écrit ; sa réponse « Je valide (Recommandé) »
  du questionnaire du 2026-12-03 est consignée en tête du design, mais le contrôle `gate` ne lit que
  la ligne `- Statut : VALIDÉ` du §16. Tant qu'il ne l'a pas écrite, le lot E1 (`t3dd_controls`) et
  tout code de `t3dd_editor` restent arrêtés. À écrire par lui : `- Statut : VALIDÉ`, la date, et
  s'il le veut une remarque (par exemple sur la question de l'amendement 1 au §13.4, les touches du
  vol). Un architecte, sollicité le 2026-12-05 pour « rédiger le §16 », ne l'a pas fait : la règle
  l'interdit à tout agent.

- Lectures des architectes à confirmer à la représentation de leur design (report des
  réponses, 2026-11-17) : « ajuster module par module » (DEC-113) = changer la marque d'un
  module dans le projet, et non une option par préparation (`core.md` §3.2,
  `commandes.md` §3.2.3) ; la marque à trois valeurs `all`, `test`, `development`, conçue
  pour servir DEC-113 ; le stockage de l'ECS : un tour d'amélioration de notre rangement,
  puis `hecs` pris s'il reste plus rapide au-delà du bruit sur une opération courante, sans
  seuil de 10 % ni de 25 % (DEC-128 lue avec DEC-130, qui amende DEC-114), notre stockage
  gardé sinon (`ecs.md` §10) ; le contrôle des valeurs en dur bloquant dès son
  entrée, sans période d'avertissement (`reglages.md` §3.15) ; le nom du module de lumière
  indirecte laissé à `illumination-globale.md`, et un projet créé avant P10 qui ne l'a pas
  (`core.md` §3.2) ; les fondus de l'interpolation laissés en pas, donc deux fois plus courts
  à 120 (`frame.md`) ; la durée de rattrapage de 67 ms, reprise de Trillion3D, d'origine non
  établie (`frame.md` §9).

- Points ouverts, écrits, à régler dans les lots : le lot L0 de `core.md` remplace, et ne
  redéclare pas, les clés que le `Cargo.toml` racine porte déjà (`serde`, `clap`, `rmcp`,
  options contraires au §10 de `commandes.md`), et retire `schemars`
  (tranché : hors du moteur, voir plus haut) ; `commandes.md` n'offre pas encore de quoi réserver la table
  d'attente d'une piste (repli écrit dans `frame.md` §13) ; `examples/p1-simulation` appartient à `core-L7`, qui crée vides les fichiers des autres lots
  (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md`) ; le vidage des modules au
  nœud S5 se fait dans un nœud exclusif.

- À la porte de chaque chantier : relire les crates-frontière que l'agent a inscrites
  (DEC-086) ; le rapport les cite, avec leur dossier. Aucune pour l'instant.

- Plus tard : la mesure d'écart et la mesure de stabilité de l'image (O-18), à la porte
  de `image-finale.md` ; la référence, le rendu hors temps réel de l'app de référence, s'essaie en P2.

- Dans Trillion3D : terminer la correction et le renommage de ce qu'il tient de l'app de référence,
  puis le signaler pour que les études soient remises à jour (T3D-11).

- À retirer par le mainteneur (DEC-131) : `bench/resultats/P1/lieurs-1.100.txt`, un essai de
  liaison avec Rust 1.100.0, pas une mesure.

- Le dossier de build de 456 Mo (`bench/prep-commandes-mcp-liste/timed/target/`), entré dans
  l'historique poussé de `develop` par la fusion `4979a19` (commit `a4bdae5`, retiré par
  `ba26104`), reste dans l'historique : le dépôt est privé, on ne réécrit pas un historique
  poussé (DEC-220).

Ce que les décisions des 2026-11-17 et 2026-11-18 laissent à faire, sans attendre le mainteneur :
| Décision | À faire | Où |
|----------|---------|----|
| DEC-098 | traduire `tools/check-conformite.sh` en anglais, dans un commit qui ne fait que cela, relu comme une livraison de code | **fait**, fusionné le 2026-11-17 (commit `2c570ad` ; deux commits : la traduction, puis les retouches de la relecture complète) |
| DEC-094, DEC-100 | le contrôle « pas de script de build » dans `crate-graph` ; la commande du banc portée en Rust | lot d'outillage de P1, après amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` |
| lot `P1-prep-maths` | l'étape `bench` de `tools/check.sh`, écrite en avance, revient au lot LT ; `bench/shared` (`bench-runner` : état de la machine, verrou, attente du calme, conditions, masquage) recouvre le portage de `measure.sh` en Rust (DEC-100) : LT s'appuie sur lui ou l'absorbe ; `bench_projects` entre dans ce portage | lot d'outillage LT de `core.md` |
| DEC-097 | remesurer la version expérimentale du compilateur avec du vrai code | rapport de P1 |
| lot `P1-conformity-script-fixes` | reportés au contrôle de conformité : un `Cargo.toml` ou un `.cargo/config` dont le nom ne diffère que par la casse ; `lumens_gi` et ses voisins ; `include!` et `#[path]` vers un fichier non `.rs` ; les liens symboliques non lus ; le nom d'une crate (`name = "…"`, `tools/crates.tsv`) jamais passé au contrôle des noms ; les étapes de shader `mesh` et `task` ; la liste des langages généraux (`py`, `js`…) ; le contrôle des chemins locaux ; le nom de composant venu de l'app de référence trouvé dans `core.md`, à ajouter à la liste du script. Puis, de sa conformité : refuser un `#[expect(…)]` sans `reason` (règle de `07-conventions-rust.md`), ou activer le lint `clippy::allow_attributes_without_reason` ; accepter `lints = { workspace = true }` et `lints.workspace = true` à la racine d'un manifeste ; étendre la liste des langages refusés aux langages de script courants, ou renommer le contrôle ; corriger le commentaire du statut 5 de `measure.sh` ; un seul jeu de statuts de sortie au portage en Rust. Puis, du lot `P1-conformity-quoted-names` : un workspace déclaré seulement par `[workspace.lints]` ou par une clé `workspace…` à la racine ; un en-tête écrit dans un texte sur plusieurs lignes ; une marque d'ordre des octets (BOM) en tête de manifeste. `tools/check-conformite.sh` (hors de sa section « Licences ») entre dans les fichiers du lot LT, dans `core.md` §14. Des bancs de P1 : les listes de variables qui changent un build, recopiées de `prep-maths` dans chaque banc avec un test d'égalité, à mettre en commun dans `bench/shared` ; le contrôle refuse le suffixe `_unchecked` même sur une fonction sûre d'une bibliothèque (`toml_parser::Raw::new_unchecked`), et prend le type `&'static mut` pour un `static mut` (contourné par un alias dans `prep-ecs`), à trancher. Du lot `P1-toolchain-1-100` : exiger `[lints.cargo] unused_dependencies = "deny"` dans les manifestes des bancs hors du workspace ; contrôler que chaque entrée de `[workspace.dependencies]` est citée par un design (le lint `unused_workspace_dependencies` est coupé) | lot d'outillage LT de `core.md` |
| DEC-117, DEC-108 | le contrôle « une feature compile partout, sauf celle marquée propre à une plateforme » ; le contrôle des valeurs en dur, bloquant (`reglages.md` Q5) | lot d'outillage LT |
| DEC-118 | Rust 1.100 : **fait**, lot fusionné (`51d4770`) ; l'outil de mesure n'a rien eu à changer ; reste : les chiffres de C-1 refaits | jamais pendant une mesure |
| DEC-122 (remplace DEC-109) | rien n'est versé de la bibliothèque de maths de Trillion3D ; ses méthodes qui gagnent hors du bruit sont réécrites dans `t3dd_math` ; l'égalité au bit près avec le web passe à l'export | `core.md` §3.11 ; `export-web.md` (P8b) |
| DEC-110, DEC-113, DEC-116 | exigences pour les designs à venir : la fenêtre des modules (`editeur.md`, P3b) ; les sorties « test » et « production » (`application-native.md`, P7) ; la cadence adaptée au web (`export-web.md`, P8b) | briefs de P3b, P7, P8b, à l'ouverture de leur chantier |
| DEC-105 | chaque design de P1 dit ce que ses règles donnent sur une très petite et une très grosse machine ; aucun défaut dépendant du matériel n'est un nombre mesuré ici ; `reglages.md` propose le moyen de le faire tenir par la macro et par C-9 | secondes et troisièmes passes des designs de P1 faites ; à vérifier par la conformité de leurs amendements, en cours |
| DEC-095, DEC-096 | chemins de sources du build livré ; sélection du niveau de CPU au lancement | design `application-native.md`, en P7 |
| DEC-128 (lue avec DEC-130, qui amende DEC-114) | mesurer le second tour de `prep-ecs` (`cf32d12`), à un moment calme si possible ; `hecs` est pris sans revenir au mainteneur s'il est plus rapide au-delà du bruit sur une opération courante, sauf si une combinaison garde les gains des deux ; la taille des paquets, l'écriture suivie, la forme des marques et la forme B des vérifications se remesurent au même tour | `ecs.md` §10 et §13 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/010-bancs-preparatoires-ecs.md` |
| DEC-129 | mesurer les deux compléments de `prep-memoire` (`30de245` : mimalloc 2 contre 3 au calme, délai de purge à zéro puis « coup de pouce ») ; corriger les retards de notre pool « à plat » face à `slotmap` (lecture de gros objets, numéro périmé) et les comparer par un banc, lu avec DEC-130 | `core.md` §6.7 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md` |
| DEC-130 | toutes les règles de bancs se lisent sans seuil relatif : l'option plus rapide au-delà du bruit de DEC-103 l'emporte, l'écart dans le bruit garde l'option en place et se remesure ; quand chaque option gagne sur un point, on les combine. Fait pour les designs et les fiches (`d1f8ce1`) et pour `prep-ordonnanceur` (`74d5c95`) ; `prep-ecs`, `prep-frame-attente` (A et D) et `prep-commandes-socket` (forme A) attendent leurs corrections : seuils retirés, règle de bruit commune, niveau de CPU lu sur la machine | fiches de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/P1-bancs-preparatoires/` ; `bench/shared` (règle de bruit commune, `aa8f3ea`) |
| DEC-142 | chaque technique qui dépend du matériel a tous ses chemins écrits, choisis au démarrage d'après les capacités lues (jamais d'après un nom de machine), compilés et validés à chaque contrôle ; une fonction que le matériel ne porte pas est bloquée et visible, jamais retirée | chaque design et chaque lot de P1, puis tous les chantiers ; à vérifier par la conformité |
| DEC-148 | aucune plateforme n'est le cas général : la machine de mesure du moment ne sert qu'à mesurer, tout se lit sur le matériel au démarrage ; les trois backends graphiques s'implémentent en P2, Vulkan et D3D12 vérifiés en CI par des pilotes logiciels, l'interface des consoles écrite en P2 | chaque design (une colonne par plateforme) ; `gpu.md`, en P2 |
| `presentation.md` amendement 17 (DEC-233), 17.14 D4 | `application-native.md` (P7, `t3dd_bundle`) : le paquet d'un jeu déclare les langues du projet comme l'éditeur (`CFBundleLocalizations` et sa langue de développement sous macOS, iOS et iPadOS ; `localeConfig` sous Android) ; sous Apple, par la fonction de l'éditeur qui écrit la liste de propriétés (`src/app_facts.rs`), qui reçoit les identifiants et la langue de repli en arguments et passe telle quelle dans `t3dd_bundle`, sans copie, retirée de l'éditeur au même lot (l'éditeur la prend par sa dépendance à `t3dd_bundle`, son script de construction par un `#[path]` vers le même fichier, sans dépendance de construction, sa ligne `cargo::rerun-if-changed` suivant le fichier à son nouveau chemin) ; la table des langues d'un jeu est une donnée du projet, pas un réglage (un fichier du projet à côté de ses traductions : codes, identifiants pour le système sous leurs trois formes Apple, Windows et gettext, noms, langue de repli), que le programme de l'hôte lit au lancement et donne par `HostLaunch.host_offers` (`core.md` point 177) ; une seule source pour la langue de repli : le champ de repli de cette table, qu'aucun réglage ne double, lu par la langue de développement du paquet (au build), par `ui.locale` et par la lecture de la langue du système (au lancement) ; un projet neuf part de l'anglais ; un jeu dont la langue choisie diffère de celle du système suit `presentation.md` 17.6 ; l'export web ne reçoit que la langue de la page | design `application-native.md`, en P7 (brief de P7) |
| `presentation.md` amendement 17 (DEC-233), 17.14 | `editeur-reglages.md` : la note d'une ligne de réglage (une phrase d'état et au plus un bouton qui joue une commande ou une courte suite de commandes, au choix d'`editeur-reglages.md`, tirés de l'état d'une commande, par un mécanisme commun ; la même pièce que la ligne « attend un rechargement » / « Recharger le module » du §3.5, un seul composant ; sous l'aide, jamais à la place du bouton de fin de ligne ; écrite par l'agent des composants dans L2b, ou dans `composants-note-de-ligne`, première part de L2b, juste avant `editeur-langues-systeme` s'il part avant L2b ; essai `a_setting_line_places_its_note_and_its_button_under_its_help`) | à verser par l'architecte d'`editeur-reglages.md` avant le départ d'`editeur-langues-systeme`, qui l'attend |
