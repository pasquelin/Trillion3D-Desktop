# core — 12. Plan de tests et de mesures … Résultats de `prep-memoire` (partie 2/2)
Index : [core.md](001-core-sommaire-et-validation.md)

### Résultats de `prep-memoire`

**La mesure.** `bench/resultats/P1/prep-memoire.json` (fiche : `bench/prep-memoire/README.md`),
départ le 2026-11-18 à 01 h 17 UTC, commit mesuré `4979a19`
(`4979a193b10434d0bd92bda7422836d9fe1f1f4f`, arbre propre au départ et à la fin), Rust 1.100.0
(`rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0`), Apple clang 21.0.0 et cmake 4.4.3
pour les bibliothèques C ; machine de mesure (MacBook Pro `Mac14,6`, Apple M2 Max, 8 cœurs
performance et 4 efficacité, 96 Gio, macOS 27.0 `26A428`), sur secteur, mode haute
performance, sans alerte thermique avant ni après ; profil `release` redit, niveau `apple-m2`.
35 min de mesure (2 087 s), 152 lancements, aucun en échec, 921 comparaisons, aucune sans
réponse. 21 échantillons par cas et par thread ; 10 processus neufs par mode et par allocateur
pour A5, 20 pour A6, 10 pour la monotonie de D1. Médiane et écart interquartile (EIQ) ; le
verdict de bruit est celui que publie le banc (DEC-103 : un écart ne compte que s'il dépasse
deux fois le plus grand EIQ des deux séries). ns = nanoseconde ; « paire » = une allocation et
sa libération.

**La machine n'était pas au repos** (permis par DEC-103 ; le résultat écrit
`machine_at_rest: false`, « a compiler or Cargo ran before or after the run »). Charge des
autres programmes, en pourcentage d'un cœur : 374 % au départ (le banc part sous 400 %), de 35
à 1 015 % après chaque lancement (médiane 244 %), 277 % à la fin ; moyenne de charge sur une
minute de 3,8 à 35,1. Des programmes Node.js, une machine virtuelle, Docker et l'indexation de
Spotlight ont tourné tout du long ; **la compilation Rust d'un autre projet** (`rustc`, `cargo`)
est vue après 77 des 152 lancements, du milieu de la deuxième passe à la fin. La colonne
« Charge » dit, ligne par ligne, ce qui en dépend : les comparaisons à 8 et 12 threads (A1,
A2, A3, G) en sont les plus touchées, leurs EIQ le montrent ; celles d'un seul thread ont des
EIQ fins ; les relevés de mémoire de A5 n'en dépendent pas (même valeur dans chaque processus
d'un mode).

