# Banc — prep-memoire

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` le 2026-11-17
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Banc 2 »). Il mesure ce que coûtent le Rust
sûr et les bibliothèques éprouvées sous `t3dd_alloc`, `t3dd_base`, `t3dd_collections` et
`t3dd_journal` ; il ne contient aucune logique du moteur et n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-A1 à Q-A4, Q-B1 à Q-B3, Q-C1, Q-C2, Q-D1, Q-D2, Q-E1, Q-E2, Q-F1, Q-G1 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`[à mesurer : banc préparatoire prep-memoire]`) ; avec les deux compléments (DEC-129), Q-A2 au calme et Q-A3 bis |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire --` (la première mesure, entière) ; les deux compléments : `T3DD_PREP_MEMOIRE_COMPLEMENTS=q-a2,q-a3-bis cargo run --locked --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire --` (voir « Les deux compléments ») ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-memoire.json` ; les compléments, `bench/resultats/P1/prep-memoire-suite.json` (`--output` pour un autre fichier ; aucun résultat n'en écrase un autre) ; sorties brutes (logs des builds, paramètres et JSON de chaque lancement, tous les échantillons) dans `bench/resultats/brut/prep-memoire/<date>/`, ignoré par git |
| **Durée** | la première mesure, mesurée : **2 087 s de mesure** (34 min 47 s, `seconds.run` de `bench/resultats/P1/prep-memoire.json`) et 256 s de builds, de pause et d'attente (4 min 16 s, `seconds.build_cooldown_and_wait`), sous l'estimation de 50 à 65 min de mesure (voir « Durée ») ; les compléments, estimés, pas mesurés : environ 2 min de builds, 1 min de pause, l'attente, puis **20 à 30 min de mesure** |

**Résultats.** La première mesure est faite (2026-11-18, commit `4979a19`, machine pas au
repos : `bench/resultats/P1/prep-memoire.json`, lue au §12 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Les deux
compléments ne sont **pas encore mesurés** : aucun chiffre n'en est publié avant la mesure
réelle, lancée après la relecture complète de leur code (DEC-078), sur une machine au repos.

**Corrigé depuis la première mesure** (audit des bancs du 2026-11-17, dont la correction a été
décidée le 2026-11-18 ; constats ME-1 à ME-6 et ME-8, numéros de cet audit, dont le document
n'est pas versionné : chacun est décrit à sa place plus bas).

**Ce qui est à remesurer**, la seule liste qui vaut (les parties plus bas y renvoient) : les
parties B, C, F et G du build `mimalloc3`, entières.

- **Biaisés** : G entière (ME-1 : des producteurs partageaient une ligne de cache ; ME-5 : Q-G1
  lisait un coût qui mêlait les refus aux écritures) ; B à 4 et 8 threads (ME-2 : des en-têtes de
  `Vec` des témoins partageaient une ligne ; l'alignement vaut maintenant pour toutes les
  candidates) ; la lecture par handle valide de C (`get_valid_random`, Q-C1 et Q-C2) et la
  recherche réussie de F (`lookup_hit`, Q-F1) (ME-6).
- **Remesurés avec eux sans être biaisés** : B à 1 thread (un seul thread ne partage aucune
  ligne), les autres opérations de C et de F. Ils tournent dans le même lancement (`parts`), et B,
  C et F se lisent ainsi chacune dans un seul résultat.
- **Pas à remesurer** : A1 à A6, D1, D2, E et les comptes de B des builds de comptage (A5 tournait
  aux défauts, que ME-3 ne change pas ; ME-4 ne change que la lecture de A6) ; les résolutions
  publiées (ME-8) étaient 1,6 % trop fines, sans qu'aucune comparaison de la première mesure n'en
  change (aucune médiane entre l'ancienne et la nouvelle résolution).

**La remesure partielle**, depuis la racine, sur un commit, l'arbre propre (les autres réglages à
leurs défauts, ceux de la première mesure) :

```
T3DD_PREP_MEMOIRE_VARIANTS=mimalloc3 T3DD_PREP_MEMOIRE_PARTS=B,C,F,G \
  cargo run --locked --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- \
  --output bench/resultats/P1/prep-memoire-remesure.json
```

(`--output` donne le nom que cette fiche cite ; sans lui, le résultat se nomme d'après ses builds et
ses parties, jamais `prep-memoire.json`.) Une fois
versée, `bench/resultats/P1/prep-memoire.json` reste dans `bench/resultats/` : il est la seule
source de A1 à A6 (sauf A6 de `count-cap`, dans `prep-memoire-a6.json` une fois versé), D, E et des
comptes de B ; ses cas B, C, F et G du build `mimalloc3` sont remplacés par ceux de
`prep-memoire-remesure.json` et ne se lisent plus. Il sort de `bench/resultats/` (git en garde
l'histoire, DEC-131) quand une mesure entière le remplace.

**À mesurer aussi, en petit** : A6 du build `count-cap`, qui publie ce que le démarrage de Rust
alloue avant `main` (`bytes_allocated_before_main`). Aucun résultat publié ne le contient encore,
et la remesure de B, C, F et G n'en produit pas ; la lecture de la partie A selon laquelle
jemalloc et snmalloc s'initialisent avant `main` attend ce chiffre. Depuis la racine, sur un
commit, l'arbre propre :

```
T3DD_PREP_MEMOIRE_VARIANTS=count-cap T3DD_PREP_MEMOIRE_PARTS=A6 \
  cargo run --locked --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- \
  --output bench/resultats/P1/prep-memoire-a6.json
```

La commande accepte ce cas (un test le tient) : elle ne construit que `count-cap` et ne lance que
ses processus neufs de A6 (`T3DD_PREP_MEMOIRE_A5_PROCESSES`, 10 par défaut).

## Ce que le banc mesure

Sept parties, celles de la demande :

| Partie | Ce qui se mesure | Questions |
|--------|------------------|-----------|
| A | cinq allocateurs globaux (système, mimalloc 3, mimalloc 2, snmalloc, jemalloc) sous six charges | Q-A1 à Q-A4 |
| B | les arènes de tâche (`bumpalo`, `bumpalo-herd`, `bump-scope`, `blink-alloc`) face au tas et à un tampon qui garde sa capacité | Q-B1 à Q-B3 |
| C | les pools à handles générationnels (`slotmap`, `slab`, `thunderdome`) face à deux témoins en Rust sûr, à plat et par blocs | Q-C1, Q-C2 |
| D | l'horloge (`std` face à `quanta`) ; une lecture de la pression mémoire par `sysctl` | Q-D1, Q-D2 |
| E | trois allocateurs de comptage (`cap`, `stats_alloc`, `allocation-counter`) : surcoût et exactitude | Q-E1, Q-E2 |
| F | trois tables de hachage | Q-F1 |
| G | un anneau `rtrb` par écrivain face à une `ArrayQueue` partagée, pour le journal | Q-G1 |

Il ne mesure pas : du code du moteur (aucun n'existe), une autre machine que la machine de
référence, Linux ni Windows (la demande les écarte), le temps de compilation des
candidates, ni l'allocateur du système réglé autrement que par défaut.

### Candidates

Versions de la demande, épinglées (`=`) dans `kernels/Cargo.toml` et figées par
`kernels/Cargo.lock` ; licences contrôlées par `cargo deny` avec le `deny.toml` de la racine,
toutes features comprises (licences, interdits et sources : ok). `cargo deny` lit la
licence que déclare chaque crate, pas celle du code C qu'elle embarque et compile. Celle-ci,
relue pour ce banc, est dans la liste blanche : MIT pour mimalloc 2 et 3 et BSD-2-Clause
pour jemalloc (fichiers de licence de la copie embarquée) ; MIT pour snmalloc, dont la
crate est publiée depuis le dépôt même de la bibliothèque (sa copie embarquée n'a pas de
fichier de licence). Les versions et licences résolues sont écrites dans
le résultat (`result.resolved_versions`).

| Partie | Candidate | Version | Options |
|--------|-----------|---------|---------|
| A | allocateur du système (macOS) | — | aucune ; la table des zones `malloc` du processus est relevée par `vmmap --summary` (voir « Ce que le système donne ») |
| A | `mimalloc` (mimalloc 3.3.2 embarquée) | 0.1.52 | `default-features = false`, `extended` (déclare seulement `version` et `stats_json` côté Rust : la bibliothèque C se construit à l'identique) |
| A | `mimalloc` version 2 (2.3.2 embarquée) | 0.1.52 | `v2`, `extended` (pour `version`) |
| A | `snmalloc-rs` (référence) | 0.7.6 | défaut (construit par `cmake`) |
| A | `tikv-jemallocator` (référence) | 0.7.0 | défaut |
| A2, G | `crossbeam-queue` | 0.3.14 | défaut |
| B | `bumpalo` | 3.20.4 | `collections` |
| B | `bumpalo-herd` | 0.1.3 | défaut |
| B | `bump-scope` | 2.4.1 | défaut ; mesurée deux fois : `Bump` possédée par le thread (`bump-scope`) et `BumpPool` partagée (`bump-scope-pool`) |
| B | `blink-alloc` | 0.4.0 | `sync` : `SyncBlinkAlloc` partagée, une `LocalBlinkAlloc` par thread et par frame, sous un `Blink` |
| C | `slotmap` | 1.1.1 | défaut ; `SlotMap` (`slotmap`) et `DenseSlotMap` (`slotmap-dense`) |
| C | `slab` | 0.4.12 | défaut |
| C | `thunderdome` | 0.6.1 | défaut |
| D | `quanta` | 0.13.0 | `default-features = false` |
| D | `sysctl` | 0.7.1 | défaut |
| E | `cap` | 0.1.2 | `stats`, autour de mimalloc 3 |
| E | `stats_alloc` | 0.1.10 | `INSTRUMENTED_SYSTEM` (autour de l'allocateur du système) |
| E | `allocation-counter` | 0.8.1 | défaut (déclare lui-même l'allocateur global, autour de celui du système) |
| F | `hashbrown` | 0.17.1 | défaut (`foldhash`) |
| F | `rustc-hash` | 2.1.3 | défaut (`FxBuildHasher`, sous `hashbrown`) |
| G | `rtrb` | 0.4.1 | défaut |
| relevés | `libproc` | 0.15.0 | défaut ; `pidrusage` (empreinte `phys_footprint`, pic de l'empreinte), `pidinfo` (nombre de threads). Son build passe par `bindgen`, qui demande `libclang` (présent avec les outils de Xcode) |
| relevés | `memory-stats` | 1.2.0 | défaut ; mémoire résidente (`resident_size`) |

Témoins écrits par le banc (boucles de référence, aucune logique du moteur) : les deux
pools de la partie C (`kernels/src/pools.rs`, voir « Ce qui manque, ou diffère de la
demande »), le tas (`heap-box`) et la capacité gardée (`kept-capacity`) de la partie B.

## Charge, partie par partie

Toutes les valeurs de comportement sont des réglages (voir « Réglages ») ; les nombres
ci-dessous sont leurs défauts. « Sur tous les lancements » : la valeur est répartie entre
les `T3DD_PREP_MEMOIRE_RUNS` lancements d'un build.

### Partie A — allocateur global

Chaque allocateur est un **build à part** (l'allocateur global se choisit à la
compilation, par une feature de `kernels/Cargo.toml`). A1 à A4 tournent à 1, 4, 8 et
12 threads : indépendants en A1 et A2 ; en A3 et A4, **synchronisés à chaque cycle** par le
relevé de l'empreinte au plein (voir A3).

| # | Charge | Échantillon |
|---|--------|-------------|
| A1 | par thread, des lots de 1 000 allocations (`T3DD_PREP_MEMOIRE_A1_BATCH`, une liste : le paramètre `batch` du cas, première mesure comprise ; une première mesure relancée n'a donc plus les identifiants A1 de `prep-memoire.json`, qui n'avaient pas `batch`) de 16, 64, 256 ou 1 024 octets (chacune touchée par une écriture), puis leur libération en ordre inverse (`reverse`) ou dans l'ordre (`same`) | lots répétés pendant au moins 10 ms ; ns par paire allocation + libération |
| A2 | 1 et 4 paires producteur → consommateur : le producteur alloue (mêmes tailles que A1), passe le bloc par une `ArrayQueue` bornée (1 024 places) **à lui**, le consommateur le libère ; 2 et 8 threads | temps du consommateur pour recevoir et libérer 10 000 blocs, ÷ 10 000 ; 3 échantillons d'échauffement écartés |
| A3 | par thread, un `Vec<u8>` qui croît par ajouts de 4 Kio jusqu'à 256 Kio, 4 Mio et 64 Mio, puis est libéré ; et une allocation par cycle, de 120 puis de 136 Kio en alternance, chacune remplie (autour du seuil de 128 Kio, `MEM-F11`) ; 1 000 cycles par thread sur tous les lancements, 3 cycles d'échauffement par tour | un cycle d'un thread, en µs ; quand tous les tampons d'un cycle sont pleins, le thread 0 relève l'empreinte entre deux barrières qu'aucun temps ne compte (les threads s'attendent donc à chaque cycle : ils ne sont pas indépendants) ; cette empreinte au plein s'écrit comme une croissance sur le relevé que fait le thread 0 au cycle 0 du tour, avant l'échauffement, entre deux barrières aussi, une fois les threads et leur tampon d'ajout (`A3_PUSH_BYTES` octets) faits et avant tout tampon de cycle : en A3, ce que le cycle plein ajoute à l'empreinte d'avant le premier cycle, mémoire que l'allocateur garde de l'échauffement comprise (il peut aussi y reprendre ce qu'il garde des cas lancés avant dans le même processus, voir « Pièges connus ») ; en A4, la capacité que les threads gardent, plein compris ; l'empreinte et la mémoire résidente après chaque tour, comme des croissances sur le relevé d'avant le tour |
| A4 | A3 en gardant la capacité (`clear()`) : le témoin « rien ne se rend » | idem |
| A5 | dans un processus neuf : allouer 1 Gio en blocs de 64 Kio, chacun rempli, tout libérer, puis relever l'empreinte (`phys_footprint`, par `libproc`) et la mémoire résidente (`memory-stats`) à 0, 10, 100 ms, 1 s, 1,5 s et 5 s après la libération, et la mémoire que macOS y tient pour reprenable
(`Reclaimable`, avec `Dirty` et `(Swapped)`, par `/usr/bin/footprint`, voir « Q-A4 ») avant
l'allocation et au dernier instant, une fois faits ses autres relevés ; en deux modes : `idle` (le processus dort entre les relevés) et `active` (il alloue et libère un bloc de 64 octets toutes les 1 ms, comme un programme qui tourne) ; 10 processus par mode et par allocateur, sur tous les lancements (au moins 10 pour une mesure). Le complément 2 ajoute deux modes à mimalloc 3, `purge-zero` et `nudge` (voir « Les deux compléments ») | Mio rendus et part rendue, par grandeur et par instant |
| A6 | au tout début de `main`, avant de lire les paramètres : l'empreinte et la mémoire résidente, le temps de la première allocation de 16 octets puis de celle de 1 Mio (l'allocation et une écriture, sans remplir ses pages) ; l'empreinte et la mémoire résidente après elles ; le temps du lancement du processus à l'entrée de `main` ; relevé dans chaque processus de A5 (ou dans des processus à lui, `T3DD_PREP_MEMOIRE_PARTS=A6` seul) ; son cas a pour identifiant `A6/<allocateur>/<paramètres>`, le nom de l'allocateur étant celui que A5 donne aussi à ses cas ; dans un processus de A5, ses paramètres portent en plus le mode de A5 (`mode`), pour que chaque mode se lise à part (`purge-zero` compris) ; rangés ainsi par mode, les cas A6 relevés dans un processus de A5 n'ont plus les identifiants de ceux de `prep-memoire.json`, et ceux d'un processus A6 seul (les lancements étiquetés `a6-{i}`) gardent les leurs | µs, Mio |

A1 à A4 tournent, pour les cinq allocateurs, dans **le même lancement** (`allocators`) ; A1
tourne en plus, à 1 et 8 threads, dans un lancement à part (`counting-a1`), le même pour le
système, mimalloc 3 et les trois compteurs de la partie E : Q-E compare ces lancements-là. Le
paramètre `set` des cas de A (`allocators` ou `counting`) les distingue.

A6 et l'initialisation de l'allocateur (corrigé après le constat ME-4 de l'audit du 2026-11-17) :
mimalloc (2 et 3) s'initialise dans un constructeur qui tourne avant `main` ; jemalloc et snmalloc
s'initialisent à leur premier appel, et ce premier appel vient du démarrage de Rust, **avant
`main`**. Le banc le relève lui-même : dans le build `count-cap` (`cap` autour de mimalloc 3, qui
compte les octets de tout le processus dès sa première allocation), A6 tourne dans des processus
neufs à lui, et la première chose que fait `main` est de lire le compteur ; A6 publie les octets
déjà alloués (`bytes_allocated_before_main`) et ceux encore vivants (`bytes_live_at_main`) à la
première ligne de `main`. Une valeur non nulle dit que le démarrage de Rust a appelé l'allocateur
avant `main` ; les builds qui ne comptent pas ne publient pas ces deux grandeurs. **Cette lecture
attend son chiffre** (« À mesurer aussi, en petit », en tête de la fiche). Si la valeur est non
nulle, comme la lecture l'attend, les deux initialisations tombent dans `start_to_main_us` (du
lancement du processus, lu par `proc_pidinfo` à la microseconde, à l'entrée de `main`, par l'horloge
du système), aucune dans `first_small_allocation_us` (qui ne compte que la première allocation que
fait `main`, sur un allocateur déjà prêt). Si la mesure la trouvait nulle, elles tomberaient dans
`first_small_allocation_us`, et ce paragraphe serait à reprendre. Les deux temps se lisent
ensemble.

La mémoire libérée de A5 est celle que ses blocs entiers ont allouée (constat ME-3 de l'audit du
2026-11-17) : `T3DD_PREP_MEMOIRE_A5_BYTES` ÷ `T3DD_PREP_MEMOIRE_A5_BLOCK_BYTES` blocs, arrondi vers
le bas, fois le bloc. C'est à elle, et non à `A5_BYTES`, que se rapportent le seuil « sans objet »
de Q-A4 (10 % de la mémoire libérée), dans le programme comme dans la commande. Chaque processus de
A5 écrit ce qu'il a alloué dans ses notes (`allocated_bytes`, `blocks`), et la commande le relit là,
sans le recalculer : `result.q_a4.rows[].freed_mib`, et la règle de Q-A3 bis qui reprend ces
lignes ; quand aucun processus ne l'écrit, ou pas pareil, la règle est « not applied ».
Choix du banc : rapporter à la mémoire réellement allouée plutôt que refuser un `A5_BYTES` qui n'est
pas un multiple du bloc, pour qu'aucun réglage ne fausse la règle ; seul est refusé (sortie 2, avant
le verrou, par un calcul fait sur les réglages ; et par le programme) un `A5_BYTES` plus petit qu'un
bloc, qui n'allouerait rien. Avec les défauts (1 Gio en blocs de 64 Kio), les deux sont égaux : la
première mesure n'en est pas touchée. Les parts rendues (`returned_share_*`) se rapportaient déjà à
ce que le relevé a vu monter (pic − avant).

Pourquoi deux modes en A5 : mimalloc ne purge que lorsqu'il est appelé (il n'a pas de thread
de fond) ; un processus qui dort après la libération ne rendrait rien, quel que soit le délai
de purge. Le moteur, lui, alloue à chaque frame : le mode `active` en est l'image, le mode
`idle` dit ce qui se passe quand il s'endort (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` Q2).

