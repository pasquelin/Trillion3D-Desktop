# Étude — le socle et la mémoire (P1) : l'état de l'art de novembre 2026

Étude de recherche et développement (DEC-140). Elle ne contient ni design, ni spec, ni code.
Date de rédaction : 2026-11-18. Sujet : `docs/design/core.md` (allocateur global, arènes,
pools, conteneurs, handles, identifiants, temps, erreurs, journal, profilage, maths, façade) et
`docs/design/workspace.md` (temps de build). Les lots visés sont ceux de `core-*` dans
`docs/plan/P1-lots.md`.

**Comment lire les marques.** Chaque affirmation porte une marque : **source** (une page ou une
publication nommée, avec son lien), **inférence** (mon raisonnement pour notre moteur),
**non vérifié** (lu dans un résumé, une page secondaire, ou de mémoire). Les chiffres sont
toujours donnés avec leur matériel quand la source le dit ; **aucun chiffre de cette étude n'est
une mesure de notre moteur**. Quand je reprends un chiffre du design (`prep-memoire`,
`prep-maths`), je le dis : c'est une mesure faite par le chantier sur la machine de référence,
pas une mesure de cette étude.

**Mots simples.** Un *allocateur* est le programme qui distribue la mémoire quand le code en
demande. Une *arène* est un grand bloc dont on distribue des morceaux en avançant un curseur, et
qu'on vide d'un coup. Un *pool* est une réserve d'objets de même taille, réutilisables. Un
*handle générationnel* est un petit numéro qui désigne un objet et qui devient invalide quand
l'objet est détruit, même si la place est reprise par un autre. Une *grande page* est un
morceau de mémoire que le processeur gère d'un seul coup (2 Mio au lieu de 4 ou 16 Kio), ce qui
évite qu'il se perde dans ses tables de correspondance. *NUMA* : une machine dont la mémoire est
répartie en plusieurs « nœuds » ; un cœur accède vite à la mémoire de son nœud et lentement à
celle des autres. *SIMD* : une instruction qui traite plusieurs nombres à la fois.

---

## Les dix recommandations, en une ligne chacune

1. **Garder mimalloc 3 comme allocateur par défaut**, mais passer à la dernière 3.x publiée
   (la 3.3.2 embarquée précède des correctifs de sécurité, de NUMA et de métadonnées de 2026) et
   rendre le choix de l'allocateur **par cible** (système sur mobile, à mesurer sur appareil).
