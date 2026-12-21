# core — 3.13 Le temps du film et de la vidéo, la couleur et la lumière, les fils de périphérique (DEC-181) … 3.16 Troisième passe : le repère de la caméra, le tirage à compteur, l'interface, les effets, le monde, le code de jeu (DEC-185 à DEC-206)
Index : [core.md](001-core-sommaire-et-validation.md)

### 3.13 Le temps du film et de la vidéo, la couleur et la lumière, les fils de périphérique (DEC-181)

Le moteur ne sert pas qu'au jeu (DEC-177) : le cinéma, la télévision, la production virtuelle et
la réalité virtuelle comptent le temps autrement. Une cadence entière ne sait pas dire 23,976
images par seconde ; une séquence à 30 images par seconde jouée contre une vidéo à 29,97 dérive
d'environ 108 images par heure (calcul de l'étude `etude-usages-hors-jeu.md` §9.3, un facteur
1001/1000 sur 108 000 images). Le mainteneur a décidé de poser ce temps dès P1 (DEC-181) : le
coût est petit maintenant, une migration plus tard serait lourde.

**`Rate`, la cadence rationnelle.** Deux entiers, `num` (32 bits, au moins 1) et `den` (32 bits,
non nul) : la cadence vaut `num / den` images ou pas par seconde. Elle est **toujours rangée
réduite** (48/2 devient 24/1 : une écriture canonique, pas une correction de sens), donc deux
cadences égales ont la même forme. Forme textuelle : `120` quand `den = 1`, sinon `24000/1001`.
Un nombre décimal (`29.97`) est **refusé** avec le code `base.rate_decimal` et la forme exacte à
écrire en indice (`30000/1001`) : deviner la fraction serait une correction silencieuse
(REG-14). L'instant de l'image ou du pas `k` vaut `⌊k × 10⁹ × den / num⌋` nanosecondes, calculé
en entiers de 128 bits : `k` sous 2⁶⁴, 10⁹ sous 2³⁰ et `den` sous 2³² laissent le produit sous
2¹²⁶, sans débordement possible. Chaque instant se calcule depuis `k`, jamais par une somme :
**aucune dérive**, même sur une journée. Une cadence dont la période tombe sous la nanoseconde
(`num > 10⁹ × den`) est **refusée** (`base.rate_period_under_ns`) : deux images y auraient le même
instant, et aucun inverse ne pourrait les séparer.

