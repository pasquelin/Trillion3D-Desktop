# Banc — prep-pistes

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.20, §12) et par l'étude
`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` (§9.4, §12, banc B4), décidé par DEC-181. La fiche
fait foi : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Banc neuf — `bench/prep-pistes/` ». Il
ne mesure que la bibliothèque standard et trois bibliothèques tierces (`toml_parser`, `ryu`,
`zmij`) ; l'évaluateur de courbes est écrit dans le banc, sans code du moteur, comme prototype
de mesure. Aucun design de P1 n'est validé.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; la question ouverte n° 1 de la seconde passe de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/011-plan-de-tests-et-de-mesures.md` (§12 : le coût des ticks face aux secondes flottantes) et l'exactitude de l'aller-retour des clés (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md` §3.20, T-FILM-1, T-FILM-3) |
| **Chantier d'introduction** | P1 ; informe `scene-L1` (le schéma des pistes) et, plus tard, le séquenceur (P6e) |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-pistes/Cargo.toml --target-dir target/bench/prep-pistes --` |
| **Sortie** | `bench/resultats/P1/prep-pistes.json` avec les réglages par défaut ; une variante prend un autre nom, d'après chaque réglage qui change ses chiffres et diffère de son défaut (voir « Réglages », « Nom d'une variante » : `prep-pistes-evaluate-roundtrip.json`, `prep-pistes-linear-mixed.json`, `prep-pistes-frame60-curves1000.json`…) ; sorties brutes (log des builds, un JSON par partie) dans `bench/resultats/brut/prep-pistes/<date>/`, ignoré par git |
| **Durée** | estimée, pas encore mesurée : environ 6 min de mesure ici, où la partie `wasm` est bloquée (build, pause de 60 s, partie `evaluate` environ 4 min, partie `roundtrip` environ 30 s) ; au moins 4 min de plus là où la partie `wasm` tourne ; plus l'attente d'une machine calme (au plus 10 min par défaut) |

**Aucun résultat n'est publié.** Le banc est écrit ; sa mesure attend sa relecture complète
(DEC-078) et la conformité. Ses chiffres vaudront pour la machine de mesure de ce jour-là
seulement : elle n'est pas une machine de référence (DEC-148), et aucun chiffre d'une
plateforme ne vaut pour une autre.

## La question que le banc tranche

Évaluer 10⁵ courbes de 10 clés à chaque image coûte combien, avec le temps écrit en ticks
entiers d'une cadence rationnelle, face au temps en secondes flottantes ? Et l'aller-retour
par l'écriture du document garde-t-il chaque clé au bit près ?

Le temps en ticks entiers est **décidé** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md` §3.20 : « jamais de secondes flottantes,
qui dérivent ») : le banc ne le remet pas en cause. Il chiffre ce qu'il coûte, et vérifie
qu'il est exact.

## Ce que le banc mesure

Trois parties, chacune dans un processus à part du programme mesuré (`timed/`) :

- **`evaluate` — le coût d'une image** : pour chaque cadence de courbe et chaque genre de
  courbe, les 10⁵ courbes évaluées à une image, sous trois formes du temps et deux lectures ;
  ns par courbe et par image (médiane, écart interquartile), et le temps de l'image entière
  rapporté à la période de l'image, pour information.
- **`roundtrip` — l'aller-retour** : les courbes écrites dans la forme du document, relues
  par `toml_parser`, chaque clé comparée au bit près ; pour les secondes flottantes, les clés
  dont le temps relu tombe sur une autre image que celle de leur instant exact.
- **`wasm` — WebAssembly (P8b)** : la partie `evaluate` construite pour
  `wasm32-wasip1` et jouée par un lanceur ; **bloquée** sur cette machine par deux logiciels
  absents, jamais compilée (voir « Conçu, non mesurable ici »).

Et une partie écrite, bloquée, qui ne produit aucun chiffre : **l'évaluation sur la carte
graphique** (P6b, voir « Conçu, non mesurable ici »).

**Ce que le banc ne mesure pas** : l'évaluateur du moteur (il n'existe pas avant le séquenceur,
P6e ; celui du banc est un prototype de mesure) ; l'évaluation sur plusieurs fils (une image
s'évalue ici sur un fil, les courbes l'une après l'autre) ; la vitesse d'écriture et de lecture
du document (l'aller-retour ne compte que l'exactitude ; la lecture d'une scène est mesurée par
`prep-scene-formats`).

### Les trois formes du temps

| Forme | Temps d'une clé | Instant de l'image | Recherche de la clé | Part de l'intervalle |
|-------|-----------------|--------------------|---------------------|----------------------|
| (a) `ticks` | `i64`, ticks entiers de la cadence de la courbe, cadence écrite à côté de chaque courbe | l'image `k` à la cadence des images, **convertie exactement, courbe par courbe**, en ticks de la cadence de la courbe : produits en entiers de 128 bits, arrondi vers le bas, reste gardé (`RationalTime`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md` §3.13) | comparaison d'entiers | `(tick − t₀ + reste / dénominateur) / (t₁ − t₀)`, en `f32` |
| (b) `f32-seconds` | `f32`, la `f32` la plus proche (via `f64`) de l'instant exact | `k × den / num`, la `f32` la plus proche, une fois par image | comparaison de `f32` | `(t − t₀) / (t₁ − t₀)`, en `f32` |
| (c) `f64-seconds` | `f64`, la plus proche de l'instant exact | la `f64` la plus proche, une fois par image | comparaison de `f64` | la même, en `f64`, puis `f32` |

