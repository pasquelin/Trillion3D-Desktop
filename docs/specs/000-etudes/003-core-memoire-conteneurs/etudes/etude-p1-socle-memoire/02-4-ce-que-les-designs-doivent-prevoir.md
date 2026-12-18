# Étude — le socle et la mémoire (P1) : l'état de l'art de novembre 2026 — partie 2/2
Index : [etude-p1-socle-memoire.md](../etude-p1-socle-memoire.md)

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