Les comptes « par frame » de A3 au sens de `MEM-F11` (appels au système) ne se lisent pas
sans outil du système ; le banc publie le temps par cycle, qui les contient, et l'empreinte.

#### mimalloc 3 en A1 : une hypothèse, non prouvée

Aux essais à blanc (machine pas au repos, réglages réduits : pas des mesures, aucun chiffre
publié), A1 a semblé donner pour mimalloc 3 des paires plus lentes que pour mimalloc 2 à
partir de 256 octets, d'autant plus que les threads étaient nombreux. La relecture du banc
n'y trouve aucun traitement à part de mimalloc 3. Une hypothèse viendrait de l'allocateur :
dans la version 3, une page libérée retournerait à l'arène commune, et cette remise lirait
l'horloge à chaque page ; quand un lot de 1 000 blocs dépasse une page de 64 Kio (blocs de
256 et 1 024 octets), chaque lot ferait aller et venir des pages. **Non prouvé.** Pour
trancher, sur une machine au repos : A1 taille par taille (l'écart devrait naître à
256 octets) ; faire varier `T3DD_PREP_MEMOIRE_A1_BATCH` (100, 1 000, 10 000 : l'écart
devrait suivre le passage d'une page) ; A1 à 1, 4, 8 et 12 threads (un écart qui grandirait
avec les threads irait dans le sens d'une ressource partagée, l'arène commune, plutôt que
d'un coût propre à chaque thread) ; un profil (`sample` ou Instruments) de A1 à
1 024 octets ; la variable `MIMALLOC_PURGE_DELAY`, que le banc refuse de son appelant. Si
l'hypothèse tenait, l'écart serait réel pour ce motif (proche de celui d'une frame) et
pèserait sur Q-A2. Le complément 1 (voir « Les deux compléments ») mesure au calme les trois
premiers points : tailles 512 et 4 096 octets en plus, lots de 100, 1 000 et 10 000, 1 à
12 threads ; le profil n'est pas dans le banc.

### Partie B — arènes de tâche

Sur mimalloc 3, dans un lancement à part (avec C, D1, D2, F et G). Une frame, sur chaque
thread : K objets de S octets (K ∈ {1 000, 100 000}, S ∈ {16, 64, 256} ; un objet est
`[u64; S/8]`, écrit en entier), puis 16 tranches de 1 à 4 Kio (longueurs régulièrement
espacées) et une tranche de 1 Mio, chacune copiée d'une même source d'octets non nuls,
préparée une seule fois par lancement, avant tout cas, et prêtée à tous ; puis la remise à
zéro. 1 000 frames sur tous les lancements, 20 d'échauffement par
tour ; 1, 4 et 8 threads. Des barrières ouvrent et ferment chaque frame sur tous les
threads, comme une frame du moteur ; le temps n'en compte aucune.

| Candidate | Forme | Remise à zéro |
|-----------|-------|---------------|
| `bumpalo` | une `Bump` par thread, possédée par sa boucle | `reset` par son thread |
| `bump-scope` | une `Bump` par thread | `reset` par son thread |
| `bumpalo-herd` | un `Herd` partagé ; chaque thread prend un membre (`get`) par frame | `reset` par le thread 0, une fois les membres rendus |
| `bump-scope-pool` | un `BumpPool` partagé ; un `get` par thread et par frame | `reset` par le thread 0 |
| `blink-alloc` | une `SyncBlinkAlloc` partagée ; une `LocalBlinkAlloc` par thread et par frame | `reset` par le thread 0 |
| `heap-box` (témoin « tas ») | une `Box` par objet, une `Box<[u8]>` par tranche, gardées dans des `Vec` par thread | `clear()` des `Vec` (libère tout) |
| `kept-capacity` (témoin « capacité gardée ») | un `Vec<Obj>` par thread, un `Vec<u8>` pour les tranches | `clear()` |

Les arènes partagées passent derrière un `RwLock` : chaque frame le lit, la remise à zéro
l'écrit ; le verrou est pris avant que le temps de la remise à zéro ne parte. Chaque
candidate fait ses tranches de la même façon, par une copie de la source :
`alloc_slice_copy` (`bumpalo`, `bumpalo-herd`, `bump-scope`), `copy_slice` (`blink-alloc`),
`Box::<[u8]>::from` (tas), `extend_from_slice` (capacité gardée).

**Aucune ligne de cache partagée par le banc entre deux threads** (constat ME-2 de l'audit du
2026-11-17). Les en-têtes des `Vec` des deux témoins (48 octets par thread) étaient rangés côte à
côte, et chaque `push` écrit leur longueur : deux à trois threads écrivaient la même ligne, ce qui
ralentissait les témoins « tas » et « capacité gardée » à 4 et 8 threads. Pour **toutes** les
candidates, ce que possède chaque thread (son arène, ses `Vec`) et ce où il écrit ses temps sont
maintenant chacun sur des lignes à eux (alignés sur 128 octets, comme en G), et l'arène partagée
est séparée de l'état du `RwLock`. Le banc refuse, avant toute mesure, une machine dont la ligne
serait plus large (voir la partie G). Les chiffres de B de `prep-memoire.json` (première mesure)
viennent d'avant cette correction : biaisés à 4 et 8 threads, toute la partie B du build
`mimalloc3` est à remesurer (voir « Ce qui est à remesurer », en tête de la fiche).

Une remise à zéro seule dure moins de quelques pas de l'horloge (41,67 ns sur la machine de
référence) : un échantillon de `reset_us_per_frame` est la **somme des remises à zéro de
`T3DD_PREP_MEMOIRE_B_FRAMES_PER_RESET_SAMPLE` frames consécutives** (20), divisée par elles.
Seuls les groupes entiers font un échantillon : les frames d'un tour qui restent après son
dernier groupe entier n'en font pas. Un tour qui a moins de frames qu'un groupe (les builds de
comptage : 16 ou 17 par tour avec les défauts) en fait un seul, de toutes ses frames, et la
résolution écrite est celle de ce groupe, le plus petit. Pour les arènes partagées, la prise
et le rendu d'un membre (`Herd::get`, `BumpPool::get`, `Blink::new_in`, puis leur `drop`), que
la frame paie et que `ns_per_object` ne compte pas, sont chronométrés de même :
`member_take_and_give_back_us_per_frame` (Q-B2). Ce sont **deux chronométrages par frame**
(la prise, puis le rendu), chacun avec le coût d'une lecture de l'horloge, du même ordre que
celui de `Herd::get` : la grandeur se lit en regard de `clock_pair_ns` (`G-clock`) ; la
comparaison entre arènes partagées, qui paient toutes ce coût, reste juste.

Le nombre d'allocations du tas global par frame se compte dans les **builds de comptage**
(partie E), pas dans le build chronométré : `allocation-counter` par thread (exact même quand
d'autres threads allouent), `stats_alloc` et `cap` pour tout le processus. 100 frames sur tous
les lancements, après le même échauffement. Dans les builds de `cap` et de `stats_alloc`, les
octets du tas encore vivants après le tour, moins avant lui, sont publiés aussi
(`live_bytes_kept_after_reset`) : contrairement à l'empreinte, ils ne dépendent pas de ce que
les cas précédents ont laissé à l'allocateur. Ce où les threads écrivent leurs temps est fait
avant le premier relevé.

### Partie C — pools à handles générationnels

Sur mimalloc 3. T de 16, 64 et 256 octets, N ∈ {1 024, 65 536, 1 048 576}. Une séquence sur
un pool neuf, sans réservation : insérer N ; lire par handle valide dans un ordre aléatoire ;
retirer la moitié au hasard ; lire par ces handles périmés (emplacements libres) ;
parcourir les vivants ; réinsérer N/2 ; relire les handles périmés (emplacements
réutilisés). Un échantillon : des séquences répétées pendant au moins 10 ms ; ns par
opération, opération par opération (le parcours se divise par les N − N/2 vivants, les
opérations sur la moitié par N/2). Puis un remplissage d'un pool neuf, une insertion
chronométrée à la fois : la pire insertion, la pire de celles qui ont fait grandir le pool
(µs, **au moment où elle arrive**, Q-C2), le nombre de croissances, et l'histogramme des
insertions qui ont fait grandir (`growing_insert_ns`) : la pire peut contenir une
interruption du système, son 99e centile se lit à côté. Les ordres sont tirés
une fois par N, les mêmes pour toutes les candidates. Chaque séquence vérifie ce que le
pool rend (somme des lectures, aucun handle périmé ne trouve de valeur avant réutilisation) ;
une réponse fausse fait échouer le lancement (voir « Lancements » : une mesure échoue alors). `slab`, sans générations, trouve une valeur par un
handle périmé une fois l'emplacement réutilisé : c'est compté
(`stale_handles_answered_after_reuse`), pas une erreur.

Le témoin par blocs prend la plus grande puissance de deux d'emplacements qui tient dans
64 Kio, et réserve sa table de blocs pour le plus grand N à la création.

**Les handles d'une boucle chronométrée sont rangés avant son chrono** (constat ME-6 de l'audit
du 2026-11-17). La lecture par handle valide allait chercher chaque handle par un indice
aléatoire dans la liste des insertions : une lecture aléatoire de plus, la même pour toutes les
candidates, que les lectures par handle périmé ne payaient pas, et qui rapprochait les rapports.
Après les insertions et hors du chrono, les handles sont maintenant recopiés dans l'ordre mélangé
des lectures, dans une liste réservée une fois par cas (aucune allocation dans la séquence), et la
boucle chronométrée les lit à la suite ; les handles retirés le sont aussi, dans l'ordre des
retraits. Les chiffres de C de `prep-memoire.json` (première mesure) viennent d'avant cette
correction : `get_valid_random_ns_per_op` est biaisé, et toute la partie C est à remesurer (voir
« Ce qui est à remesurer », en tête de la fiche).

### Partie D — horloge et pression mémoire

D1 : `std::time::Instant::now()` face à `quanta::Instant::now()`, ns par appel (1 000 appels
par pas, des pas pendant au moins 10 ms) ; puis la monotonie : 10⁸ appels de chaque horloge
sur tous les lancements, répartis entre 10 processus neufs (`D1_MONOTONY_PROCESSES`, au
moins 10 pour une mesure) et, dans chacun, sur 8 threads, chacun comptant les lectures
inférieures à sa précédente. Le nombre de threads du processus est relevé avant et après le
premier appel de `quanta` : la monotonie tourne seule dans son processus, avant tout autre
thread.

D2 : `sysctl::Ctl::new("kern.memorystatus_vm_pressure_level")` une fois, puis `value()` ;
µs par lecture dans le build chronométré, allocations et octets par lecture dans les
builds de comptage (1 000 lectures, après autant d'échauffement). La lecture est essayée par
chaque build au `--describe`, après son build : un nom que le système ne connaît pas, ou dont
la valeur n'est pas un entier positif ou nul (`kern.ostype`, un texte ; un entier négatif aussi),
arrête le banc là (sortie 2), avant toute mesure. D2 elle-même ouvre le contrôle par la même
lecture et refuse de même une telle valeur : le contrôle d'avant la mesure et la mesure jugent
pareil la première lecture (les lectures chronométrées qui suivent, `value()`, ne sont pas
converties). Les `first_value` de D2 de `bench/resultats/P1/prep-memoire.json` (première mesure)
viennent d'avant ce changement : ils y sont écrits en texte (`"Int(1)"`), en nombre maintenant ;
le reste de D2 n'en est pas changé.

### Partie E — allocateurs de comptage

Trois builds : `count-cap` (`cap` autour de mimalloc 3), `count-stats-alloc` et
`count-allocation-counter` (tous deux autour de l'allocateur du système : sur Rust stable,
`stats_alloc` n'a de constructeur utilisable dans un `static` que pour lui, et
`allocation-counter` déclare lui-même son allocateur global, autour de celui du système).

- **Surcoût** : A1 tourne dans chaque build de comptage à 1 et 8 threads ; la commande le
  compare à A1 du build de l'allocateur enveloppé (mimalloc 3 pour `cap`, le système pour
  les deux autres).
- **Exactitude** : un travail connu sur le thread principal — 1 000 blocs de tailles
  connues alloués puis libérés, puis un `Vec<u8>` qui croît octet par octet jusqu'à 1 Mio,
  dont chaque changement de capacité est relevé (le premier est une allocation, les autres
  des réallocations). Compté seul, puis pendant que 7 autres threads allouent et libèrent
  sans pause. Le compteur est exact s'il avance de ce que sa bibliothèque documente :
  - `stats_alloc` : allocations, réallocations et libérations au nombre près, octets =
    ceux des allocations + ce que chaque réallocation ajoute ;
  - `cap` : octets = ceux des allocations + la nouvelle taille de chaque réallocation ;
  - `allocation-counter` : allocations = allocations + réallocations (la réallocation par
    défaut du trait alloue, copie, libère), octets = ceux des allocations + la nouvelle
    taille de chaque réallocation.

  `stats_alloc` et `cap` comptent tout le processus : parmi d'autres threads, ils ne peuvent
  pas être exacts pour le seul thread mesuré, et le résultat le montre.

### Partie F — tables de hachage

Sur mimalloc 3. `hashbrown` (`foldhash`), `std::collections::HashMap` (SipHash 1-3, graine
aléatoire), `hashbrown` + `rustc_hash::FxBuildHasher`. Clés `u64` et clés de 32 octets
(`[u8; 32]`), N ∈ {1 024, 1 048 576}, tirées distinctes à graine fixe ; valeurs `u64`. Une
séquence : une table neuve remplie des N clés (sans réservation : sa croissance compte dans
l'insertion), puis les N clés cherchées dans un ordre mélangé (réussites), puis N clés
absentes (échecs) ; chaque séquence vérifie ses comptes. Un échantillon : des séquences
pendant au moins 10 ms ; ns par opération. Les clés des réussites sont **rangées une fois, au
tirage, dans leur ordre mélangé**, et la boucle chronométrée les lit à la suite, comme celles des
échecs (constat ME-6 de l'audit du 2026-11-17 : chaque réussite lisait sa clé par un indice
aléatoire, un coût de plus que les échecs n'avaient pas, le même pour les trois tables). Le
mélange est celui d'avant, tiré de la même graine. Les chiffres de F de `prep-memoire.json`
(première mesure) viennent d'avant cette correction : `lookup_hit_ns_per_op` est biaisé, et
toute la partie F est à remesurer (voir « Ce qui est à remesurer », en tête de la fiche).

### Partie G — anneau par thread ou file partagée

Sur mimalloc 3. Des enregistrements de 128 octets (la taille du format du journal, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md`
§3.5 : une constante de la charge, le type étant dimensionné à la compilation) écrits par 1,
4, 8 et 12 threads pendant 1 s, aussi vite que possible, et lus par un seul thread qui
visite les files sans pause, puis les vide une fois tous les écrivains finis. Le lecteur
compte comme les écrivains, après l'échauffement : son compte et son temps repartent de zéro
dès que tous les écrivains ont fini le leur (ce qui reste alors dans les files de
l'échauffement est lu et compté ensuite, au plus la capacité des files).

- `rtrb-ring-per-writer` : un anneau de 4 096 enregistrements par écrivain ; plein, il
  refuse (l'enregistrement est perdu par l'écrivain) ; à chaque visite d'un anneau, le
  lecteur n'en prend qu'autant qu'il en contient à cet instant, puis passe au suivant ;
- `crossbeam-shared-queue` : **une** `ArrayQueue` de 4 096 × écrivains places (la même
  capacité totale) ; pleine, `force_push` écrase le plus ancien (perdu).

**Aucune ligne de cache partagée par le banc entre deux threads** (constat ME-1 de l'audit du
2026-11-17). Un producteur `rtrb` fait 40 octets avec son verrou, et chaque écriture acceptée écrit
sa position en cache (`rtrb` 0.4.1) : rangés côte à côte, trois écrivains partageaient une ligne de
128 octets, et le banc ajoutait à l'anneau une dispute que la forme n'a pas. Chaque producteur est
maintenant seul sur sa ligne (aligné sur 128 octets, la ligne des puces Apple : voir « Restent des
constantes »), et, dans les deux formes, les deux compteurs que les écrivains écrivent (fin de
l'échauffement, fin de la fenêtre) le sont aussi, chacun sur la sienne. La file partagée rembourre
elle-même sa tête et sa queue (`crossbeam-queue`). Après le build, la commande lit ce que dit
`--describe` : la ligne de la machine (`machine_cache_line_bytes`, lue par
`sysctl hw.cachelinesize`, 128 sur la machine de mesure, par la même lecture que la pression de
D2) et l'alignement du build (`own_line_bytes`). Pour un build qui lance B ou G, une ligne absente
ou plus large que l'alignement **arrête le banc** (sortie 2), avant toute mesure, comme une pression
illisible ; pour ces builds, une ligne illisible l'arrête en citant la cause que le build a écrite
(`machine_cache_line_error`) ; ailleurs (par exemple `count-cap` avec A6 seul), la cause n'est que
publiée dans `described` (`machine_cache_line_error`), sans arrêter le banc ; pour un build qui
lance B ou G, c'est cette ligne, contrôlée, que publie `result.builds[].described`. En second filet,
un lancement de B ou de G relit la ligne une fois, avant ses charges, et refuse de tourner si elle
est plus large (le programme sort en 2 ; la commande compterait alors un lancement en échec, et une
mesure échouerait). Les autres lancements ne la lisent pas. Les chiffres de G de `prep-memoire.json`
(première mesure) viennent d'avant cette correction : toute la partie G est à remesurer (voir « Ce
qui est à remesurer », en tête de la fiche).

Une fenêtre : chaque écrivain écrit d'abord pendant l'échauffement (`T3DD_PREP_MEMOIRE_WARMUP_MS`,
100 ms), sans rien compter, puis pendant la fenêtre. Une écriture seule dure moins de quelques pas
de l'horloge : les écritures sont chronométrées **par paquets** de
`T3DD_PREP_MEMOIRE_G_PACKET_WRITES` (64), une paire de lectures de l'horloge par paquet. **Un
échantillon est une fenêtre** : la médiane de ses paquets (histogramme exact sous 1 024 ns, puis 64
cases par puissance de deux : pas relatif sous 1,6 % ; une case exacte se lit à sa valeur, une case
plus large en son milieu), divisée par le paquet ; 21 fenêtres par cas sur tous les lancements,
comme `T3DD_PREP_MEMOIRE_SAMPLES`. La règle de bruit porte sur ces échantillons. Chaque fenêtre en
donne deux : `write_ns`, la médiane de tous ses paquets, et **`made_write_ns`, la médiane de ses
seuls paquets sans refus** (aucune écriture refusée par un anneau plein), divisée de même : le coût
d'une écriture faite. **C'est elle que lit la règle de Q-G1** (constat ME-5 de l'audit du
2026-11-17) : un refus d'un anneau plein n'écrit rien et coûte moins qu'une écriture, et `write_ns`,
qui les mêle, aurait compté au crédit de l'anneau sa part de refus (à 12 écrivains, la première
mesure perdait 53 % des écritures de l'anneau). Une écriture de la file pleine par-dessus son plus
ancien enregistrement (`force_push`), elle, est faite, et plus chère : ses paquets restent, pour ne
pas retirer à la file ses paquets les plus chers (relecture complète du lot, premier tour).
L'enregistrement écrasé compte toujours comme perdu (`lost_share` compte refus et écrasements). Le
nom est neuf : `accepted_write_ns` désignait une autre grandeur dans la première mesure. `write_ns`
reste publié et comparé pour information (question « Q-G1 (information: every packet, refused writes
included) »). Le paquet chronométré est la boucle de la première mesure, inchangée : un seul
compteur, celui des enregistrements perdus. Chaque forme n'a qu'une façon de perdre un
enregistrement (l'anneau refuse, la file écrase) : hors du chronomètre, après le paquet, ce compteur
se lit selon la forme, et seul un paquet de l'anneau qui a perdu un enregistrement est écarté ; une
fenêtre sans paquet sans refus donne un relevé échoué (`null`), jamais un zéro. Pour le 99e centile
d'une écriture, un paquet sur `T3DD_PREP_MEMOIRE_G_SINGLE_EVERY` (16) est chronométré écriture par
écriture, à part pour les écritures faites, écrasement compris (`made_single_write_ns`), et refusées
(`refused_single_write_ns`) ; la première mesure les rangeait en acceptées et perdues
(`accepted_write_ns`, `lost_write_ns`), un écrasement de la file parmi les perdues : sous deux pas
de l'horloge, c'est le plancher de l'horloge qui se lit ; le coût de deux lectures de l'horloge est
mesuré à part (`G-clock`), pour être lu en regard. Mesures : ns par écriture faite, ns par écriture
de tout paquet, part perdue, débit du lecteur.

À 12 écrivains, le lecteur fait un treizième thread sur une machine à 12 cœurs (imposé par
la demande) : les pertes et la queue des temps comptent aussi les préemptions de ces
threads.

## Les deux compléments de la mesure du 2026-11-18 (DEC-129)

Demandés par la section « Suite de la mesure du 2026-11-18 » de
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, après les réponses du mainteneur aux questions 10 (a)
et 11 (a) de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (DEC-129), et lus avec DEC-130. Même banc, mêmes contraintes,
même partie « machine » ; ils ne refont pas la première mesure et n'écrasent pas son résultat.

Depuis la racine, sur un commit, l'arbre propre, **sur une machine au repos** :

```
T3DD_PREP_MEMOIRE_COMPLEMENTS=q-a2,q-a3-bis \
  cargo run --locked --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire --
```

`T3DD_PREP_MEMOIRE_COMPLEMENTS` choisit les compléments : `q-a2` (complément 1), `q-a3-bis`
(complément 2), ou les deux ; non posée, la commande refait la première mesure, entière, comme
avant. Avec des compléments, la commande choisit elle-même les builds, les parties et les modes de
A5 : `T3DD_PREP_MEMOIRE_VARIANTS`, `T3DD_PREP_MEMOIRE_PARTS` et `T3DD_PREP_MEMOIRE_A5_MODES` sont
alors refusées (sortie 2) ; hors essai, les réglages de `bench/shared/` qui règlent l'attente d'une
machine calme ou son contrôle le sont aussi (voir « Machine au repos »). Les autres réglages
s'appliquent (échantillons, tours, lancements, tailles…), avec leurs défauts, sauf deux listes qui
ont un défaut à elles dans les compléments (`T3DD_PREP_MEMOIRE_A1_SIZES`,
`T3DD_PREP_MEMOIRE_A1_BATCH`, voir « Réglages »). Le résultat va dans
`bench/resultats/P1/prep-memoire-suite.json` par défaut (`prep-memoire-suite-q-a2.json` pour
`q-a2` seul, de même pour `q-a3-bis`).

**Machine au repos.** La règle de Q-A2 ne se lit que sur une mesure au calme (DEC-129), et les
compléments la demandent (`machine_at_rest: true`). Une mesure des compléments (hors `--trial`)
tourne donc avec l'attente d'une machine calme et son contrôle de `bench/shared/` à leurs défauts
(jusqu'à 10 min sous la limite de charge de la règle `auto` — 100 % par cœur logique de tous
les niveaux de cœurs sauf le plus rapide, lus sur la machine, soit 400 % sur la machine de mesure
du moment —, puis le départ quand même, que le résultat note `machine_at_rest: false`) : dès que
l'un des réglages qui les règlent est posé, quelle que soit sa valeur, la commande refuse,
sortie 2, avant le verrou, en citant la valeur posée. Ce sont tous les réglages de
`bench_runner::SETTINGS` sauf les deux laissés libres (`FREE_SHARED_SETTINGS`) :
`T3DD_BENCH_LOAD_LIMIT_PERCENT`, `T3DD_BENCH_WAIT_LIMIT_SECONDS`, `T3DD_BENCH_POLL_SECONDS`,
`T3DD_BENCH_ALLOW_COMPILERS`, `T3DD_BENCH_COMPILERS`, `T3DD_BENCH_TOOLS` et
`T3DD_BENCH_THERMAL_PRESSURE_LIMIT`. La liste se calcule sur `bench_runner::SETTINGS` : un
réglage ajouté à `bench-runner` est refusé ici sans rien changer au banc. Restent libres
`T3DD_BENCH_COOLDOWN_SECONDS` (la pause après les builds ne charge pas la machine, et la charge se
contrôle après elle de toute façon) et `T3DD_BENCH_LISTED_PROCESSES` (le nombre de programmes écrits
dans les conditions ne change aucun contrôle). Chaque règle publiée porte `read_only_if` : elle ne
se lit que si le résultat dit `machine_at_rest: true`.

### Complément 1 (`q-a2`) — mimalloc 3 contre mimalloc 2, au calme

| Build | Lancements, par passe | Ce qui s'y mesure |
|-------|-----------------------|-------------------|
| `mimalloc3`, `mimalloc2` | `allocators` (le même dans les deux builds) | A1 : tailles 16, 64, 256, 512, 1 024 et 4 096 octets ; lots de 100, 1 000 et 10 000 allocations ; deux ordres de libération ; 1, 4, 8 et 12 threads. A2 : mêmes tailles ; 1→1 et 4→4 |
| `mimalloc3`, `mimalloc2` | processus neufs de A5, modes `idle` et `active` | la condition « sans rendre la mémoire moins vite » de la règle ; A6 dans chacun |

Comparaisons : question « Q-A2 (complement 1) », mimalloc 2 en `a`, mimalloc 3 en `b`, à toutes
les tailles, lots, ordres et threads (pour information, sauf les douze cas de la règle).

**La règle**, calculée et publiée par la commande (`result.rules_of_the_complements.q_a2_combination`),
telle que la demande l'écrit avant la mesure : à 8 threads, pour chacun des huit cas de A1 de la
question (16, 64, 256 et 1 024 octets, deux ordres de libération, lots de 1 000) et des quatre
cas de A2 à 4→4 (mêmes tailles), le rapport des médianes, temps de la 2 sur temps de la 3, s'il
est **hors du bruit** (DEC-103 : l'écart dépasse deux fois le plus grand écart interquartile
des deux, par la règle commune), et 1 s'il est dans le bruit (ou sous la résolution de
l'horloge). **La 2 remplace la 3 dès
que la moyenne géométrique des douze rapports est sous 1**, sans rendre la mémoire moins vite
(A5) ; à 1 exactement (les douze dans le bruit), la 3 reste et se remesure ; au-dessus de 1, la
3 reste. Chaque cas publie ses deux médianes, ses deux écarts interquartiles, le seuil de bruit,
son verdict, son rapport et le rapport compté ; un cas manquant, ou hors du bruit avec une
médiane de la 3 sous sa résolution, laisse la règle « not applied ». Aucun seuil relatif n'y est
gravé (DEC-130).

**« Sans rendre la mémoire moins vite » : lecture du banc, écrite avant la mesure** (la demande
ne la précise pas). Pour chaque mode de A5 que les deux builds ont fait (`idle`, `active`) et
chaque instant des relevés, la part de l'empreinte rendue par la 3 et par la 2 (médianes sur les
processus) : la 2 rend moins vite si celle de la 3 dépasse la sienne de plus que le bruit de
DEC-103 (la règle commune, sans pas d'horloge : une part de l'empreinte n'est pas une durée). La condition tient si aucun instant ne le montre (`memory_condition`) ; elle n'est pas
lue si aucun mode n'a tourné dans les deux builds.

### Complément 2 (`q-a3-bis`) — ce que rend une purge provoquée, et ce qu'elle coûte

Build `mimalloc3`. Les deux voies sans `unsafe` ni dépendance nouvelle que le mainteneur a
retenues (question 11 (a)), dans l'ordre de la question :

| Mode de A5 | Ce qui change, face à `active` |
|------------|--------------------------------|
| `purge-zero` | le processus est lancé par la commande du banc avec `MIMALLOC_PURGE_DELAY=0` (mimalloc purge alors à chaque page libérée : « purge directly », `mi_arena_schedule_purge` dans `c_src/mimalloc/v3/src/arena.c` de `libmimalloc-sys` 0.1.49) ; il fait ensuite exactement ce que fait `active` |
| `nudge` | `active`, et à `T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS` (1 100 ms) après la libération, au-delà du délai de purge de 1 s, il alloue un bloc de `T3DD_PREP_MEMOIRE_A5_NUDGE_BYTES` (64 Mio, bien au-delà des classes de taille de mimalloc), y écrit un octet (sans remplir ses pages, comme A6) et le libère, pour qu'il prenne et rende ses propres pages ; puis les relevés habituels. Le coup de pouce passe avant le relevé dû au même instant, s'il y en a un, et jamais avant un relevé dû plus tôt : un fil réveillé en retard (machine chargée) prend d'abord ce relevé |

10 processus neufs par mode (`T3DD_PREP_MEMOIRE_A5_PROCESSES`), les relevés de A5 (empreinte,
résident à 0, 10, 100 ms, 1 s, 1,5 s et 5 s ; `Reclaimable`, `Dirty`, `(Swapped)` avant
l'allocation et au dernier instant), plus le coup de pouce : `nudge_at_ms` (quand il est parti,
après la libération) et `nudge_us` (sa durée : allocation, écriture, libération ; elle compte aussi
la purge que la libération du bloc déclenche, s'il y en a une : mimalloc purge pendant ses appels,
il n'a pas de thread de fond).

**A3 et A4 tournent aussi au délai à zéro**, face au délai par défaut : deux lancements par passe,
les mêmes sauf la variable, `a3-a4` (défaut) et `a3-a4-purge-zero` (le processus reçoit
`MIMALLOC_PURGE_DELAY=0`). Dans le second, le candidat s'appelle `mimalloc3-purge-zero`, pour que
ses cas se comparent à ceux du premier, paramètres égaux (question « Q-A3 bis (complement 2) »,
défaut en `a`, délai à zéro en `b` : « a faster » veut dire que le délai à zéro est plus lent).

**Le mode `collect` n'est pas construit** : la demande le réserve au cas où les deux voies
échouent, que la question 11 revient et retient (b) ou (c), et après vérification de
`brk_alloc`.

**L'exception à la liste des variables refusées.** La commande refuse toujours toute variable
`MIMALLOC_*` venue de son appelant, quelle que soit sa casse (sortie 2, avant le verrou) :
mimalloc lit `mimalloc_purge_delay` comme `MIMALLOC_PURGE_DELAY`. Elle pose elle-même
`MIMALLOC_PURGE_DELAY=0` par `Command::env`, sur le seul processus d'un lancement du mode
`purge-zero` (A5 `purge-zero`, et `a3-a4-purge-zero`) : jamais sur elle-même
(`std::env::set_var` n'est pas employé), ni sur un build, ni sur `--describe`, ni sur un autre
lancement. La preuve en est écrite à chaque lancement : chaque programme écrit les variables
`MIMALLOC_*` qu'il a reçues, quelle que soit leur casse et sous le nom qu'il a vu
(`allocator_environment` de sa sortie, et de `--describe`) ; la
commande compare à ce qu'elle lui a donné (`allocator_environment_given`, dans
`result.launches`) et compte le lancement en échec s'ils diffèrent ; un programme marqué
`purge-zero` (`purge_delay_zero` de ses paramètres) refuse de tourner sans la variable, ou avec
une autre de mimalloc ; un build dont `--describe` en voit une arrête le banc. Le résultat écrit
l'exception (`result.environment_set_by_the_bench` : la variable, sa valeur, à qui, pourquoi, les
lancements). La commande ne peut pas lire l'option dans mimalloc lui-même (`mi_option_get` est un
appel C, donc `unsafe`, et `stats_json` ne la donne pas) : ce qui le montre est l'effet,
c'est-à-dire l'empreinte rendue et les purges que compte `stats_json` à la fin de chaque processus
de A5 (`allocator_statistics`, dans les notes du cas).

**La règle de Q-A3 bis**, calculée et publiée par la commande
(`result.rules_of_the_complements.q_a3_bis`), telle que la demande l'écrit : une voie convient si

1. elle rend **au moins 90 %** de la mémoire libérée en empreinte **à 1,5 s**
   (`returned_share_footprint_at_1500ms`, médiane sur les processus) ;
2. « réutilisable » se vérifie comme Q-A4, au dernier instant (5 s par défaut) : la hausse de `Reclaimable`
   couvre au moins 90 % de G (ce qui a quitté l'empreinte en restant résident) ; **lecture du
   banc** : « sans objet » (G sous 10 % de la mémoire libérée : ce qui a quitté l'empreinte a
   quitté le résident aussi) n'écarte pas la voie ; un relevé manquant laisse la règle
   « not applied » ;
3. pour `purge-zero`, en plus, A3 et A4 ne sont **pas plus lents hors du bruit** qu'au délai par
   défaut, sur aucun cas mesuré (toutes les cibles, tous les nombres de threads ; DEC-130 : tout
   ralentissement lisible compte) ; les cas plus lents sont listés avec leur rapport. Un seul
   cas plus lent suffit à écarter la voie ; pour qu'elle tienne, A3 et A4 doivent être comparés
   chacun à chaque cible et à chaque nombre de threads des réglages, sinon la condition ne se lit
   pas (« not applied », les cas manquants listés dans `not_compared`).

Parmi les voies qui conviennent, la première dans l'ordre de la question 11 (`purge-zero`, puis
`nudge`) est prise (`choice`) ; si aucune ne convient, la question 11 revient au mainteneur avec
ces chiffres. Si une voie ne se juge pas (un relevé manquant) et qu'aucune avant elle ne convient,
le choix est « not applied ».
Dans un essai dont le coup de pouce part après 1,5 s, la voie `nudge` ne se juge pas (`suits`
nul : ses relevés de 1,5 s précèdent son coup de pouce) ; si `purge-zero` n'a pas tranché avant
elle, le choix est « not applied ».

**Ce que la commande refuse pour une mesure des compléments** (pas pour un essai, dont les règles
disent alors « not applied ») : complément 1 sans 8 threads (`T3DD_PREP_MEMOIRE_A_THREADS`), sans
les tailles 16, 64, 256 et 1 024 (`T3DD_PREP_MEMOIRE_A1_SIZES`), sans les lots de 1 000
(`T3DD_PREP_MEMOIRE_A1_BATCH`) ou sans 4 paires (`T3DD_PREP_MEMOIRE_A2_PAIRS`) ; complément 2 sans
l'instant de 1 500 ms (`T3DD_PREP_MEMOIRE_A5_TIMES_MS`), ou avec un coup de pouce dû après cet
instant (`T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS` au-delà de 1 500 : la voie `nudge` serait jugée
avant son coup de pouce). Toujours, avec le complément 2 : un coup de pouce dû après le dernier
relevé de A5 (il ne se ferait jamais).

## Protocole

- **Où vit le banc.** Deux projets Cargo autonomes, chacun avec sa table `[workspace]`, hors
  du workspace du moteur, et `bench/shared/`, dont ils dépendent :
  - `bench/prep-memoire/` : la commande, qui ne dépend que de `bench/shared/` et de
    `serde_json`. Elle porte tous les réglages et leurs défauts.
  - `bench/prep-memoire/kernels/` : les charges et les candidates, construites une fois par
    allocateur ; elles reçoivent leurs réglages de la commande (un fichier JSON par
    lancement, dans le dossier brut).
  Chacun porte les lints du workspace (`unsafe_code = "forbid"`), son `Cargo.lock` est
  committé, et l'étape `tools/check.sh bench` le contrôle (format, lints, tests, licences).
  **Ce contrôle ne voit que les features par défaut des charges** (l'allocateur du
  système). Le build du banc ne lance pas `clippy` : le code des sept autres builds n'est
  vu que par le compilateur à chaque build du banc (`forbid(unsafe_code)` et les erreurs),
  et par `clippy` seulement à la main, build par build (`cargo clippy --all-targets
  --features <build> -- -D warnings`) : fait sans avertissement à la livraison de ce lot et
  après chaque correction de sa relecture.
- **Aucun `unsafe` chez nous.** Déclarer un allocateur global
  (`#[global_allocator] static …`) est du code sûr : chaque bibliothèque implémente elle-même
  le trait. `forbid(unsafe_code)` le confirme à chaque build, mais ne couvre que nos deux
  crates du banc : l'`unsafe` et le C que le banc exécute viennent des dépendances — les
  crates `-sys` des allocateurs (mimalloc, snmalloc, jemalloc, compilés en C et C++), les
  arènes, files et pools des candidates, `libc`, et les liaisons que `bindgen` génère pour
  `libproc`.
- **Huit builds**, chacun dans son dossier de sortie (`--target-dir
  target/bench/prep-memoire-kernels/<build>`, qui garde son programme), pour que les
  features ne s'unifient pas ; tous partagent un même dossier de build intermédiaire
  (`--config build.build-dir=…/prep-memoire-kernels/shared`, stable depuis Cargo 1.91) où
  Cargo range à part les artefacts de features différentes et ne construit qu'une fois ce
  que les builds ont en commun :

  | Build | Allocateur global | Parties |
  |-------|-------------------|---------|
  | `system` | système | A1 à A6 |
  | `mimalloc3` | mimalloc 3 | A1 à A6, B, C, D1, D2, F, G |
  | `mimalloc2` | mimalloc 2 | A1 à A6 |
  | `snmalloc` | snmalloc | A1 à A6 |
  | `jemalloc` | jemalloc | A1 à A6 |
  | `count-cap` | `cap` autour de mimalloc 3 | A1 (1 et 8 threads), A6 (octets alloués avant `main`, processus neufs), B (comptes), D2 (comptes), E |
  | `count-stats-alloc` | `stats_alloc` autour du système | A1 (1 et 8 threads), B (comptes), D2 (comptes), E |
  | `count-allocation-counter` | `allocation-counter` autour du système | A1 (1 et 8 threads), B (comptes), D2 (comptes), E |

  `T3DD_PREP_MEMOIRE_VARIANTS` choisit les builds, `T3DD_PREP_MEMOIRE_PARTS` les parties
  (toutes par défaut).
- **Compilateur.** Rust 1.100.0, celui que fixe `rust-toolchain.toml` à la racine (DEC-118) ;
  les deux manifestes le demandent (`rust-version = "1.100"`) et refusent une dépendance
  déclarée qui ne sert pas (`[lints.cargo] unused_dependencies = "deny"`, comme
  `bench/shared/`). La version lue est écrite dans le résultat (`result.toolchain`).
- **Build.** Profil `release` du moteur redit dans `kernels/Cargo.toml` et redit à chaque
  build par `--config` (`opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`,
  `debug-assertions=false`, `overflow-checks=false`, `incremental=false`) ; un test exige
  chaque clé du manifeste dans ces `--config`, sauf `strip`, écartée comme dans `prep-maths`
  (elle ne change aucune instruction mesurée). Niveau de CPU `apple-m2` par `--config
  'target."<hôte>".rustflags=["-C","target-cpu=apple-m2"]'` (l'hôte lu sur la machine par le compilateur, `aarch64-apple-darwin` sur celle de la mesure, jamais écrit dans le banc ; un niveau que le compilateur ne connaît pas est refusé, `CpuLevel::named`), comme
  `prep-maths`. Sans instrumentation (DEC-094). Ce que ces `--config` ne couvrent pas (un
  fichier de configuration de Cargo hors du dépôt qui ajouterait des `rustflags`, changerait
  `rustc` ou un profil par paquet) est décrit dans la fiche de `prep-maths` et vaut ici. Les
  bibliothèques C (mimalloc, snmalloc, jemalloc) sont compilées par leurs scripts de build,
  avec le compilateur C du système ; sa version et celle de `cmake` sont relevées
  (`result.toolchain`).
- **Après chaque build**, la commande demande au programme ce qu'il est (`--describe`) :
  son allocateur, la version majeure de mimalloc qu'il exécute (3 pour `mimalloc3` et
  `count-cap`, 2 pour `mimalloc2`, aucune ailleurs), et le contrôle commun par niveau de
  processeur (`CpuLevel::check_release_described`, voir `bench/shared/README.md`) au niveau
  `apple-m2`, lu sur la machine avant tout build (DEC-148) ; sinon le lancement s'arrête
  (sortie 1), avec la raison. Il dit
  aussi le pas de son horloge (`clock_step_mean_ns`, celui que lisent les résolutions : voir
  « Pas de l'horloge »), la ligne de cache de la machine
  et l'alignement des parties B et G (`machine_cache_line_bytes`, `own_line_bytes`), essaie la
  lecture de pression de D2 (un nom
  illisible arrête le banc, sortie 2) et relève la table des zones `malloc` après avoir
  alloué un bloc de chaque taille des réglages (A1, A3, A4, A5). La réponse est écrite dans
  le résultat (`result.builds[].described`).
- **Environnement.** À chaque lancement, essai compris, avant le verrou et le premier
  build, la commande refuse (sortie 2) une variable qui changerait un build ou un
  allocateur : celles que refuse tout banc (`bench/shared/README.md`, « Les listes de variables, communes avec `xtask` ») ; les outils C et leurs options
  (`AR`, `ARFLAGS`, `RANLIB`, `CC`, `CFLAGS`, `CXX`, `CXXFLAGS`, `CPPFLAGS`, `LDFLAGS`,
  `EXTRA_CFLAGS`, `EXTRA_LDFLAGS`, `CPATH`, `C_INCLUDE_PATH`, `CPLUS_INCLUDE_PATH`,
  `LIBRARY_PATH`, `CMAKE`, les `TARGET_*` de `cc` (`TARGET_CC`, `TARGET_CXX`,
  `TARGET_CFLAGS`, `TARGET_CXXFLAGS`, `TARGET_AR`, `TARGET_ARFLAGS`, `TARGET_RANLIB`,
  `TARGET_CXXSTDLIB`), `CRATE_CC_NO_DEFAULTS`, `LIBCLANG_PATH`, `LIBCLANG_STATIC_PATH`,
  `CLANG_PATH`, `LLVM_CONFIG_PATH` et `LD_LIBRARY_PATH` (lues par `clang-sys`), et toute
  `CC_*`, `CXX_*`, `CFLAGS_*`, `CXXFLAGS_*`, `AR_*`, `ARFLAGS_*`, `RANLIB_*`, `CXXSTDLIB*`,
  `BINDGEN_*` (dont `BINDGEN_EXTRA_CLANG_ARGS` et ses formes par cible), `HOST_*`,
  `CMAKE_*`, `JEMALLOC_*`, `AARCH64_APPLE_DARWIN_*`) ; les options lues par un allocateur en marche
  (`MIMALLOC_*` quelle que soit la casse, puisque mimalloc lit ainsi le nom de ses options,
  `_mi_strnicmp` dans `prim.c` ; `SNMALLOC_*`, `MALLOC_CONF`, `_RJEM_MALLOC_CONF`, toute
  `Malloc*` de l'allocateur de macOS, `DYLD_INSERT_LIBRARIES`, `DYLD_LIBRARY_PATH`). Elle relève
  `CARGO_HOME`, `DEVELOPER_DIR`, `MACOSX_DEPLOYMENT_TARGET`, `SDKROOT`, `RUSTUP_TOOLCHAIN`,
  `CI`, `MAKEFLAGS`, `CARGO_MAKEFLAGS` (`bench_settings.build_environment`, triées par nom).
  Les listes de Rust, de C et des tâches partagées sont celles de `bench-runner`, les seules,
  que `xtask` prend aussi ; le banc n'ajoute que celles des allocateurs. **Une exception voulue**, celle du
  complément 2 : la commande pose elle-même `MIMALLOC_PURGE_DELAY=0` sur le seul processus des
  lancements du mode `purge-zero` (voir « Les deux compléments », « L'exception à la liste des
  variables refusées ») ; celle de l'appelant reste refusée.
- **Lancements.** Chaque build a ses lancements : `allocators` (A1 à A4, les cinq
  allocateurs), `counting-a1` (A1 aux threads de comptage : système, mimalloc 3 et les trois
  compteurs), `parts` (B, C, D1, D2, F, G pour mimalloc 3 ; B, D2, E pour un compteur), et
  des processus neufs : A5 (deux modes), A6 seul s'il est demandé seul (et dans
  `count-cap`, qui n'a pas A5, quand A6 est demandé : `T3DD_PREP_MEMOIRE_A5_PROCESSES` processus),
  la monotonie de D1.
  Ceux des compléments sont dans « Les deux compléments » : `allocators` (A1 et A2 seuls),
  `a3-a4`, `a3-a4-purge-zero` et les processus neufs de A5 de leurs modes ; ils suivent les
  mêmes passes, le même ordre tiré et les mêmes pauses.
  La commande fait `T3DD_PREP_MEMOIRE_RUNS` passes (3) ; à chaque passe, chaque lancement une
  fois, dans un **ordre tiré de la graine**, différent à chaque passe, avec une pause de
  `T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS` (2 s) avant chaque lancement, sauf avant un processus
  neuf qui en suit un autre : un processus neuf qui suit un lancement des charges (A3 à 64 Mio
  sur 12 threads, par exemple) attend comme les autres. Les échantillons, cycles, frames et
  processus « sur tous les lancements » sont répartis entre les passes, et les statistiques
  portent sur l'ensemble. Les conditions de la machine sont relevées après chaque lancement
  (`result.launches`). **Un lancement qui échoue** (un programme qui sort en erreur : une
  réponse fausse de C, un thread qui panique…) est noté (`result.failed_launches` : lequel,
  pourquoi, ses paramètres) et les autres continuent. Le banc échoue si aucun lancement n'a
  donné de résultat. **En vraie mesure, un seul lancement en échec fait échouer le banc**
  (sortie 1) : le résultat fusionné de ceux qui ont tourné est écrit dans le dossier brut
  (`partial-result.json`, indenté et les chemins personnels cachés, comme un résultat :
  `bench_runner::write_hidden_json`), et le message d'erreur donne la liste des lancements en échec et
  ce chemin ; le résultat officiel ne porte alors que l'erreur. À l'essai à blanc, le
  résultat fusionné est écrit comme d'habitude, avec `failed_launches`, et l'essai sort en 0.
- **Dans un lancement**, les cas d'une partie sont mesurés **en tours**
  (`T3DD_PREP_MEMOIRE_ROUNDS`, 2) : à chaque tour, chaque cas une fois, dans un ordre mélangé
  à partir de la graine ; chaque cas s'échauffe à chaque tour (`T3DD_PREP_MEMOIRE_WARMUP_MS`,
  100 ms, ou les cycles et frames d'échauffement de A3 et B). Les candidates d'une même
  partie (B, C, D, F, G) alternent ainsi dans le même processus ; les allocateurs de la
  partie A, qui sont des builds, alternent entre processus, comme Q-M5 et Q-M6 de
  `prep-maths` : ces comparaisons-là restent plus exposées au bruit.
- **Échantillons.** `T3DD_PREP_MEMOIRE_SAMPLES` (21, au moins 10 pour une mesure) par cas,
  **et par thread** pour une charge à plusieurs threads, sur tous les lancements ; un
  échantillon borné par le temps dure au moins `T3DD_PREP_MEMOIRE_SAMPLE_MS` (10 ms). Les
  fenêtres de G suivent le même nombre ; A5 et la monotonie de D1 donnent un échantillon par
  processus neuf (au moins 10 pour une mesure) ; les cycles de A3 et A4 et les frames de B,
  un par cycle ou par frame (les remises à zéro de B, un par groupe de frames). Un total
  réparti entre lancements et tours doit en laisser au moins un à chacun (refus sinon, et la
  fusion refuse un cas sans échantillon) ; chacun de ces planchers n'est contrôlé que si une
  partie qui l'emploie tourne (un build choisi lance une partie choisie). Statistique : médiane, quartiles (interpolés entre
  rangs voisins), écart interquartile, 99e centile, extrêmes ; jamais le meilleur essai. Un
  relevé qui a échoué (`null`) est compté à part (`failed_readings`), jamais pris pour un
  zéro ; une grandeur dont tous les relevés ont échoué reste dans le résumé et les relevés,
  `count` à 0 ; un histogramme vide (aucune écriture perdue en G, par exemple) aussi. Une
  case exacte d'un histogramme (1 ns de large, sous 1 024 ns) se lit à sa valeur, une case
  plus large en son milieu ; le programme et la commande les lisent de même.
- **Règle « dans le bruit »** (celle de la demande) : un écart entre deux médianes ne se lit
  que s'il dépasse deux fois le plus grand des deux écarts interquartiles ; sinon
  `in the noise`. C'est la règle commune des bancs, écrite une fois dans `bench/shared`
  (`bench_runner::noise_gap`, `docs/regles/05-criteres-chiffres.md`, règle 9), avec son cas de
  l'horloge : les deux écarts interquartiles nuls et les médianes à moins de 1,5 pas l'une de
  l'autre donnent `below the clock's resolution`, qui ne départage rien. Le pas qu'elle lit est
  la plus grande des deux résolutions de la grandeur (voir « Pas de l'horloge »), publiée dans
  chaque comparaison (`clock_tick`) ; une grandeur sans résolution (une part de l'empreinte,
  un compte) n'a pas de pas, et seuls les écarts interquartiles décident. Elle porte sur des
  valeurs par échantillon (jamais sur des écritures ou des remises à zéro chronométrées une à
  une). Le banc calcule les comparaisons que lisent les
  questions (`result.comparisons`), toujours entre cas de mêmes paramètres, avec les
  médianes, leur rapport, les 99e centiles et le verdict ; il n'applique pas les règles de
  décision : c'est le design qui les lit, lues avec DEC-130 (seuls restent les seuils de 90 %
  et 10 % de Q-A3 et Q-A4, qui portent sur une part de mémoire rendue). Exceptions : Q-A4
  (`result.q_a4`, voir « Q-A4 : la règle de la demande ») et les règles des deux compléments
  (Q-A2 au calme, Q-A3 bis), appliquées par la commande.
- **Pas de l'horloge.** Une durée chronométrée seule est un nombre entier de pas de l'horloge (41,67
  ns sur la machine de mesure, relevé par chaque programme : `clock_step_mean_ns`). L'horloge y
  bat à 24 MHz et se lit en nanosecondes entières : entre deux changements, l'écart vaut 41 ou 42
  ns. Le plus petit écart vu (41 ns), seul publié par la première mesure sous le nom
  `clock_step_ns`, sous-estimait donc le pas de 1,6 % (constat ME-8 de l'audit du 2026-11-17, sans
  effet sur ses verdicts). Le pas est lu par la fonction commune des bancs,
  `bench_runner::clock_step_ns` (`bench/shared`) : l'horloge lue d'affilée jusqu'à autant de
  changements que le dit le réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES`
  (`dev.bench.clock_step_changes`, 1 000 par défaut, de 1 à 1 000 000,
  `bench/shared/README.md`), puis la moyenne des changements d'un seul pas (au plus 1,5
  fois le plus petit), soit 41,67 ns à 24 MHz ; sur une horloge plus fine qu'une lecture,
  l'intervalle entre deux lectures distinctes. Cette lecture alloue une fois, dans le programme
  mesuré, un tampon d'environ 8 Kio (1 000 × 8 octets), rendu avant toute mesure ; l'ancienne
  sonde n'allouait rien. **Changement de nom** : jusqu'à ce lot, le programme
  avait sa propre sonde et publiait `clock_step_median_ns` (la médiane, sur 1 000 sondes, de l'écart
  moyen entre 30 changements) et `clock_step_smallest_ns` (le plus petit écart) ; il publie
  maintenant `clock_step_mean_ns`, en ns comme avant, et plus le plus petit écart. Les résultats
  déjà versés gardent leurs noms. C'est ce pas que lisent toutes les résolutions. Chaque grandeur
  chronométrée porte sa résolution (`resolution` : le pas divisé par les opérations que tient
  l'échantillon le plus grossier réellement fait : le moins d'opérations
  d'un échantillon borné par le temps, de séquences de C ou de F, de frames d'un groupe de B ; la
  plus grande sur les lancements). Le rapport `b/a` n'est écrit que si la médiane de `a` dépasse sa
  résolution ; sinon il vaut `null` et la comparaison dit pourquoi (`ratio_not_written_because`) ;
  le verdict `below the clock's resolution` est celui de la règle commune (plus haut). **Changement
  de nom et de règle** : jusqu'à ce lot, le banc avait sa règle propre, dont le verdict
  `below the clock step` disait deux médianes chacune à ou sous sa résolution, quel que soit leur
  écart ; la première mesure (`bench/resultats/P1/prep-memoire.json`) a été lue ainsi, avec
  l'ancien texte de `noise_rule`, et reste telle quelle. Depuis le lot de nettoyage du
  2026-11-19, `noise_rule` commence par le texte commun de `bench/shared`
  (`noise_rule_text_with_the_clock` : « DEC-103, the noise rule of bench_runner between two
  medians (noise_gap), the step of the clock given: … »), suivi de ce qui est propre au banc
  (« , the step being the larger resolution of the two in the unit of the metric … ») ; avant :
  « DEC-103, the rule of bench_runner between two medians (noise_gap): a gap is read only past 2
  times the larger interquartile range of the two; otherwise: in the noise; both ranges zero and
  the gap under 1.5 ticks of the clock: below the clock's resolution, the tick being the larger
  resolution of the two in the unit of the metric … » ; le seuil
  publié (`noise_threshold`) est celui de `bench_runner::noise_threshold`, le même nombre. Aucun
  verdict ne change. Une comparaison
  qu'une question attend et qui n'a pu se faire (un build ou une partie non lancés, ou une valeur
  absente des réglages, comme 8 threads pour Q-A1 et Q-A2) est listée dans
  `result.unanswered_comparisons`. Ce qui n'est pas une comparaison de deux médianes (A5, A6,
  comptes de B, exactitude de E, pertes de G…) est rassemblé par question dans `result.readings`.
- **Un seul cœur performance, une classe de qualité de service : non demandés.** Comme
  `prep-maths` : il faudrait un appel au système (`pthread_set_qos_class_self_np`), donc
  du code `unsafe` ou une dépendance de plus. Les threads gardent la classe par défaut d'un
  programme lancé du terminal. À 12 threads (et 13 en G), des threads tombent forcément sur
  les 4 cœurs efficacité : c'est ce que mesure la demande à ce nombre de threads.
- **Cadre de mesure : diffère de la demande**, pour les raisons données dans la fiche de
  `prep-maths` (alternance des cas dans un processus, échantillons répartis sur des
  processus alternés, contrôles des résultats dans le même JSON), et ici en plus : les
  charges à plusieurs threads synchronisés par barrières, les processus neufs de A5, les
  allocateurs globaux par build. Les comptes d'allocations que `divan` aurait donnés
  viennent des trois allocateurs de comptage de la partie E.
- **Machine.** Celles de la partie commune des bancs : `bench/shared/README.md`, « Ce qu'elle
  fait, dans l'ordre » (refus d'un autre banc, d'un compilateur ou d'un arbre modifié, pause
  après les builds, attente d'une machine calme ; alimentation, mode d'énergie, pression
  thermique et charge relevées avant et après, et `machine_at_rest`), plus les conditions
  relevées après chaque lancement (ci-dessus, « Lancements »).
- **Affichage : sans objet.** Aucune charge ne dessine ni ne présente d'image.

### Ce que le système donne (Q-A1)

L'implémentation de `malloc` que macOS donne au processus ne se lit par aucune interface
sûre. Le banc relève, sans `unsafe`, la table des zones `malloc` du processus par
`/usr/bin/vmmap --summary <pid>` (section `MALLOC ZONE`), après l'allocation d'un bloc de
chaque taille des réglages (A1, A3, A4, A5), dans chaque build (`result.builds[].described.malloc_zones`).
Le nom des zones (`DefaultMallocZone`, et selon le système une zone « nano » ou « xzone »)
dit laquelle sert ; sous un allocateur Rust, elle ne montre que ce que le système alloue
pour lui-même.

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ne s'applique, et
aucun niveau de rendu. Ses propres réglages, chacun avec un défaut, tous lus et vérifiés
avant le verrou et le premier build ; les variables `T3DD_*` posées sont écrites dans le
résultat (`environment`), les valeurs effectives aussi (`bench_settings`). Une liste se
donne séparée par des virgules.

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_MEMOIRE_COMPLEMENTS` | aucun : la première mesure, entière | compléments à mesurer, parmi `q-a2` et `q-a3-bis` (voir « Les deux compléments ») ; posé, `T3DD_PREP_MEMOIRE_VARIANTS`, `_PARTS` et `_A5_MODES` sont refusés |
| `T3DD_PREP_MEMOIRE_VARIANTS` | les huit | builds à construire et lancer ; une partie des builds, des parties ou des modes de A5 nomme le résultat d'après elle (`prep-memoire-mimalloc3-A1.json`), jamais `prep-memoire.json` |
| `T3DD_PREP_MEMOIRE_PARTS` | toutes | parties (`A1`…`A6`, `B`, `C`, `D1`, `D2`, `E`, `F`, `G`) ; `A5` lance les processus neufs, qui relèvent A5 et A6 ; `A6` sans `A5`, des processus neufs qui ne relèvent que A6 ; une liste qu'aucun build choisi ne lance est refusée |
| `T3DD_PREP_MEMOIRE_RUNS` | 3 | passes : chaque lancement de chaque build une fois par passe ; au plus `A5_PROCESSES` et `D1_MONOTONY_PROCESSES`, et `RUNS × ROUNDS` au plus `SAMPLES`, `A3_CYCLES`, `B_FRAMES` et `B_COUNT_FRAMES`, chacun seulement si une partie qui l'emploie tourne |
| `T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS` | 2000 | pause avant chaque lancement, sauf avant un processus neuf qui en suit un autre, en ms |
| `T3DD_PREP_MEMOIRE_SAMPLES` | 21 | échantillons par cas (et par thread), et fenêtres de G, sur tous les lancements ; au moins 10 hors essai |
| `T3DD_PREP_MEMOIRE_ROUNDS` | 2 | tours qui alternent les cas d'une partie dans un lancement |
| `T3DD_PREP_MEMOIRE_SAMPLE_MS` | 10 | durée minimale d'un échantillon borné par le temps, en ms |
| `T3DD_PREP_MEMOIRE_WARMUP_MS` | 100 | échauffement d'un cas à chaque tour, en ms |
| `T3DD_PREP_MEMOIRE_SEED` | 20261117 | graine des tirages et de l'ordre des cas ; tout se tire de SplitMix64, le générateur commun aux bancs (`bench/shared/src/split_mix.rs`). L'ordre des lancements d'une passe : la graine, ou exclusif, le numéro de la passe multiplié par `PASS_MIX` (`0x2545_F491_4F6C_DD1D`, `src/main.rs` : une constante impaire qui sépare l'ordre de chaque passe ; toute valeur impaire conviendrait), sans étiquette. L'ordre des cas d'un groupe dans un lancement : la graine plus le numéro de la passe (addition modulo 2⁶⁴, `order_seed`), étiquetée du nom du groupe. Les tirages de C et de F : la graine, étiquetée `part C orders <N>`, `part F u64 <N>` ou `part F 32 bytes <N>` |
| `T3DD_PREP_MEMOIRE_A_THREADS` | `1,4,8,12` | threads de A1, A3, A4 |
| `T3DD_PREP_MEMOIRE_COUNTING_THREADS` | `1,8` | threads de A1 dans les builds de comptage |
| `T3DD_PREP_MEMOIRE_A1_SIZES` | `16,64,256,1024` ; avec des compléments, `16,64,256,512,1024,4096` | tailles de A1 et A2, en octets |
| `T3DD_PREP_MEMOIRE_A1_BATCH` | `1000` ; avec des compléments, `100,1000,10000` | allocations d'un lot de A1, une liste (un cas par lot) |
| `T3DD_PREP_MEMOIRE_A2_PAIRS` | `1,4` | paires producteur → consommateur |
| `T3DD_PREP_MEMOIRE_A2_QUEUE_CAPACITY` | 1024 | places de la file d'une paire |
| `T3DD_PREP_MEMOIRE_A2_OBJECTS_PER_SAMPLE` | 10000 | blocs par échantillon de A2 |
| `T3DD_PREP_MEMOIRE_A2_WARMUP_SAMPLES` | 3 | échantillons écartés de A2 à chaque tour |
| `T3DD_PREP_MEMOIRE_A3_TARGETS` | `262144,4194304,67108864` | tailles atteintes par croissance (A3, A4) |
| `T3DD_PREP_MEMOIRE_A3_ALTERNATE` | `122880,139264` | les deux tailles qui alternent (A3, A4), dans l'ordre donné, égales permises |
| `T3DD_PREP_MEMOIRE_A3_CYCLES` | 1000 | cycles par thread sur tous les lancements |
| `T3DD_PREP_MEMOIRE_A3_WARMUP_CYCLES` | 3 | cycles d'échauffement à chaque tour |
| `T3DD_PREP_MEMOIRE_A3_PUSH_BYTES` | 4096 | octets d'un ajout |
| `T3DD_PREP_MEMOIRE_A5_BYTES` | 1073741824 | mémoire allouée puis rendue (A5), en blocs entiers : ramenée au multiple de `A5_BLOCK_BYTES` qui la précède (voir « Partie A ») ; au moins un bloc |
| `T3DD_PREP_MEMOIRE_A5_BLOCK_BYTES` | 65536 | taille d'un bloc de A5 |
| `T3DD_PREP_MEMOIRE_A5_TIMES_MS` | `0,10,100,1000,1500,5000` | instants des relevés après la libération (1 500 ms : au-delà du délai de purge de mimalloc 3, voir Q-A3) |
| `T3DD_PREP_MEMOIRE_A5_PROCESSES` | 10 | processus neufs par mode et par build, sur tous les lancements ; au moins 10 hors essai |
| `T3DD_PREP_MEMOIRE_A5_MODES` | `idle,active` | modes de A5 de la première mesure ; ceux des compléments sont fixés par eux (`idle` et `active` pour le complément 1, `purge-zero` et `nudge` pour le 2) |
| `T3DD_PREP_MEMOIRE_A5_ACTIVITY_MS` | 1 | pas de l'activité des modes `active`, `purge-zero` et `nudge` |
| `T3DD_PREP_MEMOIRE_A5_ACTIVITY_BYTES` | 64 | bloc alloué à chaque pas de ces modes |
| `T3DD_PREP_MEMOIRE_A5_NUDGE_BYTES` | 67108864 | bloc du coup de pouce du mode `nudge` (64 Mio) |
| `T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS` | 1100 | délai du coup de pouce après la libération, en ms ; avec le complément 2, au plus le dernier instant de `T3DD_PREP_MEMOIRE_A5_TIMES_MS`, et, pour une mesure de ce complément, au plus 1 500 (l'instant que lit Q-A3 bis) |
| `T3DD_PREP_MEMOIRE_B_COUNTS` | `1000,100000` | objets par frame (K) |
| `T3DD_PREP_MEMOIRE_B_SIZES` | `16,64,256` | octets d'un objet (S), parmi 16, 32, 64, 128, 256, 512 |
| `T3DD_PREP_MEMOIRE_B_THREADS` | `1,4,8` | threads de B |
| `T3DD_PREP_MEMOIRE_B_FRAMES` | 1000 | frames mesurées sur tous les lancements |
| `T3DD_PREP_MEMOIRE_B_COUNT_FRAMES` | 100 | frames comptées dans un build de comptage, sur tous les lancements |
| `T3DD_PREP_MEMOIRE_B_WARMUP_FRAMES` | 20 | frames d'échauffement à chaque tour |
| `T3DD_PREP_MEMOIRE_B_FRAMES_PER_RESET_SAMPLE` | 20 | frames dont les remises à zéro (et prises de membre) s'additionnent en un échantillon |
| `T3DD_PREP_MEMOIRE_B_SMALL_SLICES` | 16 | petites tranches par frame |
| `T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MIN` | 1024 | plus petite tranche |
| `T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MAX` | 4096 | plus grande petite tranche |
| `T3DD_PREP_MEMOIRE_B_LARGE_SLICE` | 1048576 | la grande tranche |
| `T3DD_PREP_MEMOIRE_C_SIZES` | `16,64,256` | octets d'un élément (T), parmi 16 à 512 |
| `T3DD_PREP_MEMOIRE_C_COUNTS` | `1024,65536,1048576` | éléments (N) |
| `T3DD_PREP_MEMOIRE_C_BLOCK_BYTES` | 65536 | taille visée d'un bloc du témoin par blocs |
| `T3DD_PREP_MEMOIRE_D1_MONOTONY_CALLS` | 100000000 | appels de chaque horloge pour la monotonie, sur tous les processus ; au moins `D1_MONOTONY_PROCESSES × D1_MONOTONY_THREADS` (80 avec les défauts) : chaque processus et chaque thread en prend une part |
| `T3DD_PREP_MEMOIRE_D1_MONOTONY_THREADS` | 8 | threads de la monotonie |
| `T3DD_PREP_MEMOIRE_D1_MONOTONY_PROCESSES` | 10 | processus neufs de la monotonie, sur tous les lancements ; au moins 10 hors essai |
| `T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME` | `kern.memorystatus_vm_pressure_level` | lecture de D2, essayée par chaque build avant la mesure |
| `T3DD_PREP_MEMOIRE_D2_COUNT_READS` | 1000 | lectures comptées dans un build de comptage |
| `T3DD_PREP_MEMOIRE_E_EXACT_BLOCKS` | 1000 | blocs du travail connu |
| `T3DD_PREP_MEMOIRE_E_EXACT_GROW_BYTES` | 1048576 | taille atteinte par le `Vec` du travail connu |
| `T3DD_PREP_MEMOIRE_E_OTHER_THREADS` | 7 | threads qui allouent pendant le second compte |
| `T3DD_PREP_MEMOIRE_E_BUSY_BYTES` | 64 | bloc que ces threads allouent |
| `T3DD_PREP_MEMOIRE_F_COUNTS` | `1024,1048576` | clés (N) |
| `T3DD_PREP_MEMOIRE_G_WRITERS` | `1,4,8,12` | écrivains |
| `T3DD_PREP_MEMOIRE_G_WINDOW_MS` | 1000 | durée d'une fenêtre d'écriture |
| `T3DD_PREP_MEMOIRE_G_RECORDS_PER_WRITER` | 4096 | enregistrements d'un anneau ; la file partagée en a autant par écrivain |
| `T3DD_PREP_MEMOIRE_G_PACKET_WRITES` | 64 | écritures chronométrées ensemble (un paquet) |
| `T3DD_PREP_MEMOIRE_G_SINGLE_EVERY` | 16 | un paquet sur autant est chronométré écriture par écriture (au moins 2) |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

Restent des constantes, et c'est voulu, chacune pour sa raison :

- la taille d'un enregistrement de G (128 octets) : le type est dimensionné à la
  compilation ;
- les tailles des premières allocations de A6 (16 octets et 1 Mio) : elles sont
  chronométrées avant que les réglages puissent être lus ;
- les tailles d'objets que le programme sait construire (16 à 512 octets, puissances de
  deux) : chacune est un type construit à la compilation ;
- les 1 000 appels d'horloge par pas de D1 (`CALLS_PER_STEP`) : un pas dure des dizaines de
  µs, loin au-dessus du pas de l'horloge, et un échantillon en tient des centaines ;
- les tailles des blocs connus de E (16 octets × (1 + i mod 64), de 16 octets à 1 Kio) : la
  vérification veut des tailles connues et variées dans les petites classes d'un
  allocateur, pas une taille à régler ;
- la résolution et l'étendue de l'histogramme (exact sous 1 024 ns, 64 cases par
  puissance de deux, jusqu'à 2⁴¹ ns) : un pas relatif sous 1,6 % est plus fin que tout écart
  que lisent les questions (10 % au moins), et 2⁴¹ ns (environ 36 min) dépasse tout
  chronométrage du banc ;
- les deux seuils de Q-A4 (90 % de G couverts, 10 % de la mémoire libérée), le build
  (mimalloc 3) et le mode (`active`) qu'elle lit : ce sont ceux de la demande, tels quels ; les
  changer serait changer la question ;
- les cas de la règle de Q-A2 du complément 1 (8 threads ; 16, 64, 256 et 1 024 octets ; deux
  ordres ; lots de 1 000 ; A2 à 4 paires) et sa borne (moyenne géométrique sous 1), le seuil et
  l'instant de Q-A3 bis (90 % à 1 500 ms), l'ordre des voies (`purge-zero`, puis `nudge`), les
  builds et les modes de chaque complément : ceux de la demande, tels quels (écrits dans le
  résultat avec chaque règle) ; les changer serait changer la question ;
- la variable que pose le mode `purge-zero` et sa valeur (`MIMALLOC_PURGE_DELAY=0`) : c'est ce
  mode, pas un réglage ;
- l'alignement sur 128 octets de ce que chaque thread de B et de G écrit (`LINE_BYTES` et
  `OwnLine` de `kernels/src/harness.rs`) : un alignement se fixe à la compilation
  (`repr(align)` ne prend qu'un littéral, qu'un test relie à la constante) ; 128 octets est la
  ligne des puces Apple, lue sur la machine de mesure (`hw.cachelinesize`), et le banc refuse,
  après `--describe` et avant toute mesure, une machine dont la ligne serait plus large (un
  lancement de B ou de G aussi, en second filet) ; le nom `hw.cachelinesize` est
  celui que macOS donne à cette lecture, comme les chemins de `footprint` et `vmmap`.

Les tailles allouées avant la table des zones `malloc` (`--describe`) ne sont plus des
constantes : ce sont celles des réglages (A1, A3, A4, A5).

Les changements de l'horloge que lit `bench_runner::clock_step_ns` pour trouver son pas ne sont
plus une constante non plus : c'est le réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES`
(`dev.bench.clock_step_changes`, 1 000 par défaut, de 1 à 1 000 000, `bench/shared/README.md`).
Au défaut, assez pour voir les deux lectures d'un pas qui n'est pas un nombre entier de
nanosecondes (41 et 42 ns pour 41,67), dont la moyenne est le pas ; la lecture dure autant de pas
de l'horloge (au moins), soit environ 42 µs au défaut sur la machine de mesure du moment, et
alloue une fois un tampon de 8 octets par changement (environ 8 Kio au défaut), rendu avant toute
mesure (l'ancienne sonde n'allouait rien).

Options de la commande : `--trial` (essai à blanc, voir `bench/shared/README.md`) et
`--output <fichier>` : sans lui, une mesure écrit `bench/resultats/P1/prep-memoire.json`, ou,
avec des compléments, `bench/resultats/P1/prep-memoire-suite.json` (`bench_settings.default_output`) ;
un essai sans `--output` écrit `trial.json` dans son dossier brut (`bench/shared/`) ; jamais
par-dessus un fichier qui existe. La commande compile et
tourne **sous macOS seulement** (`vmmap`, `libproc`, `sysctl`, `footprint`, `pmset`,
`notifyutil`).

## Mesurer tout de suite sur une machine chargée (DEC-103)

Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --locked --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire --
```

Comme pour `prep-maths` : un autre banc ou un programme `prep-memoire-kernels` laissé par un
lancement interrompu fait toujours refuser ; le résultat dit `"machine_at_rest": false` et
pourquoi, avec la charge avant, après chaque lancement et après. Ce banc y est **plus
sensible** que `prep-maths` : les charges à 8 et 12 threads, la bande passante mémoire de A3
et les relevés de mémoire de A5 sont tous touchés par ce qui tourne à côté (la mémoire
qu'un autre programme prend ou rend ne change pas l'empreinte de ce processus, mais la
pression mémoire peut pousser le système à reprendre plus vite).

Cela ne vaut que pour la première mesure : une mesure des compléments
(`T3DD_PREP_MEMOIRE_COMPLEMENTS` non vide, hors `--trial`) refuse ces deux réglages, comme tout
réglage de l'attente ou du contrôle du repos (sortie 2, avant le verrou ; voir « Machine au
repos »), car leurs règles ne se lisent que sur une machine au repos.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `ns_per_pair` | ns | A1 : durée des lots ÷ paires allocation + libération ; A2 : durée du consommateur ÷ blocs reçus et libérés |
| `us_per_cycle` | µs | A3, A4 : remplissage + libération (ou `clear`) d'un cycle d'un thread, sans le relevé de l'empreinte |
| `footprint_growth_at_full_mib` | Mio | A3, A4 : empreinte du processus quand tous les tampons d'un cycle sont pleins, moins celle que relève le thread 0 au cycle 0 du tour, avant l'échauffement (threads et tampons d'ajout faits, aucun tampon de cycle) ; en A3, ce qu'un cycle plein coûte à l'empreinte, ce que l'allocateur garde de l'échauffement compris ; en A4, la capacité gardée |
| `footprint_kept_after_mib`, `resident_kept_after_mib` | Mio | A3, A4 : après un tour, moins avant lui (les valeurs absolues sont dans les notes du cas) |
| `returned_mib_footprint_at_<t>ms`, `returned_mib_resident_at_<t>ms` | Mio | A5 : pic − relevé à l'instant t |
| `returned_share_footprint_at_<t>ms`, `returned_share_resident_at_<t>ms` | part | A5 : (pic − relevé) ÷ (pic − avant l'allocation) |
| `reclaimable_<quand>_mib`, `dirty_<quand>_mib`, `swapped_<quand>_mib`, `footprint_by_tool_<quand>_mib` | Mio | A5 : totaux du processus selon `/usr/bin/footprint` (colonnes `Reclaimable`, `Dirty`, `(Swapped)`, total d'empreinte), `<quand>` = `before_allocation` ou `at_<t>ms` (le dernier instant, après ses autres relevés) ; `null` si l'outil échoue |
| `footprint_by_tool_less_phys_footprint_<quand>_bytes` | octets | A5 : total d'empreinte de l'outil − `phys_footprint` qu'il lit (0 attendu) |
| `reclaimable_gain_share_of_kept_resident_at_<t>ms` | part | A5 : (`Reclaimable` au dernier instant − avant l'allocation) ÷ G, G = empreinte rendue − résident rendu à cet instant ; `null` si G est sous 10 % de la mémoire libérée ou si un relevé a échoué, avec la raison dans les notes |
| `q_a4.rows[].g_mib`, `reclaimable_rise_mib`, `covered_share_of_g`, `verdict` | Mio, Mio, part, — | Q-A4, mimalloc 3, par mode, statistiques sur les processus : G ; hausse de `Reclaimable` ; la part ci-dessus ; la règle de la demande appliquée aux médianes |
| `release_ms` | ms | A5 : durée de la libération des blocs |
| `nudge_at_ms`, `nudge_us` | ms, µs | A5, mode `nudge` : quand le coup de pouce est parti après la libération ; sa durée (allocation du bloc, une écriture, libération, et la purge que cette libération déclenche) |
| `first_small_allocation_us`, `first_large_allocation_us` | µs | A6 : première allocation de 16 octets, puis de 1 Mio (allocation et une écriture), faites par `main` |
| `bytes_allocated_before_main`, `bytes_live_at_main` | octets | A6, build `count-cap` : octets alloués par le démarrage de Rust avant `main`, libérés ou non, puis encore vivants, lus par le compteur à la première ligne de `main` |
| `start_to_main_us` | µs | A6 : du lancement du processus (`proc_pidinfo`, à la µs) à l'entrée de `main` |
| `footprint_at_main_mib`, `resident_at_main_mib`, `footprint_after_first_allocations_mib`, `resident_after_first_allocations_mib` | Mio | A6 |
| `ns_per_object` | ns | B : durée des K allocations d'objets d'un thread dans une frame ÷ K (résolution : le pas ÷ K) |
| `slices_us_per_frame`, `reset_us_per_frame` | µs | B : les 17 tranches d'un thread (résolution : le pas) ; la remise à zéro (par thread, ou celle du thread 0 pour une arène partagée), somme sur `B_FRAMES_PER_RESET_SAMPLE` frames ÷ elles, groupes entiers seulement (résolution : le pas ÷ les frames du groupe) |
| `member_take_and_give_back_us_per_frame` | µs | B, arènes partagées : prise et rendu d'un membre par un thread (deux chronométrages par frame, chacun avec une lecture de l'horloge), somme sur les mêmes frames ÷ elles |
| `live_bytes_kept_after_reset` | octets | B, builds de `cap` et `stats_alloc` : octets du tas vivants après le tour, moins avant |
| `global_allocations_per_frame`, `global_bytes_per_frame` | nombre, octets | B, builds de comptage : allocations (et octets) du tas global pendant une frame, tous threads ensemble |
| `footprint_kept_after_reset_mib`, `resident_kept_after_reset_mib` | Mio | B : après la dernière remise à zéro d'un tour, tout encore vivant, moins avant le tour |
| `<opération>_ns_per_op` | ns | C, F : durée d'une opération sur toute la séquence ÷ opérations |
| `worst_insert_us`, `worst_growing_insert_us`, `growths_per_fill` | µs, nombre | C : pire insertion, pire insertion qui fait grandir, croissances d'un remplissage |
| `growing_insert_ns` | ns | C : histogramme des insertions qui ont fait grandir (99e centile) |
| `stale_handles_answered_after_reuse` | nombre | C : handles périmés qui trouvent une valeur après réutilisation de leur emplacement |
| `ns_per_call` | ns | D1 : durée de 1 000 appels ÷ 1 000 |
| `backward_readings`, `ns_per_call_all_threads` | nombre, ns | D1, monotonie, un par processus : lectures inférieures à la précédente du même thread ; durée × threads ÷ appels |
| `us_per_read`, `allocations_per_read`, `bytes_per_read` | µs, nombre, octets | D2 |
| `exact` | 0 ou 1 | E : le compteur avance de ce que sa bibliothèque documente (voir partie E) |
| `made_write_ns` | ns | G, un échantillon par fenêtre : médiane des paquets de la fenêtre où aucune écriture n'est refusée (une écriture de la file pleine par-dessus son plus ancien est faite, et reste) ÷ écritures d'un paquet ; ce que lit Q-G1 |
| `made_packet_share` | part | G, par fenêtre : paquets gardés par `made_write_ns` (aucun refus) ÷ tous les paquets chronométrés ensemble ; 1 pour la file partagée, qui ne refuse jamais (dans `result.readings`) |
| `write_ns` | ns | G, un échantillon par fenêtre : médiane de tous les paquets de la fenêtre ÷ écritures d'un paquet, pour information |
| `made_single_write_ns`, `refused_single_write_ns` | ns | G : histogrammes des écritures chronométrées seules (un paquet sur `G_SINGLE_EVERY`), faites (écrasement compris) ou refusées ; 99e centile |
| `lost_share`, `reader_records_per_s` | part, enregistrements/s | G, par fenêtre : perdus ÷ écrits ; lus ÷ durée du lecteur |
| `clock_pair_ns` | ns | G : deux lectures de l'horloge l'une après l'autre |
| `comparisons[].ratio_b_over_a`, `verdict` | — | rapport des médianes (`null` si la médiane de `a` est sous sa résolution, avec la raison) ; `a faster`, `b faster`, `in the noise` ou `below the clock's resolution` selon la règle commune du bruit (`below the clock step` : un verdict possible de l'ancienne règle, absent de la première mesure) |
| `comparisons[].clock_tick` | l'unité de la grandeur | le pas que lit la règle du bruit : la plus grande des deux résolutions ; `null` sans résolution |
| `resolution` (de chaque grandeur) | son unité | pas de l'horloge ÷ opérations de l'échantillon le plus grossier réellement fait (la plus grande sur les lancements) |

## Ce que chaque mesure tranche, et la règle qui décidera

Recopiées de la demande ; le banc donne les chiffres, le design applique la règle.

| Question | Ce que le banc donne | Règle de décision (demande) |
|----------|----------------------|-----------------------------|
| Q-A1 : mimalloc (imposé) reste-t-il le défaut ? | `comparisons` « Q-A1 » (système face à mimalloc 3, A1 à A3, 8 threads) ; `readings` A5 | mimalloc reste, sauf si l'allocateur du système est **dans le bruit ou plus rapide** sur A1 à A3 à 8 threads **et** rend la mémoire au moins aussi vite (A5) : la question remonte alors au mainteneur |
| Q-A2 : version 3 ou version 2 ? | « Q-A2 » (A1, A2 à 8 threads) ; A5 des deux ; au calme, le complément 1 : « Q-A2 (complement 1) » et `result.rules_of_the_complements.q_a2_combination` | la 3, sauf si la 2 est **au moins 10 % plus rapide** sur A1 et A2 à 8 threads sans rendre la mémoire moins vite. (DEC-130 : sauf si la 2 gagne au-delà du bruit en moyenne, par la règle de combinaison du complément 1, appliquée par la commande ; DEC-129 : lue sur la mesure au calme) |
| Q-A3 bis : la purge provoquée rend-elle la mémoire ? | complément 2 : A5 de mimalloc 3, modes `purge-zero` et `nudge` ; « Q-A3 bis (complement 2) » (A3, A4) ; `result.rules_of_the_complements.q_a3_bis` | une voie convient si elle rend **au moins 90 %** de la mémoire libérée en empreinte **à 1,5 s**, si « réutilisable » se vérifie comme Q-A4, et, pour `purge-zero`, si A3 et A4 ne sont pas plus lents hors du bruit qu'au délai par défaut ; la première qui convient, dans l'ordre de la question 11 ; aucune : la question 11 revient au mainteneur (appliquée par la commande) |
| Q-A3 : forcer le retour au système ? | A5 de mimalloc 3, `returned_share_footprint_at_1000ms` et `_at_1500ms` (l'empreinte, pas le résident : voir « Q-A4 »), deux modes : le relevé de 1 000 ms tombe sur le délai de purge lui-même, celui de 1 500 ms le passe | non si mimalloc 3 rend **au moins 90 %** de la mémoire libérée dans son délai de purge par défaut (1 s : `purge_delay` vaut 1 000 ms dans `c_src/mimalloc/v3/src/options.c` du paquet `libmimalloc-sys` 0.1.49, qui embarque la 3.3.2 ; relu pour ce banc) ; sinon la demande remonte au mainteneur |
| Q-A4 : « réutilisable » suffit-il ? | `result.q_a4` : A5 de mimalloc 3, mode `active`, à 5 000 ms, par processus G = F − R (`returned_mib_footprint_at_5000ms` moins `returned_mib_resident_at_5000ms`), la hausse de `Reclaimable` (`reclaimable_at_5000ms_mib` moins `reclaimable_before_allocation_mib`) et la part de G qu'elle couvre ; leurs médianes et la règle appliquée (le mode `idle` pour information) ; voir plus bas | « réutilisable » reste si la hausse de `Reclaimable` couvre **au moins 90 %** de G ; sinon la question remonte au mainteneur ; **sans objet** si G est sous **10 %** de la mémoire libérée, et le résultat le dit |
| Q-B1 : bumpalo suffit-elle ? | « Q-B1 » (`ns_per_object` face à bumpalo) ; `readings` des allocations par frame | oui, sauf si une autre est **au moins 20 % plus rapide** par allocation **et** n'alloue rien dans le tas global en régime établi. (DEC-130 : plus rapide au-delà du bruit ; aucune ne l'est, sur aucune grandeur : verdict inchangé) |
| Q-B2 : coût des arènes partagées | « Q-B1, Q-B2 » | information, aucun choix |
| Q-B3 : arène face à la capacité gardée | « Q-B3 » | information, aucun choix |
| Q-C1 : pool sûr chez nous ou `slotmap` ? | « Q-C1 » (témoin à plat face à `SlotMap` et `DenseSlotMap`) | chez nous si le témoin sûr est **à 10 % près** de `slotmap` sur la lecture et le parcours. (Tranchée par DEC-129, lue avec DEC-130 : chez nous ; chaque opération où `slotmap` est plus rapide au-delà du bruit se corrige, en reprenant au besoin son idée ; `bench/pool`, lot L9 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, vérifie qu'il n'en reste aucune) |
| Q-C2 : blocs face au plat ; coût d'une croissance | « Q-C2 », dont `worst_growing_insert_us` | les blocs restent si leur lecture et leur parcours sont **à 10 % près** de la forme à plat ; le pire temps d'une insertion qui fait grandir est publié pour les deux formes (D15). (DEC-130 : chaque forme gagne sur un point au-delà du bruit, la forme à plat en lecture et en parcours, les blocs à la croissance ; on combine : blocs par défaut, forme à plat au choix par pool ; même résultat que la première lecture) |
| Q-D1 : quelle source de temps ? | « Q-D1 » ; `readings` de la monotonie et des threads | `std` sauf si `quanta` est **au moins 2 fois moins cher** par appel, monotone, sans thread de fond. (DEC-130 : moins cher au-delà du bruit ; il l'est de 13,4 fois : verdict inchangé) |
| Q-D2 : coût d'une lecture de la pression | `readings` D2 | le défaut de `memory.pressure.poll_interval_ms` reste à 1 s si une lecture coûte **moins de 100 µs** ; sinon il devient l'intervalle qui ramène la lecture à 0,01 % d'un cœur ; les allocations par lecture sont publiées |
| Q-E1 : quel compteur pour tout le processus ? | `readings` E (`exact`, seul) ; « Q-E1 » (surcoût) | celle qui compte juste ; à exactitude égale, celle qui enveloppe mimalloc |
| Q-E2 : `allocation-counter` par thread | `readings` E (`exact`, parmi 7 threads) ; « Q-E2 » | il sert les tests par thread s'il compte juste ; son coût est publié, sans seuil |
| Q-F1 : quel hachage par défaut ? | « Q-F1 » | le plus rapide hors du bruit sur la recherche ; à égalité, `foldhash` |
| Q-G1 : anneau par thread ou file partagée ? | « Q-G1 » (`made_write_ns`, un échantillon par fenêtre : le coût d'une écriture faite) ; pour information, `write_ns` (tous les paquets) ; `readings` G (99e centile d'une écriture seule, faite ou refusée ; pertes ; lecteur) | l'anneau par thread, sauf si la file partagée est **à 10 % près** par écriture à 8 et à 12 écrivains. (DEC-130 : sauf si la file partagée est plus rapide au-delà du bruit ; mesuré dans le bruit, l'anneau reste et `bench/journal` remesure) |

**Q-A4 : la règle de la demande, appliquée par le banc.** Sur macOS, mimalloc rendrait la
mémoire en « réutilisable » (`MADV_FREE_REUSABLE`) : l'empreinte baisserait, la mémoire
résidente resterait tant que le système ne la reprend pas. C'est **attendu d'après la lecture
de mimalloc, à confirmer par A5** : dans le paquet `libmimalloc-sys` 0.1.49,
`c_src/mimalloc/v3/src/prim/unix/prim.c` (`_mi_prim_decommit`, `madvise` avec
`MADV_FREE_REUSABLE` sous macOS, commentaire « immediate rss accounting ») et
`c_src/mimalloc/v3/src/options.c` (`purge_decommits` à 1 par défaut) ; la version 2 fait de
même (`c_src/mimalloc/v2/src/prim/unix/prim.c` et `c_src/mimalloc/v2/src/options.c`). La
formule de l'ancienne demande (« de ce que le résident a rendu, la part que l'empreinte
garde ») n'aurait alors pas de dénominateur ; elle ne servait plus, et le banc ne la calcule
plus. La demande l'a remplacée (2026-11-17) par une règle sur ce que macOS expose : G = F − R,
ce qui a quitté l'empreinte en restant résident, 5 s après la libération (F, l'empreinte
rendue ; R, le résident rendu) ; et la mémoire que le système tient pour **reprenable** dans
le processus, qu'il reprend sans l'écrire ni la compresser.