**L'inverse, `index_at`** (corrigé à la préparation de la validation, DEC-223) : l'image qui
contient un instant est **la dernière image dont l'instant est au plus `ns`**, et elle vaut
`⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, en entiers de 128 bits (`ns` est un `Nanos` de 64 bits,
donc `(ns + 1) × num` reste sous 2⁹⁶). La forme des passes précédentes, `⌊ns × num / (10⁹ × den)⌋`,
était **fausse** : l'instant d'une image est arrondi par défaut à la nanoseconde, si bien que,
quand la période n'est pas un nombre entier de nanosecondes, l'image commence un peu avant la
fraction exacte, et cette forme la rangeait dans l'image d'avant. À 120 images par seconde,
l'image 1 commence à 8 333 333 ns, et l'ancienne forme rendait 0 pour cet instant. Le banc
`prep-temps-rationnel` l'a compté par des calculs en entiers, les mêmes sur toute machine : de
1 381 020 à 6 912 000 images perdues ou doublées par jour, de 24000/1001 à 120 (fiche du banc,
règle 3 ; aucun chronométrage n'entre dans ce compte). **Preuve de la forme retenue**, avec
`D = 10⁹ × den` : `⌊k × D / num⌋ ≤ ns` ⟺ `k × D / num < ns + 1` ⟺ `k × D ≤ (ns + 1) × num − 1`
(des entiers) ⟺ `k ≤ ⌊((ns + 1) × num − 1) / D⌋`. La plus grande image qui commence au plus à
`ns` est donc exactement cette valeur. La période valant au moins une nanoseconde, les instants
croissent strictement, et pour tout `k` : `index_at(instant(k)) = k` et
`index_at(instant(k + 1) − 1) = k` — aucune image perdue ni doublée. Le résultat tient en 64
bits (il ne dépasse jamais `ns`). Test : `rate_instants_exact_over_a_day` (§12, lot L1), qui
vérifie les deux égalités sur chaque image d'une journée.

**Le coût, deux points à trancher par la mesure** (§13, « Préparation de la validation »,
points C-M1 et C-M2 ; aucun ne change une valeur rendue, seulement le chemin du calcul) :

- **À trancher par la mesure — la voie `den = 1`** (C-M1). Défaut : quand `den = 1` et que le
  produit tient en 64 bits, le calcul se fait en 64 bits, la formule d'une cadence entière ; un
  jeu à 120 pas par seconde ne paie donc rien de plus. C'est l'option la plus probable : sur les
  cibles 64 bits, une division de 128 bits passe par une fonction de la bibliothèque du
  compilateur, une division de 64 bits par une instruction (fiche de `prep-temps-rationnel`,
  « Les formes de T1 » et « Conçu, non mesurable ici »). Banc : `prep-temps-rationnel`, partie
  T1, règle 2. Règle (DEC-103, DEC-130) : la branche ne part que si la formule unique de 128
  bits est **plus rapide au-delà du bruit** que la formule entière à chaque cadence entière ;
  dans le bruit, la branche reste et se remesure (option retenue par la conformité ; la règle
  2 de la fiche, qui la retirait dans le bruit, est alignée).
- **À trancher par la mesure — au-delà de 64 bits** (C-M2). Quand `k × 10⁹ × den` (ou
  `(ns + 1) × num`) dépasse 2⁶⁴ — après environ 3,6 jours d'images à 60000/1001, 8,9 jours à
  24000/1001, 4,9 ans à 120 —, la division de 128 bits prend son chemin long. Défaut : la même
  formule de 128 bits, exacte partout. Candidate : la **forme décomposée**, `k = q × num + r`,
  instant = `q × 10⁹ × den + ⌊r × 10⁹ × den / num⌋` ; pour l'inverse, avec `D = 10⁹ × den`,
  `ns + 1 = q × D + r` (`0 ≤ r < D`) : si `r = 0`, l'image vaut `q × num − 1` (et `q ≥ 1`,
  puisque `ns + 1 ≥ 1` : aucun débordement par le bas), sinon `q × num + ⌊(r × num − 1) / D⌋`
  (de `⌊((q × D + r) × num − 1) / D⌋`, le terme `q × num` sortant entier). Les deux ne font que des divisions de 64 bits quand
  `num × 10⁹ × den` tient en 64 bits, ce qui est vrai des cadences du film et de la télévision.
  Banc : `prep-temps-rationnel`, famille `past_64_bits` (publiée aujourd'hui sans règle),
  complétée de cette forme. Règle (DEC-103, DEC-130) : la forme décomposée prend le chemin long,
  et seulement lui (la moitié haute du produit choisit la branche), si elle est plus rapide
  au-delà du bruit à chaque cadence où elle s'applique ; dans le bruit, la formule unique reste.

Ces deux choix ne sont **pas des réglages** : les formes rendent la même valeur au bit près, elles
ne changent aucun comportement (règle n°4 : un réglage porte une valeur de comportement) ; un
réglage ajouterait un test lu à chaque appel. Changer d'option, ce sont quelques lignes dans
`Rate::instant_ns` et `Rate::index_at_ns`, derrière une interface inchangée, tenues par le même
test.

**`RationalTime`, un instant ou une durée en images.** Un entier signé de 64 bits et sa `Rate`.
Deux valeurs de cadences différentes se comparent exactement, par produit croisé en entiers de
128 bits. Changer de cadence (`rescale`) dit toujours son arrondi (`floor`, `nearest`, `ceil`) :
aucun arrondi caché. Le temps des courbes et des pistes d'un document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) et les
commandes datées sur le temps d'une séquence (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) s'écrivent avec lui.

**`Timecode`, le code temporel.** Heures, minutes, secondes, images, et un format
(`TimecodeFormat { rate: Rate, drop_frame: bool }`). Les **images sautées** suivent la règle
publique du code temporel de la télévision : au début de chaque minute qui n'est pas un multiple
de dix, les numéros d'image 0 et 1 sont sautés à 30000/1001 (0 à 3 à 60000/1001) ; aucune image
n'est perdue, seuls des numéros le sont, si bien que l'heure du code suit l'heure réelle. Ce
format n'est admis qu'à ces deux cadences (`base.timecode_drop_frame_invalid` sinon). Les
conversions entre code et numéro d'image sont exactes dans les deux sens ; un code qui nomme un
numéro sauté est refusé (`base.timecode_skipped`) ; au-delà de 24 heures, la conversion rend à part
le nombre de jours écoulés, jamais un code qui reboucle en silence. Forme textuelle :
`01:00:00:00`, et `01:00:00;00` (point-virgule avant les images) quand les images sont sautées.
Aucune bibliothèque n'est prise : la règle est courte, et la seule bibliothèque libre relevée
pour le code temporel audio (`libltc`) est sous LGPL, refusée par DEC-061 (étude, §4.4).

**`WallTime`, l'horloge murale.** `Nanos` reste le temps du moteur : monotone, depuis le
démarrage, il ordonne et mesure. L'horloge murale dit **l'heure du monde**, pour se caler sur une
autre machine, un code temporel de diffusion ou une horloge de réseau de précision (P9c). Une
`WallTime` est une **lecture prise au même instant que l'horloge monotone** : les nanosecondes
depuis l'époque Unix, l'échelle (`utc` ou `tai`), la source (`system` en P1 ; `ptp`, `timecode`,
`given` quand une source extérieure la fournit, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16), une incertitude, et le
`Nanos` de la lecture. `WallClock::sample()` lit l'horloge du système entre deux lectures de
l'horloge monotone (`MonotonicClock`, donc `std::time::Instant` depuis le amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md) : son `at`
se compare à tout `Nanos`, de n'importe quel fil) et donne l'écart des deux comme incertitude. Elle n'est **jamais lue dans
une frame** : par un service, par un fil de périphérique ou par une commande. `UtcTime` reste le
type de l'audit (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` l'emploie) ; `WallTime::utc()` en rend un.