| Question | Chiffres lus | Charge | Décision |
|----------|--------------|--------|----------|
| Q-A1 système ou mimalloc | A1 à 8 threads : mimalloc 3 plus rapide hors du bruit à 64 octets (6,8 contre 31,1 ns la paire), à 256 octets libérés en ordre inverse (18,3 contre 97,8), à 1 Kio (68,6 contre 463,5 et 71,1 contre 484,4) ; dans le bruit à 16 octets et à 256 octets libérés dans l'ordre. A2 (4 paires producteur → consommateur) et A3 (croissance jusqu'à 256 Kio, 4 Mio, 64 Mio ; alternance 120 et 136 Kio) dans le bruit. A5 : ni l'un ni l'autre ne rend quoi que ce soit en 5 s | touchée (EIQ jusqu'à 96 ns pour le système) ; l'écart à 1 Kio vaut 3,3 fois le seuil du bruit | **mimalloc reste** : la première condition de la règle (« le système dans le bruit ou plus rapide sur A1 à A3 ») n'est pas remplie ; rien ne remonte |
| Q-A2 mimalloc 3 ou 2 | A1 à 8 threads : la 2 plus rapide hors du bruit à 1 Kio (13,6 contre 68,6 ns ; 13,8 contre 71,1 : 5,0 et 5,2 fois) ; dans le bruit à 256 octets (9,4 contre 18,3 ; 9,1 contre 18,9 : environ 2 fois, l'EIQ de la 3 étant de 7 ns) et à 16 et 64 octets (la 3 y est devant de 7 à 20 %). A2 dans le bruit aux quatre tailles (EIQ de 108 à 171 ns). A5 : les deux ne rendent rien. Hors de la règle, pour information : sur 1 thread, la 3 est 22 à 25 % plus rapide à 16 et 64 octets (5,1 à 5,3 contre 6,8 ns, EIQ sous 0,3 ns), hors du bruit ; sur 4 threads, 19 à 24 % plus rapide, hors du bruit, sauf à 64 octets libérés dans l'ordre (5,35 contre 6,82 ns, EIQ 1,26 : dans le bruit) ; la 2 est 1,3 fois plus rapide à 1 Kio sur 1 thread (12,4 à 12,7 contre 15,9 à 16,5 ns) ; à 1 Kio, l'écart grandit avec les threads : 1,3 fois à 1 thread, 3,1 à 3,4 à 4, 5,0 à 5,2 à 8, 6,6 à 8,0 à 12 | A2 illisible ; les chiffres d'un thread sont nets | **version 3**, par la règle : la 2 n'est pas lisiblement « au moins 10 % plus rapide sur A1 et A2 » (A2 dans le bruit : repli de DEC-103, la 3) ; lue avec DEC-130, la question devient « plus rapide au-delà du bruit en moyenne », et elle se tranche sur la mesure au calme. Lecture au mainteneur : question 10, répondue (a) (DEC-129) : la 3 reste, remesurée au calme |
| Q-A3 forcer le retour au système | A5, mimalloc 3, 1 Gio en blocs de 64 Kio, puis libéré : empreinte rendue **0 %** à 0, 10 et 100 ms, 1 s, 1,5 s et 5 s, processus au repos comme en activité (10 processus sur 10 par mode, minimum et maximum à 0) ; résident rendu 0 %. Pour comparaison : mimalloc 2 0,05 %, système 0 %, jemalloc 0 %, **snmalloc 99,4 % dès la libération** | aucun effet lisible : chaque processus d'un mode donne la même valeur | **la règle échoue** (0 % pour 90 %) : la question remonte au mainteneur, question 11, répondue (a) (DEC-129) : les voies sûres se mesurent d'abord (complément 2) ; en attendant, rien n'est forcé (§6.4) |
| Q-A4 « réutilisable » ou ferme | mimalloc 3, mode actif, 5 s : G = 0 Mio, hausse de `Reclaimable` 0 Mio ; le banc applique la règle : « sans objet ». snmalloc, même appel du système : G = 1 020 Mio, hausse de `Reclaimable` 1 020 Mio, soit 100 % | aucun effet lisible | **sans objet** pour mimalloc ; `Q-6` de la spec : **« réutilisable »**, lecture de l'architecte sur la mesure de snmalloc, à confirmer par Q-A3 bis (§2) |
| Q-B1 l'arène de tâche | ns par objet : aucune autre arène n'est 20 % plus rapide que bumpalo, nulle part ; bumpalo est plus rapide hors du bruit à 16 octets sur 1 thread (et 4 threads à 100 000 objets) que `bump-scope` (qui y est 14 à 17 % plus lente), que la réserve de `bump-scope` (15 à 19 %) et que `blink-alloc` (11 à 12 %) ; dans le bruit partout ailleurs. bumpalo : **0** allocation du tas global par frame une fois chaude, à toutes les charges (maximum 0 sur 100 frames comptées) ; le témoin « tas » en fait de 1 017 à 800 136 | 4 et 8 threads touchés ; 1 thread net | **bumpalo** |
| Q-B2 arènes partagées (information) | prise et rendu d'un membre, par frame : `blink-alloc` 0,04 à 0,17 µs ; `bumpalo-herd` 0,07 à 0,13 µs sur 1 thread, 0,8 à 8,1 µs sur 4 et 8 ; réserve de `bump-scope` 0,2 à 0,26 µs sur 1, 1,6 à 9,4 µs sur 4 et 8 ; toutes trois allouent par moments dans le tas global (jusqu'à 7 allocations dans une frame) | touchée | rien à choisir : confirme que le partage n'est pas offert (§6.1) |
| Q-B3 capacité gardée (information) | face à bumpalo : plus rapide hors du bruit à 16 octets sur 1 thread (1,26 et 1,39 fois), dans le bruit ailleurs ; 0 allocation par frame | 1 thread net | rien à choisir : les deux formes restent |
| Q-C1 pool chez nous ou `slotmap` | §6.2 : par un handle valide, le témoin sûr lit 33 à 34 % moins vite que `SlotMap` sur trois cas hors du bruit (dont un pool de 1 024 emplacements), aussi vite ailleurs ; par un handle périmé dont l'emplacement a resservi, `SlotMap` est plus rapide hors du bruit sur 8 cas sur 9 (1,2 à 2,1 fois) ; par un handle périmé sur un emplacement libre, le témoin est plus rapide à 1 024 emplacements, dans le bruit ailleurs ; il parcourt 1,2 à 7,7 fois plus vite partout ; face à `DenseSlotMap`, il lit aussi vite par un handle valide, moins vite par un handle périmé, parcourt jusqu'à 3,7 fois moins vite et retire 2 à 9 fois plus vite | un thread ; EIQ fins à 1 024, plus larges à 1 048 576 | la lettre de la première règle mettait `slotmap` dessous ; **tranché par le mainteneur** (question 12, DEC-129, lu avec DEC-130) : notre pool reste, ses retards lisibles se corrigent, `bench/pool` vérifie (§6.2) |
| Q-C2 pool par blocs ou à plat | §6.2 : blocs 33 à 41 % plus lents en lecture et 12 à 65 % en parcours à 1 024 emplacements, hors du bruit ; au-delà du cache, la lecture est dans le bruit et le parcours aussi, sauf à 16 octets et 1 048 576 emplacements (55 %) et à 65 536 emplacements (16 et 64 octets : 7 et 5 %, hors du bruit mais sous 10 %) ; pire insertion qui fait grandir : 9,5 à 11,0 µs par blocs, 0,44 à 3,24 ms à plat, à 1 048 576 emplacements | un thread | **les deux** : blocs par défaut ; la forme à plat devient un choix par pool, `Refuse` imposé (`memory.pool.layout`, §9) |
| Q-D1 l'horloge | `quanta` 1,29 ns par appel (EIQ 0,05) contre `std` 17,28 ns (EIQ 0,14), 13,4 fois ; 0 lecture à rebours sur 10⁸ appels, 8 threads, 10 processus, pour l'une et l'autre ; 1 thread dans le processus avant et après le premier appel de `quanta` | un thread ; écart 56 fois le seuil | **`quanta`** (§3.3) ; **revu par le amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md) (DEC-228)** : le compte de reculs ne comparait que des lectures d'un même fil ; l'essai entre fils (8 × 100 000, `release`) en trouve 61 760 et 64 825 pour `quanta`, jusqu'à 959 ns, aucun pour `std` : `MonotonicClock` sur `std`, `ThreadStopwatch` sur `quanta` |
| Q-D2 coût d'une lecture de la pression | 1,66 µs par lecture (99e centile 2,44 µs) ; 4 allocations et 1 réallocation, 29 à 37 octets selon le compteur | faible | **1 s reste** (`memory.pressure.poll_interval_ms`, §9) ; allocations publiées (§6.6) |
| Q-E1 compteur de tout le processus | `cap` et `stats_alloc` exacts seuls (3 relevés sur 3) ; parmi 7 threads qui allouent, aucun des deux (ils comptent tout le processus : attendu) ; coût de `cap` : 1,2 à 2,5 fois mimalloc 3 sur 1 thread, 1,6 à 1,8 µs la paire à 8 threads | coût touché à 8 threads | **`cap`** : à exactitude égale, celui qui enveloppe mimalloc |
| Q-E2 compteur par thread | `allocation-counter` exact seul et parmi 7 threads (3 sur 3) ; coût 1,1 à 1,5 fois l'allocateur du système sur 1 thread, dans le bruit à 8 sauf à 16 octets (1,45 fois) | coût touché à 8 threads | **retenu** : tests par thread de C-2 et `boundary_allocates_nothing` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` |
| Q-F1 le hachage | §3.4 : `rustc-hash` plus rapide que `foldhash` hors du bruit sur 5 des 8 recherches (1,30 à 1,75 fois), dans le bruit sur 3, jamais plus lent ; les deux, 1,7 à 6,9 fois la table de la bibliothèque standard | un thread : faible | **`rustc-hash`** pour `FastMap` ; pour les clés venues de l'extérieur, `SeededMap` (ajout de l'architecte, §3.4 : `foldhash` à graine tirée de l'entropie, ou SipHash pour les tables exposées à un attaquant ; ce coût-là n'est pas mesuré en dehors de SipHash) |
| Q-G1 le journal | §3.5 : **dans le bruit au sens de DEC-103** (seuils 926 et 662 ns ; écarts interquartiles de la file : 463 et 331 ns). Pour information : médianes de 43,8 et 15,6 ns par écriture pour l'anneau contre 458 et 378 ns pour la file, à 8 et 12 écrivains ; quartiles sans recouvrement (237 contre 45,8 ns à 8, 201 contre 16,9 ns à 12) ; l'anneau perd 16 et 53 % des enregistrements, la file 0,05 et 0 % | très touchée : 12 écrivains et un lecteur sur 12 cœurs, plus la charge | **l'anneau par thread**, par le repli de la règle ; le chiffre ne tranche rien |
| Références de la partie A (information) | snmalloc face à mimalloc 3 : dans le bruit sur les petits blocs, 6 fois plus rapide à 1 Kio à 8 threads (11,3 contre 68,6 ns), mais **2,3 à 2,8 fois plus lent** sur un tampon qui croît jusqu'à 64 Mio (de 6,7 à 32,8 ms par cycle contre 2,9 à 11,7 ms, hors du bruit de 1 à 12 threads) et sur 4 Mio à 1 thread ; il rend 99,4 % du Gio libéré dès la libération. jemalloc : 2,3 à 3,6 fois plus lent que mimalloc 3 sur 1 thread de 16 à 256 octets, hors du bruit ; médianes meilleures à 1 Kio à plusieurs threads, dans le bruit ; 2,3 fois plus lent hors du bruit sur la croissance jusqu'à 64 Mio à 8 threads ; ne rend rien en 5 s | 8 et 12 threads touchés ; 1 thread net | rien à choisir par une règle ; snmalloc revient à la question 10 (c) |
| A6 démarrage (information) | mimalloc 3 : empreinte à l'entrée de `main` 1,61 Mio, résident 2,31 Mio ; première allocation de 16 octets 1,56 µs, de 1 Mio 2,13 µs ; du lancement à `main` 2,65 ms | touchée (temps de lancement) | `EX-16` (§2) |

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites ; au mainteneur
de les confirmer, §13) :

