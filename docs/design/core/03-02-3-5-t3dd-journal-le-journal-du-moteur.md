# core — 3.5 `t3dd_journal` : le journal du moteur, sans allocation ni dispute … 3.10 Un moteur qui aide l'auteur (décidé : DEC-108)
Index : [core.md](../core.md)

### 3.5 `t3dd_journal` : le journal du moteur, sans allocation ni dispute

« Journal du moteur » (`journal.*`) : ce que le moteur dit de lui-même. Le journal **de
session** des commandes appliquées est celui de `commandes.md` §3.8.2 ; ils ne se
confondent pas.

État de l'art retenu : le formatage différé, côté lecteur (`defmt` pour Rust embarqué :
https://defmt.ferrous-systems.com/print ; Quill en C++ :
https://quillcpp.readthedocs.io/en/latest/index.html ; lus le 2026-11-17). Le thread qui
écrit ne formate rien.

- Un **site** de journal est statique : niveau, canal, texte de format, fichier, ligne ; la
  macro `journal!` le crée une fois par endroit du code. Il porte aussi **son rang dans la
  table des sites**, une valeur atomique à zéro tant qu'il n'en a pas (amendement 2). Le rang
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
  (amendement 2 : la première forme annonçait 13 valeurs, sans place pour leurs étiquettes) :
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
- **L'instant d'un enregistrement vient de `MonotonicClock`** (amendement 3, DEC-228). Le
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
  vidage qui le trouve vide, et sa place resservira. **Il n'y a pas de nombre maximal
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
  `journal.min_ring_records` (défaut : 64), et le journal le dit. Quand la mémoire permise
  change en marche, le budget suit pour les anneaux créés ensuite ; un anneau existant ne
  rétrécit jamais (ce serait perdre ce qu'il contient). Exemples : 2 cœurs et 4 Gio → 3 anneaux de 128 Kio,
  budget 4 Mio ; 256 threads et 512 Gio → 32 Mio d'anneaux, budget 256 Mio ; la machine de
  référence (12 cœurs, 96 Gio) → environ 1,6 Mio.
- **Vidage, sans réveil inutile et sans minuteur** (tour d'accord final, point 4). Tant
  qu'un lot est en vol, le conducteur de `frame.md` regarde, à chaque point de service, si
  un anneau est non vide (une lecture atomique par anneau) et ne poste le vidage que s'il y a
  quelque chose : une **tâche à charge fixe de la bande `Service`**, hors du lot de service et
  sans monde (`frame.md` §3.8, `ordonnanceur.md` §3.12 ; passe de cohérence du 2026-11-19 : la
  première écriture la mettait dans le lot, qui part en bande `Frame`). Le conducteur **dort entre chaque pas**
  (`frame.md` §3.10) : la condition du réveil par l'écrivain n'est donc pas « le conducteur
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
  lui) et un `std::task::Waker`, type de la bibliothèque standard, posé par chaque hôte qui se lance et retiré à son arrêt (amendement 25 point 205) ; la première fois au démarrage
  par la façade (`hold_idle_waker` à la première étape, puis `IdleWakerHold::set_waker`), qui le construit depuis le `WakeHandle` de `frame.md`. Le
  conducteur arme et désarme par les crochets de service que la façade implémente
  (`ServiceHooks`, §3.7, étape 8), qui appellent `arm_idle_wake` et `disarm_idle_wake` du
  journal. Le service fusionne
  les anneaux par instant dans l'**historique**, un `SequencedRing` où chaque enregistrement
  reçoit un numéro croissant **quand le service le range** : `journal.read` lit après un
  numéro, depuis n'importe quel thread, sans verrou partagé avec la frame.
- **Le sujet `journal.record`** (`commandes.md`) : un crochet **appelé par le service**,
  après qu'il a numéroté et rangé un enregistrement, émet le sujet `journal.record` et, quand
  un anneau d'écrivain a perdu des enregistrements, un trou (combien, quel thread, quels
  niveaux). Il ne copie vers l'anneau d'événements que si un abonné existe (un compteur
  atomique, lu par le service, jamais par l'écrivain). Le coût est chez le service, jamais
  chez l'écrivain ; sans abonné, aucun.
- Le formatage se fait à la lecture. Le fichier du journal, s'il est demandé, s'écrit par
  le service, jamais par la frame.
- Les canaux se déclarent par module à l'étape `declare`, avec leur niveau par défaut
  (réglage). Le journal des bibliothèques tierces (`log`) s'y raccorde quand une dépendance
  l'émet (P2 : fenêtrage) ; ce raccord est un chemin froid.
- **Un sujet facultatif** (seconde passe, DEC-144, étude `etude-debug.md` §4 point 2). Un
  enregistrement peut nommer l'objet dont il parle et le pas où il est écrit :
  `journal!(warn, "ai", subject = entity, tick = tick, "target lost")`. Le sujet tient dans les
  arguments (un handle et un `TickIndex`, deux des douze places) et un bit
  des marques de l'en-tête dit qu'il est là : **le format garde ses 128 octets**, aucun
  enregistrement sans sujet ne change. Le visionneur du journal visuel (P8) et l'inspecteur
  (P3b) filtrent par sujet ; `journal.read` gagne le filtre `subject`. Test :
  `journal_subject_roundtrip` (§12).
- **Ses latences se publient par centile** (seconde passe, T-CPU-14, étude
  `etude-p1-socle-memoire.md` §2.7 et B4) : `bench/journal` mesure p50, p99 et p99,9 d'un appel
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
   design = "docs/design/ciel-et-atmosphere.md"
   kind = "module"                     # "socle" pour le socle, "tool" pour un outil
   public-deps = ["t3dd_math"]         # EX-2, contrôlé par crate-graph

   [package.metadata.t3dd.module]
   name = "sky"                        # identifiant stable ; c'est aussi le domaine de ses commandes ; jamais vide (accordé par le point 283 de l'amendement 25)
   extra-domains = []                  # facultatif : autres domaines possédés (un domaine, un seul module)
   hosts = ["game", "editor"]          # où il peut exister
   platforms = ["macos", "linux", "windows"]
   requires = ["renderer"]             # modules dont il a besoin : sous-ensemble de ses dépendances Cargo
   active-by-default = true            # dans un nouveau projet (DEC-101)
   initial-state = { development = "on", shipped = "on" }   # pris : allumé ou éteint, selon le profil de lancement
   default-only-in = "all"             # facultatif : marque à la prise, `all`, `test` ou `development` (§3.2 ; `link` : `test`)
   switch-scope = "admin"              # facultatif : l'allumer ou l'éteindre exige la portée `admin` (`link` le déclare, commandes.md)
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
   pour `editeur.md`, §9 « Dans l'éditeur »).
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
   Elle ne dépend que du socle ; elle passe l'annuaire au registre de commandes. Un module
   que le jeu ne nomme pas n'est dans aucun graphe de compilation du jeu : il n'est ni
   compilé, ni lié, ni chargé.
5. **Le nouveau projet.** `project.create` écrit un manifeste dont les dépendances sont les
   modules `active-by-default` pour son hôte et sa plateforme ; l'auteur retire. Depuis la
   seconde passe (DEC-145), il **prépare aussi le travail en équipe** : fichiers ignorés,
   attributs de git, fichiers lourds dans Git LFS, pilote de fusion des scènes (§3.15) ;
   `project.vcs.generate` le refait sur un projet existant, le réglage `project.vcs.prepare` le
   coupe.

**Quel programme génère et vérifie la liste.** L'outil `t3dd` (`commandes.md` §3.1), par ses
commandes `project.module.*`, parce qu'un vrai jeu vit hors du dépôt du moteur et n'a pas
`cargo xtask`. L'outil existe dès P1 (`t3dd_cli`, `commandes.md`) : en P1 il sert
l'exemple `p1-simulation`, et `tools/check.sh` lance `t3dd project.module.check` et
`t3dd project.module.check_presence` sur lui (étape ajoutée par le lot d'outillage LT, §14) ; en P7, la commande de build d'un jeu
(`application-native.md`) appelle la vérification avant chaque build. La logique de ces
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

**L'annuaire des modules du moteur** (`commandes.md` §3.2 et §13). Pour répondre « module
absent » sans lier le module, tout exécutable porte l'annuaire de **tous** les modules du
moteur : `&'static [KnownModule]`, chaque entrée `{ name, extra_domains, hosts }` (les hôtes depuis DEC-136 : une scène chargée sur un serveur sait qu'un module de rendu y manque par construction, `scene.md` §3.18). C'est le **seul nom** de l'annuaire, dans tous les designs (pas de second type qui l'envelopperait). `KnownModule`, `HostSet`, `HostKind` et `HostProfile` sont des **formes de donnée sans comportement**, rangées dans `t3dd_base` à côté de `ModuleName` (passe de cohérence du 2026-11-19, §4) : `t3dd_command` et `t3dd_settings`, que `t3dd_module` nomme, les reçoivent ainsi sans dépendre de `t3dd_module` ni de la façade. C'est une **donnée**, pas une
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
écrit par l'hôte seul et lisible sans verrou à chaque appel de commande (amendement 25
point 265). Chaque changement d'état et sa cause
(défaut du projet, profil de l'hôte, commande et son numéro d'invocation, besoin d'une
scène) entre dans l'historique des modules, un `SequencedRing` de
`module.history_records` enregistrements (§9) lu par `module.list_changes`, où un
enregistrement porte le **rang** du module dans la table des modules présents, jamais son nom
(amendement 2, §3.4), et émet
`module.started` ou `module.stopped`. Ce que l'hôte décide de chaque demande d'allumage ou
d'extinction (les modules basculés, les requérants d'un refus, la capacité et la raison d'un
blocage, « rien à faire ») et sa réponse sont tenus par la place de la demande jusqu'à ce que la
réponse finale de la commande les lise, et copiés à la réponse dans un second anneau, celui des
issues (`module.switch_outcomes_kept` enregistrements), écrit par l'hôte seul, que relit
`module.get_switch_outcome` (amendement 25 points 265, 267 et 269).