La valeur entre deux clés est ensuite **le même calcul en `f32` pour les trois formes** : seul
le temps diffère. La conversion de (a) est faite pour chaque courbe, puisque chaque courbe
porte sa cadence dans le format ; une conversion préparée une fois par courbe ou partagée par
les courbes d'une même cadence est l'amendement que la fiche nomme, pas ce que le banc
mesure (voir « Questions pour l'architecte »).

### Les genres de courbes

`step`, `linear`, `hermite`, `bezier` (les genres que P1 évalue, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md` §3.20 ; `event`
n'a pas de valeur entre ses clés et n'est pas évalué), et **`mixed`**, ajouté par le banc :
le genre de chaque courbe tiré parmi les quatre, comme une séquence les mélange (le choix du
genre ne se prédit plus). Bords : `hold` des deux côtés.

- `hermite` : pente d'entrée et de sortie par clé, en valeur par seconde (formes b, c) ou par
  tick (forme a, la même pente convertie).
- `bezier` : poignées en deux dimensions (temps et valeur) ; le temps d'une poignée est une
  part de l'intervalle, entre 0,1 et 0,5, ce qui garde la courbe croissante en temps ; le
  paramètre d'un instant se trouve par `T3DD_PREP_PISTES_BEZIER_STEPS` pas de Newton (4 par
  défaut). Le reste le plus grand est publié (`bezier_largest_residual`) ; un test le tient
  sous 10⁻⁵ de l'intervalle sur les poignées du jeu de données.

### Les deux lectures

- `sequential` : un curseur par courbe, avancé depuis l'image précédente ; les images se
  suivent de 0 à la fin de la séquence, puis la lecture reprend au début (une lecture).
- `random` : une image tirée au hasard dans la séquence à chaque passe, la clé trouvée par
  dichotomie (`partition_point`) parmi les clés de la courbe (un défilement à la main).

### Contrôles faits pendant la mesure, hors du temps mesuré

- **Accord des formes** : à `T3DD_PREP_PISTES_CHECK_IMAGES` images tirées, chaque forme
  flottante comparée aux ticks : nombre de valeurs dont les clés autour de l'instant ne sont
  pas celles des ticks (le flottant tombe de l'autre côté d'une clé), et plus grand écart de
  valeur sur les autres. Il dit que les trois formes évaluent bien les mêmes courbes.
- **Les deux lectures donnent les mêmes bits** : à la dernière image de la lecture
  `sequential`, la lecture `random` refaite à la même image, hors du temps mesuré, que la
  lecture `random` soit chronométrée ou non ; nombre de valeurs différentes (attendu : 0,
  `sequential_equals_random_holds`, qui vaut `null` quand la lecture `sequential` n'est pas
  jouée : rien n'a été comparé).
- **Les mêmes images pour les trois formes** : chaque forme règle seule son échauffement et ses
  passes par échantillon ; pour qu'elles ne dérivent pas chacune à son rythme dans la suite
  d'images, la suite repart au début de chaque échantillon, hors du temps mesuré, d'une graine
  qui ne dépend que de la cadence, du genre, de la lecture et du numéro de l'échantillon. Par
  sauts, les trois formes tirent donc les mêmes images ; à la suite, elles partent de la même
  image (tirée de cette graine). L'échantillon k de chaque forme commence par les mêmes images ;
  elles partagent les passes qu'elles ont en commun. Chaque forme garde son propre nombre de
  passes par échantillon : au-delà des passes communes, la forme qui en fait plus voit des
  images que les autres ne voient pas. La suite est la même d'un lancement à l'autre. Le tirage
  d'une image reste dans le temps mesuré, un par passe, du même générateur, pour les trois
  formes.

## Jeu de données

Tiré d'une graine (`T3DD_PREP_PISTES_SEED`, 20261119 par défaut), le même pour les trois formes
d'un même cas. Tout se tire de SplitMix64, le générateur commun aux bancs
(`bench/shared/src/split_mix.rs`), de la graine mêlée à une étiquette par chaque tirage, sans
autre mélange : `shape <genre> <cadence> <secondes>` pour le jeu de données d'un cas,
`<cadence> <genre> <lecture>` pour les images tirées (puis `<cadence> <genre> <lecture> <k>` au
début de l'échantillon k), `agreement` pour le contrôle d'accord des formes, et
`order <cadence> <genre>` pour l'ordre des cas.

- 10⁵ courbes (`T3DD_PREP_PISTES_CURVES`) de 10 clés (`T3DD_PREP_PISTES_KEYS`), valeurs de
  l'étude.
- Les ticks d'une courbe : 0, puis `clés − 2` ticks différents tirés uniformément entre 1 et
  le dernier tick moins un (tirage de Floyd), triés, puis le dernier tick de la séquence
  (`⌊secondes × num / den⌋`). Toutes les courbes couvrent donc toute la séquence.
- Cadences des courbes (`T3DD_PREP_PISTES_CURVE_RATES`) : `24000/1001` et `120` (la fiche) ;
  réduites avant d'être comparées entre elles, aux défauts et dans le nom d'une variante
  (`240/2` est `120`).
  Cadence des images (`T3DD_PREP_PISTES_FRAME_RATE`) : `120`, les pas par seconde d'un nouveau
  jeu (DEC-116). À `24000/1001`, l'instant d'une image change de cadence ; à `120`, il tombe
  sur un tick, mais la conversion est faite quand même.
- Séquence de la partie `evaluate` : 60 s (`T3DD_PREP_PISTES_SECONDS`), soit 7 201 images à
  120 et un dernier tick de 1 438 à `24000/1001`. Séquences de l'aller-retour : 60 s, 1 h et
  24 h (`T3DD_PREP_PISTES_ROUNDTRIP_SECONDS`), la journée de `prep-temps-rationnel`.

Les plages des nombres tirés décrivent le jeu de données et ne changent rien à ce que les
formes du temps comparent (où tombe une clé, la part de son intervalle) ; elles sont des
constantes nommées de `timed/src/curves.rs`. `VALUE_RANGE` et `SLOPE_RANGE` fixent pourtant
l'ordre de grandeur des valeurs évaluées, donc celui de `largest_difference_on_the_same_keys`,
qui est publié : le résultat les écrit (`evaluate.data_ranges`), et cet écart se lit rapporté à
elles. Elles restent des constantes : elles décrivent le jeu de données, comme les plages de
`prep-scene-formats`, et aucune règle ne lit cet écart ; un réglage ferait seulement changer
d'échelle un chiffre publié pour information.

| Constante | Plage | Rôle |
|-----------|-------|------|
| `VALUE_RANGE` | [−1, 1) | valeur d'une clé |
| `SLOPE_RANGE` | [−2, 2) | pente d'une clé `hermite`, en valeur par seconde |
| `HANDLE_SHARE_RANGE` | [0,1 ; 0,5) | temps d'une poignée de Bézier, en part de l'intervalle : la courbe reste croissante en temps, et la recherche du paramètre ne rencontre jamais une pente nulle |
| `HANDLE_VALUE_RANGE` | [−0,5 ; 0,5) | valeur d'une poignée, depuis la valeur de sa clé |

## Aller-retour

Pour chaque cadence de courbe et chaque durée, 10⁵ courbes de genre `mixed` (chaque sorte de
champ apparaît) sont écrites dans chaque forme, puis relues.

Forme écrite (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md` §3.20 ; TOML 1.0, une liste en plusieurs lignes, une table en ligne
par clé). `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md` §3.20 écrit la courbe en table en ligne, `curve = { kind, rate, keys, … }` ;
mais une table en ligne tient sur une seule ligne en TOML 1.0 (sur plusieurs lignes, c'est du
TOML 1.1), et l'écrivain du moteur écrit du TOML 1.0. Le banc écrit donc la courbe en
sous-table, `[object.track.curve]`, avec les mêmes clés ; ses clés tiennent chacune sur une
ligne :

```toml
format = "t3dd.scene.v1"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000001"

[[object.track]]
component = "bench.curve@1"
field = "value"

[object.track.curve]
kind = "hermite"
rate = "24000/1001"
before = "hold"
after = "hold"
keys = [
  { t = 0, v = -0.25, slope_in = 0.0012, slope_out = -0.004 },
  { t = 117, v = 0.5, slope_in = 0.003, slope_out = 0.003 },
]
```

Pour (b) et (c), `t` est un flottant (secondes) et la ligne `rate` est absente ; une clé
`bezier` porte `handle_in = [part, valeur]` et `handle_out = […]`.

- **Écriture** : les entiers par la bibliothèque standard ; les `f32` (valeurs, pentes,
  poignées, temps de la forme b) par `ryu`, les `f64` (temps de la forme c) par `zmij` : les
  formateurs que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` retient (DEC-221, qui précise la règle 4 que la fiche cite :
  `zmij` seul).
- **Lecture** : `toml_parser` 1.1.5 à événements, avec son option `simd` (règles 1 et 7 de
  `prep-scene-formats`), **bloc par bloc** comme le design lit une scène (§3.4 : chaque bloc
  `[[object]]` est un document à lui seul). Chaque bloc est écrit dans un seul tampon,
  réutilisé, et relu aussitôt : le document entier n'est jamais gardé, et `bytes` est la somme
  des blocs. Chaque clé est comparée dès qu'elle se ferme.

Ce qui est compté, par cas : courbes et clés écrites et relues ; courbes différentes (genre,
cadence, nombre de clés) ; **clés différentes** (un champ qui ne revient pas au bit près,
manque ou s'ajoute) ; éléments mal placés (valeur du mauvais type, erreur de l'analyseur) ;
clés dont l'instant exact est le début d'une image (`keys_at_an_image_start` : celles qu'un
flottant peut repousser à l'image d'avant) ; et **clés tombées sur une autre image**, de deux
façons :

- `keys_on_another_image_exact` : l'image dont l'intervalle contient exactement le temps relu,
  le flottant lu comme la fraction binaire qu'il est (`frame_of_seconds`), comparée à l'image
  de l'instant exact de la clé ;
- `keys_on_another_image_in_float` : l'image calculée dans le type du temps,
  `⌊t × cadence⌋` en `f32` ou en `f64`, comme le ferait un évaluateur en secondes flottantes.

Pour (a), les deux viennent des ticks relus, convertis exactement : 0 attendu.

## Protocole

- **Build** : profil `release` du moteur redit par `--config` (`opt-level = 3`,
  `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`), sans instrumentation, pour l'hôte et au
  niveau de CPU de la machine, **lus sur elle** (`bench_runner::machine_cpu`, DEC-148) ; le
  programme mesuré dit pour quoi il a été construit (`--describe`), et la commande le vérifie
  (contrôle commun `check_described`, puis pas d'assertions de débogage). Un environnement qui
  changerait le build (`RUSTFLAGS`, `CARGO_PROFILE_*`…) est refusé. Depuis le 2026-12-07, ce que
  le programme dit avoir reçu (`--describe`, `result.compiled`) porte aussi sa stratégie de
  panique (`panic`) : un champ de plus, rien de mesuré ne change.
- **Machine** : la partie « machine » de `bench/shared` (verrou, refus, pause de 60 s, attente
  d'une machine calme, conditions avant et après, `machine_at_rest`) ; les conditions relevées
  aussi après chaque partie (`conditions_after_each_part`). Une machine qui ne se calme pas :
  c'est l'agent qui conduit le chantier qui lève le refus (DEC-103), et le résultat le dit.
- **Échauffement** : par cas, une première passe froide puis des lots qui doublent, pendant
  `T3DD_PREP_PISTES_WARMUP_MS` (500 ms) ; il fixe le nombre de passes d'un échantillon pour
  qu'il dure au moins `T3DD_PREP_PISTES_SAMPLE_MS` (200 ms).
- **Répétitions** : 15 échantillons par cas (`T3DD_PREP_PISTES_SAMPLES`, au moins 10). Les six
  cas d'une cadence et d'un genre (trois formes, deux lectures) sont mesurés dans les mêmes
  tours, dans un ordre tiré à nouveau à chaque tour ; avant chaque échantillon, hors du temps, la
  suite d'images repart du début de l'échantillon (voir « Les mêmes images pour les trois
  formes »), puis une passe non chronométrée. Statistique : médiane et écart interquartile ;
  jamais le meilleur essai.
- **Pas de l'horloge** : lu dans le processus mesuré (`clock_step_ns`, avec autant de
  changements que le dit le réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES` :
  `dev.bench.clock_step_changes`, 1 000 par défaut, de 1 à 1 000 000, `bench/shared/README.md`),
  hors du temps mesuré.