2. **Ne plus compter sur l'allocateur pour rendre la mémoire** : les gros blocs du moteur
   (blocs de pool, tampons de frame au-delà d'un seuil) vont directement au système par une
   voie sûre (`memmap2`, `map_anon` n'est pas `unsafe`), à mesurer avant tout `unsafe`.
3. **Garder les arènes par worker (bumpalo) et le contrat de portée par emprunt** : c'est déjà
   la pratique des meilleurs ; y ajouter un **pré-chauffage** (toucher les pages au chargement,
   sur le thread qui s'en sert) pour qu'aucun défaut de page ne tombe dans les premières frames.
4. **Ajouter un handle compact de 32 bits** pour les tables chaudes, à côté du handle de 64 bits,
   si le banc de pool le justifie (DEC-130).
5. **Mettre `fearless_simd` 1.0 (sorti en septembre 2026) au banc des séries de maths** face à
   `wide` : `wide` ne sait pas choisir son jeu d'instructions à l'exécution, ce que visent
   Windows, Linux, Xbox et Android sur x86-64 ou ARM.
6. **Figer les chemins de calcul de l'option `deterministic`** : même largeur de lot, pas de
   multiplication-addition fusionnée (FMA) choisie selon la machine ; sinon deux machines
   donnent deux résultats (cible : rejeu et réseau de DEC-136).
7. **Publier pour le journal des latences par centile** (p50, p99, p99,9) avec un lecteur qui suit,
   le protocole de Quill, en plus de la mesure à saturation du design.
8. **Prévoir un troisième puits de profilage** (traceur de la plateforme : Instruments, Perfetto,
   PIX) à côté de Tracy, derrière l'interface de `t3dd_profiling` qui existe déjà.
9. **Pour le temps de build : garder l'éditeur de liens d'Apple sous macOS, lld sous Windows et
   Linux (défaut de Rust depuis 1.90), `wild` seulement en option sous Linux ; remesurer le
   frontal parallèle et Cranelift sur du vrai code de P1, pas sur le squelette de P0.**
10. **Ajouter au banc de P1 ce que la machine du mainteneur ne peut pas tester** sous forme de
    **tests exécutés par la CI** (pages de 4, 16 et 64 Kio, grandes pages, résultats de maths
    identiques entre x86-64 et ARM), parce qu'aucune des trois n'est une mesure possible ici
    (règle d'or, DEC-148).

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

**Décisions qui bornent le sujet** (lues dans `docs/plan/decisions.md` et dans les designs) :

- DEC-072 : une seule crate de maths, `t3dd_math` ; aucune autre ne dépend d'une bibliothèque
  de maths ; les types sont à nous (R2), la bibliothèque est dessous.
- DEC-101 : chaque fonction est un module que le projet choisit ; choisi mais éteint, il ne
  coûte rien.
- DEC-105 et DEC-148 (règle d'or) : la machine du mainteneur n'est pas une référence ; le moteur
  vise Windows, Xbox, Linux, Android, macOS, iOS, PlayStation, GPU séparé ou intégré, plusieurs
  GPU, ARM et x86-64, peu ou beaucoup de cœurs, NUMA. Rien ne suppose la machine : on lit ce
  qu'on peut au démarrage.
- DEC-130 : tout gain lisible compte ; plus de seuil de 10 %.
- DEC-136 : un jeu solo est un monde faisant autorité ; le multijoueur par défaut demande un
  calcul identique d'une machine à l'autre (option `deterministic`).
- DEC-141 et DEC-142 : la machine de référence est un plancher, jamais un plafond ; aucune
  fonction n'est absente parce qu'elle manque ; chaque système dit comment il monte avec la
  machine, et tous les chemins matériels sont écrits, bloqués seulement là où le matériel manque.
- DEC-083 et DEC-086 : pas d'`unsafe` sans recherche d'une voie sûre ; un gain de vitesse ne
  le justifie qu'en dernier recours, mesure à l'appui.
- DEC-061 : liste blanche de licences (`deny.toml` : MIT, Apache-2.0 avec ou sans exception
  LLVM, BSD-2, BSD-3, ISC, Zlib, BSL-1.0, CC0-1.0, Unicode-3.0 ; MPL et CDLA refusées).
- Déjà tranché par mesure sur la machine de référence (M2 Max, machine chargée) : mimalloc 3,
  bumpalo, pool à nous (blocs ou à plat), `quanta`, `rustc-hash`, anneau par thread pour le
  journal, glam avec `wide` pour les séries, éditeur de liens d'Apple sous macOS.

**La question que l'étude tranche.** Avant d'écrire les 66 lots de P1 : le design du socle
reprend-il les meilleures techniques connues fin 2026 ? Où l'état de l'art ferait-il mieux,
quel changement proposer, et quelle preuve le soutient ? Et que faut-il prévoir pour que le
socle tienne sur des machines très différentes de celle du mainteneur ?

**Réponse courte.** Le design est déjà au niveau des meilleurs sur la plupart des points
(arènes par worker, journal à formatage différé, handles qui se retirent au lieu de reboucler,
lecture de la taille de page au démarrage, tout à capacité fixée). Il laisse sept écarts
réels, tous petits à corriger **maintenant** parce qu'ils changent des interfaces : le choix
de l'allocateur par cible, le retour de la mémoire, le pré-chauffage, la voie SIMD à
l'exécution sur x86-64, le déterminisme des lots, le troisième puits de profilage, et le
handle compact. Deux faits nouveaux de novembre 2026 comptent aussi : l'API d'allocateur est
devenue stable dans Rust 1.100, et `fearless_simd` 1.0 existe.

---

## 2. L'état de l'art, technique par technique

### 2.1 L'allocateur global

**Ce que c'est.** Le programme qui répond à chaque demande de mémoire du moteur. Il compte
parce que le moteur en demande énormément ; un mauvais allocateur ajoute des pauses et gaspille
de la mémoire.

**Qui fait le mieux, et où nous en sommes.**

- **mimalloc** (Microsoft, licence MIT, source) : le readme du projet donne les versions 3.x de
  2026 : 3.2.6 (2026-01-08) ajoute l'option `MIMALLOC_ALLOW_THP` et des « tas de première
  classe » utilisables depuis n'importe quel thread ; 3.3.0 (2026-04-15) corrige des
  performances de collecte et l'alignement pour les grandes pages transparentes, et sépare
  par défaut les métadonnées des pages des objets ; 3.3.2 (2026-04-29) ; 3.4.1 (2026-07-14)
  sépare toutes les métadonnées, corrige l'usage de mémoire système au-delà de 4 Gio et
  applique des correctifs de sécurité issus d'un audit ; 3.4.4 (2026-08-01) corrige la
  détection des nœuds NUMA quand ils sont « creux » ; 3.4.5 (2026-08-05)
  ([readme du projet](https://raw.githubusercontent.com/microsoft/mimalloc/main/readme.md),
  lu le 2026-11-18). D'autres pages montrent des 3.5.x et une 3.7.0 : **non vérifié** (je n'ai
  pas pu ouvrir la page des versions du projet de façon fiable). Le design embarque la 3.3.2
  (via la crate `mimalloc` 0.1.52). **Inférence** : elle précède deux correctifs qui nous
  concernent (NUMA creux, mémoire au-delà de 4 Gio), et les mises à jour de sécurité de l'été.
- **Ce que mimalloc ne fait pas de lui-même** : rendre la mémoire. Sa documentation dit qu'il
  « ne libère en général pas la mémoire du système » : il la *purge* (la rend réutilisable)
  après un délai (1 000 ms par défaut en 3.x), avec `MIMALLOC_PURGE_DELAY`, et la purge
  décommet (`MADV_DONTNEED`) par défaut ([page des options](https://microsoft.github.io/mimalloc/environment.html),
  lue le 2026-11-18). Cela confirme ce que le design a mesuré (rien rendu en 5 s) : c'est un
  comportement attendu, pas un défaut de notre réglage.
- **snmalloc** (Microsoft Research, MIT) : le design l'a mesuré (aussi rapide sur les petits
  blocs, rend tout de suite, mais bien plus lent sur un tampon qui grandit). Je n'ai trouvé
  **aucun banc public récent sur ARM64 en Rust** qui le compare à mimalloc et jemalloc
  (source : recherche du 2026-11-18). Un banc de regex en Rust donne snmalloc 1,01, mimalloc
  1,03, jemalloc 1,07 (moyenne géométrique de rapports de vitesse, plus bas = mieux), mais sans
  matériel indiqué : **non utilisable** comme chiffre
  ([mimalloc-bench, issue 249](https://gh.r-mj.com/daanx/mimalloc-bench/issues/249)).
- **jemalloc** : Jason Evans a écrit en juin 2025 que le développement amont était terminé ;
  puis Meta a annoncé le 2026-03-02 qu'elle reprenait le dépôt d'origine (désarchivé), avec
  pour priorités l'allocateur de grandes pages, l'efficacité mémoire et les optimisations
  AArch64 ; la page ne donne aucun chiffre
  ([blog d'ingénierie de Meta](https://engineering.fb.com/2026/03/02/data-infrastructure/investing-in-infrastructure-metas-renewed-commitment-to-jemalloc/),
  [Phoronix](https://phoronix.com/news/meta-renewing-jemalloc)). Une 5.3.1 serait sortie en avril
  2026 et une 5.4 en septembre 2026 : une seule source pour la 5.4 (Phoronix), **non vérifié**.
  **Inférence** : jemalloc est de retour mais n'a pas de gain publié pour nous ; il reste un
  témoin de banc, pas un candidat.
- **Allocateurs de plateforme.** Android : Scudo est l'allocateur par défaut depuis Android 11 ;
  il gère l'étiquetage mémoire matériel (MTE) ; Google a rapporté « aucun ralentissement
  notable » (auto-déclaré), et une mesure indépendante donne environ 12 % de surcoût sur SPECrate
  Integer pour Scudo en mode synchrone (matériel non précisé dans le résumé que j'ai lu)
  ([NanoTag, arXiv 2509.22027](https://arxiv.org/html/2509.22027v2), **non vérifié** pour le matériel).
  Apple : l'iPhone 17 active par défaut « Memory Integrity Enforcement », bâti sur les
  allocateurs `kalloc_type`, `xzone malloc` (utilisateur) et `libpas` (WebKit), plus une version
  renforcée du marquage mémoire matériel ; Xcode permet de tester une app dans ce mode
  ([blog de sécurité d'Apple](https://security.apple.com/blog/memory-integrity-enforcement/)).
  **Inférence** : un allocateur de remplacement comme mimalloc **contourne** ces protections ;
  sur un téléphone qui les a, garder l'allocateur du système a une valeur que la vitesse seule
  ne mesure pas.
- **Sur les consoles**, aucune documentation publique ne dit quel allocateur convient ; la
  documentation Xbox GDK dit que `VirtualAlloc` y fonctionne comme sur PC et que ses tas de
  type Win32 s'appuient sur des pages de 2 Mio ([documentation Xbox](https://devdocs.xbox.com/build/console-features/memory)).
  PlayStation : **non vérifié** (documentation sous accord de confidentialité).

**Pièges.**

- Un seul allocateur global par processus : on ne peut pas « combiner » deux versions de
  mimalloc comme on combine deux bibliothèques de maths (le design le dit lui-même).
- Une 3.0.1 aurait montré une croissance de mémoire non bornée sur un relais Tor sous Linux en
  janvier 2026 ([compte rendu de 1aeo](https://1aeo.com/blog/mimalloc-209-tor-relay-deployment.html),
  secondaire, **non vérifié**) : une raison de plus de passer par un banc de longue durée.
- Les bancs d'allocateurs publiés se contredisent selon la charge ; un contributeur de
  mimalloc-bench le résume en « Irreproducible malloc benchmarks » (page
  [Dropbox Paper](https://paper.dropbox.com/doc/Irreproducible-malloc-benchmarks--BW~~drKA3xsbBtf9XP2xtvSRAQ-xgvyGU2f6EJ14r5oqHrn5), **non vérifié**) :
  la seule preuve valable est un banc avec **notre** charge.

### 2.2 Rendre la mémoire au système

**Ce que c'est.** Après un pic (un niveau chargé puis déchargé), la mémoire inutilisée doit
repartir, surtout sur mobile et console où le système tue le processus qui en garde trop.

- mimalloc rend par *purge* après un délai, seulement à la libération d'une page entière (le
  design l'a lu dans `page.c`). Pas d'appel public sûr pour tout rendre : `mi_collect` est du C.
- La note de version de 2025-06-09 de mimalloc (1.9.4, 2.2.4, 3.1.4 bêta) dit d'employer
  `MADV_FREE_REUSABLE` sous macOS ([readme](https://raw.githubusercontent.com/microsoft/mimalloc/main/readme.md)) ;
  **inférence** : sous macOS, la mémoire rendue ainsi sort de l'« empreinte » mais pas du
  « résident », ce que le design a retrouvé en mesurant snmalloc.
- **Contourner l'allocateur pour les gros blocs** : une carte anonyme du système rendue au
  `drop` (`munmap` ou équivalent). La crate `memmap2` 0.9.12 (MIT OR Apache-2.0) l'offre avec
  `MmapOptions::map_anon()`, qui **n'est pas `unsafe`**, plus `huge(Some(21))` (grandes pages de
  2 Mio sous Linux, sans effet sous Windows) et `populate()` (préremplir les pages sous Linux)
  ([docs.rs](https://docs.rs/memmap2/latest/memmap2/struct.MmapOptions.html), lu le 2026-11-18).
  Ce que je **n'ai pas vérifié** : comment elle se comporte sous Windows (engagement immédiat
  ou paresseux de la mémoire) et si ses conseils au noyau (`advise`) existent en version sûre
  pour les grandes pages transparentes.

**Pari.** Que les gros blocs rendus directement au système suffisent à tenir les budgets des
consoles et des mobiles sans toucher à mimalloc. À mesurer (section 6, banc B3).

### 2.3 Arènes et allocation par frame

**Ce que c'est.** On réserve un bloc, on avance un curseur, on remet à zéro à la fin de la frame.

- Pratique dominante chez les développeurs de moteurs « à la main » : Ryan Fleury
  (« Untangling Lifetimes: The Arena Allocator », septembre 2022, rfleury.com, et « Enter the
  Arena », Handmade Boston 2023) défend des arènes liées à une **durée de vie**, pas à un type
  ; les commentateurs soulignent qu'une arène ne remplace pas le vérificateur d'emprunts en
  Rust. Je n'ai lu que des résumés ([fil de discussion](https://red.127.pp.ua/r/programming/comments/xmnfo8/untangling_lifetimes_the_arena_allocator/ipyy34t/?context=3)) :
  **non vérifié** pour le texte original.
- **Arène à mémoire virtuelle** (André Leite, « Memory Magic Part 2 », 2025-07-04) : on
  *réserve* une grande plage d'adresses sans mémoire physique, on la *valide* page par page à
  mesure que le curseur avance ; les pointeurs ne bougent jamais. Sur un MacBook M4 Pro à 12
  cœurs, pour 1 million de petits objets de taille aléatoire, il mesure environ 0,84 ms
  d'allocation contre 8,77 ms pour `malloc`, et une libération d'arène de quelques dizaines de
  nanosecondes contre 15,07 ms ([article](https://andreleite-com.pages.dev/posts/2025/nstl/virtual-memory-arena-allocator),
  chiffres de l'auteur, code simplifié, non reproduits ici). Piège cité par l'auteur : les
  pages validées restent résidentes après remise à zéro.
- En Rust, des crates reprennent l'idée (`linalloc`, `arena-b`, `forge-alloc`) : toutes à
  capacité fixée ou peu documentées, petites et récentes ; **aucune ne répond aux critères de
  la règle 07 (éprouvée)** (source : recherche du 2026-11-18 ; **non vérifié** pour leur code).
- **Ce que le design a déjà** : une arène bumpalo par worker, prêtée à chaque tâche par un
  emprunt que le compilateur refuse de laisser survivre (E0521, essai compilé le 2026-11-17),
  remise à zéro à la fin de l'étape, zéro allocation du tas global une fois chaude (mesure du
  design, M2 Max). C'est **au niveau des meilleurs**, et plus sûr que ce que les moteurs en C ou
  C++ offrent.
- **Nouveau : l'API d'allocateur est stable dans Rust 1.100** (publié le 2026-11-12). La page
  d'annonce liste `std::alloc::Allocator`, `Global`, `System`, `Vec::new_in`,
  `Vec::with_capacity_in`, `Box::new_in`, et les impls pour `&A`, `Box`, `Rc`, `Arc`
  ([annonce de Rust 1.100.0](https://blog.rust-lang.org/2026/11/12/Rust-1.100.0/)). Un
  objectif du projet Rust pour 2026-2027 reste de stabiliser le reste (`dyn Allocator`, etc.)
  ([Allocators 1.0](https://goals.rust-lang.org/2026/allocators-1.0.html)). **Inférence** : le
  design passe par `allocator-api2` (le « faux » trait de la communauté). Quand `bumpalo` et
  `hashbrown` implémenteront le trait officiel, cette couche pourra partir ; **non vérifié**
  que ce soit déjà le cas.

### 2.4 Pools et handles

**Ce que c'est.** Un pool réutilise des places de taille fixe ; un handle les désigne sans
pointeur.

- **Handles** : Noel Llopis (« Managing Data Relationships », Games from Within, 2008) décrit
  des handles de 32 bits partagés entre un index et un compteur (exemple : 12 bits d'index, 15
  bits de compteur, 5 bits de type) ; Andre Weissflog (« Handles are the better pointers »,
  2018-06-17, mis à jour 2018-11-28) liste les gains : sécurité, déplacement possible des
  tableaux, détection d'un handle périmé, compacité, type distinct par handle, identité
  sérialisable ; et il dit qu'une place dont le compteur déborde se **désactive**, avec
  réactivation possible à un point sûr comme un changement de niveau
  ([Floooh](https://floooh.github.io/2018/06/17/handles-vs-pointers.html),
  [Games from Within](https://gamesfromwithin.com/managing-data-relationships)).
  **Le design fait la même chose** (la place est retirée, pas rebouclée) et en plus garde les
  générations des blocs rendus. C'est **au niveau des meilleurs**.
- **Ce que le design n'a pas** : un handle de 32 bits. Il a `RawHandle { index: u32, generation:
  NonZeroU32 }`, 8 octets. Pour une table de millions de places lue en boucle chaude, deux
  fois moins d'octets de handle, c'est deux fois plus de handles par ligne de cache.
  **Inférence** ; aucune source que j'aie trouvée ne chiffre le gain sur un moteur
  (« I didn't find a source that directly benchmarks 32-bit handles against pointers », résultat
  de recherche). Donc **pari à mesurer**.
- **Pool contre `slotmap`** : tranché par le mainteneur (DEC-129) et le banc.

### 2.5 Grandes pages

**Ce que c'est.** Moins d'entrées dans les tables de traduction d'adresses du processeur : moins
de ratés, donc des accès à de gros tableaux plus réguliers.

- **Linux.** Le noyau documente trois réglages (`always`, `madvise`, `never`) et un effort de
  défragmentation au moment de la faute de page ; la voie recommandée sans coût global est
  `madvise(MADV_HUGEPAGE)` sur les seules régions voulues ; risque connu : une grande page
  touchée par un seul octet gaspille de la mémoire ; le noyau accepte aussi des pages
  « multi-tailles » (16, 32, 64 Kio…) qui réduisent les fautes sans les grosses pages
  ([documentation du noyau](https://docs.kernel.org/admin-guide/mm/transhuge.html), version
  courante, lue le 2026-11-18). Phoronix a comparé `madvise` et `always` sous Linux 6.18 LTS en
  janvier 2026 sur un serveur AMD EPYC 9655P : les chiffres ne sont pas dans le résumé que j'ai
  pu lire (la page a refusé l'accès) : **non vérifié** ([article](https://www.phoronix.com/review/thp-madvise-always)).
  Un rapport de 2023 sur Team Fortress 2 est un témoignage non scientifique. **mimalloc 3.2.6 et
  suivantes** règlent seuls la taille minimale de purge à 2 Mio quand les grandes pages
  transparentes sont actives, pour ne pas les casser (readme). Défaut de `MIMALLOC_ALLOW_THP` :
  2 sous Linux, 0 sous Android (page des options).
- **Windows.** Il faut le privilège `SeLockMemoryPrivilege`, `GetLargePageMinimum`, puis
  `VirtualAlloc` avec `MEM_LARGE_PAGES` ; la mémoire est réservée et validée en un seul geste ;
  elle est toujours résidente ; Microsoft recommande de la prendre une fois au démarrage car
  la fragmentation la rend difficile à obtenir plus tard
  ([documentation Microsoft](https://learn.microsoft.com/en-us/windows/win32/memory/large-page-support)).
  **Inférence** : un jeu grand public ne peut pas compter dessus (privilège à accorder par
  l'utilisateur) ; cela reste une option pour un serveur dédié.
- **Apple.** Le design cite un fil de forum Apple : pas de grandes pages pour un programme sous
  Apple Silicon ; la page native est de 16 Kio. **Android** : depuis le 2025-11-01, les nouvelles
  applications et mises à jour avec du code natif visant Android 15 ou plus doivent
  accepter des pages de 16 Kio, et la consigne est d'interroger la taille de page à l'exécution
  ([Android Developers](https://developer.android.com/16kb-page-size)). **Le design lit déjà
  la taille de page au démarrage** : c'est exactement la bonne pratique.
- **Consoles.** Xbox : les tas Win32 utilisent des pages de 2 Mio (documentation citée plus haut) ;
  `XMemVirtualAlloc` accepte `MEM_64K_PAGES` et `MEM_2MB_PAGES` (page japonaise, **non vérifié**).
  PlayStation : **non vérifié**.

### 2.6 NUMA et machines à beaucoup de cœurs

- **Linux.** Une fois le système lancé, la règle par défaut est l'**allocation locale** : la
  page est prise sur le nœud du cœur qui provoque la faute, et reste où elle est née
  ([noyau, NUMA memory policy](https://docs.kernel.org/admin-guide/mm/numa_memory_policy.html)).
  **Inférence** : une arène créée **et touchée** par le thread qui s'en sert est « locale » sans
  rien de plus ; une arène créée par un thread puis donnée à un autre ne l'est pas.
- **Windows.** Un groupe de processeurs contient au plus 64 cœurs logiques ; depuis Windows 11 et
  Windows Server 2022, un processus s'étale par défaut sur tous les groupes ; chaque nœud NUMA
  tient dans un groupe ; si le nœud préféré n'a plus de pages, le gestionnaire prend ailleurs ;
  pour fixer des threads, il faut des appels qui connaissent les groupes
  ([Microsoft, groupes de processeurs](https://learn.microsoft.com/windows/win32/procthread/processor-groups),
  [NUMA](https://learn.microsoft.com/windows/win32/procthread/numa-support)).
- **mimalloc** détecte les nœuds NUMA à l'exécution et peut en limiter le nombre
  (`MIMALLOC_USE_NUMA_NODES`) ; il peut réserver des pages de 1 Gio réparties sur les nœuds
  (`MIMALLOC_RESERVE_HUGE_OS_PAGES`) (page des options).
- **Le design** lit la topologie par `t3dd_topology` (autre design, hors sujet) et crée une arène
  par worker.

### 2.7 Conteneurs, tables et files

- **Tables de hachage.** `rustc-hash` 2 (hachage du compilateur), `foldhash` (celui de
  `hashbrown`), `rapidhash` (successeur de wyhash), `gxhash` (exige des instructions AES sur
  x86 ou ARM). Je n'ai pas obtenu de chiffres publiés récents et comparables ; le dépôt de
  `foldhash` sert de banc commun mais mes lectures n'en montrent pas les valeurs
  ([foldhash](https://docs.rs/crate/foldhash/latest)). **Le design a mesuré lui-même** (M2 Max) et
  garde `rustc-hash` pour les clés du moteur et une graine pour les clés extérieures :
  conforme à la pratique (les auteurs de `foldhash` disent eux-mêmes qu'il n'est que
  « minimalement résistant »). **Au niveau des meilleurs** ; `gxhash` serait un piège ici (besoin
  d'instructions matérielles précises, donc d'un chemin de repli par plateforme).
- **Files sans verrou et anneaux.** Un anneau par thread écrivain, formatage à la lecture :
  c'est le modèle de **Quill** (C++, MIT) : chaque thread a une file SPSC (un producteur, un
  consommateur) ; les arguments sont sérialisés en binaire sur le thread appelant ; un thread
  de fond formate. Latence publiée (Intel Core i5-12600 à 4,8 GHz, Linux RHEL 9.4, GCC 14.2,
  `-march=x86-64-v3`, Quill 13.0.0) : médiane 6 ns et p99,9 9 ns pour un appel à 3 arguments
  sur un thread ; 4 threads : médiane 8 ns, p99,9 17 ns (file non bornée)
  ([README de Quill](https://github.com/odygrd/quill)). `defmt` (Ferrous Systems) fait pareil
  pour l'embarqué. **Le design retient la même famille** et la complète par un historique
  lisible sans verrou. Le point faible : sa mesure (Q-G1) est faite **à saturation** (des
  écrivains qui ne font qu'écrire dépassent le lecteur), ce qui ne dit pas la latence d'un
  appel normal. D'où la recommandation 7.
- **`SequencedRing` (verrou de séquence en Rust sûr).** Le design cite H.-J. Boehm (2012) et
  teste sous `loom`. Au niveau des meilleurs pour du Rust sans `unsafe` ; je n'ai rien trouvé
  de mieux.

### 2.8 Maths et SIMD en Rust

- **`glam`** : 0.34.3 au 2026-11-07 ; la 0.34.0 (2026-10-03) a relevé la version minimale de
  Rust à 1.85 et l'édition 2024 ; la 0.33.12 (2026-10-01) a accéléré l'inverse et le
  déterminant d'une matrice 2×2 en NEON ; la 0.33.7 (2026-09-07) a accéléré en NEON et SSE2 le
  sinus, la décomposition d'une transformation et un test de quaternion ; la 0.33.8 a retiré
  une permutation inutile au produit scalaire ; la 0.33.6 permet le backend `core-simd` sans
  `std` ([CHANGELOG de glam](https://github.com/bitshifter/glam-rs/blob/main/CHANGELOG.md),
  lu le 2026-11-18). **Constat** : glam est très actif et améliore précisément la voie NEON de
  notre machine de référence. Raison de plus d'avoir gardé R2 (enveloppes) : on récolte ces
  gains en changeant un numéro de version.
- **`std::simd`** : toujours instable (nightly) fin 2026, aucun calendrier
  ([suivi 86656](https://github.com/rust-lang/rust/issues/86656)). Le design le dit déjà.
- **`wide`** 1.7 (Zlib OR Apache-2.0 OR MIT) : portable, stable, mais **il ne choisit pas
  son jeu d'instructions à l'exécution** ; l'étude de Shnatsel (maintenant mainteneur de
  `fearless_simd`, daté du 2026-09-25) écrit qu'il est « incompatible » avec le choix à
  l'exécution et ne se tire d'affaire que par un binaire par niveau (`cargo multivers`) ou en
  fixant `target-cpu` à la compilation
  ([The state of SIMD in Rust in 2026](https://shnatsel.github.io/state-of-simd-rust-2026/)).
- **`fearless_simd`** 1.0 (sortie annoncée le 2026-09-22) : choix du niveau à l'exécution
  intégré (`dispatch!`, `Level::new()`), niveaux NEON, SSE4.2, AVX2 (et AVX-512 selon la
  source), cœur sans dépendance, peu d'`unsafe` dessous, licence Apache-2.0 OR MIT
  (licence lue sur la version 0.4.1 et sur le dépôt ; la 1.0 elle-même **non vérifiée**)
  ([dépôt](https://github.com/linebender/fearless_simd)). Faiblesse déclarée : pas de port des
  fonctions trigonométriques de type SLEEF ; SVE n'est couvert par aucune bibliothèque.
- **Autres** : `pulp` (choix à l'exécution, plus verbeux), `macerator` (AVX-512 demande la
  nightly). Même source.
- **Les intrinsèques sûres** de `core::arch` dans une fonction à `target_feature` (Rust 1.87) :
  déjà notées par le design comme voie de repli.

**Ce que cela change.** Sur la machine de référence (ARM, NEON 128 bits), la différence entre
`wide` et `fearless_simd` ne sera probablement pas grande (même largeur) : **inférence**. Elle
apparaît sur **x86-64**, où un PC peut avoir AVX2 ou seulement SSE2/SSE4.2 : avec `wide`, il
faut soit viser un plancher bas (donc gaspiller AVX2 qui existe sur presque tous les PC récents),
soit livrer plusieurs binaires. Le design de `workspace.md` prévoit déjà « un exécutable par
niveau et un lanceur » sur x86-64 ; c'est une voie, mais `fearless_simd` en offre une autre
dans un seul binaire. Je n'ai pas trouvé de chiffre publié de part de PC avec AVX2 (le sondage
Steam ne publie pas cette ligne dans les résumés que j'ai lus : **non vérifié**).

### 2.9 Calcul déterministe d'une machine à l'autre

DEC-136 veut qu'un jeu en réseau (ou un rejeu) donne le même résultat sur deux machines. Les
sources : Glenn Fiedler (« Floating Point Determinism », Gaffer On Games, 2010) dit que c'est
possible avec **un seul compilateur et un seul jeu d'instructions**, et que les variations
viennent de la précision des registres et des instructions fusionnées ; le billet de Box2D sur
le déterminisme (Erin Catto, 2024-08) note que la multiplication-addition fusionnée (FMA) arrondit
une seule fois et doit être coupée (`-ffp-contract=off` en C) ; un exposé GDC 2024 de Bradley
Pollard traite le sujet entre plateformes
([Gaffer](https://gafferongames.com/post/floating_point_determinism),
[Box2D](https://box2d.org/posts/2024/08/determinism/),
[GDC 2024](https://media.gdcvault.com/gdc2024/Slides/GDC+slide+presentations/Pollard_Bradley_CrossPlatformDeterminism+2024-03-26+09.34.19.pdf) ;
je n'ai lu que les résumés de recherche : **non vérifié** pour le détail).

**Fait vérifié dans la documentation de `wide`** : `mul_add` donne un seul arrondi avec FMA
matériel (x86 avec AVX+FMA, ou NEON), et **deux arrondis** sinon (x86 avec AVX seul, ou repli)
([docs.rs, `f32x8::mul_add`](https://docs.rs/wide/latest/wide/struct.f32x8.html)). **Inférence** :
si notre code appelle `mul_add` sur `wide`, ou si un choix de niveau à l'exécution bascule entre
des chemins avec et sans FMA, **deux machines donneront deux résultats**. L'option
`deterministic` doit donc interdire les deux (section 4, `core-L2`).

### 2.10 Journal et profilage

- **Journal** : voir 2.7 (Quill, `defmt`). Pour les bibliothèques tierces, `tracing` a rendu
  presque gratuit un « span » désactivé (une correction de 2022 annonce 50 à 70 % de moins
  d'écart) ; les crates concurrentes `minitrace` et `fastrace` revendiquent « 10 à 100 fois »
  mais avec des bancs contestés par un mainteneur de `tracing` (résultats de recherche ; pas de
  nanosecondes absolues trouvées) : **non vérifié**. **Inférence** : le journal du moteur n'a
  pas besoin de `tracing` ; il doit pouvoir **recevoir** ses événements (via `log`) par le chemin
  froid prévu au design.
- **Profilage** : Tracy 0.13.0 ajoute un chapitre sur les fibres ; 0.13.1 corrige une course à
  l'arrêt ([versions](https://newreleases.io/project/github/wolfpld/tracy/release/v0.13.1)). Le
  design épingle `tracy-client` 0.19.0 qui embarque Tracy 0.14.1 : **je n'ai pas pu vérifier
  cette version** (mes sources montrent 0.13.x). Les chiffres de coût par zone que j'ai trouvés
  (~15 ns, ~50 ns) viennent d'un vieux commit et d'un commentaire : **non utilisables**. La
  crate d'interface `profiling` (mince couche au-dessus de puffin, Tracy, Superluminal, optick)
  existe ; `puffin` est en Rust pur avec son interface ; Superluminal est surtout pour
  Windows (source : docs.rs/`profiling`, résumé). Le design a choisi sa propre interface avec
  preuve de coût nul (`tests/zero_cost.rs`) : c'est **plus rigoureux que ce qu'offrent ces
  crates**.
- **Puits de plateforme** (inférence, aucune source lue pour leur interface en Rust) : Instruments
  et signposts sous Apple, Perfetto sous Android et Linux, PIX sous Windows et Xbox. Ils
  n'ont pas de crate Rust éprouvée trouvée ici : **non vérifié**.

### 2.11 Temps

`quanta` lit le compteur du processeur et retombe sur l'horloge du système sinon ; le design l'a
mesurée (M2 Max) : 13 fois moins cher que `std::time::Instant`. C'est la pratique des moteurs
(compteur cadencé, converti en nanosecondes). Un seul point à surveiller, **écrit dans le
design lui-même** : l'étalonnage au premier appel prend de 0,5 ms à 200 ms au plus
(constantes de la crate lues par le design). Sur un téléphone ou une console, démarrage lent =
note de lancement. Voir `core-L7`.

### 2.12 Temps de build

- **Éditeur de liens.** Depuis Rust 1.90 (stable le 2025-09-18), `x86_64-unknown-linux-gnu`
  utilise lld par défaut ; exemple publié : ripgrep 13 en debug, édition de liens divisée par 7
  en reconstruction et build complet environ 40 % plus rapide ; matériel **non précisé**
  ([blog Rust](https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable)). `wild` (Rust,
  Apache-2.0 OR MIT) : Linux (x86-64, ARM64, RISC-V, LoongArch), **pas** macOS ni Windows,
  **pas** de lien incrémental ; version 0.9 le 2026-05-23 ; benchmarks publiés sur Ryzen 9
  9955HX, Raspberry Pi 5 et Mac Mini M4 mais sans valeurs lues ici
  ([dépôt](https://github.com/wild-linker/wild),
  [Phoronix](https://phoronix.com/news/wild-linker-0.9)). `mold` est réécrit en Rust (annonce de
  septembre 2026) : pas encore l'outil final
  ([Phoronix](https://www.phoronix.com/news/Mold-Linker-In-Rust-Coming)). La page d'installation de
  Bevy dit : macOS, l'éditeur d'Apple (« ld-prime ») est déjà plus rapide que lld ; Windows : lld ;
  Linux : lld ou mold ([Bevy](https://bevy.org/learn/quick-start/getting-started/setup/), sans
  date). **Le design a fait ce choix** (éditeur d'Apple sous macOS).
- **Frontal parallèle** (`-Zthreads`) : l'objectif 2026 du projet Rust est de le promouvoir ;
  Phoronix (2026-11-16) dit que la nightly commence à l'activer par défaut pour tester, avant
  une promotion vers la stable « dans les prochains mois » ; un bilan d'objectif de 2025 annonce
  20 à 30 % de temps de compilation en moins, matériel non précisé
  ([Phoronix](https://www.phoronix.com/news/Rust-Nightly-Parallel-Frontend),
  [objectifs 2026](https://goals.rust-lang.org/2026/parallel-front-end.html)). **Le design a
  mesuré** sur le squelette de P0 : aucun gain lisible, et jusqu'à 15 % plus lent sur la charge
  « moteur » (dans le bruit). Cohérent : un squelette vide n'a rien à paralléliser.
- **Cranelift** : toujours un « aperçu » de nightly en 2026, bien pris en charge sur Linux et
  macOS ([dépôt](https://github.com/rust-lang/rustc_codegen_cranelift)) ; Bevy annonce environ
  30 % de compilation plus rapide (sans matériel). Un commentaire de la discussion sur
  l'étude de SIMD dit que son SIMD se limite à 128 bits (**non vérifié**). Le design a mesuré
  « aucun gain sur l'incrémental ».
- **Cargo** : `hint-mostly-unused` (option de profil, instable, par dépendance, pour des
  dépendances très grandes dont on n'emploie que peu) ; `resolver.feature-unification`
  (`selected`, `workspace`, `package` ; instable, suivi 14774) ; `codegen-backend` par profil
  (instable) ([référence de Cargo](https://doc.rust-lang.org/cargo/reference/unstable.html)).
  Rust 1.100 stabilise les alertes de dépendances inutilisées (`[lints.cargo]`), la disposition
  du dossier de build et un délai minimal de publication des dépendances (annonce citée).
  `cargo-hakari` (une crate « workspace-hack ») unifie les options des dépendances tierces
  entre toutes les crates d'un workspace ([hakari](https://docs.rs/crate/cargo-hakari/0.9.38/source/src/docs/about.rs)).
  **Piège** : il ajoute une dépendance à chaque membre, ce qui touche le contrôle de couches
  `crate-graph` du design (inférence).
- **Profil de dev** : Bevy recommande `opt-level = 1` pour son propre code et `3` pour les
  dépendances ; le design a retenu la même forme.

---

## 3. Ce qui fera de nous les meilleurs : la combinaison, et les paris

**La combinaison recommandée** (inférence, appuyée par les sources ci-dessus) :

1. **Cœur à capacité fixée, sans verrou, sans `unsafe`** — ce que le design a déjà et qu'aucun
   moteur en C++ n'a par construction (arène de tâche à portée d'emprunt, handles qui se retirent,
   anneaux sans allocation). Rien à changer.
2. **Mémoire à deux étages** : mimalloc 3 (à jour) pour le courant ; **blocs directs du système**
   pour les gros blocs rendus à la demande (pari B3). Ainsi le moteur **sait** rendre la mémoire
   là où le système l'exige (mobiles, consoles) sans dépendre d'un comportement interne
   d'allocateur.
3. **Allocateur par cible**, derrière la macro d'une ligne que le design a déjà. Cela rend
   possible, sans refonte, le système sur les téléphones avec marquage matériel.
4. **Pré-chauffage et placement** : toucher les pages au chargement, sur le thread utilisateur,
   pour éviter les fautes de page dans la boucle et obtenir un placement local sous NUMA.
5. **Maths à deux étages de SIMD** : glam (types, projections) ; lots par la bibliothèque qui
   gagne au banc, avec **choix à l'exécution** sur x86-64 (fearless_simd est le candidat) et
   **chemins figés** dans `deterministic`.
6. **Journal et profilage** : l'anneau par thread (déjà au niveau de Quill) avec les centiles de
   latence publiés ; un puits de plateforme en plus de Tracy.
7. **Build** : lld et l'éditeur d'Apple (défaut des plateformes), outils instables surveillés
   mais pas adoptés avant leur passage en stable.

**Ce qui reste un pari** (à mesurer) : B3 (gros blocs directs), handle de 32 bits, pré-chauffage,
`fearless_simd` face à `wide`, gain réel de mimalloc 3.4+ face à 3.3.2, frontal parallèle sur
du vrai code.

**Ce qui est à la mode et ne convient pas.**

- Remplacer mimalloc par jemalloc : pas de chiffre publié qui le justifie (Meta annonce une
  reprise, pas un gain) ; ARM64 et grandes pages sont des *objectifs*.
- `gxhash` : dépend d'instructions matérielles précises ; pas de gain sur nos clés (entiers et
  handles).
- `tracing`/`fastrace` comme journal du moteur : formatage à l'appel, ou chemin d'exporteur ; notre
  anneau est plus simple et mesuré.
- `std::simd` : toujours nightly.
- Arène à mémoire virtuelle « maison » avec `unsafe` : il existe une voie sûre à essayer d'abord
  (`memmap2`) ; DEC-083.
- Le choix systématique de `mimalloc::purge_delay = 0` : il rendrait la mémoire plus vite mais
  au prix de la vitesse (le design le suppose et ne l'a pas mesuré : coût inconnu).

---

## 4. Ce que les designs doivent prévoir dès maintenant, lot par lot

Chaque entrée dit : ce que le lot fait aujourd'hui, ce que l'état de l'art ferait mieux, le
changement proposé, sa preuve. « Déjà au meilleur niveau » est dit quand c'est le cas.

### core-L0 — crates et dépendances de base

- **Aujourd'hui** : inscrit les six crates et épingle les dépendances de `Foundation` et
  `Commands` ; refait la résolution et `cargo-deny` en Rust 1.100.
- **Mieux** : (a) la table de dépendances doit permettre qu'on remplace `mimalloc` 0.1.52 par la
  première version qui embarque mimalloc ≥ 3.4.1 (voir `core-L3`) ; (b) `memmap2` 0.9.12
  (MIT OR Apache-2.0, admise) si la question 2 est acceptée ; (c) `fearless_simd` 1.0 en
  dépendance **de banc seulement** (hors du workspace) ; (d) `allocator-api2` à surveiller
  (voir plus haut).
- **Changement** : ajouter au dossier du lot les trois lignes ci-dessus, sous condition.
- **Preuve** : `cargo deny` en 1.100 ; licences : Apache-2.0 OR MIT admises. Sources :
  docs.rs (`memmap2`), dépôt de `fearless_simd`.

### core-L0b — dépendances des autres designs

- **Aujourd'hui** : `syn`, `quote`, `toml_edit`, `gdt-cpus`, `objc2`…
- **Mieux** : rien de mon sujet. **Déjà au niveau.** À noter : `syn` en options minimales
  réduit le temps de build des macros (inférence ; non mesuré).
- **Changement** : aucun.

### core-L1 — `t3dd_base` : handles, identifiants, temps, erreurs

- **Aujourd'hui** : `RawHandle` de 8 octets qui se retire au débordement ; `StableId` de 128
  bits ; temps en nanosecondes entières ; `quanta` ; erreurs à code stable sans allocation.
- **Déjà au meilleur niveau** : handle qui se retire (pratique citée par Weissflog) ; temps
  entiers (aucune accumulation en flottant, indispensable au rejeu) ; erreurs sans allocation
  à la frontière de frame.
- **Mieux** : (a) **un handle de 32 bits** en plus (`CompactHandle` : index et génération
  répartis par table, par exemple en réglage de déclaration), pour les tables chaudes et les
  tampons envoyés au GPU ; la place se retire au débordement et peut être rendue à un point sûr
  (changement de niveau), comme le suggère Weissflog. (b) **Réglage de calibrage d'horloge** :
  pouvoir différer l'étalonnage de `quanta` (voir `core-L7`).
- **Changement** : ajouter `CompactHandle` à la liste des types de `t3dd_base` **ou** le
  réserver explicitement dans le design pour un amendement (la forme textuelle `17v3` s'étend
  sans casser l'ancienne).
- **Preuve** : sources Floooh, Games from Within ; gain **non chiffré** en publication ;
  banc B6 (section 6) le dira.

### core-L2 — `t3dd_math`

- **Aujourd'hui** : glam derrière nos enveloppes, séries sur `wide` (`f32x4`, `f64x2`), quatre
  méthodes réécrites, option `deterministic` (fonction aléatoire à compteur).
- **Déjà au meilleur niveau** : l'enveloppe R2 (glam avance vite sur NEON : la 0.33.7 à la
  0.34.3 de l'automne 2026 sont des gains « gratuits ») ; décision par la mesure plutôt que par la
  réputation.
- **Mieux** : (a) **choix du jeu d'instructions à l'exécution** pour les lots sur x86-64 (sinon on
  perd AVX2 sur les PC qui l'ont, ou on multiplie les binaires) ; `fearless_simd` 1.0 est le
  candidat ; (b) **`deterministic`** : lots de largeur **fixe** (jamais « le plus large
  disponible »), `mul_add` interdit (ou remplacé par une multiplication puis une addition
  séparées), fonctions transcendantes par un chemin unique (la 0.34.x de glam permet `libm`).
- **Changement** : (1) la rotation `prep-maths` mesure aussi `fearless_simd` ; (2) le design
  écrit que `deterministic` fixe la largeur et exclut FMA ; (3) un test d'identité inter-machines
  tourne sur la CI des trois systèmes.
- **Preuve** : étude de Shnatsel (limite de `wide`), documentation de `wide` (`mul_add`), Box2D
  et Gaffer (FMA et déterminisme). Aucun chiffre de gain de `fearless_simd` pour nous : pari à
  mesurer **sur ARM ici** (B5), sur x86-64 par la CI (conçu, non mesuré).

### core-L3 — `t3dd_alloc`

- **Aujourd'hui** : allocateur global mimalloc 3.3.2 ; arènes bumpalo par worker ; `FrameBuffer`
  et `Pool<T>` par blocs ; lectures de la machine (page, ligne, mémoire, pression) ; compteurs
  par étiquette ; vidage sur pression ; `counting`.
- **Déjà au meilleur niveau** : arènes par worker avec contrat d'emprunt (2.3) ; taille de
  page lue à l'exécution (exigence d'Android 16 Kio, 2.5) ; pression lue par PSI sous Linux
  avec les seuils du démon d'Android ; aucune valeur en dur ; tout se compte.
- **Mieux** :
  1. **mimalloc à jour** (3.4.1 pour les correctifs NUMA et ≥ 4 Gio, 3.4.5 la plus récente
     lue dans le readme) ; choisir la crate qui l'embarque ; sinon garder la 3.3.2 et le dire.
  2. **Allocateur par cible** : la macro `install_engine_allocator!` choisit par `cfg` ; système
     sur Android et iOS jusqu'à un banc sur appareil.
  3. **Gros blocs directs au système** (2.2) pour blocs de pool au-delà d'un seuil réglable et
     pour les tampons de frame durables ; rendus au `drop` : retour sûr et prévisible.
  4. **Pré-chauffage** : une étape de chargement touche les pages de l'arène et du premier bloc
     de chaque pool, **sur le thread qui s'en sert** (placement local sous Linux, 2.6).
  5. **Grandes pages en option réglable** : Linux via conseil sur les blocs alignés sur 2 Mio ;
     Windows opt-in ; jamais par défaut ; mimalloc 3.2.6+ s'adapte seul.
  6. **Alignement des blocs de pool sur 2 Mio** sous Linux pour que les pages transparentes
     (ou multi-tailles) les couvrent : inférence ; à mesurer.
- **Changement** : amender §6.2, §6.3 et §6.4 du design (blocs directs, pré-chauffage, grandes
  pages en option) ; ajouter les réglages correspondants (`memory.block.direct_min_bytes`,
  `memory.prefault`, `memory.huge_pages`) avec défauts et dérivation de la machine.
- **Preuve** : documentation du noyau (THP, NUMA), Microsoft (grandes pages), Android
  (16 Kio), readme et options de mimalloc, docs.rs/`memmap2`. Chiffres : banc B1 à B3.

### core-L4 — `t3dd_collections`

- **Aujourd'hui** : `FastMap` (hashbrown + `rustc-hash`), `SeededMap`, noms internés
  (`boxcar`), `BoundedQueue`, `SpscRing` (`rtrb`), `SequencedRing` (à nous), `InlineVec`,
  `BitSet`, `ContentHash` (BLAKE3).
- **Déjà au meilleur niveau** : choix de hachage par clé (la bonne distinction clés internes
  et clés extérieures) ; anneaux sans allocation ; verrou de séquence écrit avec les ordres
  mémoire de Boehm et testé sous `loom`.
- **Mieux** : rien d'essentiel ; **à surveiller** : la fin de `allocator-api2` (2.3) quand
  `hashbrown` suivra le trait officiel de Rust 1.100.
- **Changement** : aucun maintenant ; une ligne de veille dans le design.
- **Preuve** : annonce de Rust 1.100 ; non vérifié pour `hashbrown`.

### core-L5 — `t3dd_journal`

- **Aujourd'hui** : site statique par appel ; enregistrement de 128 octets ; un anneau SPSC par
  thread ; vidage par le service ; historique sans verrou ; réveil armé au repos ; perte comptée
  quand un anneau est plein.
- **Déjà au meilleur niveau** : formatage différé (Quill, `defmt`) ; arguments non évalués
  quand le niveau écarte l'enregistrement ; aucun réveil au repos.
- **Mieux** : (a) **publier les latences par centile**, un lecteur qui suit, 1, 4, 8
  écrivains, comme Quill, pour pouvoir dire « notre appel coûte X ns au p99 » ; la mesure de
  saturation de Q-G1 reste utile pour la perte, pas pour la latence ; (b) le **puits de
  profilage de plateforme** (2.10) : `t3dd_profiling` a déjà `sink_inert` et `sink_tracy` ;
  prévoir un troisième puits (Instruments/Perfetto/PIX) ; (c) un pont `log` vers l'anneau pour
  les événements des bibliothèques tierces (chemin froid, déjà prévu).
- **Changement** : `bench/journal` du lot L9 publie les centiles ; amendement de
  `workspace.md` §3.2 pour le troisième puits (pas en P1 : réservé).
- **Preuve** : README de Quill (matériel et versions ci-dessus) pour la forme du banc ; notre
  matériel est différent, donc on compare la **méthode**, jamais les nanosecondes.

### core-L6 — `t3dd_module`

Hors sujet de cette étude (annuaire et cycle de vie). Aucun changement proposé.

### core-L7 — `t3dd_engine`, la façade, et l'exemple

- **Aujourd'hui** : démarrage en étapes ; premier appel de `quanta` à l'étape 1 ; graine
  tirée par `getrandom` ; réglages de couche 0 ; tests C-2 (zéro allocation dans la frame).
- **Déjà au meilleur niveau** : le démarrage ordonné ; le test C-2 qui prouve zéro allocation ;
  la graine de hachage posée avant toute table.
- **Mieux** : (a) **étalonnage de `quanta` hors du chemin de démarrage** sur mobile et console
  (jusqu'à 200 ms d'après le design) : option de le faire dans la tâche de service pendant que
  `std::time::Instant` sert ; (b) **étape de pré-chauffage** (core-L3) intégrée à l'étape de
  chargement.
- **Changement** : amender §3.7 ; `bench/demarrage` publie la durée de l'étalonnage et celle du
  pré-chauffage, **par plateforme quand c'est possible**.
- **Preuve** : constantes de `quanta` citées par le design ; inférence pour le reste.

### core-L8 — `t3dd_project`

Hors sujet. Aucun changement.

### core-L9 — les quatre bancs

- **Aujourd'hui** : `alloc-frame`, `journal`, `maths-enveloppe`, `demarrage`.
- **Mieux** : voir section 6 (B1 à B8) ; en particulier `alloc-frame` doit **compter les défauts
  de page** (le rapport de mimalloc les donne dans `stats_json`, bloc `process`, d'après le
  design) et comparer 3.3.2 à la plus récente.
- **Changement** : ajouter ces cas aux fiches de banc.

### core-LT et ses six passes (`workspace.md`)

- **Aujourd'hui** : lld sous Windows et Linux selon le défaut de Rust, éditeur d'Apple sous
  macOS ; pas de Cranelift ; pas de frontal parallèle ; profil de dev à `opt-level` fixé ;
  `sccache` et cache partagé à trancher avant P2.
- **Déjà au meilleur niveau** : mesurer avant de choisir ; refuser la nightly tant que le gain
  n'est pas lisible ; garder le profil `dev` (niveau 1 pour son code, 3 pour les
  dépendances) comme Bevy.
- **Mieux** : (a) **`-Zthreads`** : le calendrier a bougé (nightly qui l'active, stable « dans
  les mois ») : le rapport de P1 doit le remesurer sur du vrai code, une fois ; (b) **`wild`** :
  l'ajouter à la documentation Linux comme option, pas à la CI ; (c) **feature-unification** :
  mesurer `cargo build --timings` pour savoir si une même dépendance est compilée plusieurs
  fois avec des options différentes ; sinon pas de `hakari` ; (d) `hint-mostly-unused` : à
  évaluer en P2 pour les grosses dépendances (pas de grosse dépendance en P1).
- **Changement** : ajouter ces trois mesures au protocole de `dev.build_time.run_series` (§15.5).
- **Preuve** : blog Rust 1.90 (lld), dépôt de `wild`, annonce Phoronix du 2026-11-16, référence
  de Cargo.

### 4.2 Par plateforme

| Plateforme | Ce qui change pour le socle et la mémoire | Marque |
|------------|-------------------------------------------|--------|
| **macOS (référence)** | page de 16 Kio ; pas de grandes pages ; éditeur de liens d'Apple ; allocateur mimalloc (mesuré) ; pression par `sysctl`. | source (design, Apple) |
| **iOS** | page de 16 Kio ; sur iPhone 17, protections mémoire matérielles actives avec les allocateurs du système ; un allocateur de remplacement les contourne. À décider par un banc sur appareil. | source (Apple) + inférence |
| **Windows** | grandes pages seulement avec privilège ; au plus 64 cœurs logiques par groupe ; depuis Windows 11, un processus s'étale par défaut sur tous les groupes ; NUMA : chaque nœud tient dans un groupe ; lld comme éditeur de liens ; lecture de la limite d'un objet de tâche non faite (limite du design). | source (Microsoft) |
| **Linux** | mémoire locale au premier accès (donc arène créée par son thread) ; `madvise` ou `always` pour les grandes pages ; PSI pour la pression ; lld par défaut depuis Rust 1.90, `wild` en option ; page de 4 Kio sur x86-64, de 4, 16 ou 64 Kio sur ARM selon la distribution (**non vérifié** pour les 64 Kio). | source (noyau, Rust) |
| **Android** | page de 16 Kio exigée pour les nouvelles apps natives depuis 2025-11-01 ; Scudo par défaut ; MTE optionnel sur Pixel 8 à 10 par l'attribut `android:memtagMode` ; mimalloc : `ALLOW_THP` à 0 par défaut. | source |
| **Xbox** | `VirtualAlloc` comme sur PC ; tas Win32 sur pages de 2 Mio ; `XMemVirtualAlloc` pour le reste ; mimalloc : **non vérifié**. | source partielle |
| **PlayStation** | **non vérifié** : aucune documentation publique ; le socle doit rester indépendant de l'allocateur (une ligne). | non vérifié |
| **ARM contre x86-64** | cache de 128 octets supposé partout (design) ; NEON 128 bits contre AVX2 256 bits ; choix du niveau à l'exécution utile surtout sur x86-64 ; résultats de maths à rendre identiques. | inférence |
| **Peu de cœurs (1 à 2)** | une ou deux arènes ; anneaux du journal bornés (design : sous 1 Mio) ; pas de thread de fond. | design |
| **Beaucoup de cœurs, plusieurs nœuds** | arène par worker créée et touchée par son thread ; anneaux du journal proportionnés à la mémoire permise ; mimalloc détecte les nœuds (3.4.4 corrige les nœuds « creux ») ; sous Windows, appels sensibles aux groupes pour fixer les threads. | source + inférence |
| **Conteneur à mémoire limitée** | `memory.allowed_bytes` (design) ; PSI du groupe de contrôle ; déjà au niveau. | design |

---

## 5. Où le reste se range dans le plan

| Chantier | Ce qui y va |
|----------|-------------|
| **P1 (core-L0 à L9, LT)** | tout ce qui est en section 4 ; amendements de `core.md` §6.2 à §6.4, §3.7 et §3.11 ; protocoles de banc. |
| **P2** (GPU, fenêtrage) | puits de profilage Metal/Vulkan/D3D12 ; `memmap2` ou crate-frontière si la question 2 le décide ; `hint-mostly-unused` pour les grosses dépendances ; cache de build avant P2 (déjà prévu). |
| **P4** (assets, grandes pages) | grandes pages Linux et Windows ; blocs alignés sur 2 Mio ; lecture de la limite d'objet de tâche sous Windows (crate-frontière du design). |
| **P7** (CPU, niveaux) | choix des noyaux à l'exécution (`fearless_simd` ou autre) ; mécanisme T-BUILD-2 ; sélection par niveau de CPU. |
| **P9** (réseau, rejeu) | `deterministic` : chemins figés, test d'identité inter-machines en CI ; DEC-136. |
| **Mobile (P8c ou un lot dédié)** | allocateur par cible sur appareil ; MTE et protections d'Apple ; pages de 16 Kio sous Android et iOS. |

---

## 6. Les bancs de préparation à écrire avant de choisir (machine de référence)

Chaque banc se lance **sur la machine de référence** (M2 Max, macOS) quand il le peut ; ce qui
vise Linux, Windows, ARM ou x86-64 est **conçu**, exécuté par la CI, jamais publié comme mesure
de ce moteur. Les chiffres sont publiés avec la machine, la commande et le commit (règle 05).

| Banc | Question | Protocole en une ligne | Où | Règle de décision proposée |
|------|----------|------------------------|----|----------------------------|
| **B1** `prep-memoire` complément | mimalloc 3.3.2 ou la plus récente 3.4.x/3.5.x ? | refaire A1 à A3 et A5 de `prep-memoire` avec les deux versions, machine au calme | M2 Max | la plus récente gagne si elle est plus rapide hors du bruit en moyenne géométrique (DEC-130) et ne rend pas moins |
| **B2** `alloc-frame` : défauts de page | le pré-chauffage supprime-t-il les défauts de page des premières frames ? | compter les défauts de page (rapport de l'allocateur) sur 300 frames, avec et sans pré-chauffage | M2 Max | pré-chauffage retenu s'il réduit les défauts au-delà du bruit |
| **B3** gros blocs directs | un bloc direct (`memmap2`) rend-il la mémoire que mimalloc ne rend pas, à quel coût ? | allouer/libérer 1, 4, 16, 64 Mio ; empreinte par `/usr/bin/footprint` (comme le banc du design) ; temps par appel | M2 Max | retenu si ≥ 90 % rendu et coût dans le bruit du banc d'allocation courant |
| **B4** `journal` par centiles | latence d'un appel de journal sous charge réaliste | 1, 4, 8 écrivains, un lecteur qui suit ; p50, p99, p99,9 ; méthode du README de Quill | M2 Max (et CI x86-64 « conçu ») | publier ; comparer à la méthode, pas aux nanosecondes de Quill |
| **B5** `prep-maths` lots | `fearless_simd` ou `wide` pour les séries M1, M5 à M9 ? | mêmes boucles que `prep-maths`, quatre tailles, f32 et f64 ; NEON seulement | M2 Max | la plus rapide hors du bruit gagne ; sur x86-64 : conçu |
| **B6** `bench/pool` handle de 32 bits | un handle compact accélère-t-il lecture et parcours ? | lecture et parcours à 1 024, 65 536, 1 048 576 places, éléments de 16, 64, 256 octets | M2 Max | retenu si plus rapide hors du bruit sur au moins un cas sans en perdre un autre |
| **B7** build | lld contre éditeur d'Apple (1.100) ; frontal parallèle ; unification des options | séries de `dev.build_time.run_series` sur `p1-simulation` ; `cargo build --timings` | M2 Max (mac) ; Linux « conçu » | règle de `workspace.md` §15.11 (hors du bruit, sans ralentir C-1) |
| **T1** test CI d'identité des maths | `deterministic` donne-t-il les mêmes bits sur ARM macOS, x86-64 Linux et Windows ? | mêmes entrées, hachage des sorties, comparées entre les trois systèmes | CI | échec bloquant : un seul bit de différence |

---

## 7. Ce qui n'est pas vérifié

- **Versions de mimalloc au-delà de 3.4.5** : des pages montrent 3.5.x et 3.7.0 ; le readme que
  j'ai lu s'arrête à 3.4.5 (2026-08-05). La crate Rust `mimalloc` suit-elle ? **non vérifié**.
- **Chiffres de Phoronix sur les grandes pages** (page inaccessible) ; **versions** de jemalloc
  5.3.1 et 5.4 (sources secondaires) ; **version de Tracy** embarquée par `tracy-client` 0.19.0
  (je n'ai trouvé que 0.13.x).
- **Licence de `fearless_simd` 1.0** : lue sur 0.4.1 et le dépôt ; aucun fichier de la 1.0.
- **Comportement de `memmap2` sous Windows** (engagement immédiat ou paresseux) ; conseils
  sûrs pour les grandes pages ; **aucun banc** de `memmap2` contre mimalloc.
- **Support de l'API d'allocateur stable par `bumpalo` et `hashbrown`** : non vérifié.
- **Toute information de PlayStation** et la plupart de celles de Xbox : documentation sous
  accord de confidentialité ou page lue en résumé.
- **Part des PC avec AVX2** : aucun chiffre trouvé.
- **Texte original** des articles de Fleury et de Fiedler : lus par résumés.
- **Coût d'une zone de profilage** : aucun chiffre fiable ; **gain du frontal parallèle**
  (20 à 30 %) : matériel non précisé.
- **Page de 64 Kio sous des distributions ARM** : non vérifié.
- **Rien de ce rapport n'est une mesure** de notre moteur ; les chiffres du design cités sont
  ceux de `prep-memoire` et `prep-maths`.

Licences : toutes les bibliothèques proposées entrent dans la liste blanche (MIT,
Apache-2.0, MIT OR Apache-2.0, Zlib) ; aucune brevetée trouvée ; Quill (MIT) et le code de Tracy
ne sont pas à reprendre (Tracy est déjà dépendance de P0 ; sa licence : **non vérifié**, de
mémoire BSD-3-Clause, admise).

---

## 8. Questions pour le mainteneur

Recommandation en premier, comme demandé (DEC-088).

1. **Allocateur par cible ?** (a) mimalloc partout, avec une ligne par cible et un banc sur
   téléphone avant de décider du système sur mobile — **recommandé** ; (b) mimalloc partout,
   décision figée ; (c) allocateur du système sur mobile dès P1. *Pourquoi* : sur un iPhone 17 ou
   un Pixel 8 et au-delà, l'allocateur du système profite du marquage mémoire matériel qu'un
   allocateur de remplacement contourne ; on ne peut pas le savoir sans banc sur appareil.
2. **Gros blocs rendus directement au système ?** (a) oui, par `memmap2` (aucun `unsafe` chez
   nous), à mesurer d'abord par B3 — **recommandé** ; (b) non, forcer mimalloc par son réglage de
   purge au lancement ; (c) une crate-frontière pour réserver/valider la mémoire (DEC-083 : seulement
   si (a) échoue).
3. **`fearless_simd` au banc de maths ?** (a) oui, au banc seulement, sans toucher à la décision
   de `wide` avant la mesure — **recommandé** ; (b) non.
4. **`deterministic` fige-t-il les chemins de calcul ?** (a) oui : largeur de lot fixe, FMA
   interdit, un seul chemin pour les fonctions transcendantes, test d'identité en CI —
   **recommandé** ; (b) non, les résultats peuvent différer entre machines.
5. **Handle compact de 32 bits ?** (a) oui si B6 le justifie (DEC-130) — **recommandé** ;
   (b) non.
6. **Grandes pages ?** (a) option réglable, éteinte par défaut ; Linux par conseil sur blocs
   alignés, Windows en opt-in — **recommandé** ; (b) jamais ; (c) activées par défaut sous Linux.
7. **`wild` sous Linux ?** (a) à documenter comme option, pas dans la CI — **recommandé** ;
   (b) l'adopter pour les builds Linux de dev ; (c) l'ignorer.

---