- **Le relevé.** Dans chaque processus neuf de A5, de chaque build et dans les deux modes, le
  programme mesuré lance `/usr/bin/footprint --pid <son pid> -f bytes -w --json <fichier>`
  (sans `unsafe`, comme `vmmap`) et relit le JSON en Rust sûr ; les deux fichiers restent dans
  le dossier brut, à côté de la sortie du lancement (`<lancement>.footprint-before-allocation.json`,
  `<lancement>.footprint-at-5000ms.json`). Lu sur la machine de mesure (macOS 27.0,
  `man footprint`) : la colonne `Reclaimable` est « la mémoire résidente marquée explicitement
  disponible pour un réemploi (`madvise` avec `MADV_FREE`, mémoire purgeable volatile), que le
  système peut reprendre à tout moment sous pression » ; `Dirty` est l'empreinte (« l'empreinte
  d'un processus est le total de sa mémoire Dirty »), `(Swapped)` en est la part compressée ou
  sortie sur disque. Sans `-w`, la sortie texte n'a pas la colonne `(Swapped)` ; le JSON ne
  s'écrit que dans un fichier (essayé sur `/dev/stdout` : vide). Le JSON donne, pour le
  processus (`processes[]`, par son numéro), chaque colonne par catégorie de mémoire
  (`categories`, chacune avec `dirty`, `swapped`, `clean`, `reclaimable`, `wired`), le total
  d'empreinte (`footprint`) et le `phys_footprint` que l'outil lit lui-même (`auxiliary`), en
  unités de `bytes per unit` (1). Le banc fait le total d'une colonne en additionnant ses
  catégories ; une catégorie `total`, que l'outil n'écrit que par moments, est laissée de côté.
  Le banc garde `Reclaimable`, `Dirty`, `Swapped` et le total d'empreinte, et vérifie à chaque
  relevé que ce total égale `phys_footprint` (`footprint_by_tool_less_phys_footprint_*_bytes`,
  0 attendu). Deux relevés par processus : avant l'allocation (avant même le relevé `before`,
  pour que ce que le lancement de l'outil laisse dans le processus soit dans tous les relevés),
  et au dernier instant (5 000 ms), une fois faits les relevés de `libproc` et `memory-stats` de
  cet instant : aucun ne tombe dans un temps chronométré ni entre deux relevés. Les instants du
  second sont dans les notes du cas (`footprint_tool`). Si l'outil manque ou échoue, chaque
  relevé vaut `null`, la raison est dans les notes, et le résumé le garde (`count` 0,
  `failed_readings`).