**`ColorSpace` et `PhotometricUnit`, des étiquettes.** Une couleur sans son espace est ambiguë,
une lumière sans son unité aussi. `ColorSpace` nomme l'espace : `srgb`, `linear_srgb`,
`display_p3`, `linear_display_p3`, `rec2020_linear`, `rec2100_pq`, `rec2100_hlg`, `acescg`,
`aces2065_1`, `cie_xyz_d65`, et `named` pour un espace qu'un projet déclare (une configuration de
gestion des couleurs, P3c) ; chaque valeur connue porte en données ses primaires, son blanc et sa
courbe de transfert, sans aucun calcul ici (les conversions vivront dans `t3dd_math`, P3c).
**Qui possède le nom des courbes** (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md) : `core-L1` avait écrit `TransferCurve` ici et
`core-L2` `color::ColorCurve` dans les maths, deux énumérations aux mêmes valeurs, `Linear`,
`Srgb`, `Pq`, `Hlg`). Le nom est une **étiquette**, comme `ColorSpace` qui la porte : il vit ici,
**`TransferCurve`**, et seulement ici. `t3dd_math` n'a plus d'énumération à lui : `color` réexporte
`TransferCurve` et lui donne ses calculs par un trait, `TransferMath` (`encode`, `decode`), écrit
dans les maths. `t3dd_base` ne peut pas dépendre de `t3dd_math` (il n'a qu'une dépendance
tierce, `quanta`), alors que `t3dd_math` peut dépendre de `t3dd_base` sans boucle : c'est ce que
fait cet amendement, et c'est ce qu'il faudra de toute façon en P3c, quand les maths
convertiront d'un `ColorSpace` à l'autre. `PhotometricUnit` nomme l'unité d'une grandeur de lumière :
`lm` (flux), `cd` (intensité), `lx` (éclairement), `nit` (luminance, candela par mètre carré),
`ev100` (exposition). La réflexion de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` les attache à un champ ; le document les écrit ;
l'éditeur les affiche. **`NameKey`**, le nom que porte `ColorSpace::Named` : `t3dd_base` n'a pas les
noms internés (`NameId` vit dans `t3dd_collections`, au-dessus), donc un nom court gardé en place,
**32 octets** (une longueur sur un octet et 31 octets de texte), copiable, sans allocation ; sa
grammaire est celle d'un segment de nom du moteur : `snake_case` en ASCII, `[a-z][a-z0-9_]*`, de 1 à
31 octets ; sa forme textuelle est le texte lui-même ; un nom plus long ou hors grammaire est refusé
(`base.name_key_invalid`), jamais tronqué. Test : `name_key_grammar_and_bounds` (L1). Rien n'est converti en silence : un champ d'unité `lm` reçu en `cd` est
refusé avec les deux unités.

**Le fil « périphérique ».** Une carte de capture, un paquet du réseau, une horloge extérieure ou
un casque font attendre un thread dans le système. Ce thread n'est jamais un worker : c'est un
**thread dédié de rôle `Peripheral`**, créé par l'ordonnanceur pour le module qui en a besoin
(`ordonnanceur.md` §3.23), déclaré `Sleeping` (il attend presque toujours), d'une classe réglable,
haute pour une horloge extérieure. Il ne touche aucun monde : ce qu'il lit part par un anneau à
un producteur (`SpscRing`) et un réveil (`WakeHandle` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). Rien ne se code en P1 au-delà
du rôle : les appareils arrivent en P2 et en P9c.

**Le son, à l'échantillon près** (seconde passe, étude `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` §4 et
§7). Une commande ou un événement sonore se date à l'échantillon : c'est un `RationalTime` dont la
cadence est celle de l'appareil (`48000/1`) — **nom arrêté avec `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`** : `RationalTime` est
à la fois l'instant de séquence et l'instant en échantillons ; la forme « échantillon » de la cible
d'une commande porte un `RationalTime` à la cadence de l'appareil, jamais un `u64` nu, et la durée d'un bloc s'écrit de même (`128` à
`48000/1`, soit 2,67 ms) ; aucun type de plus. La comparaison exacte d'un instant en échantillons à
un pas de la simulation ou à une image d'une séquence vient du produit croisé (ci-dessus).
**La file sans attente d'un producteur à un consommateur** que demandent le son, le réseau et
l'entrée est déjà au socle : `SpscRing<T>` (§3.4), sur `rtrb` 0.4.1 (MIT OR Apache-2.0, retenu par
Q-G1) : sans attente des deux côtés, sans verrou, sans allocation après sa création, donc
utilisable par le fil temps réel du son. `triple_buffer`, que l'étude écarte, est sous MPL-2.0,
refusée (DEC-061) : il n'entre pas. Test : `spsc_ring_never_waits_nor_allocates` (L4).

**Sans fenêtre ne veut pas dire sans carte graphique.** `HostProfile::Headless` dit seulement
qu'il n'y a pas de fenêtre ; une machine de rendu d'une ferme de calcul (P9b) est sans fenêtre,
avec les modules de la carte graphique. Les modules présents le disent, pas le profil.

### 3.14 Toutes les plateformes, tous les matériels : les chemins du socle (DEC-142, DEC-148)

La machine du mainteneur n'est pas une référence (DEC-148) : elle sert à mesurer. Ce socle ne
suppose ni mémoire unifiée, ni taille de page, ni ligne de cache, ni nombre ou type de cœurs, ni
jeu d'instructions. Ce qu'il ne peut pas lire, il le dit (`memory.status`, `engine.info`). Chaque
chemin qui dépend du matériel ou du système est écrit ; celui qui ne tourne pas sur la machine de
mesure est compilé et testé par la CI des trois systèmes, et « conçu sans être mesuré ».

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-------------|-------------|-----|-------|------|
| allocateur global (T-CPU-3, DEC-153) | mimalloc | mimalloc, non vérifié | mimalloc | **allocateur du système** | mimalloc | **allocateur du système** | celui du kit, par la même ligne | celui de la cible WebAssembly (P8b) | l'allocateur du système | mesuré sur macOS (`prep-memoire`) ; le reste conçu ; l'écart sur téléphone se publie quand un appareil existe, sans changer le défaut (DEC-153) |
| gros blocs rendus au système (T-CPU-9) | `memmap2`, mémoire anonyme | non vérifié | idem Windows | idem Windows | idem Windows | idem Windows | par l'interface du kit | aucun : la mémoire linéaire ne se rend pas (P8b) | mimalloc et les voies de la question 11 | à mesurer par B3 sur macOS ; conçu ailleurs (§6.7) |
| pré-chauffage des pages (T-CPU-10) | écrire les pages par le thread qui s'en sert | idem Windows | idem, et le conseil « remplir pour écrire » sur un bloc direct (noyau 5.14 et suivants) | idem Windows | idem Windows | idem Windows | idem Windows | sans objet | rien de plus | à mesurer par B2 sur macOS, plateforme par plateforme (§6.7, DEC-194) |
| grandes pages (T-CPU-7) | pages larges par mimalloc, avec le droit du système, demandées avant le lancement | non vérifié | conseil `HugePage` sur un bloc direct aligné sur 2 Mio | non | aucune pour un programme (§6.3) : refus dit | aucune : refus dit | non vérifié | sans objet | pages ordinaires | éteint par défaut (DEC-154) ; tests de CI |
| taille de page | lue | lue | lue (4, 16 ou 64 Kio sur ARM) | lue (4 ou 16 Kio) | lue (16 Kio) | lue (16 Kio) | lue | 64 Kio (la page de WebAssembly) | 4 Kio pour les arrondis, dit | tests de CI à 4, 16 et 64 Kio par faits fournis (T-CPU-16) |
| ligne de cache | lue (x86-64) ; constante sur ARM | constante | lue | lue | lue | lue | constante | constante | 128 octets | mesuré sur macOS |
| mémoire permise | physique en P1 (objet de tâche non lisible sans `unsafe`, §6.3) | non vérifié | groupe de contrôle | groupe de contrôle | physique | physique | non vérifié | la mémoire linéaire permise (P8b) | la physique, dit | conçu |
| plusieurs nœuds mémoire (NUMA) | l'arène d'un worker est créée **et touchée** par son thread ; le groupe de processeurs du worker suit son affinité souple (`ordonnanceur.md` §3.23) | non vérifié | idem : la page naît sur le nœud du thread qui la touche (politique par défaut du noyau) | un seul nœud | un seul nœud | un seul nœud | non vérifié | un seul nœud | un seul nœud | conçu, non mesuré : aucune machine à plusieurs nœuds |
| SIMD des séries (T-CPU-2, T-CPU-12) | niveau de base et niveau x86-64-v3 livrés côte à côte, choisis au lancement (T-BUILD-2, T-ECS-7) ; choix à l'exécution par `fearless_simd` s'il gagne au banc | non vérifié | idem Windows sur x86-64 ; NEON sur ARM | NEON | NEON | NEON | non vérifié | `simd128` (P8b) | scalaire | NEON mesuré (`prep-maths`) ; x86-64 conçu |
| calcul identique d'une architecture à l'autre (T-CPU-13) | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | — | test de CI sur aarch64, x86-64 et `wasm32-wasip1` (§12, étape `xarch-identity` de LT7) |
| horloge monotone, `MonotonicClock` (amendement 3) | `std::time::Instant` (`QueryPerformanceCounter`) | non vérifié | `std::time::Instant` (`CLOCK_MONOTONIC`) | idem Linux | `std::time::Instant` (`CLOCK_UPTIME_RAW`) | idem macOS | non vérifié | `quanta` par l'horloge de la page ; origine propre à chaque fil du navigateur, à corriger en P8b (§3.16 point 8) | — | mesuré sur macOS (aucun recul entre fils, DEC-228) ; le test entre fils joue sur la CI des trois systèmes |
| chronomètre d'un fil, `ThreadStopwatch` (amendement 3) | compteur du processeur par `quanta` (`rdtsc`) si le compteur est invariant et `rdtscp` présent, sinon l'horloge du système (`src/detection.rs`) | non vérifié | idem Windows sur x86-64 ; compteur `cntvct_el0` sur ARM | compteur `cntvct_el0` | idem Android | l'horloge du système : `quanta` n'y lit pas le registre (`src/detection.rs`) | non vérifié | `quanta` par l'horloge de la page | l'horloge du système (`quanta` y retombe) | mesuré sur macOS ; durée d'étalonnage publiée par plateforme (`bench/demarrage`) |
| horloge murale | horloge du système | idem | idem | idem | idem | idem | idem | idem | — | P1 : système seulement ; sources extérieures en P9c |
| puits du profileur (T-CPU-15) | Tracy ; PIX réservé | PIX réservé | Tracy ; Perfetto réservé | Perfetto réservé | Tracy ; Instruments réservé | Instruments réservé | celui du kit, réservé | aucun (P8b) | aucun puits : coût nul | Tracy mesuré (P0) ; puits de plateforme réservés (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17) |
| éditeur de liens (T-BUILD-4) | `lld` | celui du kit | `lld` ; `wild` en option documentée | celui du NDK | l'éditeur de liens du système | l'éditeur de liens du système | celui du kit | celui de la cible WebAssembly | — | mesuré sur macOS ; Linux conçu (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.10) |
| mémoire partagée avec la carte graphique | **rien supposé** : aucune donnée du socle n'est lue par la carte graphique ; P2 lit le fait et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 en tire ses deux chemins | idem | idem | idem | idem | idem | idem | idem | — | — |

### 3.15 Débogage et travail en équipe : ce que le socle pose dès P1 (DEC-143 à DEC-145)

**Débogage (DEC-144, étude `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/002-etude-debug-ce-que-le-mainteneur-a-decide-et-l.md` §4).** Le socle ne livre aucun outil de débogage en
P1 ; il réserve leur place pour qu'aucun format ne se migre plus tard.

- **Domaines réservés** : `debug`, `inspect`, `trace`, `replay`. La liste des domaines réservés
  est celle de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; ce design en dit l'appartenance : quand il existe, le module
  `debug` (marque `test`, §3.2) les possède (son domaine et trois `extra-domains`). D'ici là, une
  commande de ces domaines répond « module absent ».
- **Le débogage ne change jamais la simulation.** Rien de ce que le socle offre pour regarder
  (journal, compteurs, profileur, dessin de débogage, observation) n'écrit dans un monde. La
  preuve est un test de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`debug_tools_change_nothing`, §12 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) : une partie
  rejouée avec tous les outils de P1 allumés donne les mêmes empreintes qu'éteints.
- **Le sujet d'un enregistrement du journal** (§3.5) et **les compteurs à domaine** du profileur
  (processeur, carte graphique, mémoire, réseau, chargement ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17).
- **Le dessin de débogage** : la crate `t3dd_debug_draw`, nom et place réservés (§3.8). Ses
  formes sont des données écrites dans des tampons par worker, publiés au pas par le mécanisme de
  publication de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (un canal) ; ses macros se compilent à vide sans le module `debug`, et
  `project.module.check_presence` prouve qu'aucun symbole ne reste. Elle naît avec son premier
  dessin (P3b).

**Travail en équipe (DEC-143, DEC-145, étude `docs/specs/P8-editeur-complet-export-web-et-ia/366-travail-en-equipe/002-etude-equipe-ce-que-le-mainteneur-a-decide-et-l.md` §4).**

- **`project.create` prépare le projet pour git**, d'office, et `project.vcs.generate` le refait sur
  un projet existant (le même code, qui ne change que ce qui manque : le refaire ne change rien) :
  - **fichiers ignorés** (`.gitignore`) : le dossier de build (`target/`), le cache de cuisson
    (P4 : jamais dans git, étude `etude-assets-streaming.md` §5), l'état local de chaque personne
    (le fichier d'utilisateur des réglages, que `reglages.md` §3.11 sépare des réglages partagés ;
    l'état de l'éditeur), les fichiers temporaires de l'écriture qui ne perd rien
    (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1), les caches de shaders et de pipelines (P2). La liste est un réglage,
    `project.vcs.ignore_patterns` ;
  - **attributs de git** (`.gitattributes`) : fins de ligne en LF pour les textes ; les
    documents du moteur qu'un pilote sait fusionner sont rattachés à ce pilote (`merge=t3dd`, motifs
    ci-dessous) ; les **fichiers lourds** dans Git LFS et
    **verrouillables** (`filter=lfs diff=lfs merge=lfs -text lockable`), par la liste
    `project.vcs.lfs_patterns`. **Le texte n'est jamais verrouillé** (DEC-145) ;
  - **le pilote de fusion des scènes** (`scene.merge`, DEC-143, au lot de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) inscrit
    dans la configuration locale du dépôt (`merge.t3dd.driver`, qui appelle
    `t3dd merge-driver`) ;
  - **git est appelé par son programme du système** (`project.vcs.program`, `git` par défaut),
    derrière une interface « fournisseur de versions » de `t3dd_project` (`VersionProvider`) qui
    admettra d'autres outils (P3b, P8). Pas de dépôt : `git init`. Git LFS absent : le reste se
    fait, et la réponse le dit (`project.vcs_lfs_missing`, avec la commande qui l'installe) ;
    rien n'est caché. Tout cela est une entrée-sortie d'**outil**, jamais d'un hôte en marche.
- **Noms arrêtés avec `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** : l'état local de chaque personne vit sous
  `.t3dd/`, ignoré par git ; un seul pilote de fusion, **`t3dd`**, pour les documents de scène
  (`*.scene.toml`, `*.scene/**/*.toml`) et les fichiers de réglages (`settings/**/*.toml`), écrit
  `merge=t3dd` dans `.gitattributes`, avec `eol=lf` ; `project.validate` (défini par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`)
  refuse un fichier qui garde une table `merge_conflict` laissée par le pilote.
- **Fichiers du projet faciles à fusionner** : `project.module.add` et `project.module.remove`
  rangent les dépendances de module du manifeste du jeu dans l'ordre des noms, une par ligne ;
  `engine_modules.rs` est généré dans un ordre fixe, et après une fusion git,
  `project.module.check` dit s'il faut le régénérer (`project.module.generate`) au lieu de
  résoudre un conflit à la main.
- **Identité d'un asset indépendante de son chemin** (T-IO-3, MUST, P1 et P4 ; DEC-145) : la forme
  est **arrêtée**, comme au §3.3 : `AssetId(u128)` dans `t3dd_base`, écrit en P1 (lot L1), forme
  textuelle de 32 chiffres hexadécimaux, réexporté par `t3dd_ecs::identity` ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` fige les liens
  d'un document vers un asset sur cet identifiant. Sa création (128 bits tirés au hasard, collision
  testée) est à l'outil (`t3dd_project`, P4), jamais dans une frame ; **seul son rangement** (fichier
  d'accompagnement ou index central) reste à trancher avec l'architecte de P4. Cela tient DEC-145 et
  T-IO-3 parce que le lien ne nomme que l'identifiant, jamais le chemin ni l'endroit où il est rangé :
  déplacer ou renommer un asset ne casse aucun lien, deux personnes qui créent des assets en parallèle
  sur leurs branches n'entrent pas en collision, et le choix du rangement par P4 ne change ni la valeur
  ni la forme des liens.