- **Q-A2.** La règle lit A1 et A2 ensemble ; A2 est illisible sur cette machine chargée, et A1
  se contredit selon la taille : la 3 gagne nettement sur les petits blocs à peu de threads, la
  2 gagne de 5 fois à 1 Kio à 8 threads, un écart qui grandit avec les threads. La fiche du banc
  avance une explication, que le source confirme sans la prouver : dans la version 3, une page
  libérée retourne à l'arène commune et la libération lit l'horloge et une valeur partagée par
  tous les threads (`_mi_arenas_collect`, `page.c`, `arena.c` de la version embarquée).
  Appliqué : la 3 (repli). Question 10, répondue (a) (DEC-129) : la 3 reste et les deux
  versions se remesurent au calme. **Règle de combinaison pour cette mesure**, écrite avant
  elle (complément 1 de la demande) et lue avec DEC-130 : à 8 threads, pour chacun des huit
  cas de A1 (16, 64, 256 et 1 024 octets, deux ordres de libération) et des quatre cas de A2
  (4→4), on prend le rapport des médianes, temps de la 2 sur temps de la 3, s'il est **hors du
  bruit**, et 1 s'il est dans le bruit (DEC-103 : aucun écart lisible). La 2 remplace la 3 dès
  que la **moyenne géométrique des douze rapports est sous 1** — elle gagne au-delà du bruit en
  moyenne, quelle que soit la taille du gain —, sans rendre la mémoire moins vite (A5) ; à 1
  (tout dans le bruit), la 3 reste et se remesure ; au-dessus, la 3 reste. Combiner les deux
  versions, comme DEC-130 le demande quand chacune gagne sur un point, n'est pas possible ici :
  un processus n'a qu'un allocateur global, d'où la moyenne. Les tailles comptent à égalité,
  faute de savoir lesquelles le moteur demande le plus : c'est une supposition, dite. Cette
  règle ne se lit que sur la mesure au calme : sur les chiffres chargés d'aujourd'hui, elle
  donnerait 0,76 (seuls les deux cas de 1 Kio sont hors du bruit), et c'est justement pourquoi
  le mainteneur a demandé de remesurer avant de changer.