- **Ce que le programme publie**, par processus :
  `reclaimable_gain_share_of_kept_resident_at_5000ms`, la hausse de `Reclaimable` entre les
  deux relevés ÷ G (G = empreinte rendue − résident rendu à 5 000 ms) ; `null` quand G est sous
  10 % de la mémoire libérée, ou qu'un relevé a échoué, avec la raison dans les notes
  (`gain_share_null_because`).
- **La règle**, appliquée par la commande (`result.q_a4`), par processus puis sur les médianes :
  G, la hausse de `Reclaimable` entre les deux relevés, et la part de G qu'elle couvre (la
  grandeur ci-dessus).
  « Réutilisable » reste si cette part vaut **au moins 90 %** ; sinon la question remonte au
  mainteneur ; si G est sous **10 %** de la mémoire libérée (celle des blocs entiers de A5,
  `T3DD_PREP_MEMOIRE_A5_BYTES` ramenée au multiple du bloc),
  la règle est **sans objet** et le résultat le dit (ce qui n'a pas quitté l'empreinte relève
  de Q-A3). Les deux seuils sont ceux de la demande, tels quels (constantes citées de la
  commande, écrites dans le résultat : `cover_share`, `moot_share` ; la commande donne le
  second au programme, `q_a4_moot_share`, qui en a besoin pour son `null`). Elle se lit sur mimalloc 3 en mode
  `active` ; le mode `idle` est publié pour information. L'instant est le dernier de
  `T3DD_PREP_MEMOIRE_A5_TIMES_MS` (5 000 ms par défaut : les 5 s de la demande).