### 3.16 Troisième passe : le repère de la caméra, le tirage à compteur, l'interface, les effets, le monde, le code de jeu (DEC-185 à DEC-206)

Sources : les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels et du code de jeu (DEC-185 à DEC-206) ; les lignes T-AUD, T-UI, T-MON, T-EFX et T-JEU de
`docs/regles/03-techniques-de-pointe/00-sommaire.md`. **P1 prévoit, il ne code pas les chantiers suivants** : ce
qui suit est ce que le socle offre pour que P3, P6, P6b, P6c, P7 et P9 n'aient rien à casser. Chaque
point dit ce qu'il coûte quand le module qui s'en sert est absent.

**1. Un seul passage vers le repère de la caméra (T-MON-1, T-MON-2).** Les positions restent en `f64`
absolues, sans origine mobile. Côté processeur, les matrices sont **en double** : `WorldAffine`, une
partie linéaire 3×3 en `f64` et une origine `WorldPosition`, se compose en `f64`. La **seule**
réduction vers `f32` est écrite une fois, dans `t3dd_math` : `camera_relative(&WorldAffine, camera)`
rend l'`Affine` en `f32` relative à la caméra, et `WorldPosition::relative_to` est le même calcul pour
un point. Les champs de `WorldPosition` et de `WorldAffine` sont privés : aucun autre chemin ne sort un
`f32` d'une position du monde, et le compilateur le tient. L'origine flottante, que DEC-198 garde en
option mesurée pour les appareils modestes, ne change que la position soustraite : la même fonction la
sert (P6). Ce qui reste en repère monde sur la carte graphique (ombres lointaines, brouillard, océan,
par décalage de cellule en entiers) est l'affaire de P3, P3c et P6. Test `camera_relative_error_bounded`
(L2) : à 10, 100, 1 000 et 6 400 km de l'origine, l'erreur de position relative reste sous un ulp de
`f32` de la distance à la caméra. Coût sans grand monde : aucun ; c'est le passage que tout rendu
fait déjà.

