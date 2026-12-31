# Banc — gpu-plan

Banc du moteur, pas un banc préparatoire : il mesure le code de `crates/t3dd_gpu`, le plan
d'une image (`ImageWork::plan`, `crates/t3dd_gpu/src/encode.rs`), les appels de ses parts et sa
soumission (`submit_image`, `crates/t3dd_gpu/src/submit.rs`), là où l'ancien texte `034-l-audit-du-code-encodage-historique-des-heures` (archive) de
`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` place ses lignes 7 et 8 :

- **ligne 7** (« gpu O1 : le plan ne reprend plus un tour que la soumission a vidé en
  entier ») : la boucle de rejet du plan, qui récrit chaque case du tour d'avant alors que la
  soumission (`fill_lists`) les a déjà toutes prises ; en retour, `fill_lists` pose un drapeau
  (`round_taken`) dans le nœud de soumission : du travail retiré du plan, mesuré, et du travail
  ajouté à la soumission, que le banc ne peut pas isoler (voir les chemins `*-submit`) ;
- **ligne 8** (« gpu O2 : la forme gardée choisie lue une fois par bande et par image ») : la
  lecture `ImageTape::resubmitted` (`KeptTape::is_chosen`), faite quatre fois par bande gardée
  et par image (les deux passes de `share`, `mark`, et `encode_parts` sur les fils des parts).