Les relevés de `footprint` sont faits aussi dans les autres builds (dans `readings` A5), pour
information.

**Q-A3 se lit sur l'empreinte, pas sur le résident** : `returned_share_footprint_at_1000ms` et
`_at_1500ms`. Sous macOS, la mémoire rendue en « réutilisable » sortirait de l'empreinte (ce
que le système compte au processus) sans sortir du résident — attendu d'après la lecture de
mimalloc (les fichiers cités plus haut, « Q-A4 »), à confirmer par A5 ;
`returned_share_resident_*` ne dirait donc pas ce que mimalloc rend : il est publié pour
information.

**Essai restreint de Q-A4** (`--trial`, `T3DD_PREP_MEMOIRE_PARTS=A5`,
`T3DD_PREP_MEMOIRE_VARIANTS=mimalloc3,mimalloc2,system`, 3 processus par mode, machine pas au
repos : pas une mesure, aucun chiffre publié). Il a vérifié que le relevé de `footprint` se
fait dans chaque processus et que la règle s'applique de bout en bout. Ce que la fiche disait
avant de la mémoire « réutilisable » venait de la lecture du code de mimalloc, pas d'un
relevé : les essais à blanc d'avant ne relevaient que jusqu'à 100 ms. Si la vraie mesure
trouvait que mimalloc 3 ne rend rien, ni en empreinte ni en résident, 5 s après la
libération, la règle de Q-A4 serait sans objet et Q-A3, qui se lit sur l'empreinte, ne
trouverait pas ses 90 % : les deux questions seraient alors à reprendre par l'auteur de la
demande.