Contrôles ajoutés à `crate-graph` (amendement de `docs/design/workspace.md`, lot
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
| `needs` (seconde passe) | un fait qui n'a pas la grammaire d'un fait (`domaine.nom`, `reglages.md` §3.6) ; le registre, lui, refuse au démarrage un fait qu'aucun fournisseur ne déclare, en nommant le module |
| programme serveur (DEC-136, §3.12) | dans le graphe d'un programme construit pour l'hôte `server`, un module dont `hosts` ne nomme pas `server` (fenêtre, carte graphique, son, interface) |
| features propres à une plateforme (DEC-117) | une marque « propre à une plateforme » (`[package.metadata.t3dd.platform-features] <feature> = { platforms = ["macos"], design = "<design>#<section>" }`) qui nomme une feature inexistante, ou qui ne renvoie pas à la section du design qui la justifie (comme la clé `build-script`) ; la CI et `tools/check.sh` lisent cette marque pour n'activer la feature que sur ses plateformes, et construisent toute autre feature sur les trois systèmes. Aucune feature de ce design n'est propre à une plateforme (§10) |

Alternatives pesées : §11 (une feature Cargo par module sur la façade, l'inscription au
moment de l'édition de liens, les bibliothèques dynamiques, tout compiler et éteindre).

### 3.7 Démarrage, allumage, entretien, arrêt (EX-4, EX-9)

Un module a **six étapes**, les mêmes dans tous les scénarios ; `start` est coupé en deux,
`prepare` et `install`, pour qu'un module qui lit ses fichiers n'arrête jamais sa piste
(tour d'accord final, point 3 ; `frame.md` §3.8) :

| Étape | Ce qu'elle fait | Ce qu'elle a le droit de toucher | Où elle tourne | Budget |
|-------|-----------------|----------------------------------|----------------|--------|
| `declare` | dit, par données, ses commandes, ses réglages, ses étiquettes mémoire, ses canaux de journal, ses codes d'erreur, ses types de composants (réflexion) | **seulement sa propre valeur de déclarations**, rendue à la façade : ni le monde, ni l'ordonnanceur, ni fichier, ni état global. Pure : deux appels donnent la même chose | le thread de la façade, au démarrage | aucun (pure et brève) |
| `prepare` | tout ce qui est long et ne demande **pas** le monde : lire ses fichiers, décoder, allouer ses réserves, construire ses tables, lancer ses propres tâches de fond | lecture des registres **gelés** ; l'ordonnanceur pour ses propres tâches (`spawn_fixed`, `open_lane`, `arm_timer`) ; ses fichiers et ses I/O ; sa propre valeur préparée. **Jamais le monde**, jamais un registre en écriture | **tâche en boîte de la bande `Deferred`** de l'ordonnanceur (`spawn_boxed`, `ordonnanceur.md`), hors de tout lot de pas ; les modules d'un même rang en parallèle ; les pistes continuent pendant ce temps | pas de budget de pas ; le seuil d'avertissement `engine.module_prepare_warn_ms` signale une préparation lente au journal |
| `install` | met en place ce que `prepare` a préparé : ressources dans le monde, systèmes et nœuds à inscrire, ensembles de réglages publiés | sa valeur préparée (consommée) ; **sa propre** `StartOutput` ; le monde des pistes rentrées, par le `ServiceContext` | **nœud exclusif S3 (modules) du lot de service** (ci-dessous), après les `stop` | **une part du budget du lot de service** (`module.install_budget_fraction`, lu comme une fraction du lot et non du pas : `frame.md` §3.6, « Les budgets des nœuds sont des parts du budget du lot ») ; un dépassement est un défaut du module, journalisé avec sa durée |
| `trim` | rend ce qu'il garde en réserve, selon la portée demandée (§6.4) | **seulement ce qu'il possède** (`&mut self`) ; pas le monde : ce qu'un module garde dans le monde est vidé côté monde : ses magasins par les nœuds parallèles de S5 (`trim_nodes(world)` d'`ecs.md`, un par magasin), le reste du monde (ressources, voies, files) par `World::trim`, au début du nœud exclusif de S5 | **nœud exclusif de S5 (vidage des caches)**, qui a l'entrée du lot en `&mut` et appelle le `trim` des modules servis, module après module ; à côté, un nœud parallèle par magasin du monde | ce qui reste du budget du lot ; un `trim` inachevé le dit dans son `TrimReport` et reprend au service suivant |
| `settings_changed` | prend en compte un ensemble de réglages changé (`reglages.md` §3.10) | ce qu'il possède ; le monde par le `ServiceContext` | nœud exclusif S3, après les `install` | la même part du budget du lot |
| `stop` | rend tout ce que `prepare` et `install` ont pris | ce qu'il possède, le monde par le `ServiceContext` ; après `stop`, ses étiquettes mémoire valent zéro et il n'a aucun système ordonnancé (test, §12) | nœud exclusif S3, avant les `install` | la même part du budget du lot |

Ce qui est déclaré existe et se lit même quand le module est éteint (`commandes.md` §3.2).

**L'indicateur de présence de chaque module** (`ordonnanceur.md` `277d128`, §3.7). L'hôte
des modules (`t3dd_module`, possédé par la façade) crée, à l'étape `declare` de chaque module,
un `ModulePresence` à « absent » (`ModulePresence::new_absent()`, un type de `t3dd_tasks` qui
ne sait rien des modules), et le **garde toute la vie du moteur**, à côté de l'état du module.
Il le passe à chaque nœud du module par `NodeSpec::presence` quand les nœuds du module entrent
dans un graphe. Le nœud S3, et lui seul, le pose à « présent » (`set_present`) quand `install`
a réussi, et à « absent » (`set_absent`) au début de `stop`, avant que `stop` ne rende quoi que
ce soit. Tout nœud d'un module absent, de pas ou de service, a un plan nul et ne prend aucun
accès : le pas suivant ne joue jamais un nœud d'un module arrêté, même si le nouveau graphe n'a
pas pu s'installer. Un changement du jeu de modules attend que ses graphes soient compilés,
hors de la frame ; S3 n'arrête ou n'installe le module qu'à ce point de service.
`t3dd_module` dépend déjà de `t3dd_tasks` (§3.1) et `t3dd_tasks` ne dépend d'aucun module ni
de `t3dd_module` : aucune boucle.

**L'ordre, total et reproductible.** Le socle démarre dans l'ordre de ses couches, fixé par
le graphe des crates. Puis les modules présents : **rang** = longueur du plus long chemin
de `requires` jusqu'à lui ; ordre de démarrage = rang croissant, puis nom croissant. Jamais
l'ordre d'une table de hachage, jamais l'horloge. **L'arrêt suit l'ordre inverse de ce tri**
(rang décroissant, puis nom décroissant), le même à chaque lancement : un module s'arrête
toujours avant ceux qu'il requiert, qu'il peut donc utiliser jusqu'à son arrêt.

**Le démarrage en parallèle, sans verrou et sans dépendre de l'horloge.**

1. `declare` de chaque module présent rend une valeur privée (ci-dessous, étape 3 : dans
   l'ordre du tri, sans worker). La façade **fusionne** ces valeurs dans les registres **dans
   l'ordre du tri**, l'une après l'autre, puis **gèle** les registres de commandes et de
   réglages (`commandes.md` : gel avant la première frame). Un doublon (commande, domaine,
   code d'erreur, réglage) fait échouer le démarrage en nommant les deux modules.
2. Les modules d'un même rang font leur `prepare` **en parallèle**, en tâches de fond :
   chacun ne lit que les registres gelés et rend **sa propre** valeur préparée. Aucun ne
   voit celle d'un autre ; aucun registre n'est écrit, donc aucun verrou.
3. Quand tout le rang est préparé, les `install` passent **dans l'ordre du tri**, chacun un
   nœud exclusif du lot de service : chacun écrit sa `StartOutput`, que le lot applique
   aussitôt. Le résultat est le même d'un lancement à l'autre, quel que soit l'ordre des
   fins de `prepare`.
4. Une étape qui échoue : la valeur préparée ou la sortie est jetée ; les modules déjà
   installés (rangs inférieurs, et ceux du même rang déjà passés) s'arrêtent dans l'ordre
   inverse du tri ; l'erreur nomme le module et son code.

**Qui assemble ce que porte `StartOutput`** (tour d'accord final, point 1, tranché) : la
sortie d'un module porte ses déclarations de systèmes (`&'static SystemDecl`) et ses nœuds ;
`frame.md` fournit le **gabarit** du graphe d'un pas (frontière et horloge, lectures,
systèmes, plan d'application, magasins, entités et journal, réactions, publication,
bilan) ; `ecs.md` fournit les **nœuds de systèmes et d'application** ; `ordonnanceur.md`
**compile** le graphe et l'exécute. Ce socle ne fait que porter les déclarations de
`install` jusqu'à eux, dans l'ordre du tri ; l'installation d'un graphe recompilé est elle
aussi un travail du lot de service.

**L'ordre de démarrage du moteur entier** (accords avec `reglages.md` et `ordonnanceur.md`) :

1. La façade lance l'horloge monotone (`MonotonicClock::start`, §4 : l'origine de `Nanos`, sans
   étalonnage depuis l'amendement 3) et déclenche l'étalonnage du chronomètre d'un fil
   (`ThreadStopwatch::calibrate`, §4) : `quanta` s'y étalonne, une seule fois pour tout le
   processus (§3.3), avant tout thread du moteur ; elle passe l'horloge monotone au journal
   (`t3dd_journal::set_clock`, §3.5) ; elle
   tire aussi de l'entropie du système la graine des tables à graine (`install_hash_seed`, §3.4).
   `t3dd_alloc` lit **une fois** la page, la ligne de cache, la mémoire physique et la mémoire
   que le processus a le droit d'utiliser (`read_machine_memory_facts`, §6.3) ; la mémoire
   permise et la pression sont ensuite relues à l'intervalle de la pression (§6.4) ; `t3dd_topology` lit la topologie avec elles
   (`read_topology(line, page)`). Des faits fournis au lieu d'être lus
   (`setting.facts_override`, `--fact`, `reglages.md`) remplacent cette lecture : c'est le
   seul moyen de forcer une machine (tour d'accord final, point 7). Avec ces faits, la façade
   lit **une fois** les quatre dossiers de l'utilisateur que demande `reglages.md` (§3.6) :
   `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`, par
   la bibliothèque standard seule (variables d'environnement et dossier personnel, selon le
   système : table de `reglages.md` §3.6), sans `unsafe` ni dépendance ; un dossier que le
   système ne donne pas est un fait **absent**, jamais deviné.
2. La façade déclare l'ensemble `EngineCoreSettings` (domaines `memory`, `journal`, `name`,
   `id`, `module`, `engine` : au singulier, grammaire de `commandes.md` §9.3) pour les crates de couche 0,
   et, à côté, l'ensemble `CommandCoreSettings` : les réglages de `commandes.md` §9.4 des
   domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`,
   `history` et `persist`, pour `t3dd_command`, qui les reçoit en valeurs ordinaires
   (`CommandSettingsValues`, passée à `RegistryBuilder::new` à sa construction ; §9, « Les
   réglages de `t3dd_command` ») ; le journal et la mémoire tournent
   d'abord sur les **défauts déclarés** (et les règles `derived`).
3. `declare` de chaque module présent, dans l'ordre du tri : pur et bref, il n'a besoin
   d'aucun worker.
4. Le registre de réglages lit ses fichiers, résout, puis **se gèle**, avec celui des
   commandes (`commandes.md` : gel avant la première frame).
5. La façade crée l'**ordonnanceur** (`SchedulerConfig` résolu, `CpuTopology`), avant tout
   `prepare` ; il s'arrêtera en dernier.
6. La façade passe aux crates de couche 0 leurs valeurs résolues (des valeurs ordinaires,
   comme à chaque changement ensuite).
7. Dans un hôte qui aura un conducteur, la façade crée d'abord le tableau des sorties
   (`OutputBoard`, `frame.md` amendement 24 point 4), sur le fil qui mènera le conducteur, et
   le donne à l'hôte (`ModuleHost::give_activity_releaser`, sa poignée `ActivityReleaser`) et au
   `ServiceContext` du premier lot de service (`output`) ; puis `prepare` des modules, rang par
   rang, en parallèle dans un rang (`spawn_boxed` et attente coopérative de la façade) ; puis
   `install` dans l'ordre du tri, dans ce premier lot de service. Un hôte sans conducteur ne
   crée pas de tableau (`output` vaut `None`). Amendement 25 point 268.
8. La façade crée le conducteur de `frame.md`, lui donne le tableau des sorties et l'attente de
   l'hôte, et implémente ses `ServiceHooks` ; la première frame part.

**Allumer et éteindre pendant le jeu.** `module.enable` dépose une demande que l'hôte applique
à sa passe suivante, au nœud S3 (le même lot de service en production) ; l'hôte lance alors
`prepare` du module (et de ceux qu'il requiert et qui sont éteints) en tâche de fond ; `install`
passe au nœud S3 du point de service qui suit la fin de `prepare`. `module.disable` refuse si un module
demandé allumé le requiert (la réponse les nomme) ou, avec `cascade`, éteint aussi ceux-là, dans
l'ordre inverse du tri. Ces refus, et « rien à faire », sont décidés par l'hôte et portés par la
réponse finale ; après `pending`, `module.get_switch_outcome` les rend (amendement 25 points 265
et 267). Ce que « sans redémarrer » permet ou non pour un module donné : son
design le dit (brief, DEC-101) ; `module.enable` rend alors `unavailable` avec la raison.

**Le lot de service : où et quand tourne l'entretien des modules** (`frame.md` §3.8 ; tour
d'accord final, point 2, confirmé par écrit par `frame.md`). Le conducteur ne fait que
décider. Tout travail de service qui touche un monde ou un module — `install`, `trim`,
`settings_changed`, `stop`, commandes de portée globale, résolution des réglages, projection en
attente d'une scène, installation d'un graphe — tourne dans un **lot de service possédé**
(`run_graph_owned` de `ordonnanceur.md`), sur les workers de frame (bande `Frame`). Le vidage du
journal et la relecture de la topologie **n'y sont pas** : ce sont des tâches à charge fixe de la
bande `Service`, sans monde, que le conducteur poste à un cycle qui a lieu de toute façon
(`frame.md` §3.8, `ordonnanceur.md` §3.12 ; passe de cohérence du 2026-11-19). Le vidage des caches
(`trim`), lui, est dans le lot : c'est son nœud S5. Ses nœuds sont ceux que nomme `frame.md` (§3.8),
dans cet ordre :

| Nœud | Ce qui y tourne | Forme |
|------|-----------------|-------|
| S1 registre des réglages | l'unique écrivain du registre (`reglages.md`) : résolution, version | exclusif |
| S2 commandes globales | commandes de portée globale ; création et retrait des pistes | exclusif |
| S3 modules | `stop` des modules qui s'éteignent (ordre inverse du tri), puis `install` des modules préparés (ordre du tri), puis `settings_changed` des modules dont un ensemble a changé | exclusif, un `ServiceContext` par appel |
| S4 projection de scène | `apply_pending` de `t3dd_scene` (`scene.md`) | exclusif |
| S5 vidage des caches | les magasins du monde (`trim_nodes(world)` d'`ecs.md`), le reste du monde (`World::trim`), `trim` de chaque module servi (§6.4), `release_capacity` des emplacements de frame | d'abord un nœud parallèle par magasin, fabriqué par `trim_nodes(world)` (`ecs.md` §4, `frame.md` §3.8) ; puis un nœud **exclusif**, qui a l'entrée du lot en `&mut`, appelle `World::trim` pour ce qui n'est pas d'un magasin, puis vide les modules servis (`RunningModule::trim(&mut self, …)`) module après module (un nœud parallèle ne touche jamais l'entrée du lot, où vivent les modules servis : `ordonnanceur.md` §3.8) |
| S6 installation | le graphe recompilé de la piste | exclusif | **L'entrée possédée du lot**
contient les mondes des pistes rentrées et les `RunningModule` que la façade prête ; elle
revient au conducteur par le port de fin. Le **`ServiceContext`** est ce que reçoit un nœud
**exclusif** de ce lot : un accès `&mut` à cette entrée (le monde de chaque piste rentrée qu'il
touche, et le module visé).

| Étape | Acceptée | Exécutée |
|-------|----------|----------|
| `install` (allumage) | `module.enable` à la frontière de commandes d'un pas | au point de service qui suit la fin de `prepare`, entre deux pas |
| `stop` (extinction) | `module.disable` à la frontière | au point de service qui suit, entre le pas k et le pas k+1 |
| `trim` | `memory.trim`, ou la pression lue au point de service | au nœud S5 du lot de service qui suit ; les arènes, par leur worker |
| `settings_changed` | un réglage d'un ensemble du module a changé à une frontière | idem |
| `stop` à l'arrêt | `engine.stop` | quand tous les mondes sont rentrés, dans l'ordre inverse du tri, rang par rang ; **après** la copie des changements non enregistrés (ci-dessous) |

**Arrêter sans perdre le travail** (amendement 25 point 270 ; `scene.md` amendement 22 points 3
et 9 ; `commandes.md` amendement 43 point 72 (d) ; DEC-270, DEC-274). Avant d'arrêter quoi que
ce soit, la façade demande à chaque module en marche son gardien de travail non enregistré
(`RunningModule::keep_unsaved(&self) -> Option<Box<dyn UnsavedKeeper>>`, `None` par défaut et
quand rien n'est modifié : aucun coût), par l'hôte, au nœud S3 d'un lot de service. Le gardien
ne lit pas les pages : un document peut vivre dans le monde d'une autre piste ; `keep_unsaved`
ferme les modifications du module (`close_edits`), dépose une demande d'instantané à chaque piste
qui tient de son travail, servie par le nœud S4 du lot de service de cette piste (pause et
sommeil compris : la demande en fait jouer un), et le gardien attend ces instantanés avant
d'écrire (point 274) ; une piste retirée avant d'avoir servi, dont les documents ont donc tous
été fermés propres, compte comme servie pour le gardien ; une piste qui ne sert pas dans la borne fait refuser l'arrêt comme une
copie qui échoue. Elle fait
avancer chaque gardien dans un travail de fond (`UnsavedKeeper::step(&mut self, ctx: &mut
JobCtx<'_>) -> Result<JobStep, CommandError>`, jusqu'à `JobStep::Done`), dans la borne
`engine.stop.user_files_budget_ms` (la même que l'attente des fichiers du joueur, amendement 25
point 21). Une copie qui échoue, ou qui n'a pas fini à la borne, fait **refuser** l'arrêt
(`engine.unsaved_not_kept`, avec les documents et l'erreur) avant que rien ne soit arrêté : le
moteur continue, rien n'est perdu ; la personne rappelle `engine.stop`, enregistre, ou choisit
`discard_unsaved`. Les copies faites sont nommées par le résultat (document, rang), écrites au
journal au niveau `warn`, et `scene.reload {document, backup}` les remet après la réouverture.
`engine.stop {discard_unsaved: true}` saute cette étape : marquée `no_way_back(loses_work)`, elle
attend, à chaque appel, l'accord d'une personne (`commandes.md` §3.9.2), qu'aucune option de
lancement, aucun réglage, aucun droit ne donne d'avance (DEC-274).

**Pendant la copie, rien ne se modifie** (point 271, M3). `keep_unsaved` garde `&self`, comme
`scene.md` l'écrit : le module pose ce refus par un drapeau atomique qu'il tient (levé par
`close_edits`, que `keep_unsaved` appelle d'abord, baissé par `stop_refused`), que ses commandes
qui modifient lisent, avec une barrière au seul passage « propre → modifié » d'un document (la
règle à deux barrières du point 274, qui tient contre une piste qui tourne en parallèle) ; coût : un mot
par module qui en a besoin, une lecture par commande de modification, hors de l'image (point
273, m2). Un module à qui la façade demande son
gardien refuse, dès cet instant, **qu'il en rende un ou `None`** (une modification faite ensuite
dans un module qui n'avait rien à garder serait perdue tout autant), celles de ses commandes qui
modifieraient son travail non enregistré (code
`module.stop_underway`, déclaré par `t3dd_module`, le message dit que le moteur s'arrête et
qu'il faut rappeler la commande si l'arrêt est refusé) ; c'est une règle du contrat
`UnsavedKeeper`, que chaque module qui en implémente un tient sur ses propres commandes (la scène :
ses commandes `edit` et `destroy` sur un document). L'enregistrement (`persist`) reste permis :
il ne perd rien. Le refus tient jusqu'à l'arrêt du module. Un arrêt refusé (une copie échouée ou
trop longue) : la façade lâche les gardiens, puis appelle, par l'hôte au nœud S3, sur chaque
module à qui elle avait demandé le sien, `RunningModule::stop_refused(&mut self)` (méthode
fournie, vide par défaut), qui rouvre ses commandes. Essai (lot `arret-garde-travail`, avec un
module d'essai) : `edits_are_refused_while_the_stop_keeps_copies` (pendant la copie, une
modification reçoit `module.stop_underway` ; après un arrêt refusé, la même passe ; faute posée :
pas de refus, la modification se fait après la copie et l'arrêt la perd).

**Un arrêt demandé par le système** (un signal, la fermeture de session, l'application que le
système termine ; point 271, M2) n'est pas une commande et **ne peut pas être refusé** ; il fait
**aussi** la copie, dans la même borne `engine.stop.user_files_budget_ms`, abrégée au temps que le
système laisse quand il le dit. La façade écrit d'abord au journal, au niveau `warn`, les
documents qu'elle va copier ; puis la copie ; une copie qui échoue ou dépasse la borne est écrite
au niveau `error`, avec les documents dont le travail est perdu, et l'arrêt continue. Si le
système tue le processus avant (il ne laisse parfois que quelques secondes, ou rien), la première
ligne reste : on sait ce qui était en jeu. Le temps que chaque système laisse et la façon dont il
le dit sont `[à vérifier : documentation de chaque système, au départ du lot qui reçoit l'arrêt du
système]` ; la règle ne suppose aucune durée (DEC-148). Essai : `a_system_stop_keeps_what_it_can`
(un arrêt du système simulé ; la copie faite ; puis une copie qui échoue : la ligne `error` nomme
les documents, l'arrêt continue). Qui reçoit les signaux du système,
ce qu'ils demandent, ce que fait un signal pendant un arrêt et ce qui reste à la fin de l'hôte :
amendement 53, points 2 à 8.

**L'ordonnanceur s'arrête depuis le fil de l'hôte** (point 278 (m) ; `ordonnanceur.md` amendement 34
point 20). L'hôte arrête son ordonnanceur depuis son propre fil, avant de lâcher sa poignée et avant
de vider et fermer le fichier du journal, par `Scheduler::stop_here` : un arrêt qui ne dépend pas des
autres poignées de l'ordonnanceur et attend, comme `stop`, la fin des pas en cours et la sortie des
workers de frame, là où son fil peut attendre (sous le web, il n'attend pas) ; `Arc::try_unwrap` ne
décide plus si l'hôte arrête. Essai `engine_stop_waits_while_a_task_command_holds_the_scheduler`. Lot : `tasks-fin-sans-blocage`, par
exception sur `crates/t3dd_engine/src/stop.rs` (le seul appel de l'arrêt, la documentation de `StopReport::workers_left` et les commentaires qui nomment l'arrêt de l'hôte ; `ordonnanceur.md` amendement 34 point 20, accord du 2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité) et sur
`crates/t3dd_engine/tests/l7a_host.rs` (cet essai). Lot : `tasks-fin-sans-blocage`, par exception sur `crates/t3dd_module/src/opener.rs` (la seule ligne `# Errors` de `ModuleOpener::open_lane`, le code `task.lane_too_large` ; `ordonnanceur.md` amendement 34 point 14, accord des paniques du troisième relais, écrit par l'architecte, validé par DEC-233 après sa conformité ; versé ici le 2026-12-02 par l'agent qui conduit).

**Une panique qui arrête le moteur** (point 278 (n) ; `ordonnanceur.md` §3.24 et amendement 34
point 21 (d) ; point 278 (n)). Une panique d'un nœud du gabarit ou d'un nœud exclusif du lot de
service, ou, quand `task.panic.on_system` vaut `stop`, d'un nœud de système (l'exécution finit en
`task.node_panicked`), et, sous le même réglage, le sujet `task.worker_panicked` que la pompe des
sujets de la façade (`TaskEvents`) lit à son point de service (lu par le conducteur à chaque cycle,
réveillé par la panique au repos : amendement 52), font arrêter le moteur dans l'ordre
par la façade, qui publie d'abord `engine.stopped_on_panic` (§9), avec la source `template_node`,
`system` ou `worker`. L'issue d'une exécution qui échoue ne dit pas encore l'origine du nœud :
demandée à `ordonnanceur.md` (point 278 (n)). Rien de cela n'est codé aujourd'hui : lot `core-L7b`
(dans `run/**`, et par une exception neuve sur `service_only/mod.rs`, à écrire dans sa ligne) ;
essais `engine_stops_in_order_on_a_worker_panic_when_on_system_is_stop`,
`engine_stops_in_order_on_a_system_panic_when_on_system_is_stop` et
`engine_stops_in_order_on_a_template_node_panic`. D'ici là, en `stop`, le worker finit et le moteur
continue.

**La pompe d'un fil attaché** (`ordonnanceur.md` amendement 34 point 24 ; point 279).
`AttachedThread::pump` rend `Result<PumpReport, TaskError>` et refuse `task.wait_inside_task` quand
il est appelé depuis une tâche (`ordonnanceur.md` amendement 34 point 24). La façade n'appelle pas
`pump` (ni ce design ni `crates/t3dd_engine/src`, lus le 2026-11-30) ; si un lot l'y appelle, c'est
sur le fil de l'hôte, hors de toute tâche, et l'erreur remonte en `EngineError` de même code, jamais
avalée.

Pendant un lot de service, la piste dont le monde est dans l'entrée ne lance pas de lot de
pas ; les autres pistes continuent ; le budget d'un nœud est une part du budget du lot, lui-même
une fraction du pas (`frame.md` §3.6), donc une piste n'attend jamais plus qu'une fraction de pas
par étape de module. `module.enable` et
`module.disable` rendent leur enveloppe quand `install` ou `stop` est fini ; si cela dure plus
que l'attente que l'appelant a demandée (ce qui arrive surtout pendant `prepare`), la réponse
est `pending` avec un numéro de travail (`commandes.md` §3.5.2), puis `module.started` ou
`module.stopped` quand elle finit. La réponse finale porte l'issue que l'hôte a écrite pour la
demande, et `module.get_switch_outcome {invocation}` la rend à qui a reçu `pending` (amendement
25 points 265 et 267).

**Ce que la façade fait, et ce qui revient à d'autres** (`commandes.md`, entrée 8) :

| Attendu | Ici | Ailleurs |
|---------|-----|----------|
| inscrire les commandes du socle puis de chaque module présent, dans l'ordre de démarrage | oui (étape 1 ci-dessus) | la forme de `add_set` : `commandes.md` |
| geler le registre avant la première frame | oui | — |
| fournir l'exécution des tâches de fond (`BackgroundRunner`) | la façade le branche | son exécution : `ordonnanceur.md` |
| démarrer `link` selon le profil de l'hôte | oui : l'état initial d'un module dépend du profil d'hôte (développement, jeu livré, sans fenêtre) et du réglage du module | ce que fait `link` : `commandes.md` |
| annoncer les capacités de l'hôte (`gpu`, `window`, `editor`…) | oui : déduites des modules présents et allumés et du type d'hôte | leur usage : `commandes.md` §3.13 |
| déclarer les commandes du socle (`journal.*`, `memory.*`, `error.*`, `name.*`, `engine.*`, `profiling.status`, `profiling.trace.*`) | oui (§9) ; `module.*` sont déclarées par `t3dd_module` | celles de l'ECS, de la frame, des réglages, de la scène : leurs designs |

### 3.8 Le socle commun : chaque besoin a une place

| Besoin commun | Crate | Ce qui est établi ici |
|---------------|-------|------------------------|
| Maths : vecteurs, matrices, quaternions, positions du monde en `f64`, volumes englobants, rayons, courbes de couleur, suites à graine ; lots SIMD | `t3dd_math` | §3.11 ; dessous par la mesure |
| Handles générationnels, identifiants stables, temps, erreurs ; formes de donnée des modules (`ModuleName`, `KnownModule`, `HostSet`, `HostKind`, `HostProfile`) | `t3dd_base` | §3.3, §3.6, §4 |
| Journal du moteur | `t3dd_journal` | §3.5 (amende la ligne du brief qui le mettait dans `t3dd_base`) |
| Allocateur global, arènas de tâche, tampons de frame, pools, étiquettes mémoire, pression, vidage des caches, allocateur de comptage | `t3dd_alloc` | §6 |
| Hachage des tables, empreinte de contenu, noms internés, files bornées, anneaux (un producteur ; un écrivain et des lecteurs sans verrou), petits conteneurs, ensembles de bits | `t3dd_collections` | §3.4 — la ligne « à placer par `core.md` » du brief |
| Alignement sur la ligne de cache (128 octets ici) | `t3dd_alloc` (`CacheAligned<T>`) | §6.3 |
| Lecture de la machine : page, ligne de cache, mémoire physique et permise, pression ; niveaux de cœurs pour la topologie | `t3dd_alloc` pour la mémoire, la page, la ligne et la pression ; `t3dd_topology` pour les cœurs | par système, une bibliothèque à interface sûre ou un fichier du noyau lu par la bibliothèque standard (§6.3) ; `sysctl` est partagé avec `t3dd_topology` sur les systèmes d'Apple (amendement 2) |
| Descripteurs, état et cycle de vie des modules ; l'annuaire comme donnée (sa forme, `KnownModule`, est dans `t3dd_base`) | `t3dd_module` | §3.6, §3.7 |
| Zones et compteurs de profilage | `t3dd_profiling` | livré en P0 |
| Topologie du processeur, placement des threads | `t3dd_topology` | `ordonnanceur.md` |
| Cadence rationnelle, instant rationnel, code temporel, horloge murale ; étiquettes d'espace colorimétrique et d'unité de lumière (seconde passe, DEC-181) | `t3dd_base` | §3.3, §3.13 ; les conversions de couleur, plus tard, à `t3dd_math` (P3c) |
| Signal de pression mémoire des systèmes d'Apple : la fonction de rappel tourne sur un fil de la file globale du système, hors de l'ordonnanceur et de toute image ; une mise à jour atomique, rien d'autre (amendement 47, DEC-311) | `t3dd_apple_pressure_signal` (crate-frontière, couche 0) | amendement 47 |
| Disposition d'un signal sous les systèmes de la famille Unix : savoir, avant d'y poser un gestionnaire, si le lanceur l'ignore ; un seul appel `sigaction` sans action neuve (amendement 53, point 12) | `t3dd_unix_signal_disposition` (crate-frontière, couche 0) | amendement 53 |
| Fil « périphérique » : un thread dédié qui attend un appareil (carte de capture, paquet du réseau, horloge extérieure) sans occuper de worker (seconde passe, DEC-181) | `t3dd_tasks` | `ordonnanceur.md` §3.23 ; la règle : §3.13 |
| Dessin de débogage : formes et textes écrits comme des données dans des tampons par pas, compilés à vide quand le module `debug` est absent (seconde passe, DEC-144) | `t3dd_debug_draw` (couche 1, nom réservé) | §3.15 ; la crate naît avec son premier dessin (P3b), pas en P1 |
| Fournisseur de versions : git appelé par son programme, derrière une interface qui admettra d'autres outils (seconde passe, DEC-145) | `t3dd_project` (outil) | §3.15 |

Un besoin commun qui apparaît plus tard s'ajoute à cette table par un amendement de ce
design ; il ne naît pas dans une crate de rendu ou de jeu.

### 3.9 Ce que ce design fournit aux six autres designs de P1, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| `ordonnanceur.md` | `CacheAligned<T>` ; le **contrat des arènes de tâche** (§6.1 : niveau (a) honoré, niveau (b) non offert) ; la page et la ligne de cache lues une fois (`read_machine_memory_facts`) ; `BoundedQueue<T>`, `SpscRing<T>` ; l'inscription de chaque worker et thread dédié au journal (§3.5) ; le contrat des **tâches de service** hors du graphe de frame (vidage du journal, lecture de la pression, relecture de la topologie ; le vidage des caches, lui, est le nœud S5 du lot de service, §3.7) et le signal de vidage des arènes (§6.4) ; les étapes `prepare` en parallèle et le lot de service où passent `install`, `trim`, `settings_changed`, `stop` (§3.7) ; la sonde d'allocation par tâche du mode diagnostic de C-2 (§12) | workers, vol de travail, classes de qualité de service, cœurs efficacité, crate-frontière éventuelle des appels au système |
| `ecs.md` | `RawHandle`, `define_handle!`, `Pool<T>` par blocs et sa règle de génération ; l'arène de tâche pour les données de travail d'un système ; `FastMap` ; `WorldPosition` (f64) et les maths ; l'étiquette mémoire par module | disposition des entités, format de l'identifiant d'entité pour la réplication (D12), détection de changement ; un module éteint n'a aucun système (DEC-101) ; `World::trim`, nœud de S5, pour ses magasins ; son journal de structure, borné par une règle qui lit `memory.allowed_bytes` (§6.3) |
| `frame.md` | `Nanos`, `NanoDuration`, `FrameIndex`, `TickIndex`, `MonotonicClock`, `UtcTime` ; `FrameBuffer<T>` pour ce qui traverse les étages ou attend la frontière ; le **point de service** à la frontière de frame, où le lot de service passe l'allumage d'un module (nœud S3) et le vidage des caches (nœud S5), et où le vidage du journal est posté à part, en tâche de service à charge fixe hors du lot (§3.7) | anneau des frames en vol (profondeur réglable), pas fixe, interpolation, pause |
| `commandes.md` | `ErrorCode` et `EngineError` à son enveloppe ; `RawHandle` et sa forme textuelle ; `IdSource` ; `UtcTime` ; le journal du moteur et ses commandes `journal.*` (§3.5, §9) ; `SequencedRing` pour ses anneaux d'événements et son journal de session ; `BoundedQueue` pour ses files ; l'annuaire, l'état et l'historique des modules (§3.6) ; l'étape `declare` ; `ContentHash` pour l'empreinte du catalogue | forme de la déclaration, transports, schémas, codes généraux ; « module absent » et « module éteint » comme réponses (DEC-101) ; le module `link` |
| `reglages.md` | la table des réglages de ce design (§9) ; l'étape `declare` qui inscrit les réglages d'un module ; les faits du socle, dont les quatre dossiers de l'utilisateur (`os.user_*_dir`, §3.7) | registre, portées, profils ; un réglage d'un module absent n'existe pas, celui d'un module éteint se lit et dit qu'il est éteint |
| `scene.md` | `StableId` et `IdSource` (la source des objets d'un document vit chez lui) ; `ContentHash`, `NameId` ; l'**annuaire des modules** (§3.6) pour nommer un module manquant | format, versions, migration ; état restaurable de la source d'identifiants ; ce qui est gardé tel quel d'un composant dont le module est absent (rien n'est perdu en silence) |

**Depuis la seconde passe** (DEC-181), tous reçoivent aussi d'ici `Rate`, `RationalTime`,
`Timecode`, `WallTime`, `ColorSpace` et `PhotometricUnit` (§3.3, §3.13) : `frame.md` pour la
cadence des pistes et des sorties, l'horloge image par image et les horloges extérieures ;
`reglages.md` pour ses types de réglage rationnel et d'espace colorimétrique ; `ecs.md` pour la
réflexion (unités de lumière, espace d'une couleur) ; `scene.md` pour le temps des courbes et
des pistes ; `commandes.md` pour les commandes datées sur le temps d'une séquence ;
`ordonnanceur.md` porte le fil « périphérique » (§3.8). Aucun ne redéfinit ces types.

Conventions communes que ces designs suivent sans les redéfinir : temps en entiers de
nanosecondes ; alignement des données partagées par `CacheAligned` ; aucune donnée de
frame hors d'une arène de tâche ou d'un `FrameBuffer` ; aucune `HashMap` de la bibliothèque standard
dans le moteur (`FastMap`) ; une étiquette mémoire par module au moins.

### 3.10 Un moteur qui aide l'auteur (décidé : DEC-108)

Lecture de « on doit être intelligent » (DEC-101) par l'agent qui conduit le chantier,
**confirmée par le mainteneur** (DEC-108, question 2 du §13) : le moteur conseille dans les
deux sens, retirer un module qui ne sert pas et ajouter celui qui manque. Les conseils se
lisent par `project.module.suggest` et dans la fenêtre des modules de l'éditeur (DEC-110) :

- **Un module pris qui ne sert à rien.** `project.module.suggest` croise ce que chaque
  module déclare fournir (`provides` : types de composants, sortes d'assets, familles de
  réglages) avec le contenu du projet : `t3dd_project` lit chaque fichier de scène et en passe
  les **octets** à `t3dd_scene::scan_types(file: &[u8]) -> Result<TypesUsed, SceneError>`
  (`scene.md` `35b7bf8` : une entrée-sortie reste chez celui qui l'ordonne), qui ne lit que
  les en-têtes de blocs, sans décoder les valeurs ; l'outil `t3dd` lie cette fonction par `t3dd_project` et, si une
  session tourne, avec ses compteurs (systèmes qui n'ont jamais travaillé). Il répond par
  une liste : module, raison, gain attendu (taille mesurée en P7). Il signale aussi une
  dépendance de module ajoutée à la main sans liste régénérée (§3.6).
- **Un module qui manque.** L'**annuaire des modules** (§3.6) est dans tout exécutable et
  dans les outils. Quand une scène nomme un type qu'aucun module présent ne fournit, le
  chargement le garde tel quel (`scene.md`), émet `scene.module_missing` avec le nom du
  module qui le fournit, et `project.module.suggest` le liste.
- **Un module pris par défaut qui manque au projet** (§3.2) : par exemple un module arrivé
  après la création du projet, comme la lumière indirecte en P10. `project.module.suggest`
  le liste à part, à titre d'information, sans le compter comme un manque.