L'amendement veut ce banc « écrit et lancé sur `develop` avant toute ligne de code de ces
lignes » (en-tête, ligne 7 (c), ligne 8 (c), ligne 11), « plan d'une image de 64 bandes et
8 parts, avant et après », « au rapport ». La fiche n'ajoute rien à ce qu'il décide ; elle dit
comment le chiffre se prend et se lit.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `docs/regles/05-criteres-chiffres.md` ; la mesure « avant et après » des lignes 7 et 8 de l'ancien texte `034-l-audit-du-code-encodage-historique-des-heures` (archive) de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, lue par la règle du bruit (DEC-103, DEC-130), et DEC-080 (une perte relevée se corrige) |
| **Chantier d'introduction** | P2, avant le code des lignes 7 et 8, que porte le lot `P2-audit-gpu-plan` (ligne 12 bis de l'ordre de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` point (4)) |
| **Commande** | depuis la racine du dépôt, arbre propre : `T3DD_GPU_PLAN_HEAD=<révision> cargo run --locked --manifest-path bench/gpu-plan/Cargo.toml --target-dir target/bench/gpu-plan --` ; le résultat écrit cette commande sans les variables, et les variables à part (`bench_settings`) (voir « Jouer la mesure ») |
| **Sortie** | `bench/resultats/P2/gpu-plan.json` aux réglages par défaut ; un contrôle « A contre A » prend `gpu-plan-control.json`, une variante un autre nom (voir « Réglages ») ; les sorties de chaque lancement dans `bench/resultats/brut/gpu-plan/<date>/launch-<rang>-<bâti>.json`, ignoré par git |
| **Durée** | voir « Durée » |

**Aucun résultat publié.** Le banc est écrit et a passé une seule passe courte d'essai
(`--trial`), qui prouve qu'il tourne et ne mesure rien. Sa série se joue comme le dit « Jouer la
mesure », après sa relecture complète (DEC-078). Ses chiffres ne vaudront que pour la machine de
mesure de ce jour-là : elle n'est pas une machine de référence (DEC-148), et un chiffre d'une
plateforme ne vaut pas pour une autre.

## La question que le banc tranche

Le plan d'une image, les appels de ses parts et sa soumission sont-ils plus rapides, plus lents,
ou dans le bruit, sur la tête que sur sa référence, au p50 et au p99 ? Avant le code des lignes 7 et 8, le
contrôle « A contre A » sur `develop` donne le chiffre d'avant ; après, la mesure de la tête
contre sa référence donne l'écart, que la règle (« La règle qui décide ») lit.

## Ce que le banc mesure

**Le graphe d'une image**, tel que le moteur le joue : le nœud qui encode par bandes
(`NativeEncodeTask`, son plan puis ses parts sur les fils de l'image), puis le nœud qui soumet
(`SubmitTask`), sur un ordonnanceur de la machine lue (`t3dd_tasks`, `t3dd_topology`). Le
programme mesuré joue image après image, depuis son fil attaché : il enregistre les bandes, prend
les cases de l'image (`claim_image_cases`), prête les bandes, lance le graphe, reprend les bandes
et **attend la valeur de l'image sur la file principale**. Chaque image est ainsi soumise en
entier avant la suivante : son tour est pris en entier par la soumission, **le cas ordinaire de
la ligne 7**, celui que son drapeau `round_taken` doit reconnaître.

**Les deux nœuds sont ceux de la crate, enveloppés** : le programme mesuré entoure chacun d'un
nœud à lui qui ne fait que l'appeler (`TimedEncode` et `TimedSubmit`, écrits une fois pour les programmes mesurés de `t3dd_gpu` dans `bench/timed-gpu`, avec la mise en place de la forme et chaque image, `ImageGraph` ; le programme le prend par son chemin), et
lit l'horloge (`Instant`) juste avant et juste après **le plan** (`FrameTask::plan`, qui appelle
`ImageWork::plan`), **chaque appel des parts** (`FrameTask::run`, qui appelle
`ImageWork::encode_parts`) et **la soumission** (`ExclusiveTask::run` de `SubmitTask`, qui
appelle `submit_image`, dont `fill_lists`, où la ligne 7 pose son drapeau). Rien d'autre n'est
chronométré : ni l'enregistrement des bandes, ni la prise des cases, ni l'attente de la valeur.

**Deux formes d'image**, chacune sur un appareil et un ordonnanceur neufs :

| Forme | Bandes | Ce qu'elle porte |
|-------|--------|------------------|
| `plain` | B bandes enregistrées pour l'image, une passe de copie chacune, qui remplit un mot | le chemin de la **ligne 7** seul : aucune bande gardée |
| `kept` | B bandes gardées (`CommandTape::keep`), les mêmes d'une image à l'autre, chacune avec sa part de la table gardée | les **lignes 7 et 8** : le plan lit `resubmitted` trois fois par bande (deux passes de `share`, `mark`), les parts une fois de plus (`encode_parts`) |

**Six chemins**, jugés chacun à part :

| Chemin | Ce qu'il chronomètre | Ce qu'il dit des lignes 7 et 8 |
|--------|----------------------|--------------------------------|
| `plain-plan` | le plan d'une image de B bandes enregistrées | la **ligne 7** : la boucle de rejet retirée (au plus `gpu.pools.max_per_queue` plus les files natives écritures de case, en pratique les P blocs du tour d'avant) contre un échange atomique ; et ce que la ligne 8 ajoute sur une bande non gardée (une écriture `false`) |
| `plain-parts` | les appels des parts de la même image, sommés | rien de la ligne 7 ; de la ligne 8, la lecture d'un booléen au lieu de `resubmitted` sur une bande non gardée : attendu dans le bruit |
| `kept-plan` | le plan d'une image de B bandes gardées | les **lignes 7 et 8 ensemble** : la boucle de rejet, et trois lectures `is_chosen` (`Arc::ptr_eq`, une indexation, une lecture `Relaxed`) de moins par bande, une écriture de plus |
| `kept-parts` | les appels des parts de la même image, sommés | la **ligne 8** côté parts : une lecture `is_chosen` de moins par bande |
| `plain-submit` | la soumission de l'image de B bandes enregistrées, **exécution de la réalisation de référence comprise** | la soumission de la référence exécute sur le processeur toutes les commandes de l'image : ce chemin comprend cette exécution, ne vaut pas pour une carte et **ne peut pas montrer le coût du drapeau** de la ligne 7 (`round_taken`, posé par `fill_lists`, qu'aucun appel public ne chronomètre seul) ; il dit seulement si la soumission entière change au-delà du bruit |
| `kept-submit` | la même chose pour l'image de B bandes gardées | de même ; la ligne 8 n'y change rien |

**Pour séparer les lignes 7 et 8** sur `kept-plan` : `plain-plan` donne la ligne 7 seule (plus
l'écriture `false` de la ligne 8, une par bande) ; et si le lot code chaque ligne dans son propre
commit, deux mesures les séparent tout à fait : la ligne 7 contre son parent, puis la ligne 8
contre la ligne 7 (`T3DD_GPU_PLAN_REFERENCE`, voir « Jouer la mesure »).

**Le grain.** Un lot est **R** images jouées d'affilée ; sa valeur est le temps de leurs plans
(ou de leurs parts, ou de leurs soumissions), sommé, divisé par R : **des nanosecondes par
image**. Chaque plan et chaque soumission est lu seul (une lecture de l'horloge avant, une
après) : la résolution d'une valeur est le pas de l'horloge pour un plan ou une soumission, le pas
fois le nombre d'appels des parts d'une image pour les parts (voir « Protocole »). **Un lot dont une image n'a pas joué comme demandé est refusé** : un plan qui n'a
pas tourné une fois, une soumission qui n'a pas tourné une fois, un plan d'un autre nombre de
blocs que les P parts (une image refusée par le plan, ou partagée autrement), une prise de cases
refusée faute de case libre (`gpu.pool_exhausted` ; toute autre erreur arrête le lancement), une
valeur non soumise ou non atteinte. La première image d'un appareil, jouée avant le premier lot,
est refusée de même, sans numéro de lot (`lot: null`).
La forme s'arrête sur lui, et la règle dit « ne tranche pas ».

### Ce que le banc ne mesure pas

- **Une forme gardée choisie.** Les formes gardées ne se font qu'au point de service du module
  (`serve_kept_forms`, appelée par `memory/serve.rs`), qu'aucun appel public de `t3dd_gpu`
  n'atteint hors du module ; le programme mesuré ne joue pas le module. Ses bandes gardées ont
  leur part de la table et leur forme demandée, jamais faite : le plan les met dans les blocs et
  les parts les encodent, image après image. **Chaque lecture que la ligne 8 retire est les mêmes
  instructions, la forme choisie ou non** (`KeptTape::is_chosen` : la part, `Arc::ptr_eq`,
  l'indexation, la lecture du drapeau `chosen`). **Mais le nombre de lectures change** : une bande
  dont la forme est choisie n'entre dans aucun bloc, et les parts ne la relisent pas
  (`encode_parts`) ; ici, chaque bande gardée est lue trois fois par le plan et une fois par les
  parts. `kept-plan` et `kept-parts` mesurent donc **une borne haute** du gain de la ligne 8 par
  bande : sur une forme choisie, le gain côté parts n'existe pas. Mesurer une forme
  choisie demanderait un appel public qui fasse les formes hors du module, ou un banc qui joue le
  module entier (`t3dd_gpu_module`, son point de service) et enveloppe son nœud d'encodage : un
  amendement de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, pas ce banc.
- **Une image refusée ou une panique entre l'encodage et la soumission** (le cas où la boucle
  de rejet de la ligne 7 jette un lot) : un chemin froid, hors du jeu.
- **Une réalisation d'une carte** (Metal, Vulkan, D3D12) : le plan est le même code au-dessus
  de toutes ; elle change les parts et la soumission, pas le plan. Les parts sont mesurées ici
  sur la réalisation de référence (le processeur) ; leur chiffre ne se transpose pas à une carte.
- La prise des cases, l'enregistrement des bandes, l'attente de la valeur.

## Scène ou charge

Aucune scène : la charge est l'image ci-dessus, entièrement fixée par les réglages (voir
« Réglages ») ; rien n'y est tiré au hasard, aucune graine. Aux défauts, pour chaque lancement
du programme mesuré :

| | Valeur aux défauts |
|---|---|
| appareil | un par forme, neuf : la réalisation de référence (`reference-backend`), son adaptateur simulé (`simulated_adapter`, colonne Vulkan, tous les liens, celui des essais de la crate) ; les réglages déclarés de la crate bâtie (`DeviceOptions::default()`), sauf les deux que dit « Réglages » |
| ordonnanceur | un par forme, neuf, arrêté après elle : P workers de frame, aucun de service, aucune aide du service à la frame, sonde éteinte, le reste aux défauts déclarés de `t3dd_tasks` ; le fil du programme attaché en rôle `Participant` |
| image | B = 64 bandes sur la file principale, une passe de copie chacune, qui remplit un mot (4 octets) d'un tampon de 64 mots |
| parts | P = 8 : le plan voit 8 participants et partage l'image en 8 blocs (le programme refuse le lot sinon) |
| formes | les deux, dans l'ordre `plain`, `kept` |
| lot | R = 16 images |
| lots par forme | 50 d'échauffement, écartés, puis 500 gardés ; avant le premier lot, une image de plus, la première d'un appareil, qui prend ses cases pour une part |
| lancements | 10 de chaque bâti, en alternance (20 en tout), chacun un processus neuf |

Tout cela se reconstruit à l'identique par la commande et ses réglages, écrits dans le résultat
(`bench_settings`, et par chemin `table` et `scheduler_config` des lancements).

## Le cadre commun des deux bâtis

Le même programme mesuré (`timed/`), écrit une fois, **bâti deux fois, où seule la crate
`t3dd_gpu` change** — le cadre commun des bancs à deux bâtis, écrit une fois dans `bench/shared`
(`bench_runner::pair`, `bench/shared/src/pair/`), que `bench/ordonnanceur` emploie aussi ; ce
banc n'y donne que ses données — sa crate, son programme mesuré, son profil épinglé
(`src/copies.rs`) — puis ses chemins, la résolution d'un chemin et ses mots de décision
(`src/rules.rs`) :

1. Le commit du banc est lu (`HEAD` de l'arbre qui lance la commande ; l'arbre doit être propre
   pour une mesure) avec les réglages, puis relu sous le verrou de la machine, avant les
   copies : s'il a changé entre-temps, le banc s'arrête (sortie 1).
2. Dans le dossier de travail (`T3DD_GPU_PLAN_WORK`, hors du dépôt), un dossier de lancement
   marqué ; deux copies y sont faites par `git archive` du commit du banc lu par `tar` : rien
   n'est écrit dans le dépôt, pas même son index.
3. Dans chaque copie, `crates/t3dd_gpu` est retiré puis remis tel qu'au commit de son bâti :
   celui de la tête (`T3DD_GPU_PLAN_HEAD`) dans l'une, celui de la référence dans l'autre.
   Toutes les autres crates, le programme mesuré et son `Cargo.lock`, le manifeste du
   workspace, `.cargo/config.toml` et `rust-toolchain.toml` sont ceux du commit du banc.
4. **La référence** est, par défaut, la base commune de la tête et de `develop`
   (`git merge-base`) ; elle se donne aussi par `T3DD_GPU_PLAN_REFERENCE`.
5. Le programme mesuré n'emploie que l'interface publique de `t3dd_gpu` que les lignes 7 et 8
   ne changent pas (`NativeEncodeTask`, `SubmitTask`, `FrameTask`, l'enregistrement des bandes,
   `KeptTape`) : la même source se bâtit contre les deux crates, sans trait ni option qui
   choisisse un corps. **Si la tête change les dépendances de `t3dd_gpu`**, le bâti `--locked`
   échoue (le `Cargo.lock` du programme mesuré est celui du commit du banc) : le banc s'arrête,
   il ne mesure jamais un autre graphe de crates.
6. Les deux bâtis : même profil, le `game-release` du moteur (celui d'un jeu livré, DEC-204),
   redonné par `--config` (`bench_runner::PINNED_GAME_RELEASE`) pour qu'aucun fichier de
   configuration ne le change ; même
   niveau de CPU, celui de la machine lu sur elle (`bench_runner::machine_cpu`) ; même commande ;
   `--locked`. Chaque programme bâti dit pour quoi il a été compilé (`--describe`) ; un bâti qui
   n'est pas celui demandé (niveau, assertions de débogage, panique qui ne déroule pas) arrête le
   banc.
7. Les deux bâtis sont lancés **en alternance**, l'ordre de chaque paire inversé d'une paire à
   l'autre.
8. Les copies et leurs dossiers de build s'effacent avec le dossier de lancement, quelle que
   soit la fin du lancement (`RunFolder` de `bench/shared`) ; un dossier laissé par un
   lancement interrompu est effacé au lancement suivant (DEC-131).

Le programme mesuré ne dépend que de `t3dd_gpu` (avec `reference-backend`), des crates qu'elle
tire elle-même et qu'il nomme (`t3dd_tasks`, `t3dd_topology`, `t3dd_alloc`, `t3dd_base`,
`t3dd_collections`), de `bench/shared` (son côté commun seul), de `bench/timed-gpu` (le graphe
d'une image enveloppé, commun aux programmes mesurés de `t3dd_gpu` : les copies l'emportent avec
le commit du banc, et il se bâtit contre la `t3dd_gpu` de chaque copie) et de `serde_json`. Le résultat
écrit l'arbre de `crates/t3dd_gpu` de chaque bâti (`t3dd_gpu_tree`) : **si la tête change
ensuite `src/encode.rs` ou `src/submit.rs`, la mesure se rejoue.**

## Protocole

- **Build** : profil `game-release` du moteur (celui d'un jeu livré, qui déroule la pile,
  DEC-204 : le code du plan, des parts et de la soumission qu'un jeu livre, ses pavés de
  nettoyage compris), épinglé (`bench_runner::PINNED_GAME_RELEASE`) ; chaque bâti décrit sa
  stratégie de panique (`--describe`), et un bâti qui n'est pas `unwind` arrête le banc ; niveau de CPU de la machine ; commit du banc
  et commits des deux bâtis écrits dans le résultat ; sans instrumentation (règle de mesure 8,
  DEC-094).
- **Machine** : la machine de mesure **au calme** ; **`uptime` lu d'abord** ; secteur, mode
  d'énergie le plus performant, applications fermées ; **un seul banc à la fois, aucun agent qui
  compile** ; **aucun commit dans l'arbre mesuré** pendant la mesure (DEC-124). La partie
  « machine » de `bench/shared` attend une machine calme et relève les conditions avant et après
  le lancement ; le banc relève en plus les conditions **avant et après chaque lancement** du
  programme mesuré et juge chacun « au repos » par les mêmes limites. **Un lancement pas au repos
  ne tranche rien** : l'issue est 3, et la mesure se rejoue.
- **Échauffement** : `T3DD_GPU_PLAN_WARMUP_LOTS` lots (50 par défaut) joués puis écartés, pour
  chaque forme de chaque lancement, après la première image de l'appareil.
- **Répétitions** : `T3DD_GPU_PLAN_EXECUTIONS` lancements de chaque bâti (10 par défaut), chacun
  de `T3DD_GPU_PLAN_LOTS` lots gardés (500 par défaut) par forme.
- **Statistique** (celle du cadre commun, `bench/shared/src/pair/reading.rs`) : pour chaque bâti et chaque chemin,
  **l'écart interquartile est toujours celui de la grandeur comparée**. **Au p50** : la médiane
  des valeurs de tous ses lots gardés, sur tous ses lancements, et l'écart interquartile de ces
  valeurs. **Au p99** : le p99 **de chaque lancement**, tiré de ses seuls lots gardés, puis **la
  médiane de ces p99 et leur écart interquartile**. Quantiles interpolés entre les deux rangs
  voisins (`bench_runner::quantile`). Le résultat donne aussi le résumé de chaque lancement, le
  minimum et le maximum.
- **Ce qu'il faut pour qu'un p99 se lise** : **au moins 100 lots gardés** par lancement, **au
  moins 4 lancements** de chaque bâti ; en dessous, le banc refuse les réglages au départ
  (sortie 2) ; un essai ne refuse que moins d'un lot ou d'un lancement.
- **Comparer les deux bâtis** : la règle commune du bruit (règle de mesure 9, DEC-103 :
  `noise_gap` de `bench/shared/src/noise.rs`, deux fois le plus grand des deux écarts
  interquartiles), **avec pour pas la résolution de la valeur d'une image** : le pas de l'horloge
  que les lancements ont écrit (`resolution_ns`, `clock_step_ns` de `bench/shared`, lu une fois
  par lancement, hors des lots), **fois les lectures de l'horloge qu'une valeur somme**
  (`readings_per_unit`) : une pour un plan, les appels des parts d'une image pour les parts (8
  aux défauts). La plus grande de ces résolutions sur les lancements est prise, la plus prudente :
  chaque lecture est faite au pas près, et la valeur d'un lot, moyenne de R images, ne se lit pas
  plus finement qu'une image. Aucun seuil relatif (DEC-130).
- **Affichage** : sans objet (aucune fenêtre).

## La règle qui décide, écrite avant la mesure

Chemin par chemin, au p50 et au p99, la tête d'abord, la référence ensuite (la règle de
`bench/ordonnanceur`, point 30 (e) de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, appliquée à cette crate) :

| Issue | Quand | Ce qui suit |
|-------|-------|-------------|
| **3 — le banc ne tranche pas** | un lancement pas au repos, un lot refusé, un chemin sans valeur d'un côté, sa résolution non écrite ; puis la même crate des deux côtés (le contrôle « A contre A », qui ne compare rien) ; puis une mesure sans contrôle passé ; ou, sans perte ailleurs, un écart « sous la résolution de l'horloge » | la mesure se rejoue ; si c'est l'horloge, B relevé : une valeur ne se lit pas plus finement qu'un pas par lecture, quel que soit R, et seule une lecture qui couvre plus de travail (un plan de plus de bandes) rend l'écart plus grand que le pas ; une image de plus de bandes est une variante, qui prend son nom à part (`bands<B>`), comme « N relevé » pour `bench/ordonnanceur` ; si c'est le contrôle, R relevé (plus d'images par lot resserre les valeurs) ; aucune lecture par défaut ; s'il ne tranche toujours pas après une reprise, la question va au conducteur, puis au mainteneur |
| **2 — plus lent au-delà du bruit** | sur un chemin au moins, au p50 ou au p99, la tête plus lente que la référence au-delà du bruit | une perte (DEC-080) : le code des lignes n'est pas gardé tel quel ; l'auteur le relit, et le banc se rejoue ; une perte qui reste va au conducteur |
| **1 — pas plus lent** | aucun chemin plus lent au-delà du bruit, ni au p50 ni au p99 | le code reste ; `decision.head_faster_on` nomme les chemins plus rapides au-delà du bruit (le gain mesuré) ; vide, « aucun gain mesuré sur cette machine » |

**Ce que dit chaque chiffre pour décider des lignes 7 et 8** :

- `plain-plan` plus rapide au-delà du bruit : **la ligne 7 paie dans le plan**, mesuré. Dans le
  bruit : la ligne 7 ne se voit pas dans le plan de cette image (aux défauts, le tour d'avant n'a
  que P = 8 cases) ; le rapport l'écrit « dans le bruit ». Plus lent : une perte (DEC-080), le
  drapeau coûte plus que la boucle qu'il évite.
- `plain-submit` et `kept-submit` : la soumission entière, **exécution de la référence
  comprise** ; ils ne montrent pas le coût du drapeau `round_taken` de la ligne 7, qui s'y noie.
  Dans le bruit : la soumission ne change pas au-delà du bruit, rien de plus. **Plus lent au-delà
  du bruit : une issue 2, comme sur tout autre chemin** (c'est ce que la règle commune écrit) :
  une perte (DEC-080), le code n'est pas gardé tel quel ; aucun gain d'un autre chemin ne la
  compense.
- `kept-plan` plus rapide au-delà du bruit, et plus que `plain-plan` : **la ligne 8 paie** dans
  le plan. Dans le bruit alors que `plain-plan` gagne : le gain de `kept-plan` est celui de la
  ligne 7 seule. Plus lent : une perte, le tableau `tape_chosen` coûte plus que les lectures
  qu'il évite.
- `kept-parts` plus rapide : la ligne 8 paie aussi sur les fils des parts. Dans le bruit : la
  lecture retirée y est noyée dans l'encodage de la bande (attendu : une lecture contre
  l'encodage d'une passe).
- `plain-parts` : un témoin ; attendu dans le bruit. Plus lent au-delà du bruit : une perte
  à lire (la lecture du booléen sur une bande non gardée).

L'issue 3 pour un lancement pas au repos ou un lot refusé passe avant tout : même une perte n'y
est pas lue. Le contrôle et la mesure sans contrôle passé se jugent ensuite, **avant les issues
2 et 1**.

**Le contrôle « A contre A ».** Dans la même séance et **juste avant la mesure**, un lancement
dont la référence est la tête elle-même (`T3DD_GPU_PLAN_REFERENCE` = la tête), aux mêmes
réglages. Il ne compare rien (issue 3 par construction), mais écrit pour chaque chemin, au p50 et
au p99, sa lecture par la règle ci-dessus. **Il passe** quand aucun chemin n'y lit un écart
au-delà du bruit, ni « plus lent » ni « plus rapide » (`decision.control.passed`, sinon
`decision.control.failed_on` nomme les chemins ; un écart « sous la résolution de l'horloge »
est écrit à part, `decision.control.below_the_clock_on`). **S'il ne passe pas**, la règle ne
tient pas sur cette machine ce jour-là : la mesure ne se joue pas. Son résultat prend la partie
`control` dans son nom (`gpu-plan-control.json` aux défauts) : jamais le nom publié.

**Le contrôle sur `develop` est le chiffre d'avant** que l'amendement demande : ses deux bâtis
sont la crate de `develop`, et ses médianes et ses p99 par chemin (`paths[].head`,
`paths[].reference`) sont le plan d'une image de 64 bandes et 8 parts avant les lignes 7 et 8.

**La mesure ne tranche qu'avec un contrôle passé.** Le fichier du contrôle est lu au départ d'une
mesure dont les deux bâtis ont des crates différentes. Il sert la mesure seulement si **toutes
les conditions** d'un contrôle, écrites une fois dans `bench/shared/README.md` (« Les treize
conditions d'un contrôle »), tiennent, ici avec les variables de ce banc : un fichier nommé par
`T3DD_GPU_PLAN_CONTROL`, lu depuis le dossier courant ; un résultat de ce banc (`bench` vaut
`gpu-plan`) ; au même commit du banc ; qui dit « contrôle passé » ; que `bench/shared` n'a pas
rangé en échec (`integrity_problems` vide) ; au repos (`machine_at_rest`) ; qui écrit ses
réglages par variable ; dont la référence est sa tête ; dont tous les autres réglages par
variable valent ceux de la mesure, sauf `T3DD_GPU_PLAN_REFERENCE` et `T3DD_GPU_PLAN_CONTROL`
(la tête comprise : un contrôle d'une autre tête ne sert pas) ; dont les réglages de la partie
« machine » valent ceux de la mesure ; du même jour UTC ; sur la même machine
(`bench_runner::machine_facts`). Le tout comparé sous le masquage de l'enveloppe
(`hide_personal`). Sinon la mesure s'écrit issue 3 et le résultat donne toutes les raisons. **Le
résultat de la mesure garde de son contrôle ce sur quoi sa décision repose** (`decision.control.control`). Un essai
(`--trial`) n'est jamais au repos : il ne sert jamais de contrôle.

## Réglages

Le banc tient la règle n°4 comme le moteur (DEC-254) : chaque paramètre de l'expérience est une
variable de sa commande, avec un défaut et des bornes, et ses sources passent
`dev.hardcoded.check`. Aucun défaut n'est un trait d'une machine (DEC-148) : le nombre de parts
est celui que l'amendement nomme, et le programme mesuré lit les unités de la machine à chaque
lancement, refusant plus de fils occupés (P workers et le fil du programme) qu'elle n'en a.

| Variable | Défaut | Bornes | Rôle |
|----------|--------|--------|------|
| `T3DD_GPU_PLAN_HEAD` | aucun : à donner | un commit du dépôt qui a `crates/t3dd_gpu` | la tête |
| `T3DD_GPU_PLAN_REFERENCE` | la base commune de la tête et de `T3DD_GPU_PLAN_MAINLINE` | idem | la référence ; égale à la tête : un contrôle « A contre A » |
| `T3DD_GPU_PLAN_MAINLINE` | `develop` | une branche | d'où la référence par défaut est lue |
| `T3DD_GPU_PLAN_WORK` | le dossier temporaire du système | hors du dépôt | où se font les copies et leurs builds |
| `T3DD_GPU_PLAN_CONTROL` | aucun | un résultat de contrôle | le contrôle de la séance, lu par une mesure |
| `T3DD_GPU_PLAN_SHAPES` | `plain,kept` | parmi `plain`, `kept` | les formes jouées |
| `T3DD_GPU_PLAN_BANDS` | 64 | 1 au moins ; au plus `gpu.tape.tapes_per_image`, et pour la forme `kept` au plus `gpu.kept.max_tapes` (une bande sans sa part de la table gardée ne lit aucune forme), vérifié à chaque lancement | B, les bandes d'une image |
| `T3DD_GPU_PLAN_PARTS` | 8 | 1 au moins ; divise B (le plan ne partage des bandes égales en autant de blocs que de parts qu'alors) ; au plus les unités que le système donne au processus moins une, vérifié au départ (`available_parallelism`), puis à chaque lancement sur la topologie lue | P, les parts (workers de frame) |
| `T3DD_GPU_PLAN_IMAGES` | 16 | 1 au moins | R, les images d'un lot |
| `T3DD_GPU_PLAN_LOTS` | 500 | 100 au moins en mesure, 1 en essai | les lots gardés par forme et par lancement |
| `T3DD_GPU_PLAN_WARMUP_LOTS` | 50 | 1 au moins en mesure, 0 en essai | les lots d'échauffement |
| `T3DD_GPU_PLAN_EXECUTIONS` | 10 | 4 au moins en mesure, 1 en essai | les lancements de chaque bâti |
| `T3DD_GPU_PLAN_WAIT_LIMIT_MS` | 10 000 | 1 au moins | l'attente la plus longue de la valeur d'une image ; au-delà, le lancement s'arrête |

**Bornes hautes** : `T3DD_GPU_PLAN_IMAGES`, `T3DD_GPU_PLAN_LOTS`, `T3DD_GPU_PLAN_WARMUP_LOTS`,
`T3DD_GPU_PLAN_EXECUTIONS` et `T3DD_GPU_PLAN_WAIT_LIMIT_MS` n'en ont aucune : aucune structure du
banc ne les limite (les sommes sont saturées, l'attente aussi), seule la durée d'un lancement
croît avec eux, et qui la règle l'accepte ; un nombre plus grand qu'un entier de 64 bits est
refusé à la lecture.

Les réglages de la partie « machine » sont ceux de `bench/shared` (`T3DD_BENCH_*`).

**Une variante** (une forme seule, ou B, P, R, les lots, les lots d'échauffement ou les
lancements hors de leur défaut) prend un autre nom que le résultat publié :
`gpu-plan-<formes>-bands<B>-parts<P>-images<R>-lots<n>-warmup<n>-executions<n>.json` pour ce qui
change, puis `-control` pour un contrôle. Les nombres de lots et de lancements ne changent que la
précision des chiffres, pas ce qu'ils mesurent ; une mesure à d'autres nombres ne prend pas pour
autant le nom publié.

**Les réglages du moteur que le banc change** (tous les autres aux défauts déclarés de la crate
bâtie, écrits par chemin dans `table`) :

| Réglage | Valeur du banc | Défaut de `DeviceOptions` | Pourquoi |
|---------|----------------|---------------------------|----------|
| `gpu.pools.image_cases` | P (8) | 1 | le module le dérive des workers qui encodent ; aucun point de service ne tourne ici pour faire les cases qu'une croissance demande, et le plan ne partage jamais une image en plus de parts que de cases prises |
| `gpu.pools.max_per_queue` | relevé au plancher que ces cases demandent, par la vérification de la crate elle-même (`DeviceOptions::image_case_bound`), 128 aux défauts | 110 | le plancher que la crate exige de P cases (sinon l'ouverture est refusée) |
| `task.frame_workers`, `task.service_workers` | P, 0 | dérivés de la machine | les P parts que l'amendement nomme ; aucun service entre deux images |
| la sonde de l'ordonnanceur (`ThrottleConfig::probe`) | éteinte | allumée | elle ne doit pas tourner pendant la mesure (comme dans `bench/ordonnanceur`) |
| `task.service_helps_frame` | éteint | allumé | aucun worker de service ici ; le graphe d'une image ne tourne que sur les P workers de frame et le fil du programme |

Niveau de rendu : sans objet (aucune image affichée).

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| valeur d'un lot, chemin `*-plan` | ns par image | somme des durées des R plans du lot (chacune entre deux `Instant`, autour de `FrameTask::plan` du nœud de la crate), divisée par R |
| valeur d'un lot, chemin `*-parts` | ns par image | somme des durées de tous les appels `FrameTask::run` des parts des R images, divisée par R |
| valeur d'un lot, chemin `*-submit` | ns par image | somme des durées des R soumissions (chacune entre deux `Instant`, autour de `ExclusiveTask::run` du nœud de soumission de la crate), divisée par R |
| p50 d'un chemin et d'un bâti | ns par image | médiane des valeurs de tous les lots gardés, tous lancements ; avec leur écart interquartile |
| p99 d'un chemin et d'un bâti | ns par image | médiane des p99 de chaque lancement ; avec l'écart interquartile de ces p99 |
| seuil du bruit | ns | deux fois le plus grand des deux écarts interquartiles (`T3DD_BENCH_NOISE_IQR_PERMILLE`) |

## Format du résultat

L'enveloppe de `bench/shared` (machine, système, commit, commande, date, réglages, conditions
avant et après, repos), et dans `result` : `decision` (`issue`, `words`, `control`,
`head_faster_on`) ; `paths[]` (par chemin : `units_per_lot`, `resolution_ns`,
`readings_per_unit`, `head`, `reference` avec leurs résumés,
`p99_of_each_execution_ns` et `p99_of_the_executions`, puis `p50`, `p99` et leurs lectures, ou
`not_read_because`) ; `noise_rule` ; `clock_step_ns` ; `bench_commit` ; `copies` ; `toolchain` ;
`cpu_level` ; `build` (la ligne qui rebâtit) ; `profile` ; `compiled` ; `launch_order` (ces sept
champs écrits par le cadre commun) ; `pinned_profile` ; `launches[]` (par lancement : son rang,
son bâti, son repos, et par chemin le résumé, le refus, `table`, `scheduler_config`, `participants_seen`, `readings_per_unit`) ;
`designed_not_measured_here`.

## Seuils

Aucun seuil absolu : la règle du bruit décide (DEC-103, DEC-130).

## Conçu, non mesurable ici (DEC-142, DEC-148)

- **Une forme gardée choisie** : voir « Ce que le banc ne mesure pas ».
- **Les parts sur une réalisation d'une carte** : le banc ne joue que la réalisation de
  référence.

Le résultat les écrit dans `designed_not_measured_here`.

## Jouer la mesure

Depuis la racine d'un arbre propre au commit du banc, la machine au calme, `uptime` lu d'abord.

**Avant le code des lignes 7 et 8 : le chiffre d'avant, sur `develop`.** Le contrôle « A
contre A » de `develop` (la tête et sa référence par défaut, leur base commune, sont le même
commit) :

```
uptime
T3DD_GPU_PLAN_HEAD=develop \
  cargo run --locked --manifest-path bench/gpu-plan/Cargo.toml --target-dir target/bench/gpu-plan --