**2. Un seul générateur aléatoire, à compteur, identique partout (T-ECS-6, T-MON-7, T-EFX-25,
T-NON-37).** Le tirage de l'ECS (`Random::draw`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17), celui des effets (graine de l'effet,
indice de naissance) et celui de la génération des mondes (graine, clé de cellule, règle, indice) sont
**la même fonction**, écrite à un seul endroit, `t3dd_math::draw` :
- **la fonction** : Philox 4×32 à 10 tours (Salmon, Moraes, Dror, Shaw, « Parallel Random Numbers: As
  Easy as 1, 2, 3 », SC11, https://www.thesalmons.org/john/random123/), une clé de 64 bits, un compteur
  de 128 bits, quatre mots de 32 bits en sortie. Elle n'a **aucun état** et n'emploie que des opérations
  entières (produits 32 × 32 → 64 bits, ou exclusif, additions) : les mêmes bits sur x86-64, arm64 et
  WebAssembly, sans l'option `deterministic`. Les conversions vers `[0, 1)` (`unit_f32` sur 24 bits,
  `unit_f64` sur 53 bits) sont exactes. Une grandeur transcendante tirée d'un aléa passe par le seul
  chemin de `t3dd_math` (DEC-154, §3.12) ;
- **la clé de 64 bits tirée de `WorldSeed` (128 bits)** : `key_from_seed(seed)` rend les deux premiers
  mots de `block(haut de la graine, bas de la graine)`, la moitié haute en clé, la moitié basse en
  compteur ; les 128 bits comptent, la clé se calcule **une fois** par monde, à sa création, et ne
  s'écrit nulle part (elle se recalcule de `WorldSeed`) ;