## Ce qui manque, ou diffère de la demande

- **A1 à A3 « à 12 threads » sur 8 cœurs performance + 4 efficacité** : mesuré tel que
  demandé ; le placement des threads n'est pas maîtrisé (aucun appel de qualité de service
  sans `unsafe`).
- **A2 « 4→4 »** : lu comme quatre paires indépendantes, chacune sa file. Une seule file
  pour les quatre mesurerait surtout la dispute sur la file.
- **A6, « coût de la première allocation »** : celle que fait `main`, pas la première du
  processus — le démarrage de la bibliothèque standard peut allouer avant `main`, et cela ne
  se mesure pas sans s'insérer avant lui. Le temps du lancement à `main`
  (`start_to_main_us`) contient ce qui s'y fait, dont l'initialisation de chaque allocateur :
  celle de mimalloc par son constructeur, celle de jemalloc et de snmalloc par la première
  allocation du démarrage de Rust.
- **Q-A4, la mémoire rendue « fermement »** : le banc mesure le défaut de mimalloc, comme la
  demande. D'après la lecture de mimalloc (à confirmer par A5), aucune de ses options ne la
  rendrait fermement sur macOS : `purge_decommits` (`MIMALLOC_PURGE_DECOMMITS`) vaut déjà 1
  par défaut (`c_src/mimalloc/v3/src/options.c`), et la purge y passerait par
  `MADV_FREE_REUSABLE` (`c_src/mimalloc/v3/src/prim/unix/prim.c`, dans le paquet
  `libmimalloc-sys` 0.1.49), qui laisse au système le soin de reprendre les pages. La rendre fermement
  demanderait un autre appel au système, hors des options de mimalloc, donc du code `unsafe`
  dans une crate-frontière : hors de ce banc. Voir aussi plus haut, « Q-A4 : la règle de la demande, appliquée par le
  banc ».