- **Comparer deux formes** : la règle du bruit commune (DEC-103, `noise_gap` avec le pas de
  l'horloge ; texte publié `noise_rule`) entre les médianes en ns par courbe. Le pas de
  l'horloge dans cette unité est `clock_step_ns` divisé par les passes d'un échantillon et les
  courbes d'une passe, le plus grossier des deux cas comparés. Un écart dans le bruit s'écrit
  « in the noise » ; tout écart au-delà du bruit compte, sans seuil relatif (DEC-130).
- **Affichage** : sans objet (aucun rendu).

## Règles de décision, écrites avant la mesure

Celles de la fiche, que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` retient (§12, question 1 de la seconde passe) :

1. **Le format en ticks est décidé** ; le banc ne le remet pas en cause.
2. **Coût** : pour chaque cadence, genre et lecture, les ticks face à `f32-seconds` et face à
   `f64-seconds`. Si les ticks coûtent plus au-delà du bruit, l'écart est publié
   (`where_the_ticks_cost_more`) et l'architecte de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` en cherche la cause par
   amendement, **sans changer le format**. Dans le bruit, ou moins cher : rien à faire.
3. **Aller-retour des ticks : exact**, 0 clé différente et 0 clé sur une autre image ; un seul
   écart est un défaut, revu avant la porte (`ticks_defects`, verdict `defect`). Rien ne se
   règle dans le banc pour qu'il passe.
4. **Publiés sans règle** : le temps d'une image rapporté à sa période ; pour (b) et (c), les
   clés tombées sur une autre image ; l'accord des formes ; le reste de Bézier.

## Réglages

Chaque réglage est une variable d'environnement, avec un défaut ; un réglage incompris arrête
tout avant le build (sortie 2). Un essai (`--trial`) a des défauts plus petits, donnés en second.

| Variable | Défaut (mesure / essai) | Rôle |
|----------|-------------------------|------|
| `T3DD_PREP_PISTES_PARTS` | `evaluate,roundtrip,wasm` | parties lancées ; une autre liste nomme le résultat d'après elle (« Nom d'une variante ») |
| `T3DD_PREP_PISTES_CURVES` | 100000 / 1000 | courbes de la partie `evaluate` (valeur de l'étude) |
| `T3DD_PREP_PISTES_KEYS` | 10 | clés par courbe (valeur de l'étude), au moins 2 |
| `T3DD_PREP_PISTES_KINDS` | `step,linear,hermite,bezier,mixed` | genres de la partie `evaluate` |
| `T3DD_PREP_PISTES_READINGS` | `sequential,random` | lectures de la partie `evaluate` |
| `T3DD_PREP_PISTES_CURVE_RATES` | `24000/1001,120` | cadences des courbes (`num/den` ou `num`) |
| `T3DD_PREP_PISTES_FRAME_RATE` | `120` | cadence des images jouées (DEC-116) |
| `T3DD_PREP_PISTES_SECONDS` | 60 | durée de la séquence de la partie `evaluate`, en secondes |
| `T3DD_PREP_PISTES_ROUNDTRIP_CURVES` | 100000 / 1000 | courbes de chaque document de l'aller-retour |
| `T3DD_PREP_PISTES_ROUNDTRIP_SECONDS` | `60,3600,86400` | durées des séquences de l'aller-retour, en secondes |
| `T3DD_PREP_PISTES_SAMPLES` | 15 / 2 | échantillons par cas ; au moins 10 pour une mesure |
| `T3DD_PREP_PISTES_SAMPLE_MS` | 200 / 1 | durée minimale d'un échantillon, en ms |
| `T3DD_PREP_PISTES_WARMUP_MS` | 500 / 1 | échauffement de chaque cas, en ms (au moins une passe) |
| `T3DD_PREP_PISTES_SEED` | 20261119 | graine du jeu de données, des images tirées et de l'ordre des cas |
| `T3DD_PREP_PISTES_BEZIER_STEPS` | 4 | pas de Newton du paramètre d'une courbe de Bézier |
| `T3DD_PREP_PISTES_CHECK_IMAGES` | 64 / 4 | images du contrôle d'accord des formes |
| `T3DD_PREP_PISTES_WASM_TARGET` | `wasm32-wasip1` | cible de la partie `wasm` |
| `T3DD_PREP_PISTES_WASM_RUNNER` | `wasmtime run` | lanceur de la partie `wasm` (programme et arguments, séparés par des espaces) |

Les réglages de la partie « machine » sont ceux de `bench/shared/README.md`.

### Nom d'une variante

Une variante ne prend jamais le nom du résultat publié : sinon la vraie mesure serait ensuite
refusée (le fichier existe déjà). Le nom publié reçoit, dans cet ordre et séparés par des tirets,
chaque réglage qui change les chiffres d'une partie lancée et diffère de son défaut de mesure (un
essai n'écrit jamais sous ce nom) :

- les parties, quand ce ne sont pas les trois ;
- les genres et les lectures, si `evaluate` ou `wasm` tourne ;
- les cadences des courbes, réduites (`num` ou `num_den`), triées et comparées comme un
  ensemble : le même ensemble dans un autre ordre garde le nom publié ;
- puis, nommés, par condition :
  - toujours : `frame<cadence>` (cadence des images), `keys<n>`, `seed<n>` ;
  - si `evaluate` ou `wasm` tourne : `curves<n>`, `seconds<n>`, `bezier<n>`, `check<n>` ;
  - si `roundtrip` tourne : `rtcurves<n>`, `rtseconds<durées>` ;
  - si `wasm` tourne : `target<cible>` (`T3DD_PREP_PISTES_WASM_TARGET`), `runner<mots joints
    par _>` (`T3DD_PREP_PISTES_WASM_RUNNER`).

La cadence des images est réduite et comparée comme un nombre (`240/2` est `120`, le défaut) ;
elle s'écrit `num`, ou `num_den` (`frame24000_1001`). Un `/` s'écrit `_`, les durées se joignent
par `_` (`rtseconds60_3600`). Les réglages de précision (`SAMPLES`, `SAMPLE_MS`, `WARMUP_MS`)
gardent le nom, comme dans les autres bancs.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `ns_per_curve` | ns | temps d'une passe (une image de toutes les courbes) divisé par le nombre de courbes ; médiane, quartiles, écart interquartile, 95ᵉ centile, extrêmes, sur les échantillons (`bench_runner::spread`) |
| `ns_per_image` | ns | temps d'une passe ; et `median_share_of_the_image_period`, sa médiane divisée par la période de l'image (8 333 333 ns à 120) |
| `comparisons[]` | — | par lecture, les ticks face à chaque forme flottante : médianes, écart, rapport, seuil du bruit, pas de l'horloge, verdict et décision |
| `agreement` | compte, valeur | voir « Contrôles faits pendant la mesure » |
| `roundtrip.cases[]` | compte, octets | voir « Aller-retour » ; plus `bytes`, la taille du document |

## Comparaison avec l'app de référence

Sans objet : banc préparatoire.

## Format du résultat

Le JSON commun de `bench/shared` (banc, essai ou non, `machine_at_rest` et ses raisons, date,
commit, commande, machine, réglages, conditions avant et après), et sous `result` :
`toolchain`, `resolved_versions` (versions et licences de `toml_parser`, `winnow`, `memchr`,
`ryu`, `zmij`, `serde_json`), `cpu_level` (le niveau lu, son écart, et si le contrôle du build
le distingue du niveau par défaut), `build` (la ligne qui reconstruit le programme mesuré),
`compiled`, `noise_rule`, `evaluate` (règle, comptes des verdicts, cas où les ticks coûtent
plus, groupes avec leurs cas, comparaisons et contrôles ; `data_ranges` ; `clock_step_ns` et
`clock_step_changes`, le pas de l'horloge lu dans le programme mesuré et le nombre de changements
lus), `roundtrip` (règle, défauts des ticks, cas), `wasm` (état, `reason`, `blocked_by`,
`never_compiled`, `install_with`, ou mesure), `conditions_after_each_part`, `machine_traits`
(voir plus bas), `platforms` (`measured_here`, et `other_platforms` : `x86_64`,
`webassembly_p8b`, `gpu_p6b`, chacune avec `status` et `reason` ; une entrée peut y valoir
« measured here », sur un hôte de cette plateforme).

**`machine_traits`**, les traits de la machine, lus au départ et jamais supposés (DEC-148) :

- processeurs logiques (`gdt-cpus` ; si sa lecture échoue, non lus, avec la raison : le
  parallélisme disponible s'écrit à part, `available_parallelism`, jamais à leur place) ;
- niveaux de cœurs : `levels`, le nombre de genres de cœurs présents, les cœurs de chaque genre,
  et les processeurs logiques du niveau performance ;
- caches par genre de cœur (L1 données, L1 instructions, L2) et taille de chaque domaine L3, lus
  par `gdt-cpus` ; un cache dont `gdt-cpus` lit la taille ou la ligne à 0 (son mot pour « non
  lu ») s'écrit non lu, avec la raison ; sous macOS, la ligne de chaque cache est celle que lit
  le banc (`sysctl -n hw.cachelinesize`), pas celle de `gdt-cpus`, qui y écrit 64 quand sa
  lecture échoue ;
- ligne de cache, lue par le banc sous macOS, ailleurs la plus large lue par `gdt-cpus` ;
- taille de page (`getconf PAGESIZE`) ;
- mémoire physique (`sysctl -n hw.memsize` sous macOS ; ailleurs `getconf _PHYS_PAGES` fois la
  page).

Chaque trait s'écrit `{ "read": true, "value": … }` ou `{ "read": false, "why": … }`. Ils servent à
lire les chiffres : aucun ne refuse le lancement. Même lecture que `prep-reglages-lecture`, plus
la mémoire.

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| aller-retour des ticks : `keys_differing`, `keys_on_another_image_exact` | 0 | fiche, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/011-plan-de-tests-et-de-mesures.md` §12 |
| coût des ticks face aux secondes flottantes | aucun seuil : un écart au-delà du bruit est publié et part à l'architecte | fiche, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/011-plan-de-tests-et-de-mesures.md` §12, DEC-130 |

## Conçu, non mesurable ici (DEC-142, DEC-148)

Le résultat les écrit dans `platforms.other_platforms`, chacune avec son état et sa
raison.

- **x86-64** : le programme mesuré est du Rust portable ; la même commande construit pour
  l'hôte et le niveau de CPU qu'elle lit, et mesure donc x86-64 **sur un Mac x86-64** : la
  partie « machine » de `bench/shared` relève les conditions avec des programmes de macOS
  (`pmset`, `notifyutil`, `sysctl`), si bien que la commande, telle quelle, ne tourne que sous
  macOS. Ici, l'hôte est `aarch64` : `platforms.other_platforms.x86_64` le dit. Une
  mesure sous émulation ne compte pas. La division de 128 bits de la forme (a) y passe aussi par
  une fonction de la bibliothèque du compilateur, d'un autre coût.
- **WebAssembly (P8b)** : la partie `wasm` est écrite, mais **elle n'a jamais été compilée** ni
  jouée. Elle construit le programme mesuré pour `wasm32-wasip1` (sans niveau de CPU), vérifie
  sous le lanceur qu'il dit `wasm32` et pas d'assertions de débogage, puis joue la partie
  `evaluate` avec les mêmes paramètres, résultat sur la sortie standard. Elle est **bloquée par
  deux logiciels absents, pas par un matériel absent** : la bibliothèque standard de
  `wasm32-wasip1` pour la toolchain du banc, et le lanceur `wasmtime`. Le résultat écrit
  `status: "blocked"`, `reason`, `blocked_by` (une ligne par logiciel vraiment absent, trouvé au
  lancement), `never_compiled: true`, la ligne de build, et `install_with`, la seule commande de
  chaque logiciel absent, que le banc ne lance jamais :
  `(cd bench/prep-pistes/timed && rustup target add wasm32-wasip1)` pour la bibliothèque, et
  `curl https://wasmtime.dev/install.sh -sSf | bash` pour le lanceur par défaut (le script
  d'installation officiel de `wasmtime`) ; un autre lanceur s'écrit « install <lanceur> », sans
  script. Les installer est un téléchargement, qui n'a pas été autorisé. La même description
  sert dans `result.wasm` et dans `platforms.other_platforms.webassembly_p8b`.
  Débloquée, elle est construite et vérifiée **avant** le programme de l'hôte : un échec de son
  build ou de son contrôle arrête la commande avant toute mesure. Un échec pendant son jeu, lui,
  arrête la commande après les parties de l'hôte, sans résultat ; on mesure alors le reste avec
  `T3DD_PREP_PISTES_PARTS=evaluate,roundtrip`, sous un autre nom
  (`prep-pistes-evaluate-roundtrip.json`).
- **L'évaluation sur la carte graphique (P6b)** : conçue, **bloquée**, sans code ni
  bibliothèque dans le banc (`platforms.other_platforms.gpu_p6b`, raison « no
  graphics layer in the engine before P2; the evaluation on the GPU is P6b »).
  - **Ce qu'elle mesurerait** : la même évaluation sur la carte graphique, les 10⁵ courbes de
    10 clés d'un cas dans des tampons du GPU.
  - **Comment** : une invocation d'un shader de calcul par courbe et par image, l'instant de
    l'image donné une fois par lancement. Le temps en ticks entiers (entiers de 64 bits là où
    l'appareil les a ; sinon des ticks ramenés sur le CPU à 32 bits depuis le début de la
    séquence), face aux secondes `f32` (`f64` seulement là où l'appareil l'a). La durée d'un
    lancement par les horodatages du GPU, médiane et écart interquartile sur les échantillons,
    avec la règle du bruit de `bench_runner`. Les valeurs relues une fois, hors du temps, et
    comparées à celles du CPU. La forme du temps suivra la réponse à la question ouverte 5
    (« Questions pour l'architecte »).
  - **Sur quelles plateformes** : Metal (macOS, iOS), Vulkan (Linux, Android, Windows),
    Direct3D 12 (Windows, Xbox), l'interface du constructeur (PlayStation), WebGPU (export web,
    P8b) ; chacune par la couche graphique de P2, jamais par une bibliothèque de ce banc.
  - **Pourquoi bloquée** : le moteur n'a pas de couche graphique avant P2, et l'évaluation sur
    le GPU est à P6b. Cette machine porte Metal : ce n'est pas un matériel qui manque.

## Durée

Estimée, pas encore mesurée : build du programme mesuré, quelques dizaines de secondes ; pause
de 60 s ; partie `evaluate`, environ 4 min (dix groupes de six cas : 3 s d'échauffement et
15 tours de 6 échantillons de 200 ms chacun) ; partie `roundtrip`, environ 30 s (18 documents
d'environ 85 Mo) ; plus l'attente d'une machine calme, au plus 10 min par défaut. Là où la
partie `wasm` tourne, au moins 4 min de plus : son build, et la partie `evaluate` rejouée sous le
lanceur, au moins aussi longue qu'en natif. L'essai à blanc a pris 14 s, build compris.

## Pièges connus

- **La machine travaille à côté** : les échantillons à deux niveaux (un groupe plus lent) se
  lisent dans l'écart interquartile, que la règle du bruit absorbe ; `machine_at_rest` le dit.
- **Le surcoût attendu de (a) est sa conversion** : une division d'entiers de 128 bits par
  courbe et par image, appel d'une fonction de la bibliothèque du compilateur ; c'est ce que la
  fiche demande de chiffrer, pas un défaut du banc.
- **Les secondes flottantes « tombent » sur une autre image surtout quand la clé est au début
  d'une image** (cadence des courbes égale à celle des images) : la plus proche représentation
  flottante peut être sous l'instant exact, donc dans l'image d'avant. Lire
  `keys_on_another_image_*` avec `keys_at_an_image_start`.
- **Mémoire** : environ 60 Mo par groupe de la partie `evaluate` ; un document de 10⁵ courbes
  fait environ 85 Mo de texte, jamais gardé entier : un bloc à la fois.

## Questions pour l'architecte

1. **Forme (a) préparée.** Le banc convertit l'instant de l'image pour chaque courbe, en 128
   bits, comme le format le permet (chaque courbe porte sa cadence). Si les ticks coûtent plus
   au-delà du bruit, la fiche renvoie à un amendement ; le banc peut mesurer tout de suite une
   forme (a′) qui prépare la conversion (une fois par cadence et par image, ou des facteurs par
   courbe) si l'architecte le demande.
2. **`mixed`** : genre ajouté par le banc (genre de chaque courbe tiré). Le garder dans la
   lecture de la règle de coût, ou le publier seulement ?
3. **Images « déplacées » des secondes flottantes** : deux définitions sont publiées (exacte,
   et calculée en flottant) ; laquelle l'architecte lit-il ?
4. **Formateur de l'aller-retour** : la fiche cite `zmij` (règle 4) ; le banc suit DEC-221
   (`ryu` pour les `f32`, `zmij` pour les `f64`). Les deux écrivent la plus courte forme qui se
   relit au bit près : l'exactitude ne dépend pas de ce choix.
5. **Carte graphique (P6b)** : les ticks `i64` demandent des entiers de 64 bits dans un shader,
   que Metal offre mais que Vulkan (`shaderInt64`) et Direct3D 12 (`Int64ShaderOps`) laissent
   facultatifs, et que WebGPU n'a pas. Sur un appareil qui ne les a pas, le moteur ramène-t-il
   les ticks sur le CPU à un décalage de 32 bits depuis le début de la séquence (ce que la partie
   conçue mesurerait), ou évalue-t-il ces courbes sur le CPU ? La réponse fixe la forme du temps
   que la partie GPU mesurera à P6b.

## Contrôle de conformité

Aucun `unsafe` (`unsafe_code = "forbid"` dans les deux manifestes), aucune logique du moteur,
aucun nom de l'app de référence. Projets Cargo hors du workspace ; `tools/check.sh bench` les contrôle
(format, lints, tests, licences avec le `deny.toml` du dépôt). Licences des dépendances :
`toml_parser` et `serde_json` (MIT OR Apache-2.0), `winnow` et `zmij` (MIT), `memchr`
(Unlicense OR MIT), `ryu` (Apache-2.0 OR BSL-1.0), déjà admises pour `prep-scene-formats` ; dans
la commande seule, `gdt-cpus` 0.2606.1 et sa chaîne (les traits de la machine), déjà admis pour
`prep-frame-attente` et `prep-ordonnanceur`.

## Essai à blanc

`cargo run --locked --manifest-path bench/prep-pistes/Cargo.toml --target-dir target/bench/prep-pistes -- --trial --output <fichier hors du dépôt>`
prouve que le banc tourne, avec les petits défauts d'essai. Ce n'est pas une mesure : son
résultat ne se verse pas, et s'efface (DEC-131), avec `bench/resultats/brut/prep-pistes/` et
`target/bench/prep-pistes*`.
