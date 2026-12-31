# core — 3.5 `t3dd_journal` : le journal du moteur, sans allocation ni dispute … 3.10 Un moteur qui aide l'auteur (décidé : DEC-108) (partie 1/2)
Index : [core.md](001-core-sommaire-et-validation.md)

### 3.5 `t3dd_journal` : le journal du moteur, sans allocation ni dispute

« Journal du moteur » (`journal.*`) : ce que le moteur dit de lui-même. Le journal **de
session** des commandes appliquées est celui de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2 ; ils ne se
confondent pas.

État de l'art retenu : le formatage différé, côté lecteur (`defmt` pour Rust embarqué :
https://defmt.ferrous-systems.com/print ; Quill en C++ :
https://quillcpp.readthedocs.io/en/latest/index.html ; lus le 2026-11-17). Le thread qui
écrit ne formate rien.

- Un **site** de journal est statique : niveau, canal, texte de format, fichier, ligne ; la
  macro `journal!` le crée une fois par endroit du code. Il porte aussi **son rang dans la
  table des sites**, une valeur atomique à zéro tant qu'il n'en a pas (l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive)). Le rang
  est donné **par le service, au premier rangement d'un de ses enregistrements dans
  l'historique** : le service est le seul écrivain de l'historique, il lit le rang, et s'il vaut
  zéro, il ajoute le site à la table (un tableau en ajout seul, `boxcar`, lu sans verrou) et
  pose le rang. Aucune inscription au `declare` n'est nécessaire (elle ne pourrait pas voir les
  sites créés par la macro), aucun registre à l'édition de liens, rien sur le chemin de
  l'écrivain. Un lecteur de l'historique retrouve le site par son rang ; un rang qu'il ne
  trouverait pas (impossible : l'ajout précède l'écriture « release » du numéro de
  l'enregistrement) se lirait « site inconnu », jamais une erreur de mémoire.
- **Un enregistrement écarté par le niveau** coûte une lecture atomique relâchée (le niveau
  effectif du canal, un octet dans le tableau des niveaux) et un branchement. Le tableau est
  alloué **une fois, au gel des registres**, à la taille exacte du nombre de canaux déclarés
  par le socle et les modules présents (éteints compris) : aucun nombre maximal de canaux.
  Avant le gel, un site écrit au niveau par défaut de son canal. Les arguments ne
  sont **pas évalués** : la macro les place dans la branche prise.
- **Un enregistrement retenu** fait 128 octets, **une taille fixée par son format** : un
  en-tête de 24 octets (instant `Nanos`, site, thread, marques) et 104 octets
  d'arguments encodés par `EncodedArgs` (§3.3) — **12 places** de 8 octets et leurs étiquettes
  (l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive) : la première forme annonçait 13 valeurs, sans place pour leurs étiquettes) :
  12 valeurs (entiers, flottants, booléens, handles, `NameId`, durées, instants), ou un texte
  de 95 octets au plus, copié jusqu'à la place restante et marqué tronqué ; un texte statique
  se copie comme les autres. **Deux formes du même enregistrement** : dans l'anneau de
  l'écrivain (`SpscRing`, qui garde des valeurs Rust), l'en-tête porte la référence du site
  (`&'static`, 8 octets), le numéro du thread (4) et les marques (4) ; dans l'**historique**
  (`SequencedRing`, en mots), le service le range en 16 mots : l'instant, le rang du site et le
  thread, les marques, le mot des étiquettes, puis les 12 places. La conversion se fait chez le
  service, jamais chez l'écrivain. 128 est aussi un
  multiple de toute ligne de cache connue : sur une ligne de 64 octets, un enregistrement en
  occupe exactement deux ; sur la machine de mesure (128 octets), une ; jamais deux
  enregistrements ne partagent une ligne. Il part dans **l'anneau du thread qui
  écrit** (`SpscRing`, un seul producteur, un seul lecteur) : un accès à une donnée locale
  au thread pour trouver son anneau, l'encodage, une écriture « release » qui le publie.
  Aucune ligne de cache n'est partagée entre deux écrivains, aucune boucle de
  compare-et-échange. Plein, l'anneau **perd l'enregistrement nouveau** et compte la perte,
  par niveau, sans jamais bloquer.