- **Q-A3.** La règle ne prévoyait pas un retour nul : elle remonte au mainteneur, avec les
  voies trouvées depuis (§6.4). Question 11.
- **Q-A4.** La règle est sans objet pour mimalloc ; la réponse à `Q-6` se lit sur un autre
  allocateur qui fait le même appel du système. Lecture écrite au §2, à confirmer par
  Q-A3 bis sur mimalloc lui-même.
- **Q-C1.** La règle supposait `slotmap` au moins aussi bon que le témoin partout ; il lit plus
  vite par un handle valide sur trois cas (gros objets, dont un petit pool) et par un handle
  périmé sur un emplacement resservi dans 8 cas sur 9, mais parcourt bien moins vite, et n'a
  pas de blocs. Tranché par le mainteneur (question 12, DEC-129) : notre pool, corrigé là où
  `slotmap` est plus rapide.
- **Q-F1.** La règle choisit un hachage par défaut ; elle ne dit rien des clés qu'un autre que
  le moteur choisit. Ajouté par l'architecte : `SeededMap` pour celles-là (§3.4), sans question
  (aucune dépendance de plus, et la règle reste appliquée là où le moteur choisit ses clés).

**Ce qui reste non mesuré, ou que cette machine ne tranche pas.**

- La vitesse de la libération depuis un autre thread (A2) : dans le bruit partout ; elle se
  relira sur une machine calme (`EX-3`, question 10).