```

Son résultat, `bench/resultats/P2/gpu-plan-control.json`, est le chiffre d'avant (au rapport) ;
s'il ne passe pas (`decision.control.passed` faux), la règle ne tient pas sur la machine ce
jour-là, et il se rejoue au calme.

**Après le code des lignes 7 et 8**, sur la tête du lot `P2-audit-gpu-plan` (ligne 12 bis de
l'ordre de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` point (4)), **avant sa fusion**
(fusionné, la base commune serait la tête elle-même), **dans la même séance, le contrôle d'abord,
puis la mesure** :

```
uptime
# 1. Le contrôle « A contre A » : la tête contre elle-même, aux réglages de la mesure.
T3DD_GPU_PLAN_HEAD=lot/P2-audit-gpu-plan \
T3DD_GPU_PLAN_REFERENCE=lot/P2-audit-gpu-plan \
  cargo run --locked --manifest-path bench/gpu-plan/Cargo.toml --target-dir target/bench/gpu-plan -- \
  --output "bench/resultats/brut/gpu-plan/controle-$(date -u +%Y-%m-%d).json"
# 2. La mesure, seulement si le contrôle a passé (decision.control.passed : true).
T3DD_GPU_PLAN_HEAD=lot/P2-audit-gpu-plan \
T3DD_GPU_PLAN_CONTROL="bench/resultats/brut/gpu-plan/controle-$(date -u +%Y-%m-%d).json" \
  cargo run --locked --manifest-path bench/gpu-plan/Cargo.toml --target-dir target/bench/gpu-plan --
```