- **L'instant d'un enregistrement vient de `MonotonicClock`** (l'ancien texte `002-ce-que-la-compilation-de-core-l1-a-trouve` (archive), DEC-228). Le
  service **fusionne les anneaux de tous les fils par instant** (ci-dessous), et un lecteur trie
  et filtre l'historique par instant : c'est une comparaison entre fils, la seule que l'horloge
  rapide ne tient pas. La première forme du design faisait lire `quanta` à l'écrivain, à chaque
  enregistrement retenu : **c'était le cas signalé par l'amendement**, une lecture rapide dans un
  chemin chaud dont le résultat se compare entre fils ; avec elle, deux enregistrements écrits par
  deux fils, le second après avoir vu le premier, pouvaient sortir dans le mauvais ordre, à
  jusqu'à 959 ns d'écart (essai de DEC-228). **Coût** : environ **17 ns** par écriture retenue au
  lieu de **1,3 ns** (17,28 contre 1,29 ns sur la machine de mesure, `prep-memoire` D1), soit
  environ 16 ns de plus, payées seulement par un enregistrement retenu : un enregistrement écarté
  par le niveau ne lit pas l'horloge (la lecture est dans la branche prise, comme les arguments).
  Pour mémoire, l'écriture retenue mesurée sans horloge par `prep-memoire` G coûtait de 15,6 à
  43,8 ns en médiane ; `bench/journal` (L9) publie le coût avec l'horloge, et ses seuils (§12)
  s'y lisent. Un ordre faux dans le journal n'est pas un prix acceptable : il trompe celui qui
  lit une course entre deux fils, précisément le cas où l'on ouvre le journal. **D'où vient
  l'horloge** : le journal garde une `MonotonicClock` (une valeur `Copy`, dans un `OnceLock`, lue
  par un chargement atomique), que la façade lui donne à la première étape du démarrage
  (`set_clock`, §3.7), avant tout fil du moteur ; ses `Nanos` ont ainsi la même origine que ceux
  du reste du moteur. Un enregistrement écrit avant (un test, un outil sans façade) fait démarrer
  au journal sa propre horloge ; un `set_clock` venu ensuite est refusé
  (`journal.clock_already_set`) et le dit, sans changer l'origine des enregistrements déjà écrits.