- **Forcer la purge (`mi_collect`)** : appel C, donc `unsafe` ; non mesuré, et Q-A3 n'en a
  pas besoin (elle demande ce que le défaut rend). Le mode `collect` de la demande (par
  `brk_alloc`) n'est pas construit : elle le réserve au cas où les deux voies du complément 2
  échouent.
- **Le coup de pouce n'écrit qu'un octet** de son bloc de 64 Mio : la demande veut que mimalloc
  prenne et rende ses propres pages, pas que l'empreinte monte de 64 Mio entre deux relevés.
- **L'option de mimalloc n'est pas relue dans mimalloc** (`mi_option_get` est un appel C) : le
  banc prouve que le processus a reçu la variable, et l'effet se lit dans les relevés (voir
  « Les deux compléments »).
- **Quelle implémentation de `malloc` le système donne** : lue indirectement par la table
  des zones de `vmmap` (voir plus haut), aucune interface sûre ne la nomme.
- **`stats_alloc` et `allocation-counter` n'enveloppent pas mimalloc** : sur Rust stable,
  ils ne le peuvent pas sans `unsafe` (le constructeur `const` de `StatsAlloc` générique est
  réservé à `nightly`, `allocation-counter` fixe son allocateur). Leur surcoût se lit donc
  face à l'allocateur du système ; seul `cap` enveloppe mimalloc 3.
- **`stats_json` de mimalloc** : relu à la fin de chaque processus de A5 du build
  `mimalloc3` (`readings` A5, dans les notes de chaque cas), pour dire quels champs un build
  sans statistiques de mimalloc remplit (information demandée par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/013-core-vider-les-caches-du-moteur-sur-c.md` §6.4).
- **`criterion` et `divan` ne sont pas employés** (voir « Protocole »).
- **Les échantillons bruts ne sont pas dans le résultat committé** : A1 à A4 en produisent
  environ 230 000 par build d'allocateur (A3 et A4 : 1 000 cycles × 25 threads-cas ×
  4 tailles × 2 charges ; plus les relevés d'empreinte et A1), plus d'un million sur les cinq
  builds d'allocateur. Ils sont dans les JSON de chaque lancement, dans le dossier brut ; le
  résultat porte leurs statistiques et leur nombre.
- **Moins de 10 relevés** : la mémoire gardée après la remise à zéro de B
  (`*_kept_after_reset_mib`, `live_bytes_kept_after_reset`) est relevée une fois par tour,
  soit `RUNS × ROUNDS` fois (6 par défaut). Ce n'est pas une comparaison de médianes : elle
  est rassemblée dans `result.readings`, et ses 6 relevés ne suffisent pas à la règle de
  bruit. Toutes les autres grandeurs ont au moins 10 échantillons dans une mesure.
- **Q-E, surcoût d'un compteur** : comparé dans le lancement `counting-a1` (A1 à 1 et 8
  threads), le même pour le compteur et pour l'allocateur qu'il enveloppe ; A1 du lancement
  `allocators` ne sert qu'à Q-A1, Q-A2 et aux références.
- **Rust 1.100.0 au lieu de 1.99.1** : le banc a été écrit et relu en 1.99.1 ; il passe en
  1.100.0 avec le dépôt (DEC-118) ; ses contrôles et un essai à blanc sont refaits dans cette
  version, sur `b1cc45c` (voir « Essai à blanc »). La demande ne nomme pas de version.
- **`extended` pour mimalloc 2** : la demande ne prend `extended` que pour mimalloc 3 (lire
  `stats_json`) ; le banc l'allume aussi pour mimalloc 2 (et pour `count-cap`), afin que le
  programme lise la version qu'il exécute (`version`, voir « Après chaque build »). Dans le
  paquet `libmimalloc-sys` 0.1.49, `extended` n'ajoute que des déclarations côté Rust
  (`src/extended.rs`, et la dépendance `cty`) : `build.rs` ne la lit pas, le code C construit
  est le même.
- **`libmimalloc-sys` 0.1.49** : `kernels/Cargo.lock` résout `libmimalloc-sys` 0.1.49 (la
  version dont dépend `mimalloc` 0.1.52), et non une 0.1.52 à relire comme le pense la
  demande : le code C construit est celui qu'elle a lu.
- **Témoins de la partie C** : une centaine de lignes chacun, plus que la « quarantaine de
  lignes » annoncée, parce qu'ils offrent aussi le parcours, la capacité et les tests ; leur
  forme est celle de la demande.

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-memoire.json` (les compléments :
`bench/resultats/P1/prep-memoire-suite.json`, même forme) :

- l'enveloppe de `bench/shared/` : banc, essai ou non, machine au repos ou non et pourquoi,
  date, commit, changements de l'arbre, commande rejouable depuis la racine, réglages
  `T3DD_*` posés, machine et OS, réglages effectifs, programmes mesurés, attente,
  conditions avant et après, compilateurs vus, durées ;
- `result.toolchain` (rustc, cargo, compilateur C, cmake), `result.resolved_versions` ;
- `result.builds[]` : build, feature, parties, commande de build rejouable, et ce que le programme
  dit de lui-même (`described`) : allocateur, compteur, version de mimalloc, extensions, assertions
  de débogage, options de mimalloc reçues (`allocator_environment`), zones `malloc` ; le pas de
  l'horloge (`clock_step_mean_ns`, celui des résolutions ; `clock_step_median_ns` et
  `clock_step_smallest_ns` avant ce lot, `clock_step_ns`, le plus petit écart seul, dans la
  première mesure) ;
  l'alignement de B et G (`own_line_bytes`) et la ligne de la machine (`machine_cache_line_bytes`,
  ou `machine_cache_line_error` quand sa lecture échoue), absents de la première mesure ; la lecture
  de la pression de D2 (`pressure_reading` : `name`, et `value`, un entier, ou `error`), dont
  `value` était un texte dans la première mesure (`"Int(1)"`) ;
- `result.launches[]` : chaque lancement réussi, son build, ses parties, les conditions
  après lui ; `result.failed_launches[]` : ceux qui ont échoué, pourquoi, leurs paramètres ;
- `result.comparisons[]` : question, partie, paramètres, métrique, `a`, `b`, médianes,
  écarts interquartiles, 99e centiles, résolutions, pas lu par la règle
  (`clock_tick`), rapport (ou pourquoi il manque), seuil de bruit, verdict ; `result.unanswered_comparisons[]` : celles qu'une question attend et
  qui n'ont pu se faire ;
- `result.readings[]` : par question, les relevés qui ne se comparent pas deux à deux
  (médiane, 99e centile, extrêmes, nombre, relevés échoués) ;
- `result.q_a4` : la règle de Q-A4, sa source et ses seuils, l'instant, et pour chaque mode de A5 de
  mimalloc 3 la mémoire libérée qu'ont écrite ses processus (`rows[].freed_mib`, en Mio, ou `null`
  quand aucun processus ne l'a écrite, ou pas pareil), les statistiques de G, de la hausse de
  `Reclaimable` et de la part couverte, et le verdict ; le niveau du haut n'a plus de `freed_mib`
  (la première mesure l'y écrivait une fois, calculé sur `A5_BYTES`) ;
- `result.plan` (`first measure` ou `complements`), `result.complements` ; avec les
  compléments, `result.environment_set_by_the_bench` (l'exception de `MIMALLOC_PURGE_DELAY=0` et
  ses lancements) et `result.rules_of_the_complements` : `q_a2_combination` (les douze cas,
  leurs médianes, écarts interquartiles, seuils de bruit, verdicts et rapports, la moyenne
  géométrique, la condition sur la mémoire, le verdict) et `q_a3_bis` (par voie : la part rendue
  à 1,5 s, la règle de Q-A4, le coût sur A3 et A4, si elle convient ; le choix) ; chaque lancement
  porte `allocator_environment_given` ;
- `result.cases[]` : chaque cas de chaque build (`partie/candidate/paramètres`), ses
  métriques résumées (médiane, quartiles, écart interquartile, 99e centile, extrêmes,
  nombre, relevés échoués, unité, résolution) et ses notes.

Les chemins sous le dossier personnel y sont écrits `<home>`, le nom d'utilisateur
`<user>`.

## Seuils

Aucun seuil de critère. Les règles de décision sont celles de la demande, recopiées
plus haut ; le banc donne les chiffres et le verdict de bruit, il ne tranche pas, sauf là où la
demande lui demande d'appliquer sa règle : Q-A4, et les règles des deux compléments (Q-A2 au
calme, Q-A3 bis), appliquées telles qu'elles sont écrites, sans seuil relatif de plus
(DEC-130).

## Durée

Estimée sur la construction du banc et l'essai à blanc, puis **mesurée** par la première mesure
(2026-11-18, `bench/resultats/P1/prep-memoire.json`) : 2 087 s de mesure (34 min 47 s,
`seconds.run`) et 256 s de builds, de pause et d'attente (4 min 16 s,
`seconds.build_cooldown_and_wait`), sous l'estimation qui suit.

- **Builds** : huit builds en LTO complète avec leurs bibliothèques C, sur un dossier de
  build partagé (les dépendances communes ne se construisent qu'une fois) ; 3 min 30 s à
  l'essai à blanc du 2026-11-17, en Rust 1.99.1, avant ce partage, sur une machine où
  d'autres sessions compilaient. Puis 60 s de pause et l'attente réglée.
- **Mesure**, par ordre de poids :
  - A3 et A4 : environ 25 à 30 min pour les cinq allocateurs. Le cas de 64 Mio domine :
    1 000 cycles par thread, chacun de l'ordre de 10 à 100 ms selon le nombre de threads,
    puisque la bande passante mémoire se partage.
  - A5 : environ 9 min (10 processus × 2 modes × 5 allocateurs × environ 5,5 s).
  - B : environ 7 min ; C : environ 3 min.
  - G : environ 3 min (8 cas × 21 fenêtres × 1,1 s).
  - A1, A2, D, E, F et les builds de comptage : environ 5 min ensemble.
  - Pauses entre lancements : environ 2,5 min, au plus 3 min (par passe, les 14 lancements
    des charges, et les processus neufs qui suivent l'un d'eux, au plus 14 ; × 3 passes ×
    2 s).
  - **Total : 50 à 65 minutes.**
- Pour l'abréger, réduire d'abord `T3DD_PREP_MEMOIRE_A3_TARGETS` ou
  `T3DD_PREP_MEMOIRE_A3_CYCLES` (au prix de s'écarter de la demande, ce que le résultat
  écrit).
- **Les corrections de l'audit du 2026-11-17** ne changent pas ces estimations : l'alignement de
  G et de B (ME-1, ME-2) ne change ni le nombre de cas ni leur durée, bornée par les réglages
  (fenêtres, frames), et ajoute une lecture `sysctl` au `--describe` et une par lancement de B ou
  de G ; A5 (ME-3) alloue ce qu'il
  allouait déjà ; A6 (ME-4) lit un compteur à l'entrée de `main` dans
  `count-cap`, qui lance pour cela quelques processus neufs de plus (une fraction de seconde
  chacun) ; G (ME-5) chronomètre ses paquets par la boucle de la première mesure et ne les trie
  qu'après ; C et F (ME-6) rangent leurs clés hors du chrono : une copie de
  N handles par séquence de C (de l'ordre d'une insertion de plus, dans le temps non chronométré
  d'un échantillon, qui dure toujours au moins 10 ms : un peu moins de séquences par
  échantillon, pas plus de durée), une seule fois par taille pour F ; la lecture du pas de
  l'horloge (ME-8, `bench_runner::clock_step_ns` depuis) dure 1 000 fois le pas de l'horloge
  par programme (au moins), soit environ 42 µs sur la machine de mesure du moment (un pas de
  41,67 ns), au démarrage de chacun, hors de tout relevé.

**Les deux compléments**, estimés de même, **pas mesurés** (aucun chiffre d'essai n'entre
ici) :

- **Builds** : deux (mimalloc 3 et 2), sur le dossier de build partagé : environ 2 min ; puis
  60 s de pause et l'attente d'une machine calme (0 à 10 min).
- **Mesure**, par ordre de poids :
  - A3 et A4 de mimalloc 3, deux fois (délai par défaut, délai à zéro) : de l'ordre de 8 à
    12 min, deux fois la part d'un allocateur dans l'estimation de la première mesure ;
  - A5 : 60 processus neufs (complément 1 : 10 × 2 modes × 2 builds ; complément 2 : 10 ×
    2 modes), environ 5,5 s chacun : environ 5,5 min ;
  - A1 : 144 cas par build (6 tailles × 2 ordres × 3 lots × 4 nombres de threads), chacun
    100 ms d'échauffement et 3 ou 4 échantillons de 10 ms par tour, 2 tours, 3 passes, 2 builds :
    environ 4 min ;
  - A2 et les pauses entre lancements : environ 1 min.
  - **Total : 20 à 30 minutes**, plus les builds et l'attente.

## Pièges connus

- La machine qui travaille à côté (DEC-103) : voir plus haut ; la dispersion le montre.
- La limitation thermique : A3 à 12 threads chauffe la puce pendant plusieurs minutes ; la
  pression thermique est relevée après chaque lancement.
- La mémoire des cas précédents : un processus garde ce que son allocateur n'a pas rendu ;
  les relevés d'empreinte de A3, A4 et B sont des différences ou des valeurs absolues
  dans un processus qui a déjà travaillé. Seuls A5 et A6 partent d'un processus neuf.
- Les échantillons très courts (A1 à 16 octets, D1) : le pas d'un échantillon est de
  1 000 opérations ; la lecture de l'horloge y pèse à égalité pour toutes les candidates.
- Le pas de l'horloge (41,67 ns) : tout ce qui se chronomètre seul (une remise à zéro, une
  écriture de G, une insertion de C) en est un multiple. D'où les sommes sur plusieurs frames
  de B, les paquets de G, et la résolution écrite avec chaque grandeur.
- G : une écriture chronométrée seule porte deux lectures de l'horloge (`clock_pair_ns`, à
  lire en regard) ; ses 99e centiles se lisent au-delà de ce coût. Les paquets n'en portent
  qu'une paire pour 64 écritures.

## Essai à blanc