- **les usages**, dont chacun bâtit son compteur sans rien ajouter à la fonction : l'ECS (clé tirée de
  `WorldSeed` par `key_from_seed`, compteur = clé de l'entité, pas, rang) ; les effets (clé = graine de l'effet, compteur =
  indice de naissance ; graine d'un enfant = `child_key(parent, indice stable)`, un mélange par un bloc de Philox depuis
  le amendement [`005-le-premier-tour-de-la-relecture-complete-de-core-l2`](amendements/005-le-premier-tour-de-la-relecture-complete-de-core-l2.md), au lieu de la somme que disait T-EFX-25) ; la génération (clé = `key_from_seed(WorldSeed)`, compteur = empreinte de la clé de cellule, règle,
  indice). L'identité d'un objet généré, une empreinte de ces mêmes valeurs, est `generated_id` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
  §3.22.4 (T-MON-7) ;
- **la carte graphique** : P6b écrit la même fonction dans ses shaders, et son test la compare à
  celle-ci, valeur par valeur ; aucun générateur à état partagé dans un shader (T-NON-37) ;
- **pas de `rand` pour la génération** : aucune crate du moteur ne tire son aléa d'une bibliothèque à
  état ; un banc peut s'en servir, hors du moteur ;
- **les tests** : `counter_random_matches_fixture` (L2, déjà écrit à la première passe) prend pour
  valeurs figées celles de référence publiées par les auteurs de la fonction (fichier `tests/kat_vectors` de Random123,
  https://github.com/DEShawResearch/random123, les lignes `philox4x32 10`, lues le 2026-11-18) ;
  l'étape `xarch-identity` de `core-LT7` le joue sur arm64, x86-64 et `wasm32-wasip1`.
  `counter_draw_order_independent` (L2) : les mêmes tirages quel que soit l'ordre et le nombre de
  threads. Coût d'un tirage publié par la série « tirage » de `bench/maths-enveloppe` (`core-L9`)
  `[à mesurer]`. Coût sans module qui tire : aucun, c'est une fonction.

**3. Les modules de l'interface, des effets, du monde et du code de jeu (DEC-101).** Leurs noms sont
réservés au §3.2 : `ui`, `ui_text`, `ui_access` (pris par défaut, P3b), `ui_debug`, `ui_vector`
(au choix) ; `effects`, `effects_render` (pris par défaut, jamais sur l'hôte `server`, T-EFX-27),
`effects_tools` (l'éditeur) ; `world`, `world_gen`, `geo` ; `camera`, `save` (pris par défaut,
DEC-205), `inventory`, `dialogue`, `quest`, `ability` (au choix) ; `code_reload` (jamais livré). Les
domaines `ui`, `effects`, `input`, `water`, `traffic` et `editor` rejoignent la liste alignée avec
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; `world` reste au socle et cède cinq sous-domaines au module `world` (§3.2). **L'arène de
l'étape d'interface** : l'étape « interface » de la frame (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17) reçoit les arènes de tâche
des workers qui la font tourner, au contrat du §6.1, remises à zéro à la fin de l'étape ; rien de neuf
dans le socle, et rien n'est réservé quand `ui` est absent.

**4. La file sans attente un-à-un, des deux côtés (T-AUD-2).** Elle est déjà au socle : `SpscRing<T>`
sur `rtrb` 0.4.1 (§3.4, §3.13 ; dernière version publiée, le 2026-10-25, API de crates.io lue le
2026-11-18). Le module du son (P6b) en ouvre deux, une dans chaque sens, pour de petites structures
copiables : **le fil audio ne détruit jamais ce qu'il a reçu**, il le rend par la file du retour, et
c'est le fil du jeu qui libère. Test `spsc_round_trip_returns_ownership` (L4) : aucune allocation ni
verrou dans le consommateur, tout ce qui part revient.

**5. Le code de jeu qui se recharge, préparé dans le contrat des modules (T-JEU-3, T-JEU-6,
DEC-203).** Le rechargeur est à P7 ; P1 pose le contrat pour qu'il n'ait rien à casser :
- **`stop` rend tout.** L'hôte des modules tient pour chaque module la liste de ce que son `install`
  a inscrit : systèmes, ressources, nœuds de graphe, voies, minuteries, abonnements aux commandes,
  services. Après `stop`, il vérifie que la liste est vide ; ce qui reste, il le retire lui-même et le
  dit (`module.stop_left_over`, avec la sorte et le nombre). Test `module_restart_leaves_nothing` (L6) :
  cent arrêts et reprises d'un module témoin, rien ne reste ;
- **`declare` est rejouable à chaud** : il est pur (§4) et rend une valeur privée. Test
  `declare_replays_identically` (L6) ;
- **le descripteur** dit si le module est rechargeable (`reloadable`, clé du manifeste, §3.6), sur
  quelles plateformes (`platforms`, déjà) et avec quelle **empreinte de chargement** (`LoadFingerprint` :
  version du compilateur, options de build, empreinte du catalogue d'API du module), que la liste des
  modules générée calcule. `check_load_fingerprint` refuse un module d'empreinte différente avec une
  raison lisible (`module.fingerprint_mismatch`, qui nomme le champ). Test
  `load_fingerprint_mismatch_refused_readably` (L6). Le jeu livré est statique : `reloadable` y est
  ignoré et aucun rechargeur n'y entre (T-NON-42) ;
- **la crate-frontière du rechargement** n'est pas inscrite avant le dossier de DEC-086, qui ne se fait
  qu'après le banc `prep-recharge-code` (DEC-203) ; si le correctif binaire (`subsecond`, 0.7.10,
  MIT OR Apache-2.0) gagne, son `unsafe` reste dans la dépendance publiée, sans crate-frontière à nous
  (T-JEU-2, §10).
Coût sans rechargeur : la liste tenue par l'hôte vit hors des frames (à l'installation et à l'arrêt) ;
l'empreinte est une constante de la liste générée.

**6. Les extensions de l'éditeur : deux types au socle (DEC-209, étude `etude-editeur.md` §2.15 et §5).**
L'éditeur et ses extensions sont à P3b et P8 ; P1 pose les deux types qu'ils nommeront, dans
`t3dd_base`, pour que le manifeste d'une extension, le registre et l'éditeur parlent la même langue :
- **`ExtensionApiRange`** : la plage de versions de l'interface d'extension qu'une extension accepte
  (`min` incluse, `max` exclue, chacune `ExtensionApiVersion { major, minor }`) ; l'interface est tirée
  du registre de commandes et versionnée avec l'éditeur ; une extension hors de la plage est refusée
  avec la version attendue (`base.extension_api_out_of_range`) ;
- **`ExtensionTrust`** : `TrustedRust` (l'extension du studio, compilée avec l'éditeur, un module au
  sens de DEC-101) ou `IsolatedWasm` (l'extension d'un tiers, en WebAssembly, derrière notre interface,
  avec ses limites lisibles par commande, comme les mods de T-JEU-10). Les **droits** qu'une extension
  isolée demande sont les niveaux d'accès par classe d'effet de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (lecture seule,
  annulable, confirmation, destructrice) : aucun troisième système de droits ;
- forme textuelle stable (`1.4..2.0`, `trusted_rust`, `isolated_wasm`), test
  `extension_types_text_stable` (L1). Coût sans éditeur : deux petits types, jamais lus.

**L'éditeur complet n'entre jamais dans un jeu livré (DEC-207).** Ce n'est pas un module d'un jeu :
c'est l'hôte `editor`, un autre programme. Dans un jeu, seule une **vue de débogage en lecture seule**
peut rester, dans le module `debug` (domaine `inspect`, marque `test` : présente dans la sortie
« test », absente de la sortie « production », §3.2). Le contrôle des hôtes (`dev.crate_graph.check`)
refuse qu'une crate d'hôte `editor` seulement soit dépendance d'un jeu.

**7. La panique d'un système et le profil du jeu livré (DEC-204, T-JEU-8, T-BUILD-1 amendé).** La
frontière qui attrape est celle de chaque nœud de système, dans l'ordonnanceur (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
§3.24) ; le profil `game-release`, qui compile le jeu livré avec le déroulement (`panic = "unwind"`),
est dans le `Cargo.toml` racine (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18, écrit par `core-L0`). Le socle n'ajoute rien
d'autre : ses structures rendent leurs ressources par `Drop`, donc aussi pendant un déroulement.

**8. Ce que demande l'export web (DEC-211, DEC-212, DEC-215 ; étude `etude-export-web.md` §6).** L'export
web a deux chemins (DEC-215) : le **chemin 1**, principal, par Trillion3D, où seule la logique de jeu
en Rust est compilée en WebAssembly et appelle des crates du moteur ; le **chemin 2**, plus tard, notre
moteur entier dans le navigateur avec WebGPU (`export-web-webgpu.md`, P8b). P1 prépare le socle des
deux sans rien en faire payer à un jeu natif :
- **les fils viennent d'un fournisseur** : zéro fil de travail, ou une réserve de Workers, et le fil
  principal du navigateur n'attend jamais (`ordonnanceur.md` §3.24, point 6) ; le socle ne crée aucun
  fil : le vidage du journal et la lecture de la pression sont des tâches de service (§5). La façade
  publie le fait d'hôte **`host.caller_may_wait`** (booléen, faux sur le fil principal d'un
  navigateur), lu une fois au démarrage auprès du fournisseur de fils (`caller_may_block`), et le fait
  **`clock.resolution_ns`** (la résolution de l'horloge monotone, lue une fois au démarrage, qui ne
  change pas en marche ; dans un navigateur, de quelques à une centaine de microsecondes) ;
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.8 s'en sert ;
- **la cible du navigateur se contrôle** : `wasm32-unknown-unknown` compile `std::time::Instant::now`,
  `std::fs` et `std::thread`, mais ils échouent ou paniquent à l'exécution (bibliothèque standard de
  Rust 1.100.0, `library/std/src/sys/time/unsupported.rs` : « time not implemented on this
  platform », lu le 2026-11-18). L'étape `web-target` (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) compile les crates
  centrales pour cette cible et les passe à une analyse statique qui refuse ces appels. L'horloge
  monotone y passe par `quanta` sur l'horloge de la page (§3.3) : c'est **la seule cible où
  `MonotonicClock` ne lit pas `std::time::Instant`** (amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)), par un `cfg` sur
  `all(target_arch = "wasm32", target_os = "unknown")`, le reste du code inchangé. Cette lecture
  n'a pas le défaut du compteur du processeur (pas de lecture de registre), mais
  `performance.now()` compte depuis **l'origine de chaque contexte** : celle d'un fil du navigateur
  est l'instant où il a été créé (https://developer.mozilla.org/en-US/docs/Web/API/Performance/timeOrigin,
  lu le 2026-11-20). Deux fils du navigateur ne peuvent donc comparer leurs instants qu'en ajoutant
  `performance.timeOrigin`. P1 ne lance aucun fil dans le navigateur ; **la variante à fils (P8b)
  fait cet ajout** (la crate `web-time` 1.1.0, MIT OR Apache-2.0, le fait, source lue dans le
  registre local le 2026-11-20 ; le choix est à P8b) ;