- Ce que rendent, et ce que coûtent, les voies de la question 11 : le délai de purge à zéro
  (rendu, et ralentissement de A3), le coup de pouce, et `mi_collect` : non mesurés ; c'est le
  complément 2 de la demande (Q-A3 bis), qui vérifie aussi « réutilisable » (`Q-6`) sur
  mimalloc lui-même.
- Le facteur de `memory.pool.default_block_bytes` : une seule taille de bloc mesurée (64 Kio).
- La cause de l'écart de lecture entre le témoin et `SlotMap` sur les gros objets : non
  expliquée par la taille des emplacements (80 contre 72 octets à 64 octets d'objet).
- Le temps de build de snmalloc (bibliothèque C++ construite par `cmake`) : hors du banc.
- La purge que mimalloc compte à la fin des processus de A5 (255 purges, 1 017 Mio), alors
  que l'empreinte et la mémoire engagée n'ont pas bougé : non expliquée.
- Linux et Windows : la demande les écarte ; rien n'en est mesuré.

Tests unitaires : handles (génération retirée au bout du compteur, forme textuelle
aller-retour), pools par blocs (aucun déplacement à la croissance, générations gardées à la
remise d'un bloc), `FrameBuffer` (aucune opération ne libère sauf `release_capacity`), noms
(concurrence, longueur, `name.get` sans internement), `IdSource` (mêmes identifiants depuis le même état,
plages disjointes de `split`, unicité sur 10⁷), `SequencedRing` (lecteurs concurrents qui ne
voient jamais un enregistrement à moitié écrit), journal (perte comptée quand un anneau est
plein), tri des modules (départage déterministe, domaines en double refusés).

Exemple : `examples/p1-simulation`, partagé par les designs de P1 ; ce design le crée et en
possède le manifeste, `main.rs`, le `README.md` et les tests C-2 (lot L7, §14), et y apporte
l'installation de l'allocateur, la liste générée des modules, `memory.*`, `journal.*` et
`module.*`. Les bancs de ce §12 sont au lot L9.