Le 2026-11-17, sur la machine de mesure, sur le code de ce lot avant son commit, avec
des réglages réduits (2 échantillons, 2 lancements, 1 tour, 1 ms par échantillon et
d'échauffement, 1 et 2 threads, A3 à 256 Kio et 4 Mio sur 4 cycles, A5 sur 64 Mio à 0, 10
et 100 ms dans 2 processus par mode, B à K = 1 000 sur 4 frames, C à N = 1 024 et 65 536,
G sur 50 ms), sortie hors de `bench/resultats/`. Il a montré que les huit builds se
construisent avec le profil redit, au niveau `apple-m2`, sans assertion de débogage, et
exécutent l'allocateur demandé (mimalloc 30302 et 20302 où il le faut) ; que tous les
lancements et les 36 processus tournent à tour de rôle ; que chaque séquence de C et F
passe ses contrôles ; que `vmmap` rend la table des zones dans chaque build ; que la
lecture `sysctl` rend un entier ; que le JSON se forme avec ses comparaisons et ses
relevés pour chaque question. La machine n'était pas au repos (des compilateurs
tournaient) : aucun de ses chiffres n'est une mesure, aucun n'est publié, et son résultat
n'est pas committé.

Relancé le même jour sur le commit `a968ed7`, arbre propre, à 1 et 8 threads (A, E, G) :
mêmes constats, et les comparaisons à 8 threads de Q-A1, Q-A2 et Q-G1 sortent. Il a dû
attendre que le verrou de la machine se libère : le banc d'un autre lot tournait (refus,
sortie 3, comme prévu).

Relancé le même jour après les corrections de la première relecture complète, sur l'arbre
de travail non committé, avec les réglages réduits du premier essai (1 et 8 threads pour A
et G, B en groupes de 2 frames, monotonie de D1 sur 2 processus de 10⁶ appels, aucune pause
entre lancements) : les huit builds se construisent sur le dossier de build partagé ; chaque
programme dit un pas d'horloge de 41 ns et lit la pression de D2 ; les 50 lancements
tournent, aucun n'échoue ; les comparaisons sortent pour chaque question, aucune n'est sans
réponse ; les rapports sous la résolution sont `null` avec leur raison. Puis un essai
restreint à A1 de mimalloc 3 et 2 (voir « mimalloc 3 en A1 »). La machine n'était pas au
repos (le banc d'un autre lot construisait et tournait à côté) : aucun chiffre n'est une
mesure.

Relancé le même jour après les corrections de la deuxième relecture complète et le relevé de
Q-A4, sur l'arbre de travail non committé, avec les mêmes réglages réduits (A5 sur 64 Mio à 0,
10 et 100 ms : la règle de Q-A4 s'y lit à 100 ms, le dernier instant) : les huit builds disent
un pas de 41 ns ; les 50 lancements tournent, aucun n'échoue ; 582 comparaisons, aucune sans
réponse, chacune avec la résolution de ses deux grandeurs ; un histogramme vide (`lost_write_ns`
à 1 écrivain) reste dans le résumé, `count` 0 ; `footprint` est lu dans chaque processus de A5 ;
la règle de Q-A4 s'applique de bout en bout (`result.q_a4`). La machine n'était pas au repos
(les bancs et contrôles d'autres lots à côté) : aucun chiffre n'est une mesure. Puis l'essai
restreint de Q-A4 (voir « Q-A4 : la règle de la demande »).

Relancé le même jour après les corrections de la troisième relecture complète, sur l'arbre de
travail non committé, avec les mêmes réglages réduits, sauf A1, A3 et A4 à 1, 8 et 12 threads,
A3 et A4 jusqu'à 64 Mio (`grow-67108864`) sur 4 cycles, B à 4 frames en groupes de 2, C et F à
N = 1 024 et 65 536, G à 1 et 8 écrivains : les huit builds se construisent ; les 50 lancements
tournent, aucun n'échoue ; 613 comparaisons, aucune sans réponse ; `footprint` est lu dans
chacun des processus de A5 de mimalloc 3, et son total y passe le contrôle du banc (égal à
`phys_footprint`) ; la règle de Q-A4 s'applique de bout en bout (`result.q_a4`). La machine
n'était pas au repos (les bancs et contrôles d'autres lots à côté) : aucun chiffre n'est une
mesure.

`footprint_growth_at_full_mib` part maintenant du relevé fait au cycle 0, avant l'échauffement
(il partait de la fin de l'échauffement) : en A3, c'est ce qu'un cycle plein ajoute à
l'empreinte, ce que l'allocateur a gardé des cycles d'échauffement compris ; en A4, c'est la
capacité que les threads gardent. Cet essai l'a relevée ; ses valeurs ne sont pas publiées
(pas des mesures). Elles pourraient dépendre aussi des cas lancés avant dans le même processus
(l'ordre est tiré) : un allocateur qui remplirait son tampon dans de la mémoire gardée d'un cas
précédent n'ajouterait presque rien (voir « Pièges connus »).

Relancé le même jour sur le commit `b1cc45c`, arbre propre au début et à la fin, en Rust 1.100.0
(`rustc` et Cargo 1.100.0), avec les réglages réduits de l'essai d'après la première relecture
complète (A à 1 et 8 threads, G à 1 et 8 écrivains, B en groupes de 2 frames, monotonie de D1
sur 2 processus de 10⁶ appels, aucune pause entre lancements), sortie hors de
`bench/resultats/` : les huit builds se construisent, sans assertion de débogage, et rendent la
table des zones `malloc` ; les 50 lancements tournent, aucun n'échoue ; 528 comparaisons,
aucune sans réponse ; `footprint` est lu dans chaque processus de A5, aucune lecture en échec ;
aucun problème d'intégrité ; la règle de Q-A4 s'applique de bout en bout (`result.q_a4`). Juste
avant ce commit, sur l'arbre qui allait le devenir, `tools/check.sh bench`, `tools/check.sh` et
le `clippy` de chacun des huit builds passent. La machine n'était pas au repos (un essai
n'attend pas une machine calme) : aucun chiffre n'est une mesure, aucun n'est publié ; le JSON
et les sorties brutes de l'essai ont été effacés (DEC-131). C'est le dernier essai des huit builds
ensemble ; les derniers essais de ce banc sont ceux de `48e1279`, à la fin de cette section.

**Les deux compléments**, essayés le 2026-11-18 sur le commit `a2921f7` (les essais d'avant, sur
`9b4a441`, `ddd9722` puis `e16bc84`, sont remplacés : les commits de leur relecture ont changé du
code qui tourne), arbre propre au début et à la fin, avec
`T3DD_PREP_MEMOIRE_COMPLEMENTS=q-a2,q-a3-bis` et des réglages réduits (2 passes, 1 tour, 2
échantillons, 1 ms par échantillon et d'échauffement, A1 et A3 à 1 et 8 threads, A3 et A4 à 256 Kio
et 4 Mio sur 4 cycles, A5 sur 64 Mio à 0, 10, 100, 1 000 et 1 500 ms dans 2 processus par mode,
aucune pause entre lancements ; tailles et lots de A1 par défaut des compléments), sortie hors de
l'arbre : les deux builds se construisent ; les 20 lancements tournent, aucun n'échoue ; 96
comparaisons, aucune sans réponse ; aucun problème d'intégrité ; `MIMALLOC_PURGE_DELAY=0` est donné
aux 4 processus des lancements `purge-zero` (A5 et A3-A4) et à aucun des 16 autres ; les cas A6
sortent par mode, sous le nom de l'allocateur ; les deux règles se calculent de bout en bout (la
moyenne de Q-A2 et sa condition sur la mémoire ; les deux voies de Q-A3 bis, leur coût sur A3 et A4,
le choix) ; le coup de pouce porte `nudge_delay_ms` (1 100). Puis la commande, lancée hors essai
avec les compléments et `T3DD_BENCH_LOAD_LIMIT_PERCENT=5000`, puis
`T3DD_BENCH_THERMAL_PRESSURE_LIMIT=3`, puis `T3DD_BENCH_COMPILERS=gcc`, puis
`T3DD_BENCH_ALLOW_COMPILERS=0`, refuse chaque fois (sortie 2, avant le verrou), en citant la valeur
posée. La machine n'était pas au repos (un essai n'attend pas ; la pression thermique était à 1
avant et après) : aucun chiffre n'est une mesure, aucun n'est publié ; le JSON et les sorties brutes
de l'essai ont été effacés (DEC-131). Les commits d'après `a2921f7` n'ont pas été essayés : ils ne
touchent que la fiche, des tests et le nom d'une fonction (`refuse_rest_check_settings`), sans rien
changer à ce qui tourne.

**Après les corrections de l'audit** (ME-1 à ME-6, ME-8) et les relectures du lot, des essais
intermédiaires ont tourné le 2026-11-18 : la première mesure restreinte à A5, B, C, F et G et les
deux compléments sur `051ec5c`, G seule sur `54b4ed9`, G et D2 sur `6cc191c`. Ils sont remplacés
par les deux essais ci-dessous, sur le dernier commit de code : les commits de relecture et de
conformité d'après eux ont changé du code qui tourne. Les noms que publiait `051ec5c` pour G ne
sont plus ceux du banc : `accepted_write_ns` (les paquets sans perte), `accepted_single_write_ns`,
`lost_single_write_ns` et la question « Q-G1 (information: every packet, lost writes included) »
ont été remplacés en `01ef71f` par `made_write_ns` (les paquets sans refus),
`made_single_write_ns`, `refused_single_write_ns` et « Q-G1 (information: every packet, refused
writes included) ».

**Les deux essais d'ensemble**, le 2026-11-18, sur le commit `48e1279`, qui portait le code de
toutes les parties tel qu'il tourne (son dernier changement était `fad4762` ; `75310c0` n'avait
changé que des commentaires). Depuis, `6e6bc3e` a changé ce qui tourne en deux points, la cause
d'une ligne de cache illisible publiée par `--describe` (`machine_cache_line_error`) et le refus
de la commande qui la cite, essayés sur `ace956f` (dernier point ci-dessous) ; les autres commits
ne changent que la fiche et des tests. Arbre propre au début et à la fin, sorties hors de
l'arbre. La machine n'était pas au repos (d'autres sessions compilaient et
lançaient leurs bancs : de 816 à 900 % de charge) : aucun chiffre n'est une mesure, aucun n'est
publié ; les JSON et les sorties brutes ont été effacés (DEC-131).

- **Toutes les parties de la première mesure**, dans les builds `mimalloc3` (A1 à A6, B, C, D1,
  D2, F, G) et `count-cap` (A1, A6, B, D2, E), depuis la racine :

  ```
  T3DD_PREP_MEMOIRE_VARIANTS=mimalloc3,count-cap T3DD_PREP_MEMOIRE_RUNS=1 \
  T3DD_PREP_MEMOIRE_ROUNDS=1 T3DD_PREP_MEMOIRE_SAMPLES=2 T3DD_PREP_MEMOIRE_SAMPLE_MS=1 \
  T3DD_PREP_MEMOIRE_WARMUP_MS=1 T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS=0 \
  T3DD_PREP_MEMOIRE_A_THREADS=1,8 T3DD_PREP_MEMOIRE_A3_TARGETS=262144,4194304 \
  T3DD_PREP_MEMOIRE_A3_CYCLES=2 T3DD_PREP_MEMOIRE_A5_BYTES=67109864 \
  T3DD_PREP_MEMOIRE_A5_TIMES_MS=0,10,100 T3DD_PREP_MEMOIRE_A5_PROCESSES=2 \
  T3DD_PREP_MEMOIRE_B_COUNTS=1000 T3DD_PREP_MEMOIRE_B_SIZES=16,64 T3DD_PREP_MEMOIRE_B_THREADS=1,4,8 \
  T3DD_PREP_MEMOIRE_B_FRAMES=4 T3DD_PREP_MEMOIRE_B_COUNT_FRAMES=4 T3DD_PREP_MEMOIRE_B_WARMUP_FRAMES=1 \
  T3DD_PREP_MEMOIRE_B_FRAMES_PER_RESET_SAMPLE=2 T3DD_PREP_MEMOIRE_C_COUNTS=1024 \
  T3DD_PREP_MEMOIRE_C_SIZES=16 T3DD_PREP_MEMOIRE_F_COUNTS=1024 \
  T3DD_PREP_MEMOIRE_D1_MONOTONY_PROCESSES=1 T3DD_PREP_MEMOIRE_D1_MONOTONY_CALLS=1000000 \
  T3DD_PREP_MEMOIRE_G_WRITERS=1,8,12 T3DD_PREP_MEMOIRE_G_WINDOW_MS=50 \
    cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- \
    --trial --output <fichier hors de l'arbre>
  ```

  Ce qu'il vérifie : les deux builds se construisent, disent un pas de 41,67 ns, une ligne de
  128 octets pour un alignement de 128 (le contrôle de la commande passe) et une pression de D2
  entière ; les 12 lancements tournent (dont les 4 processus de A5, les 2 de A6 de `count-cap` et
  celui de la monotonie de D1), aucun n'échoue ; aucun problème d'intégrité ; 189 comparaisons, et
  15 sans réponse, toutes des builds qui ne tournaient pas (`system`, `mimalloc2`, `snmalloc`,
  `jemalloc`, les deux autres compteurs) ; A6 de `count-cap` publie `bytes_allocated_before_main`
  et `bytes_live_at_main` ; Q-G1 compare `made_write_ns`, `made_packet_share` sort (1 pour la file
  partagée) ; chaque processus de A5 écrit 1 024 blocs et les lignes de `result.q_a4` lisent 64 Mio
  libérés (et non 64,001) ; B, C, E et F passent leurs contrôles. Les builds `system`, `mimalloc2`,
  `snmalloc`, `jemalloc`, `count-stats-alloc` et `count-allocation-counter` n'y tournent pas : leur
  dernier essai est celui de `b1cc45c` (plus haut), et le code qu'ils partagent avec ces deux builds
  y a tourné.
- **Les deux compléments**, depuis la racine :

  ```
  T3DD_PREP_MEMOIRE_COMPLEMENTS=q-a2,q-a3-bis T3DD_PREP_MEMOIRE_RUNS=2 T3DD_PREP_MEMOIRE_ROUNDS=1 \
  T3DD_PREP_MEMOIRE_SAMPLES=2 T3DD_PREP_MEMOIRE_SAMPLE_MS=1 T3DD_PREP_MEMOIRE_WARMUP_MS=1 \
  T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS=0 T3DD_PREP_MEMOIRE_A_THREADS=1,8 \
  T3DD_PREP_MEMOIRE_A3_TARGETS=262144,4194304 T3DD_PREP_MEMOIRE_A3_CYCLES=4 \
  T3DD_PREP_MEMOIRE_A5_BYTES=67109864 T3DD_PREP_MEMOIRE_A5_TIMES_MS=0,10,100,1000,1500 \
  T3DD_PREP_MEMOIRE_A5_PROCESSES=2 \
    cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- \
    --trial --output <fichier hors de l'arbre>
  ```

  Ce qu'il vérifie : les deux builds (`mimalloc3`, `mimalloc2`) se construisent et disent le même
  pas ; les 20 lancements tournent, aucun n'échoue ; 96 comparaisons, aucune sans réponse ; aucun
  problème d'intégrité ; `MIMALLOC_PURGE_DELAY=0` est donné aux 4 processus des lancements
  `purge-zero` et à aucun des 16 autres ; les deux règles se calculent de bout en bout (la moyenne
  de Q-A2 ; les deux voies de Q-A3 bis et le choix), sur les 64 Mio que les processus ont écrits.
- **A6 de `count-cap`**, après la relecture des corrections de conformité, sur le commit
  `ace956f`, arbre propre au début et à la fin, machine pas au repos, depuis la racine :

  ```
  T3DD_PREP_MEMOIRE_VARIANTS=count-cap T3DD_PREP_MEMOIRE_PARTS=A6 T3DD_PREP_MEMOIRE_RUNS=1 \
  T3DD_PREP_MEMOIRE_A5_PROCESSES=2 T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS=0 \
    cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- \
    --trial --output <fichier hors de l'arbre>
  ```

  Ce qu'il vérifie : la commande accepte ce cas et ne lance que les 2 processus neufs de A6, aucun
  n'échoue, aucun problème d'intégrité ; `--describe` donne le pas, la ligne de 128 octets
  (`machine_cache_line_error` nul), l'alignement et la pression en nombre ; chaque processus publie
  `bytes_allocated_before_main` et `bytes_live_at_main`. Ses chiffres ne sont pas une mesure : ils
  ne se publient pas (voir « À mesurer aussi, en petit »). JSON et sorties brutes effacés.

**La règle commune du bruit et le pas de l'horloge.** Le 2026-11-19, en Rust 1.100.0, sur le
commit `311fddc` (arbre propre, sortie hors du dépôt, effacée ensuite avec le dossier brut), un
essai réduit, depuis la racine :

```
T3DD_PREP_MEMOIRE_VARIANTS=system,mimalloc3 T3DD_PREP_MEMOIRE_PARTS=A1 T3DD_PREP_MEMOIRE_RUNS=1 \
  T3DD_PREP_MEMOIRE_ROUNDS=1 T3DD_PREP_MEMOIRE_SAMPLES=3 T3DD_PREP_MEMOIRE_SAMPLE_MS=1 \
  T3DD_PREP_MEMOIRE_WARMUP_MS=1 T3DD_PREP_MEMOIRE_A_THREADS=1,8 T3DD_PREP_MEMOIRE_A1_SIZES=16 \
  T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS=0 \
  cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- \
  --trial --output <fichier hors du dépôt>
```

Il a montré que chaque build dit son pas par la fonction commune (`described.clock_step_mean_ns`,
environ 41,67 ns, sans `clock_step_median_ns` ni `clock_step_smallest_ns`), que le résultat porte
le texte de la règle commune (`noise_rule`), et que chaque comparaison de Q-A1 publie le pas
qu'elle lit (`clock_tick`, la résolution de `ns_per_pair`) et un verdict de la règle commune.
Machine pas au repos (un essai n'attend pas une machine calme ; d'autres sessions compilaient).
Ses chiffres ne sont pas une mesure : ils ne se publient pas.

Faits plus tôt et toujours vrais pour ce code (la commande et ses refus n'ont pas changé depuis) :
hors essai, la commande refuse un réglage du contrôle du repos avec les compléments
(`T3DD_BENCH_POLL_SECONDS=5`, sur `051ec5c` : sortie 2, avant le verrou) ; essai compris, elle
refuse un `A5_BYTES` plus petit qu'un bloc (`A5_BYTES=1000`, même commit) et une pression de D2 qui
n'est pas un entier (`T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME=kern.ostype`, sur `6cc191c` : sortie 2, au
`--describe`).