- **Pourquoi pas une seule file partagée.** Une file à plusieurs producteurs fait, à chaque
  écriture, une opération atomique sur la même ligne de cache que tous les autres
  écrivains ; écraser le plus ancien y est une boucle « retirer puis pousser ». Avec 8 à 12
  workers qui écrivent dans la même frame, c'est un point de dispute sur le chemin chaud.
  L'anneau par thread n'en a aucun ; il coûte une donnée locale au thread et une fusion par
  instant à la lecture. Le banc préparatoire `prep-memoire`, partie G (pure bibliothèque :
  `rtrb` face à `crossbeam-queue`), a été mesuré (Q-G1, §12) : la file unique n'aurait été
  retenue que si elle était plus rapide que l'anneau par thread au-delà du bruit, par
  écriture, à 8 et 12 écrivains simultanés (DEC-130 ; la règle disait d'abord « à 10 % près »). **Verdict : dans le bruit au sens de DEC-103** (seuils du bruit de 926
  et 662 ns : la file partagée disperse énormément, écarts interquartiles de 463 et 331 ns,
  sur une machine chargée) ; **repli de la règle : l'anneau par thread**. Le chiffre ne
  tranche donc rien ; le repli, si. Pour information seulement, enregistrements de 128 octets,
  écrivains à pleine vitesse : médianes de 43,8 ns par écriture pour l'anneau contre 458 ns
  pour la file à 8 écrivains, 15,6 contre 378 ns à 12 (21 fenêtres d'une seconde), et les
  quartiles ne se recouvrent pas (le premier quartile de la file, 237 et 201 ns, reste
  au-dessus du troisième de l'anneau, 45,8 et 16,9 ns) ; au 99e centile d'une écriture seule,
  0,33 contre 20,9 µs à 8, 0,29 contre 45,8 µs à 12. Mais les deux ne font pas le même
  travail : l'anneau **perd** une part médiane de 16 % des enregistrements à 8 écrivains et de
  53 % à 12 (des écrivains qui ne font qu'écrire dépassent un lecteur seul, qui lit 101 et
  113 millions d'enregistrements par seconde), la file partagée 0,05 % et 0 %, parce que ses
  écrivains, ralentis par la dispute, ne vont pas plus vite que son lecteur (7 et 8 millions
  par seconde). Le rapport des médianes surestime donc l'avantage de l'anneau à charge égale.
  Le journal le sait : un anneau plein perd l'enregistrement nouveau et compte la perte ; le
  banc annoncé `bench/journal` mesurera les écritures à un débit que le lecteur suit (§12).
- **Inscription d'un thread, sans plafond fixe** (DEC-105). L'ordonnanceur inscrit chaque
  worker et chaque thread dédié à sa création (`register_current_thread`, hors de toute
  frame) : son anneau est créé là, jamais pendant une frame. Un autre thread (outil, thread
  d'une bibliothèque) reçoit le sien à sa **première écriture** ; un thread qui n'écrit
  jamais n'a pas d'anneau. La liste des anneaux est un tableau en ajout seul (`boxcar`), lu
  sans verrou par le service ; un anneau dont le thread s'est terminé est rendu au premier
  vidage qui le trouve vide, et sa place resservira. La fin d'un thread n'alloue rien :
  l'inscription fait tout ce que l'entrée de son anneau garde, verrous compris : là où le
  verrou du système est fait à sa première prise (mutex POSIX : macOS, iOS, d'autres), sa
  case du tas naît à l'inscription. La fin d'un worker d'un ordonnanceur arrêté tombe donc
  sans allocation dans la frame d'un autre (demande 57). L'essai
  `the_end_of_a_thread_takes_the_lock_of_the_rest_without_an_allocation` le prouve sur ces
  systèmes ; là où le verrou ne demande aucune case (Linux, Android, Windows), il passe aussi
  sans la règle.
  **Il n'y a pas de nombre maximal
  d'écrivains** : il suit les participants de l'ordonnanceur et ses threads dédiés.
  *Dans la première et la seconde passe*, un réglage le plafonnait à 64 : le 65ᵉ thread
  recevait une erreur à son inscription et tout ce qu'il écrivait était perdu, sans trou
  signalé. C'était un défaut ; il est retiré.
- **Taille des anneaux, par règle** (DEC-105). Un anneau de worker ou de thread dédié reçoit
  `journal.thread_ring_records` enregistrements (défaut : 1 024, soit 128 Kio) ; un autre
  thread, `journal.other_thread_ring_records` (défaut : 256). Le total des anneaux est borné
  par `journal.rings_max_bytes`, dont le défaut est une règle : **0,1 % de la mémoire que le
  processus a le droit d'utiliser (`memory.allowed_bytes`, §6.3), entre 1 Mio et 256 Mio**.
  Quand une inscription dépasserait ce budget, l'anneau du nouveau thread est réduit, jusqu'à
  `journal.min_ring_records` (défaut : 64), et le journal le dit.
  **L'anneau vide d'un thread fini ne compte plus dans ce budget** (demande 40). Ses octets en
  sortent à la fin du thread, si l'anneau est vide et ses pertes dites ; sinon, au vidage qui le
  vide. Une inscription lit la place en une seule opération atomique : elle n'attend jamais, et
  un autre thread qui rend des anneaux au même moment ne réduit pas le sien. Elle rend les
  anneaux finis quand ils dépasseraient le budget avec le sien ; si un autre y travaille déjà,
  ces anneaux restent en mémoire jusqu'à l'inscription ou au vidage suivant.
  **Ce dépassement est borné** : au-delà d'un budget entier d'anneaux finis en attente, leurs
  octets comptent de nouveau : l'inscription rend d'abord ces anneaux, et réduit le sien si un
  autre y travaille déjà. Les anneaux tiennent donc au plus
  **deux fois le budget**, plus les anneaux de la plus petite taille et un anneau par autre
  thread qui s'inscrit au même instant. La fin du thread et le vidage regardent l'anneau sous un
  verrou à eux : une écriture ne le prend jamais, et ne perd donc rien à cause de lui.
  Essais : `two_threads_born_together_beside_two_ended_rings_are_whole` et
  `the_bytes_of_a_ring_that_ends_beside_a_drain_leave_the_budget_once` (`loom`),
  `rings_that_wait_to_be_given_back_hold_at_most_one_more_budget` et
  `rings_born_and_ended_beside_a_drain_at_work`. Ailleurs, même partage : la fin du thread marque
  son tampon, le service le rend une fois vide (source du fil de service de Quill,
  https://github.com/odygrd/quill ; enregistreur de vol d'OpenJDK,
  https://github.com/openjdk/jdk ; lus le 2026-12-22). Quand la mémoire permise
  change en marche, le budget suit pour les anneaux créés ensuite ; un anneau existant ne
  rétrécit jamais (ce serait perdre ce qu'il contient). Exemples : 2 cœurs et 4 Gio → 3 anneaux de 128 Kio,
  budget 4 Mio ; 256 threads et 512 Gio → 32 Mio d'anneaux, budget 256 Mio ; la machine de
  référence (12 cœurs, 96 Gio) → environ 1,6 Mio.
- **Vidage, sans réveil inutile et sans minuteur** (tour d'accord final, point 4). Tant
  qu'un lot est en vol ou qu'une piste est éveillée, le conducteur de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` regarde, à la fin de chaque cycle, si
  un anneau est non vide (une lecture atomique par anneau) et ne poste le vidage que s'il y a
  quelque chose : une **tâche à charge fixe de la bande `Service`**, hors du lot de service et
  sans monde (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.12 ; passe de cohérence du 2026-11-19 : la
  première écriture la mettait dans le lot, qui part en bande `Frame`). Le conducteur **dort entre chaque pas**
  (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10) : la condition du réveil par l'écrivain n'est donc pas « le conducteur
  dort », qui réveillerait jusqu'à une fois par pas et par thread, mais **« la boucle est au
  repos »** (plus aucun lot en vol). Le conducteur pose une valeur atomique **« réveil
  armé »** quand il entre au repos, et la retire quand il relance un lot. L'écrivain :
  - lit « réveil armé ? » (une lecture atomique relâchée) ; **non armé** — c'est le cas
    pendant tout le jeu —, il écrit et s'arrête là ;
  - armé, et seulement si son anneau était vide avant l'écriture (une seconde lecture), il
    retire l'armement par un échange atomique (un seul écrivain gagne) et réveille le
    conducteur par le **`std::task::Waker`** que le journal garde (sans verrou ni
    allocation : `wake_by_ref`).

  **Coût** : pendant le jeu, une lecture atomique relâchée de plus par écriture retenue, et
  jamais un réveil ; au repos, un réveil au plus par passage au repos, quel que soit le
  nombre d'écrivains ; un journal vide ne réveille rien : **zéro réveil par seconde au
  repos**. **Ce qui porte le réveil à la couche 0** : le journal (couche 0) ne dépend pas de
  `t3dd_frame`. Il garde lui-même la valeur « réveil armé » (une valeur atomique alignée, à
  lui) et un `std::task::Waker`, type de la bibliothèque standard, posé par chaque hôte qui se lance et retiré à son arrêt (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 205) ; la première fois au démarrage
  par la façade (`hold_idle_waker` à la première étape, puis `IdleWakerHold::set_waker`), qui le construit depuis le `WakeHandle` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`. Le
  conducteur arme et désarme par les crochets de service que la façade implémente
  (`ServiceHooks`, §3.7, étape 8), qui appellent `arm_idle_wake` et `disarm_idle_wake` du
  journal. Le service fusionne
  les anneaux par instant dans l'**historique**, un `SequencedRing` où chaque enregistrement
  reçoit un numéro croissant **quand le service le range** : `journal.read` lit après un
  numéro, depuis n'importe quel thread, sans verrou partagé avec la frame.
  **Pendant le jeu** (demande 192), le conducteur regarde les anneaux à la fin de chaque cycle et poste
  un vidage (`Rest::drain_in_play`), aucun autre tant que celui-ci attend ou travaille, ni tant
  qu'un vidage du repos, lent, travaille encore à la reprise du jeu. Une ligne écrite pendant le jeu, comme les
  commandes sautées par la carte graphique, se lit donc sans attendre le repos. Un vidage refusé
  par la file est posté au cycle suivant. Sans thread de service (`task.service_workers = 0`), le
  conducteur joue ce vidage entre deux images, comme tout le service. Ce vidage range les lignes et
  réveille le fil du fichier : il n'écrit rien sur le disque (demande 416, plus bas). Essai : `a_record_written_in_play_is_kept_without_a_rest`.
  **Ce vidage n'agrandit aucune table des anneaux** : le conducteur fait l'historique à sa création
  (`make_history`), et chaque thread qui s'inscrit fait la place de son anneau dans les tables du
  vidage (`make_room_for`). Le vidage échange alors ses tables contre cette place, sans allouer.
  L'historique ne coûte pas plus au jeu livré : l'hôte le faisait déjà à son démarrage, avant la
  première image. Sa taille se règle par `journal.history_records`.
  La table des sites a sa première place avec l'historique ; elle double ensuite, au service.
  Essai : `a_record_written_in_play_allocates_nothing`.
- **Le sujet `journal.record`** (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) : un crochet **appelé par le service**,
  après qu'il a numéroté et rangé un enregistrement, émet le sujet `journal.record` et, quand
  un anneau d'écrivain a perdu des enregistrements, un trou (combien, quel thread, quels
  niveaux). Il ne copie vers l'anneau d'événements que si un abonné existe (un compteur
  atomique, lu par le service, jamais par l'écrivain). Le coût est chez le service, jamais
  chez l'écrivain ; sans abonné, aucun.
- Le formatage se fait à la lecture. Le fichier du journal, s'il est demandé, s'écrit
  hors de la frame, jamais par elle (demande 416). Dès que `journal.file` nomme un fichier, une boucle
  d'image crée un fil dédié, `journal-file`, qui dort. Chaque vidage le réveille ; il copie dans le
  fichier ce que l'historique a reçu depuis son dernier passage. Un disque lent ne retarde donc
  jamais une image, même sans thread de service. Sans fichier demandé, aucun fil n'existe. Une ligne
  que l'historique a perdue avant que le fil l'écrive est comptée dans le fichier. À l'arrêt, le fil
  écrit la fin de l'historique. L'arrêt l'attend ce qui reste de sa limite, et au moins
  `engine.stop.last_drain_ms`. Le fil garde le fichier jusqu'à sa dernière écriture : un disque qui
  la retient ne retient aucun vidage, donc pas l'arrêt. Un hôte sans boucle
  d'image garde l'écriture par le vidage : il n'a pas d'image à retarder. Essais :
  `a_disk_that_hangs_never_holds_a_drain`, `a_disk_that_hangs_as_the_thread_ends_holds_no_drain`,
  `the_file_of_the_journal_has_a_thread_of_its_own_beside_the_conductor`.
- Les canaux se déclarent par module à l'étape `declare`, avec leur niveau par défaut
  (réglage). Le journal des bibliothèques tierces (`log`) s'y raccorde quand une dépendance
  l'émet (P2 : fenêtrage) ; ce raccord est un chemin froid.
- **Un sujet facultatif** (seconde passe, DEC-144). Un
  enregistrement peut nommer l'objet dont il parle et le pas où il est écrit :
  `journal!(warn, "ai", subject = entity, tick = tick, "target lost")`. Le sujet tient dans les
  arguments (un handle et un `TickIndex`, deux des douze places) et un bit
  des marques de l'en-tête dit qu'il est là : **le format garde ses 128 octets**, aucun
  enregistrement sans sujet ne change. Le visionneur du journal visuel (P8) et l'inspecteur
  (P3b) filtrent par sujet ; `journal.read` gagne le filtre `subject`. Test :
  `journal_subject_roundtrip` (§12).
- **Ses latences se publient par centile** (seconde passe, T-CPU-14, B4) : `bench/journal` mesure p50, p99 et p99,9 d'un appel
  retenu, de 1, 4 et 8 écrivains, avec un lecteur qui suit le débit, en plus de la mesure à
  saturation (§12). On compare la méthode à celle que publie Quill, jamais ses nanosecondes :
  le matériel diffère.

### 3.6 Les modules d'un projet : déclaration, annuaire, assemblage

**Le point dur : la façade ne dépend d'aucun module.** Mécanisme retenu : **c'est le jeu qui
dépend des modules qu'il choisit, et qui les passe à la façade.**

1. **Ce qu'est un module, par des données (EX-3, EX-12).** Une crate de module porte, dans
   son manifeste :

   ```toml
   [package.metadata.t3dd]
   chantier = "P3c"
   couche = 3
   design = "docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md"
   kind = "module"                     # "socle" pour le socle, "tool" pour un outil
   public-deps = ["t3dd_math"]         # EX-2, contrôlé par crate-graph

   [package.metadata.t3dd.module]
   name = "sky"                        # identifiant stable ; c'est aussi le domaine de ses commandes ; jamais vide (accordé par le point 283 de l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive))
   extra-domains = []                  # facultatif : autres domaines possédés (un domaine, un seul module)
   hosts = ["game", "editor"]          # où il peut exister
   platforms = ["macos", "linux", "windows"]
   requires = ["renderer"]             # modules dont il a besoin : sous-ensemble de ses dépendances Cargo
   active-by-default = true            # dans un nouveau projet (DEC-101)
   initial-state = { development = "on", shipped = "on" }   # pris : allumé ou éteint, selon le profil de lancement
   default-only-in = "all"             # facultatif : marque à la prise, `all`, `test` ou `development` (§3.2 ; `link` : `test`)
   switch-scope = "admin"              # facultatif : l'allumer ou l'éteindre exige la portée `admin` (`link` le déclare, 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md)
   provides = ["ScatteringSky"]        # types de composants qu'une scène peut nommer de lui (§3.10)
   needs = []                          # facultatif, seconde passe (DEC-142) : faits sans lesquels il est bloqué (§3.2)
   reloadable = false                  # facultatif, troisième passe (DEC-203, T-JEU-6) : son code peut-il être rechargé sur le poste (§3.16)
   ```

2. **Ce que choisit un projet, par des données.** Le manifeste du jeu : ses dépendances
   Cargo vers les crates de module **sont** le choix, sans seconde liste. Ajouter ou retirer
   un module se fait par commande (`project.module.add`, `project.module.remove`), qui édite
   le manifeste et régénère la liste. Dans l'éditeur, c'est **une fenêtre qui liste les
   modules avec un interrupteur chacun** (DEC-110) : derrière elle, ces mêmes commandes et
   cette même liste générée ; le moteur ne se recompile pas, seul le jeu se relie (exigence
   pour `009-editeur/009-editeur-sommaire-et-validation.md`, §9 « Dans l'éditeur »).
3. **La liste que la façade reçoit.** `project.module.generate` lit `cargo metadata` du jeu,
   **pour sa cible et ses options**, trouve les crates `kind = "module"` de son graphe résolu,
   les ordonne (§3.7) et écrit un fichier Rust **versionné** dans le jeu
   (`src/engine_modules.rs`) qui contient trois données constantes : la liste des modules
   présents (`PresentModule`), dans l'ordre du tri, **l'annuaire** des modules du moteur
   (ci-dessous), et la **marque de construction** (ci-dessous). `project.module.check` refuse
   un fichier qui ne correspond plus au graphe. Aucun script de build (DEC-094), aucune
   inscription avant `main`.

   **La marque de construction lie le binaire aux options vérifiées.** Le fichier généré
   porte un texte constant, préfixé d'une marque de format (`t3dd.build_mark.v1`), qui dit :
   les noms des modules présents, l'état des options `t3dd-development` et `t3dd-test`
   (donc la sortie, développement, « test » ou « production », et la présence des textes
   des commandes, §3.2), l'état des options du multijoueur des crates du socle
   (`rollback`, `paired-tracks`, `replication` : DEC-136, §3.12 ; absentes d'un jeu solo), le système et
   l'architecture visés, et l'empreinte (`ContentHash`) du graphe résolu que
   `project.module.generate` a lu pour ces options. Les entrées propres à une option sont
   écrites sous leur `#[cfg(feature = …)]`, si bien que le texte compilé est celui des
   options réelles du build. La façade lit ce texte au démarrage (`engine.info` le rend), il
   est donc atteint et gardé par l'édition de liens. `project.module.check_presence` ouvre le
   **binaire livré** comme un fichier (lecture d'octets, sans l'exécuter), y trouve la marque,
   recalcule le graphe résolu avec `cargo metadata` pour les options et la cible qu'elle
   nomme, et refuse si l'empreinte diffère ou si un module de la marque manque au graphe (ou
   l'inverse).
4. **La façade** prend ces deux données :
   `EngineBuilder::new(host, profile).modules(engine_modules::PRESENT, engine_modules::DIRECTORY, engine_modules::MARK)`.
   `.allocator(engine_modules::ENGINE_ALLOCATOR)` lui dit l'allocateur que la liste installe.
   Elle ne dépend que du socle ; elle passe l'annuaire au registre de commandes. Un module
   que le jeu ne nomme pas n'est dans aucun graphe de compilation du jeu : il n'est ni
   compilé, ni lié, ni chargé.
5. **Le nouveau projet.** `project.create` écrit un manifeste dont les dépendances sont les
   modules `active-by-default` pour son hôte et sa plateforme ; l'auteur retire. Depuis la
   seconde passe (DEC-145), il **prépare aussi le travail en équipe** : fichiers ignorés,
   attributs de git, fichiers lourds dans Git LFS, pilote de fusion des scènes (§3.15) ;
   `project.vcs.generate` le refait sur un projet existant, le réglage `project.vcs.prepare` le
   coupe.

**Quel programme génère et vérifie la liste.** L'outil `t3dd` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.1), par ses
commandes `project.module.*`, parce qu'un vrai jeu vit hors du dépôt du moteur et n'a pas
`cargo xtask`. L'outil existe dès P1 (`t3dd_cli`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) : en P1 il sert
l'exemple `p1-simulation`, et `tools/check.sh` lance `t3dd project.module.check` et
`t3dd project.module.check_presence` sur lui (étape ajoutée par le lot d'outillage LT, §14) ; en P7, la commande de build d'un jeu
(`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md`) appelle la vérification avant chaque build. La logique de ces
commandes vit dans une crate d'outil, `t3dd_project` (couche 5, `kind = "tool"`, jamais dans
un hôte), que ce design demande (§3.1) et que l'outil `t3dd` lie. `cargo xtask` ne garde que
`dev.*`.

**Une dépendance de module ajoutée à la main, sans régénérer la liste** : le module est
compilé, mais aucun code ne nomme son entrée ; il n'est donc jamais démarré, et son code,
jamais atteint, est retiré à l'édition de liens : rustc demande par défaut le retrait du code
mort (option `-C link-dead-code`, défaut « non » :
https://doc.rust-lang.org/rustc/codegen-options/index.html#link-dead-code, lu le
2026-11-17) `[à vérifier sur p1-simulation : le contrôle second par la table des symboles,
§12]`. Le temps de build est perdu, rien d'autre.
Qui le dit à l'auteur, et quand : `project.module.check`, avant chaque build lancé par
`t3dd` (P7) et à chaque `tools/check.sh` (P1, exemple), refuse avec le nom du module et la
commande qui régénère ; `project.module.suggest` le signale aussi. L'hôte en marche ne peut
pas le voir : il ne connaît que ce qu'on lui passe.

**L'annuaire des modules du moteur** (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.2 et §13). Pour répondre « module
absent » sans lier le module, tout exécutable porte l'annuaire de **tous** les modules du
moteur : `&'static [KnownModule]`, chaque entrée `{ name, extra_domains, hosts }` (les hôtes depuis DEC-136 : une scène chargée sur un serveur sait qu'un module de rendu y manque par construction, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.18). C'est le **seul nom** de l'annuaire, dans tous les designs (pas de second type qui l'envelopperait). `KnownModule`, `HostSet`, `HostKind` et `HostProfile` sont des **formes de donnée sans comportement**, rangées dans `t3dd_base` à côté de `ModuleName` (passe de cohérence du 2026-11-19, §4) : `t3dd_command` et `t3dd_settings`, que `t3dd_module` nomme, les reçoivent ainsi sans dépendre de `t3dd_module` ni de la façade. C'est une **donnée**, pas une
dépendance : `project.module.export_catalog` la tire des métadonnées de toutes les crates
`kind = "module"` du dépôt du moteur dans un **catalogue des modules** versionné
(`t3dd.modules.v1`, qui porte aussi, pour les outils et la fenêtre des modules de
l'éditeur, la description du module — le champ `description` de son manifeste —,
`requires`, hôtes, plateformes, `provides`, `active-by-default` et son chantier), livré
avec l'outil ; `project.module.generate` en écrit la partie nécessaire (noms, domaines et hôtes) dans
la liste du jeu. Le socle ne dépend ainsi d'aucun module. Poids : de l'ordre de 3,5 Kio de
données constantes, estimé sur **environ 70 modules** (les tables du §3.2, modules réservés
compris) × une cinquantaine d'octets (40 pour l'entrée : le nom et la liste des domaines en plus
sont deux références de 16 octets, l'ensemble des hôtes un octet aligné ; plus une dizaine pour le
texte du nom) ; sous 4 Kio, mais sans grande marge, et l'annuaire grandit d'une entrée par module
nouveau. **Le test du lot L7 tranche** (`directory_bytes_reported` : somme des octets de
l'annuaire de `p1-simulation`, publiée au rapport de P1, puis en P7 par
`bench/build-application`) ; 4 Kio n'est pas une limite du moteur, c'est l'ordre de grandeur
annoncé. Au gel du registre, chaque domaine de commande doit
appartenir à un seul module de l'annuaire ou au socle, sinon le démarrage échoue.

**L'état des modules d'un hôte** (même entrée 7). Les modules présents forment une table
fixée au démarrage ; l'état de chacun (éteint, allumé, en transition) est un octet atomique,
écrit par l'hôte seul et lisible sans verrou à chaque appel de commande (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive)
point 265). Chaque changement d'état et sa cause
(défaut du projet, profil de l'hôte, commande et son numéro d'invocation, besoin d'une
scène) entre dans l'historique des modules, un `SequencedRing` de
`module.history_records` enregistrements (§9) lu par `module.list_changes`, où un
enregistrement porte le **rang** du module dans la table des modules présents, jamais son nom
(l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive), §3.4), et émet
`module.started` ou `module.stopped`. Ce que l'hôte décide de chaque demande d'allumage ou
d'extinction (les modules basculés, les requérants d'un refus, la capacité et la raison d'un
blocage, « rien à faire ») et sa réponse sont tenus par la place de la demande jusqu'à ce que la
réponse finale de la commande les lise, et copiés à la réponse dans un second anneau, celui des
issues (`module.switch_outcomes_kept` enregistrements), écrit par l'hôte seul, que relit
`module.get_switch_outcome` (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) points 265, 267 et 269).

Contrôles ajoutés à `crate-graph` (amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, lot
d'outillage de P1, §14) :

| Contrôle | Refuse |
|----------|--------|
| socle → module | une crate `kind = "socle"` qui dépend d'une crate `kind = "module"` (la façade comprise) |
| `requires` | un module dont `requires` n'est pas inclus dans ses dépendances Cargo, ou qui nomme un module inconnu |
| `domains` | un domaine possédé par deux modules, ou par un module et le socle |
| `public-deps` | une dépendance publique déclarée qui n'est pas une dépendance (EX-2) |
| script de build | une de nos crates qui a un script de build sans clé `build-script = "<design>#<section>"` qui le justifie (DEC-094, « Reçu de P0 ») |
| hôtes | une crate `kind = "tool"`, ou un module d'hôte « éditeur », dans le graphe d'un jeu |
| marques `only_in` | dans un jeu du workspace (`p1-simulation`), un module marqué `development` requis par un module marqué `test` ou `all`, ou un module marqué `test` requis par un module marqué `all` (§3.2) ; hors du workspace, `project.module.check` fait le même contrôle |
| `default-only-in` | une valeur autre que `all`, `test` ou `development` |
| `needs` (seconde passe) | un fait qui n'a pas la grammaire d'un fait (`domaine.nom`, `163-reglages-sommaire-et-validation.md` §3.6) ; le registre, lui, refuse au démarrage un fait qu'aucun fournisseur ne déclare, en nommant le module |
| programme serveur (DEC-136, §3.12) | dans le graphe d'un programme construit pour l'hôte `server`, un module dont `hosts` ne nomme pas `server` (fenêtre, carte graphique, son, interface) |
| features propres à une plateforme (DEC-117) | une marque « propre à une plateforme » (`[package.metadata.t3dd.platform-features] <feature> = { platforms = ["macos"], design = "<design>#<section>" }`) qui nomme une feature inexistante, ou qui ne renvoie pas à la section du design qui la justifie (comme la clé `build-script`) ; la CI et `tools/check.sh` lisent cette marque pour n'activer la feature que sur ses plateformes, et construisent toute autre feature sur les trois systèmes. Aucune feature de ce design n'est propre à une plateforme (§10) |

Alternatives pesées : §11 (une feature Cargo par module sur la façade, l'inscription au
moment de l'édition de liens, les bibliothèques dynamiques, tout compiler et éteindre).