- **la mémoire** : la mémoire de WebAssembly **ne diminue jamais**, et sur iOS seules quelques centaines
  de Mo sont fiables (étude, §3.6). Le moteur s'y tient par deux règles qui valent partout : un
  **budget par classe d'appareil** (`memory.budget_bytes`, tiré de `memory.allowed_bytes` et plafonné
  par `memory.budget.class_cap_bytes` selon le fait `device.class`), que les pools, les caches et les
  réserves de l'ECS lisent comme limite (les octets des réserves de l'ECS comptent sous les étiquettes
  mémoire du socle, §6.5 ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.8 y renvoie) ; et des **arènes réutilisées, jamais rendues** (`memory.arena.retention = keep`,
  déjà). Le fait **`memory.returns_to_system`** (booléen, publié par `t3dd_alloc` au démarrage : faux pour
  WebAssembly) dit si rendre de la mémoire au système existe ; quand il est faux, `memory.trim` de portée
  `allocator` est refusé (`memory.release_unavailable`), et `World::trim` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.8) garde ses
  réserves au lieu de les rendre. Le fait **`device.class`** (choix : `desktop`, `laptop`, `console`,
  `handheld`, `tablet`, `phone`, `browser`) est lu par la façade au démarrage, ou donné par l'hôte. **Rien ne repose sur
  Memory64** : les tailles se comptent en `u64`, mais aucune structure ne suppose plus de 4 Gio
  d'adresses ;
- **le profil web** : `web-release` (`panic = "abort"`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18), à part de
  `game-release` ; aucune interface du socle ne dépend d'une reprise après panique, les erreurs sont des
  valeurs (§3.3) ;
- **le compilateur de nuit** (DEC-212) n'est employé que par l'outil d'export web, pour la variante à
  fils ; le socle compile en Rust stable 1.100 et n'emploie aucune fonction instable.
**Coût pour un jeu natif** : aucun dans le binaire. Le budget est une valeur dérivée de plus, lue où
la mémoire permise l'était déjà ; l'étape `web-target` ne coûte que du temps de CI. Tests
`memory_budget_follows_device_class` et `allocator_trim_refused_where_memory_never_shrinks` (L3, sur
faits fournis).