**La référence de la mesure** est celle par défaut : la base commune du lot et de `develop`. Le
lot `P2-audit-gpu-plan` ne porte que les lignes 7 et 8 (les autres lignes de l'ancien texte `034-l-audit-du-code-encodage-historique-des-heures` (archive) sont
déjà dans `develop`, par `P2-audit-gpu` et `P2-audit-metal`) : seules elles séparent les deux
bâtis. **Pour séparer les deux lignes, seulement si chacune a son propre commit** : une mesure de
la ligne 7 contre son parent (`T3DD_GPU_PLAN_HEAD` le commit de la ligne 7,
`T3DD_GPU_PLAN_REFERENCE` son parent), puis une de la ligne 8 contre la ligne 7, chacune avec son
contrôle (la tête de chacune contre elle-même) ; sinon, `plain-plan` (la ligne 7 seule, plus
l'écriture `false` de la ligne 8 par bande) et `kept-plan` (les deux) les séparent en partie.

Le contrôle s'écrit dans `bench/resultats/brut/` (ignoré par git) : un fichier neuf ailleurs
dans le dépôt laisserait l'arbre modifié, et `bench/shared` refuserait la mesure. **Le jour
d'une séance est le jour UTC** : le contrôle et la mesure doivent partir le même jour UTC. **Un
contrôle à rejouer le même jour** : effacer d'abord son fichier ; `bench/shared` n'écrit jamais
sur un résultat qui existe. Le résultat versé, effacer `bench/resultats/brut/gpu-plan/` et
`target/bench/gpu-plan/` (DEC-131) ; les copies et leurs builds sont déjà effacés.

## Durée

**À mesurer** : aucun chiffre n'en est publié. Estimée à partir des seuls réglages : deux builds
en LTO entière, la pause de `bench/shared` (`T3DD_BENCH_COOLDOWN_SECONDS`, 60 s par défaut),
l'attente d'une machine calme (`T3DD_BENCH_WAIT_LIMIT_SECONDS`, au plus 10 min par défaut), puis
2 × E lancements (E = 10), chacun jouant, pour chacune des deux formes, 1 + (50 + 500) × R
images (R = 16 : 8 801 images), plus l'ouverture de deux appareils et de deux ordonnanceurs et la
lecture des conditions de la machine autour de chaque lancement. La durée d'une image sur la
réalisation de référence, et celle des builds, se liront dans le résultat de la première série
(les heures de l'enveloppe) ; une séance après le code joue la commande deux fois (le contrôle,
puis la mesure).

## Pièges connus

- **Un lancement dans un arbre modifié** : en mesure, `bench/shared` refuse ; en essai, les
  copies prennent le **commit** du banc, pas les fichiers modifiés de l'arbre.
- **Une tête qui change les dépendances de `t3dd_gpu`** : le bâti `--locked` échoue (voir le
  cadre, point 5).
- **Le système qui coupe un plan** (une interruption, un autre programme) : il allonge ce lot,
  que le p99 voit ; c'est pourquoi la machine doit être au calme et chaque lancement jugé au
  repos.
- **Les fils de la réalisation de référence et des parts** : le plan tourne pendant que les
  autres workers attendent leurs blocs ; une machine chargée les fait attendre plus et brouille
  les parts plus que le plan.
- **La dérive thermique** : l'alternance, l'ordre inversé de paire en paire, et la pression
  thermique relevée autour de chaque lancement.
- **La référence après la fusion de la tête** : voir « Jouer la mesure ».

## Essai à blanc

`--trial` prouve que le banc tourne ; ce n'est pas une mesure. Il accepte un arbre modifié et un
compilateur en cours, abaisse les nombres minimaux (1 lot, 0 lot d'échauffement, 1 lancement par
bâti : sous 100 lots et 4 lancements, ses p99 ne se lisent pas, et il ne tranche rien), et n'est
jamais au repos : son issue est 3, et un contrôle joué en essai ne passe jamais.
