# Banc — gpu-encodage-copies

Banc du moteur, pas un banc préparatoire : il mesure le code de la réalisation de Metal
(`crates/t3dd_gpu_metal`) et de sa frontière (`crates/t3dd_metal_bridge`), sous la couche
(`crates/t3dd_gpu`), là où l'ancien texte `034-l-audit-du-code-encodage-historique-des-heures` (archive) de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` place deux de ses lignes :

- **ligne 1** (« Metal C1 : l'encodage trouve une ressource par deux tables, plus par trois ») :
  chaque ressource qu'une commande nomme est cherchée dans la table des poignées de la couche,
  puis dans la table de la réalisation (`MetalDevice::named`, `buffer`, `texture`), puis dans
  celle de la frontière ; la ligne retire la lecture de la table de la réalisation. Sa mesure,
  ligne 1 (f) : « N copies de tampon et N copies de rangées par bande, nanosecondes par commande,
  avant et après ». La présentation aussi y cherche sa sortie (ligne 1 (e), m9) ;
- **ligne 2 (c)** (« Metal C3 : l'historique des heures de présentation tenu une seule fois ») :
  à chaque acquisition, la réalisation prend les heures neuves que la frontière lui donne ; la
  ligne a retiré l'anneau de la frontière, sa relecture en deux morceaux et la lecture des
  compteurs. Sa mesure : « un cas `acquire` puis `present` d'une surface, N tours, en ns par
  tour, avant et après ».

L'ancien texte `034-l-audit-du-code-encodage-historique-des-heures` (archive) veut ce banc « écrit et lancé sur `develop` avant toute ligne de code » de la
ligne 1 (ligne 1 (f) et (h), en-tête) ; l'ancien texte `043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34` (archive) point (5) fixe la mesure de la ligne 2
(c), déjà codée : « avant », `c087f19c4`, le commit de `develop` d'où `lot/P2-audit-metal` est
parti ; « après », sa fusion dans `develop` (`188289216`), prise avant toute ligne de code de la
ligne 1, et **ce même lancement sert de « avant » à la ligne 1**. La fiche n'ajoute rien à ce
qu'ils décident ; elle dit comment le chiffre se prend et se lit.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `docs/regles/05-criteres-chiffres.md` ; la mesure « avant et après » des lignes 1 et 2 (c) de l'ancien texte `034-l-audit-du-code-encodage-historique-des-heures` (archive) de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, lue par la règle du bruit (DEC-103, DEC-130), et DEC-080 (une perte relevée se corrige) |
| **Chantier d'introduction** | P2, avant le code de la ligne 1 (lot `P2-audit-metal`, ligne 13 de l'ordre de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` point (5)) |
| **Commande** | depuis la racine du dépôt, arbre propre : `T3DD_GPU_COPIES_HEAD=<révision> cargo run --locked --manifest-path bench/gpu-encodage-copies/Cargo.toml --target-dir target/bench/gpu-encodage-copies --` ; le résultat écrit cette commande sans les variables, et les variables à part (`bench_settings`) (voir « Jouer la mesure ») |
| **Sortie** | `bench/resultats/P2/gpu-encodage-copies.json` aux réglages par défaut ; un contrôle « A contre A » prend `gpu-encodage-copies-control.json`, une variante un autre nom (voir « Réglages ») ; les sorties de chaque lancement dans `bench/resultats/brut/gpu-encodage-copies/<date>/launch-<rang>-<bâti>.json`, ignoré par git |
| **Durée** | voir « Durée » |

**Aucun résultat publié.** Le banc est écrit ; aucune série n'a tourné. Sa série se joue comme le
dit « Jouer la mesure », après sa relecture complète (DEC-078). Ses chiffres ne vaudront que pour
la machine de mesure de ce jour-là et pour Metal : elle n'est pas une machine de référence
(DEC-148), et un chiffre d'une plateforme ne vaut pas pour une autre.

## La question que le banc tranche

Sur la tête, l'encodage des copies d'une image sous Metal et un tour d'une surface (son
acquisition et sa présentation) sont-ils plus rapides que sur sa référence, plus lents, ou dans le
bruit, au p50 et au p99 ?

## Ce que le banc mesure

**Trois formes**, chacune sur un appareil de Metal neuf, ouvert sur la carte que la couche choisit
(`AdapterChoice::Auto`), comme les essais de la réalisation l'ouvrent :

| Forme | Chemin | Ce qu'il chronomètre | Lignes |
|-------|--------|----------------------|--------|
| `buffer` | `buffer-encode` | l'encodage d'une image de B bandes, chacune une passe de N copies de tampon (`copy_buffer`, `T3DD_GPU_COPIES_COPY_BYTES` octets chacune, d'un tampon source dans la place propre de la bande d'un tampon destination) | **ligne 1** : par commande, deux ressources cherchées |
| `rows` | `rows-encode` | l'encodage d'une image de B bandes, chacune une passe de N copies d'une rangée (`copy_texture`, `TextureCopy::BufferToTexture`, une rangée de `T3DD_GPU_COPIES_ROW_TEXELS` texels `Rgba8Unorm` d'un tampon dans la rangée propre de la bande d'une texture) | **ligne 1** : un tampon et une texture cherchés, les métadonnées de la texture lues |
| `surface` | `surface-turn` | un tour d'une surface sur une fenêtre : les lectures du lien d'affichage jusqu'à sa mise à jour (`link_update`), puis l'acquisition de l'image de cette mise à jour et sa présentation (la copie d'une sortie dans l'image, une petite soumission à elle) | **ligne 2 (c)** dans `link_update` et l'acquisition (la prise des heures) ; **ligne 10 (b)** dans l'acquisition et la présentation (l'identité de l'image lue une fois) ; **ligne 1 (e)** dans la présentation (la sortie cherchée) |

**L'encodage, dans le graphe d'une image**, tel que le moteur le joue : le nœud qui encode par
blocs (`NativeEncodeTask`), puis le nœud qui soumet (`SubmitTask`), sur un ordonnanceur de la
machine lue (`t3dd_tasks`, `t3dd_topology`). Le programme mesuré joue image après image, depuis
son fil attaché : il prend les cases de l'image, enregistre les B bandes, les prête, lance le
graphe, reprend les bandes, **attend la valeur de l'image**, puis joue un point de service
(`t3dd_gpu::conformance::service_point`, comme le module en joue un entre deux images). Le nœud
qui encode est celui de la crate, **enveloppé** : le programme lit l'horloge (`Instant`) juste
avant et juste après **chaque appel de ses parts** (`FrameTask::run`, l'encodage des bandes dans
le lot natif, là où la réalisation cherche chaque ressource). L'enveloppe est celle que partagent
les programmes mesurés de `t3dd_gpu` (`bench/timed-gpu`) : elle chronomètre aussi le plan et la
soumission, chacun entre ses deux `Instant`, **hors de la fenêtre des parts** ; ce banc ne lit pas
ces deux temps. Rien d'autre n'est chronométré : ni l'enregistrement des bandes, ni l'attente, ni
le point de service.

**La vérification des copies.** Avant la première image, le tampon source est rempli d'un mot
(`0xA5A5_A5A5`, ses quatre octets égaux : Metal remplit par octet) et la destination effacée (tampon) ou passée à la disposition d'une destination de
copie (texture). Après le dernier lot, la destination est relue (`ReadbackRing`) : **chaque place
écrite doit tenir le mot de la source**, sinon le lancement s'arrête sans rien mesurer. Le
résultat l'écrit (`table.copies_checked`). **Ce qu'elle prouve, et rien de plus** : que chaque
commande des bandes a été encodée et exécutée **au moins une fois** depuis l'effacement, par
l'une des images du lancement ; un défaut qui saute toutes les commandes d'une ressource (une
ressource jamais résidente, une passe toujours refusée) arrête donc le lancement. Elle ne prouve
pas que **chaque image** a encodé toutes ses commandes : la destination n'est pas effacée entre
deux images ou deux lots, et une commande sautée dans une image, puis encodée dans une autre,
laisse la même place écrite. Une image qui ne tourne pas comme demandé (pas un plan, pas une
soumission, pas P blocs, aucun appel des parts, aucune valeur neuve) refuse, elle, son lot.

**Le tour d'une surface.** La réalisation de Metal ne fait aucune surface hors écran (une couche
vit dans une vue : `gpu.surface.window_kind_unsupported`) : le tour est celui d'une **fenêtre** de
`T3DD_GPU_COPIES_SIDE` pixels de côté, sa surface faite par la couche seule (`GpuSurface`), pour
que la même source se bâtisse sur les deux commits (l'ancien texte `043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34` (archive) point (5) ; la fenêtre au lieu
d'une surface hors écran est une précision de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, pas un écart), comme l'essai du
moteur sur la carte la fait (`crates/t3dd_gpu_metal/tests/surface_on_main.rs`) : le fil principal
du programme tient la fenêtre et le lien d'affichage (`display_link`, à `T3DD_GPU_COPIES_RATE_HZ`,
latence `T3DD_GPU_COPIES_LINK_LATENCY`), un fil de présentation joue les tours. Un tour lit le
lien jusqu'à sa mise à jour suivante (`GpuSurface::link_update` : sous Metal, la réalisation y
prend les heures de présentation que la frontière lui donne, la ligne 2 (c), et marque le tour
lu) : **chaque appel est chronométré** entre deux `Instant`, le temps où le fil dort entre deux
appels (`park_timeout`) jamais. Puis, non chronométrés, la présentation du tour d'avant est
attendue et un point de service joué, qui rend sa réserve de fond (ce que fait le point de
service du module une fois la carte arrivée à sa valeur). Puis il chronomètre d'un seul tenant
`GpuSurface::acquire` et `GpuSurface::present` (le chemin `copy`, d'une sortie `Bgra8Unorm` de la
taille de la surface). Le temps d'un tour est la somme de ces durées. La cadence de l'écran
rythme les tours ; elle n'entre pas dans le temps lu. Un tour qui fait plus de
`T3DD_GPU_COPIES_MOST_LINK_CALLS` appels de `link_update` (un réveil spontané du fil) refuse son
lot : un seul tour ne fait jamais grossir le pas de tout le chemin ; le résultat écrit le nombre
de tours par nombre d'appels (`table.turns_by_calls_of_link_update`, tous les tours du
lancement). Le fil de présentation réveille la boucle du fil principal à sa fin, panique
comprise (une garde qui le fait en tombant) : la boucle le rejoint et dit sa panique, elle ne
reste jamais bloquée.

**Ce que le banc ne mesure pas** :

- les attaches d'une passe de rendu (ligne 1 (c), la lecture de `is_ready` de la frontière) : les
  chemins n'encodent que des passes de copies, comme le design nomme ce banc ; une passe de rendu
  demande un pipeline et ses shaders, que le banc ne bâtit pas ;
- les autres commandes (lectures, remplissages, copies de texture à texture ou à tampon) : elles
  cherchent leurs ressources par les mêmes `named`, `buffer` et `texture` ;
- un encodage en plusieurs parts sur les fils de la machine : une part par défaut ; une série le
  règle (`T3DD_GPU_COPIES_PARTS`), sous un autre nom ;
- un autre backend que Metal (Vulkan, D3D12) : conçus sans être mesurés sur cette machine
  (DEC-142) ;
- la latence ou la cadence d'affichage : le tour mesure le temps du processeur dans la couche.

Le résultat les écrit dans `designed_not_measured_here`.

## Scène ou charge

De quoi reconstruire la charge à l'identique, aux défauts :

| Élément | Valeur |
|---------|--------|
| carte | celle que la couche choisit (`AdapterChoice::Auto`), sur la réalisation de Metal, options de l'appareil aux défauts déclarés sauf `gpu.pools.image_cases` (P au moins) et `gpu.pools.max_per_queue` (relevé au plancher qu'elles demandent) |
| image | B = 8 bandes, chacune une passe de copies sur la file principale, enregistrée pour l'image ; P = 1 part ; aucun worker de service |
| `buffer` | N = 64 copies de 256 octets par bande, d'un tampon source de N × 256 octets (rempli de `0xA5A5_A5A5`) vers la place propre de chaque copie d'un tampon destination de B × N × 256 octets (effacé à 0), tous deux en mémoire de la carte |
| `rows` | N = 64 copies d'une rangée de 64 texels `Rgba8Unorm` (256 octets) par bande, d'un tampon source de N rangées (pas des rangées : le plus petit multiple des pas que la carte demande) vers la rangée propre de chaque copie d'une texture de 64 × (B × N) texels |
| lots d'encodage | R = 16 images par lot, 20 lots d'échauffement, 200 gardés, la première image de l'appareil à part |
| `surface` | une fenêtre de 256 × 256 pixels, surface `Bgra8Unorm`, espace sRGB, opaque, chemin `copy` d'une sortie `Bgra8Unorm` de la même taille ; lien d'affichage à 60 Hz, latence 2 ; T = 2 tours par lot, 20 lots d'échauffement, 200 gardés |
| graine | aucune : rien d'aléatoire |

## Sans écran, sans carte, sur un autre système

- **Sans carte au plancher de la couche** (aucune carte de Metal qui le tienne) : chaque forme
  s'arrête à l'ouverture de son appareil, avec la raison (« no adapter of this machine meets the
  floor of the layer … nothing is measured on this machine ») ; le lancement échoue, le banc
  s'arrête (sortie 1) : **rien n'est mesuré**, rien n'est publié.
- **Sans écran** (aucun moniteur) : la forme `surface` s'arrête (« no screen: the path
  surface-turn is not measured on this machine ») ; l'écran endormi, verrouillé ou la fenêtre
  cachée : aucune mise à jour du lien dans `T3DD_GPU_COPIES_UPDATE_LIMIT_MS`, la forme s'arrête
  avec la raison. Le banc s'arrête ; **les formes d'encodage se mesurent seules** par
  `T3DD_GPU_COPIES_SHAPES=buffer,rows` (une variante, nommée à part) ; le chemin `surface-turn`
  s'écrit alors « non mesuré » au rapport, avec la raison.
- **Hors des systèmes d'Apple** : la réalisation de Metal n'y existe pas ; le programme mesuré s'y
  bâtit sans elle et dit qu'il ne mesure rien.

## Le cadre à deux bâtis

Le cadre commun de `bench/shared` (`bench_runner::pair`, `bench/shared/README.md`, « Le cadre
des bancs à deux bâtis ») fait les deux copies du dépôt au commit du banc, **où les trois crates
`crates/t3dd_gpu`, `crates/t3dd_gpu_metal` et `crates/t3dd_metal_bridge` sont remises ensemble**
de la tête dans l'une et de la référence dans l'autre (les lignes mesurées changent leurs
interfaces ensemble : une seule crate remise ne se bâtirait pas) ; il les bâtit, vérifie ce pour
quoi chacune a été compilée, les lance en alternance, lit les chemins et décide. Ce banc ne donne
que ses données (`src/copies.rs`), ses réglages (`src/settings.rs`), sa règle et ses mots
(`src/rules.rs`) et son programme mesuré (`timed/`).

1. Le programme mesuré n'emploie que l'interface publique de la couche que les lignes 1 et 2 ne
   changent pas (l'appareil, les bandes, `NativeEncodeTask`, `SubmitTask`, `GpuSurface`) : la
   même source se bâtit contre les crates des deux commits, sans trait ni option qui choisisse un
   corps. **Si la tête change les dépendances de l'une des trois crates**, le bâti `--locked`
   échoue (le `Cargo.lock` du programme mesuré est celui du commit du banc) : le banc s'arrête.
2. Les deux bâtis : même profil, le `game-release` du moteur (celui d'un jeu livré, DEC-204),
   redonné par `--config` (`bench_runner::PINNED_GAME_RELEASE`) ; même niveau de CPU, celui de la
   machine ; `--locked`. **Précision de l'ancien texte `034-l-audit-du-code-encodage-historique-des-heures` (archive) ligne 1 (f), portée par `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`** (décision du conducteur du 2026-12-08 ; une précision, pas un écart) : « au
   profil `bridge-alloc` » se lit « sans assertions de débogage, au profil release » ; `bridge-alloc` est le profil des essais d'allocation des crates-frontière (`dev`
   sans assertions de débogage, sous lesquelles `objc2` vérifie chaque message et alloue), et la
   règle de mesure 3 de `docs/regles/05-criteres-chiffres.md` veut le profil release pour un chiffre. Le banc
   prend `game-release`, sans assertions de débogage lui aussi (chaque bâti le prouve par
   `--describe`).
3. `t3dd_gpu` est bâtie avec l'option `conformance`, pour un seul appel : le point de service
   joué hors d'un module (`conformance::service_point`). L'option n'ajoute aucun code à
   l'encodage ni à la présentation (un drapeau de ce point de service dans le travail de fond) ;
   elle tire la réalisation de référence, que le programme n'ouvre jamais.
4. Le résultat écrit l'arbre de chaque crate de chaque bâti (`t3dd_gpu_tree`,
   `t3dd_gpu_metal_tree`, `t3dd_metal_bridge_tree`) : **si la tête change ensuite l'une d'elles,
   la mesure se rejoue.**
5. Rien n'est recopié de `bench/gpu-plan` (décision du conducteur : pas de doublon). Le
   graphe d'une image de chaque forme — les fils occupés contrôlés, l'ordonnanceur de P parts et
   ses workers, le fil du programme rattaché, le graphe et ses deux nœuds enveloppés installés,
   puis chaque image (cases réservées, bandes prêtées et reprises, valeur propre attendue) —,
   les lots d'une forme et le lot refusé (`play_lots`, `Refused` : le programme ne donne que ce
   qu'il somme d'une image), la topologie de la machine et les options d'un appareil de P parts
   sont ceux que partagent les programmes mesurés de `t3dd_gpu`, écrits une fois dans
   `bench/timed-gpu` (`ImageGraph`, `Bands`), elle-même appuyée sur `bench/timed-tasks` pour ce
   qui ne touche qu'à l'ordonnanceur ; le programme la prend par chemin : les copies
   l'emportent avec le commit du banc, et il se bâtit contre les crates remises de chaque copie
   (les commits contre lesquels c'est vérifié : `bench/timed-gpu/README.md`). Les mots des issues
   1 et 2 (`Words::plain`), le contrôle des parts et des fils (`pair::parts_fit`, `pair::units`),
   la partie commune de la commande (`PairCommand`) et les aides d'essai (`pair::test_support`)
   sont ceux du cadre commun ; un réglage borné des deux côtés, `bounded_whole_setting` ; la lecture d'un entier de 32 bits des paramètres
   (`ParamsReader::whole_u32`), celle de `bench/shared`. Ce programme ne lit que les parts ; le
   plan et la soumission y sont chronométrés aussi, sans être lus.

## Protocole

- **Build** : profil `game-release`, épinglé ; chaque bâti décrit sa stratégie de panique
  (`--describe`), et un bâti qui n'est pas `unwind` arrête le banc ; niveau de CPU de la machine ;
  commit du banc et commits des deux bâtis écrits dans le résultat ; sans instrumentation (règle
  de mesure 8, DEC-094).
- **Machine** : la machine de mesure **au calme** ; **`uptime` lu d'abord** ; secteur, mode
  d'énergie le plus performant, applications fermées ; **un seul banc à la fois, aucun agent qui
  compile** ; **aucun commit dans l'arbre mesuré** pendant la mesure (DEC-124) ; **l'écran allumé
  et déverrouillé, la fenêtre du banc laissée devant** (une fenêtre cachée arrête le lien
  d'affichage). La partie « machine » de `bench/shared` attend une machine calme et relève les
  conditions avant et après ; le cadre relève en plus les conditions **avant et après chaque
  lancement** et juge chacun « au repos ». **Un lancement pas au repos ne tranche rien** : issue 3.
- **Échauffement** : la première image (ou le premier tour) de chaque appareil, puis
  `T3DD_GPU_COPIES_WARMUP_LOTS` lots (20 par défaut), joués puis écartés, pour chaque forme de
  chaque lancement.
- **Répétitions** : `T3DD_GPU_COPIES_EXECUTIONS` lancements de chaque bâti (10 par défaut),
  chacun de `T3DD_GPU_COPIES_LOTS` lots gardés (200 par défaut) par forme.
- **Statistique** (celle du cadre commun, `bench/shared/src/pair/reading.rs`) : **au p50**, la
  médiane des valeurs de tous les lots gardés d'un bâti et leur écart interquartile ; **au p99**,
  le p99 de chaque lancement, puis la médiane de ces p99 et leur écart interquartile.
- **Ce qu'il faut pour qu'un p99 se lise** : au moins 100 lots gardés par lancement, au moins 4
  lancements de chaque bâti ; en dessous, le banc refuse les réglages au départ (sortie 2).
- **Comparer les deux bâtis** : la règle commune du bruit (règle de mesure 9, DEC-103,
  `bench/shared/src/noise.rs`), **avec pour pas la résolution d'une valeur** : le pas de
  l'horloge (`clock_step_ns`, lu une fois par lancement, hors des lots), fois les lectures qu'une
  valeur somme (`readings_per_unit`) : les appels des parts d'une image pour un chemin
  d'encodage (1 aux défauts) ; pour un tour, ses appels de `link_update` plus une, le plus grand
  nombre d'un tour du lancement. Aucun seuil relatif (DEC-130).
- **Affichage** (`docs/regles/08-machine-de-reference.md`, « Protocole de mesure sur un portable ») :
  **l'écran intégré**, seul (aucun écran externe), **luminosité fixe**, la fenêtre du banc seule au
  premier plan ; une fenêtre de 256 × 256 pixels (aux défauts), chemin `copy`, sans réglage de mode
  de présentation (celui de la couche par défaut), lien d'affichage à 60 Hz, latence 2. **L'écran
  est à fréquence variable** : le lien lui demande une cadence fixe (minimum = maximum = préférée =
  `T3DD_GPU_COPIES_RATE_HZ`), que le résultat écrit (`table.rate_hz_asked`) ; la cadence rythme
  les tours sans entrer dans le temps lu, et elle est la même pour les deux bâtis d'une séance. Un
  écran qui n'offre pas cette cadence la ramène à une des siennes : la séance la garde la même
  pour le contrôle et la mesure.

## La règle qui décide, écrite avant la mesure

Chemin par chemin, au p50 et au p99, la tête d'abord, la référence ensuite (la règle commune du
cadre, celle de `bench/gpu-plan`) :

| Issue | Quand | Ce qui suit |
|-------|-------|-------------|
| **3 — le banc ne tranche pas** | un lancement pas au repos, un lot refusé, un chemin sans valeur d'un côté ; puis les mêmes crates des deux côtés (le contrôle « A contre A ») ; puis une mesure sans contrôle passé ; ou, sans perte ailleurs, un écart « sous la résolution de l'horloge » | la mesure se rejoue ; si c'est l'horloge, N relevé (plus de copies par bande : une lecture couvre plus de commandes ; une variante, `copies<N>`) ; si c'est le contrôle, R relevé (plus d'images ou de tours par lot) ; s'il ne tranche toujours pas, la question va au conducteur |
| **2 — plus lent au-delà du bruit** | sur un chemin au moins, au p50 ou au p99, la tête plus lente | une perte (DEC-080) : le code n'est pas gardé tel quel ; l'auteur le relit, et le banc se rejoue |
| **1 — pas plus lent** | aucun chemin plus lent au-delà du bruit | le code reste ; `decision.head_faster_on` nomme les chemins plus rapides au-delà du bruit (le gain mesuré) ; vide, « aucun gain mesuré sur cette machine » |

Les chemins d'encodage se décident en **ns par image** ; le résultat donne à côté le chiffre que
le design nomme, en **ns par commande** (`per_command` : la médiane de chaque bâti divisée par les
B × N commandes d'une image, 512 aux défauts) ; la division par un nombre fixé par les réglages ne
change aucune issue.

**Ce que dit chaque chiffre pour décider de la ligne 1** (mesure : la tête du lot de la ligne 1
contre `develop`, sa base) :

- `buffer-encode` ou `rows-encode` plus rapide au-delà du bruit : **la ligne 1 paie**, mesuré,
  en ns par commande (`per_command`). Dans le bruit : la lecture retirée (une lecture `arc-swap`
  et deux lectures `Acquire` par ressource) ne se voit pas à côté de l'appel natif de la copie ;
  le rapport l'écrit « dans le bruit » ; la ligne reste (le design : « la correction n'en dépend
  pas »), sauf perte. Plus lent : une perte (DEC-080), la lecture tenue (`hold`) coûte plus que
  les tables qu'elle évite.
- `surface-turn` : la présentation cherche sa sortie par la frontière au lieu de la table de la
  réalisation (ligne 1 (e)) : attendu dans le bruit à côté d'une soumission ; plus lent au-delà
  du bruit, une perte. La tête du lot de la ligne 1 et sa base portent toutes deux les lignes 2 (c)
  et 10 (b) : elles ne séparent pas les deux bâtis.

**Ce que dit chaque chiffre pour la ligne 2 (c)** (mesure : la fusion de `lot/P2-audit-metal`,
`188289216`, après, contre `c087f19c4`, avant) :

- `surface-turn` plus rapide au-delà du bruit : **les lignes 2 (c) et 10 (b) paient ensemble**,
  mesuré. Le lot `P2-audit-metal` les porte toutes deux, et `surface-turn` les lit toutes deux : la
  ligne 2 (c), quatre lectures atomiques et le calcul des deux morceaux de moins par prise des
  heures (dans `link_update` et dans l'acquisition), une sortie de file par heure ; la ligne
  10 (b), l'identité de l'image (`drawableID`) lue une fois à l'acquisition, plus relue à la
  présentation ni au renvoi. Le banc ne les sépare pas (un commit de chacune n'existe pas) ; le
  rapport les nomme ensemble. Dans le bruit : le gain ne se voit pas à côté d'une présentation ;
  le rapport l'écrit. Plus lent au-delà du bruit : une perte (DEC-080) à reprendre, les lignes
  étant déjà dans `develop`.
- `buffer-encode` et `rows-encode` : des témoins ; la ligne 2 ne touche pas l'encodage, attendus
  dans le bruit. Plus lents au-delà du bruit : une perte à lire (le lot `P2-audit-metal` a aussi
  changé le veilleur, ligne 10 (c)).

**Le contrôle « A contre A ».** Dans la même séance et **juste avant la mesure**, un lancement
dont la référence est la tête elle-même, aux mêmes réglages. Il ne compare rien (issue 3 par
construction) et **passe** quand aucun chemin n'y lit un écart au-delà du bruit
(`decision.control.passed`). **La mesure ne tranche qu'avec un contrôle passé**, lu au départ,
qui tient toutes les conditions écrites dans `bench/shared/README.md` (« Les treize conditions
d'un contrôle »), avec les variables de ce banc (`T3DD_GPU_COPIES_CONTROL` ; la tête du contrôle
égale à celle de la mesure ; tous les autres réglages égaux, sauf la référence et le fichier du
contrôle). Le résultat de la mesure garde de son contrôle ce sur quoi sa décision repose (`decision.control.control`).

## Réglages

Le banc tient la règle n°4 comme le moteur (DEC-254) : chaque paramètre de l'expérience est une
variable de sa commande, avec un défaut et des bornes, et ses sources passent
`dev.hardcoded.check`. Aucun défaut n'est un trait d'une machine (DEC-148) : une part par défaut,
les unités de la machine lues à chaque lancement, la carte choisie par la couche, la cadence
demandée au lien un défaut du banc qu'une série règle pour un écran plus rapide.

| Variable | Défaut | Bornes | Rôle |
|----------|--------|--------|------|
| `T3DD_GPU_COPIES_HEAD` | aucun : à donner | un commit du dépôt qui a les trois crates | la tête |
| `T3DD_GPU_COPIES_REFERENCE` | la base commune de la tête et de `T3DD_GPU_COPIES_MAINLINE` | idem | la référence ; égale à la tête : un contrôle |
| `T3DD_GPU_COPIES_MAINLINE` | `develop` | une branche | d'où la référence par défaut est lue |
| `T3DD_GPU_COPIES_WORK` | le dossier temporaire du système | hors du dépôt | où se font les copies et leurs builds |
| `T3DD_GPU_COPIES_CONTROL` | aucun | un résultat de contrôle | le contrôle de la séance, lu par une mesure |
| `T3DD_GPU_COPIES_SHAPES` | `buffer,rows,surface` | parmi ces trois | les formes jouées |
| `T3DD_GPU_COPIES_BANDS` | 8 | de 1 à 2³² − 1 ; au plus `gpu.tape.tapes_per_image`, vérifié à chaque lancement | B, les bandes d'une image |
| `T3DD_GPU_COPIES_COPIES` | 64 | de 1 à 2³² − 1, et B × N aussi, refusé dès la lecture ; B × N rangées au plus la hauteur d'une texture que la carte accepte (refusé à sa création) | N, les copies d'une bande |
| `T3DD_GPU_COPIES_PARTS` | 1 | 1 au moins ; divise B ; au plus les unités du processus moins une | P, les parts (workers de frame) |
| `T3DD_GPU_COPIES_COPY_BYTES` | 256 | de 4 à 2³² − 1, multiple de 4 ; et ses octets × B × N, la destination, sur 64 bits, refusé dès la lecture | les octets d'une copie de tampon |
| `T3DD_GPU_COPIES_ROW_TEXELS` | 64 | de 1 à 2³² − 1 ; au plus la largeur d'une texture que la carte accepte | les texels d'une rangée copiée (`Rgba8Unorm`) |
| `T3DD_GPU_COPIES_IMAGES` | 16 | 1 au moins | R, les images d'un lot d'encodage |
| `T3DD_GPU_COPIES_TURNS` | 2 | 1 au moins | T, les tours d'un lot de la surface |
| `T3DD_GPU_COPIES_LOTS` | 200 | 100 au moins en mesure, 1 en essai | les lots gardés par forme et par lancement |
| `T3DD_GPU_COPIES_WARMUP_LOTS` | 20 | 1 au moins en mesure, 0 en essai | les lots d'échauffement |
| `T3DD_GPU_COPIES_EXECUTIONS` | 10 | 4 au moins en mesure, 1 en essai | les lancements de chaque bâti |
| `T3DD_GPU_COPIES_WAIT_LIMIT_MS` | 10 000 | 1 au moins | l'attente la plus longue d'une valeur ; au-delà, le lancement s'arrête |
| `T3DD_GPU_COPIES_SIDE` | 256 | de 1 à 2³² − 1 | le côté de la fenêtre, en pixels |
| `T3DD_GPU_COPIES_RATE_HZ` | 60 | de 1 à 1 000 | la cadence demandée au lien d'affichage |
| `T3DD_GPU_COPIES_LINK_LATENCY` | 2 | de 1 à 255 | la latence du lien, en images |
| `T3DD_GPU_COPIES_UPDATE_LIMIT_MS` | 2 000 | 1 au moins | l'attente la plus longue d'une mise à jour du lien ; au-delà, la forme `surface` s'arrête |
| `T3DD_GPU_COPIES_MOST_LINK_CALLS` | 4 | de 1 à 1 000 | le plus d'appels de `link_update` qu'un tour peut faire ; au-delà (un réveil spontané), son lot est refusé, pour qu'il n'élargisse jamais le pas de tout le chemin |

Les réglages de la partie « machine » sont ceux de `bench/shared` (`T3DD_BENCH_*`). **Une
variante** (une forme de moins, ou un réglage qui change les chiffres hors de son défaut) prend un
autre nom que le résultat publié : `gpu-encodage-copies-<formes>-bands<B>-copies<N>-…json`, puis
`-control` pour un contrôle.

**Les réglages du moteur que le banc change** (tous les autres aux défauts déclarés des crates
bâties, écrits par chemin dans `table`) :

| Réglage | Valeur du banc | Défaut | Pourquoi |
|---------|----------------|--------|----------|
| `gpu.pools.image_cases` | P au moins | celui de `DeviceOptions` | aucun point de service du module ne fait ici les cases qu'une croissance demande |
| `gpu.pools.max_per_queue` | relevé au plancher que ces cases demandent (`DeviceOptions::image_case_bound`), seulement s'il est dessous | celui de `DeviceOptions` | sinon l'ouverture est refusée |
| `task.frame_workers`, `task.service_workers` | P, 0 | dérivés de la machine | les parts de l'encodage ; aucun service entre deux images |
| la sonde de l'ordonnanceur | éteinte | allumée | elle ne doit pas tourner pendant la mesure |
| `task.service_helps_frame` | éteint | allumé | aucun worker de service |

Niveau de rendu : sans objet (aucune image rendue ; la surface présente une sortie jamais dessinée).

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| valeur d'un lot, `buffer-encode`, `rows-encode` | ns par image | somme des durées de tous les appels `FrameTask::run` des parts des R images du lot, chacune entre deux `Instant`, divisée par R |
| `per_command` | ns par commande | le p50 de chaque bâti d'un chemin d'encodage divisé par B × N |
| valeur d'un lot, `surface-turn` | ns par tour | somme des durées des T tours du lot (`T3DD_GPU_COPIES_TURNS`), divisée par T ; la durée d'un tour est celle de ses appels de `link_update` jusqu'à la mise à jour, chacun entre deux `Instant` (le sommeil entre deux appels exclu), plus celle d'`acquire` puis `present`, entre deux `Instant` ; `readings_per_unit` est le plus grand nombre de lectures d'un tour (ses appels de `link_update`, plus une) |
| p50, p99 d'un chemin et d'un bâti | comme la valeur | voir « Protocole » |
| seuil du bruit | ns | deux fois le plus grand des deux écarts interquartiles |

## Format du résultat

L'enveloppe de `bench/shared`, et dans `result` : `decision` ; `paths[]` (par chemin :
`units_per_lot`, `resolution_ns`, `readings_per_unit`, `head`, `reference`, `p50`, `p99`, ou
`not_read_because`) ; `per_command` ; `noise_rule` ; `clock_step_ns` ; `bench_commit` ; `copies` ;
`toolchain` ; `cpu_level` ; `build` ; `profile` ; `compiled` ; `launch_order` ; `pinned_profile` ;
`launches[]` (par chemin : le résumé, `commands_per_unit`, le refus, `table`, dont la carte,
`copies_checked` et, pour la surface, ses compteurs et les heures tenues) ;
`designed_not_measured_here`.

## Seuils

Aucun seuil absolu : la règle du bruit décide (DEC-103, DEC-130).

## Jouer la mesure

Depuis la racine d'un arbre propre au commit du banc (`develop` après la fusion de ce banc), la
machine au calme, `uptime` lu d'abord, l'écran allumé. Le contrôle s'écrit dans
`bench/resultats/brut/` (ignoré par git) : un fichier neuf ailleurs laisserait l'arbre modifié,
et `bench/shared` refuserait la mesure. Le contrôle et la mesure partent **le même jour UTC**, au
même commit du banc, **sans commit entre les deux**.

**Séance 1, maintenant : la ligne 2 (c), et le « avant » de la ligne 1.** La tête est la fusion
de `lot/P2-audit-metal`, `188289216`, comme l'ancien texte `043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34` (archive) point (5) la nomme (depuis, la chasse
aux doublons a changé `crates/t3dd_gpu` dans `develop`, par `lot/doublons-7` : `develop` n'est plus
exactement « après ») ; la référence, `c087f19c4`. Le contrôle et la mesure partagent la même
tête, comme le contrôle l'exige :

```
uptime
# 1. Le contrôle « A contre A » de la fusion.
T3DD_GPU_COPIES_HEAD=188289216 \
T3DD_GPU_COPIES_REFERENCE=188289216 \
  cargo run --locked --manifest-path bench/gpu-encodage-copies/Cargo.toml --target-dir target/bench/gpu-encodage-copies -- \
  --output "bench/resultats/brut/gpu-encodage-copies/controle-$(date -u +%Y-%m-%d).json"
# 2. La mesure de la ligne 2 (c), seulement si le contrôle a passé.
T3DD_GPU_COPIES_HEAD=188289216 \
T3DD_GPU_COPIES_REFERENCE=c087f19c4 \
T3DD_GPU_COPIES_CONTROL="bench/resultats/brut/gpu-encodage-copies/controle-$(date -u +%Y-%m-%d).json" \
  cargo run --locked --manifest-path bench/gpu-encodage-copies/Cargo.toml --target-dir target/bench/gpu-encodage-copies -- \
  --output bench/resultats/P2/gpu-encodage-copies-ligne-2.json
```

Le résultat `gpu-encodage-copies-ligne-2.json` décide de la ligne 2 (c) (`surface-turn`), et
**ses chiffres de la tête (`paths[].head`, `per_command`) sont le « avant » de la ligne 1** que
l'ancien texte `043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34` (archive) point (5) nomme : les crates de la fusion, avant tout code de la ligne 1 ; son
contrôle les redonne mesurés une seconde fois, dans ce que le résultat en garde, ce sur quoi sa
décision repose (`decision.control.control`). La
décision de la ligne 1 se lit, elle, à la séance 2, contre la base de son lot, qui comprend les
changements de `develop` faits depuis.

**Séance 2, après le code de la ligne 1**, sur la tête de son lot, **avant sa fusion** (fusionné,
la base commune serait la tête elle-même) ; la référence par défaut, la base commune du lot et de
`develop` :

```
uptime
T3DD_GPU_COPIES_HEAD=<branche du lot de la ligne 1> \
T3DD_GPU_COPIES_REFERENCE=<branche du lot de la ligne 1> \
  cargo run --locked --manifest-path bench/gpu-encodage-copies/Cargo.toml --target-dir target/bench/gpu-encodage-copies -- \
  --output "bench/resultats/brut/gpu-encodage-copies/controle-$(date -u +%Y-%m-%d).json"
T3DD_GPU_COPIES_HEAD=<branche du lot de la ligne 1> \
T3DD_GPU_COPIES_CONTROL="bench/resultats/brut/gpu-encodage-copies/controle-$(date -u +%Y-%m-%d).json" \
  cargo run --locked --manifest-path bench/gpu-encodage-copies/Cargo.toml --target-dir target/bench/gpu-encodage-copies --
```

Son résultat, `bench/resultats/P2/gpu-encodage-copies.json`, décide de la ligne 1. **Sans écran**
(ou l'écran indisponible pendant la séance), chaque commande prend en plus
`T3DD_GPU_COPIES_SHAPES=buffer,rows` (le contrôle et la mesure aux mêmes réglages), et
`surface-turn` s'écrit « non mesuré ». Un contrôle à rejouer le même jour : effacer d'abord son
fichier. Le résultat versé, effacer `bench/resultats/brut/gpu-encodage-copies/` et
`target/bench/gpu-encodage-copies/` (DEC-131).

## Durée

**À mesurer** : aucun chiffre n'en est publié. Estimée à partir des seuls réglages : deux builds
en LTO entière, la pause et l'attente d'une machine calme de `bench/shared`, puis 2 × E
lancements (E = 10), chacun jouant, pour chaque forme d'encodage, 1 + (20 + 200) × R images
(R = 16 : 3 521 images de 512 copies, chacune attendue), et pour la surface 1 + (20 + 200) × 2 =
441 tours à la cadence du lien (environ 7 s à 60 Hz), plus l'ouverture de trois appareils.

## Pièges connus

- **Un lancement dans un arbre modifié** : en mesure, `bench/shared` refuse ; en essai, les
  copies prennent le commit du banc, pas les fichiers modifiés.
- **La fenêtre cachée, l'écran qui s'endort** pendant la forme `surface` : le lien s'arrête, la
  forme aussi ; garder l'écran allumé, ne pas toucher à la machine.
- **Le compositeur du système** : il rythme la présentation ; une autre fenêtre animée à l'écran
  le charge et brouille `surface-turn`.
- **Une ressource pas encore résidente** : ses commandes sont sautées ; la vérification des copies
  l'attrape et arrête le lancement.
- **La dérive thermique** : l'alternance, l'ordre inversé de paire en paire, et la pression
  thermique relevée autour de chaque lancement.

## Essai à blanc

`--trial` prouve que le banc tourne ; ce n'est pas une mesure. Il accepte un arbre modifié et un
compilateur en cours, abaisse les nombres minimaux (1 lot, 0 lot d'échauffement, 1 lancement par
bâti), et n'est jamais au repos : son issue est 3, et un contrôle joué en essai ne passe jamais.
