# Banc — prep-temps-rationnel

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par la seconde passe de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§3.13 et §12, DEC-181) et lu
aussi par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.16, point 1). La demande fait foi :
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Banc neuf — `bench/prep-temps-rationnel/` ». Le
banc ne mesure que des formules écrites d'après les phrases du design et la règle publique du
code temporel ; il ne contient aucune logique du moteur et n'entre dans aucune crate. Aucun
design de P1 n'étant validé, ces formules vivent dans le banc, comme prototypes de mesure.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; la règle de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/017-core-plan-de-tests-et-de-mesures.md` §12 (« coût du temps rationnel ») et le test `rational_rate_never_drifts` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, que le banc précède ; il informe `core-L1` (`Rate`, `RationalTime`, `Timecode`) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-temps-rationnel/Cargo.toml --target-dir target/bench/prep-temps-rationnel --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-temps-rationnel.json` avec les trois parties et la couverture par défaut ; une partie seule, ou une couverture réduite, prend un autre nom (`prep-temps-rationnel-t1.json`, `…-t2t3.json`, `…-t1families.json` ; voir « Réglages ») ; sorties brutes : le seul journal du build (`build.log`) dans `bench/resultats/brut/prep-temps-rationnel/<date>/`, ignoré par git, le programme mesuré rendant son résultat sur sa sortie standard |
| **Durée** | estimée, non mesurée : environ 7 s de mesure, plus le build du programme mesuré, la pause de 60 s et l'attente d'une machine calme (au plus 600 s) ; voir « Durée » |

**Résultats : aucun.** Le banc est écrit, il n'est pas mesuré. Il passe d'abord par la
relecture complète (DEC-078) et la conformité ; ses chiffres viendront de la mesure qui suit.
Ils ne vaudront que pour la machine mesurée ce jour-là : elle n'est pas une machine de référence
(DEC-148), et aucun chiffre d'une plateforme ne vaut pour une autre.

## La question que le banc tranche

La cadence rationnelle (`num / den`, instant de l'image `k` égal à `⌊k × 10⁹ × den / num⌋`
nanosecondes, en entiers de 128 bits) coûte-t-elle plus, par pas, que la formule entière
qu'avaient les designs (`⌊k × 10⁹ / cadence⌋`) ? Garde-t-elle zéro dérive sur une journée ? Le
code temporel à images sautées fait-il l'aller-retour exact sur 10⁶ valeurs ?

## Ce que le banc mesure

Trois parties, chacune dans un lancement à part du programme mesuré (`timed/`), toutes sur un
thread :

- **T1 — coût par pas** : le temps par appel de chaque forme, en nanosecondes, sur des indices
  consécutifs (ou des instants consécutifs pour les formes inverses).
- **T2 — dérive sur 24 h** : pour la forme rationnelle, des comptes (instants faux, écart à la
  partie entière de la fraction exacte, images perdues ou doublées) sur tous les indices d'une journée ; pour les
  témoins, leur dérive en images et en nanosecondes à 1 h et à 24 h. Rien n'y est chronométré.
- **T3 — code temporel** : des comptes (allers-retours faux, codes sautés refusés, jours rendus à
  part contre une attente calculée à part, valeurs publiques retrouvées) et le temps d'une
  conversion dans chaque sens.

Puis il lit la règle de décision de la demande (`result.rules`, voir « Règle de décision »).

Il ne mesure pas : le code du moteur (aucun n'existe ; `core-L1` écrira `Rate`, `RationalTime`
et `Timecode`, que leurs tests tiendront) ; le coût d'un appel dans le conducteur réel, qui le
paie une fois par pas parmi bien d'autres choses ; la forme textuelle des cadences et des codes
(le banc lit ses réglages, il ne mesure pas leur lecture) ; une autre machine que celle où il
tourne (voir « Conçu, non mesurable ici »).

### Les formes de T1

Écrites dans `timed/src/forms.rs`, d'après la demande, la même boucle pour toutes :

| Forme | Formule | Où elle tourne |
|-------|---------|----------------|
| `loop_alone` | la boucle des formes avant seule : rend l'indice, sans formule | partout ; ce qu'un appel avant coûte au-dessus d'elle |
| `loop_alone_inverse` | la boucle des formes inverses seule : rend l'instant, sans formule | partout ; la référence des inverses |
| `reference_integer` | `⌊k × 10⁹ / cadence⌋` en 64 bits | cadences entières (`den = 1`), hors de la famille « au-delà de 64 bits » |
| `reference_rational` | `⌊k × 10⁹ × den / num⌋` en 128 bits | partout |
| `reference_rational_den1` | la même, avec une branche qui prend la formule entière quand `den = 1` (la voie que le design garde en repli) | à `den = 1`, hors de la famille « au-delà de 64 bits » (la branche y calcule en 64 bits) ; à `den = 1001`, partout, y compris au-delà de 64 bits : elle y prend la branche de 128 bits, le coût de la branche seule |
| `reference_integer_inverse` | `⌊ns × cadence / 10⁹⌋` en 64 bits : l'image qui contient un instant | comme `reference_integer` |
| `reference_rational_inverse` | `⌊ns × num / (10⁹ × den)⌋` en 128 bits, l'inverse qu'écrit le design | partout |
| `reference_rational_den1_inverse` | la même, avec la branche de `den = 1` | comme `reference_rational_den1` |

`num` et `den` passent par `std::hint::black_box` **à chaque appel**, et l'indice aussi : dans le
moteur, ce sont des réglages lus en marche et un compteur qui avance, jamais des constantes que
le compilateur plie, ni une boucle qu'il peut récrire en bloc (sortir de la boucle le test
`den = 1` ou le produit `10⁹ × den`). Chaque résultat passe par `black_box`, pour qu'aucun appel
ne disparaisse. La formule est intégrée dans la boucle, comme le ferait le build du moteur
(`lto = "fat"`) : chaque forme a sa copie de la boucle (fonction générique), sans appel
indirect. Sur cette machine (aarch64), une division de 128 bits passe par une fonction de la
bibliothèque du compilateur, qui prend un chemin court quand le dividende tient en 64 bits :
d'où la troisième famille d'indices.

Avant de chronométrer un groupe, le banc vérifie que toutes ses formes donnent la même valeur à
chaque appel du groupe (les formes avant entre elles, les inverses entre elles) : il chronomètre
bien la même fonction. Un écart arrête le banc ; le résultat écrit `forms_agree: true`.

## Charge

### T1

| Paramètre | Valeur par défaut |
|-----------|-------------------|
| cadences | `60`, `120` (défaut d'un jeu neuf, DEC-116), `1000` (borne haute de `frame.sim.rate_hz`), `24000/1001`, `30000/1001`, `60000/1001` : celles de la demande |
| familles d'indices | `start` : `calls` indices consécutifs depuis `k₀ = 0` (ce que fait un conducteur) ; `day_end` : les `calls` indices qui finissent par la première image du jour suivant (`⌈86 400 × num / den⌉`), moins s'il y en a moins dans la journée ; `past_64_bits` : `calls` indices depuis le premier pour lequel `k × 10⁹ × den` dépasse 2⁶⁴ |
| appels par échantillon | 10⁶ (la demande) |
| échantillons | 21 par forme, après 2 tours d'échauffement |

La famille `past_64_bits` est **ajoutée par le banc**, pour information, sans règle : la journée
de la demande ne sort jamais des 64 bits (à 1000 pas par seconde, `k × 10⁹` vaut au plus
8,6 × 10¹⁶), si bien que la division de 128 bits y prend toujours son chemin court. Elle en sort
après environ 3,6 jours d'images à `60000/1001`, 8,9 jours à `24000/1001`, et après 1,8 × 10¹⁰
pas à une cadence entière (environ 4,9 ans à 120) : un serveur qui tourne une semaine à
`60000/1001` paie le chemin long. Seules les formes qui ne calculent pas en 64 bits à
cette cadence y tournent : les boucles seules, les formes de 128 bits, et la branche `den = 1` à
`den = 1001` ; les formes entières et la branche à `den = 1` y déborderaient.

Pour les formes inverses, l'instant part de celui du premier indice du groupe et avance d'une
période arrondie par défaut à la nanoseconde. Il prend donc du retard sur l'instant de l'indice
de même rang, au plus le nombre d'appels fois la partie décimale de la période (moins d'une
nanoseconde par appel), et tombe le plus souvent dans l'image `k − 1`. Le coût d'un appel n'en
dépend pas : la division est la même, sur des valeurs de même grandeur.

Où tombent les groupes, et s'ils restent dans 64 bits, est calculé par un seul fichier,
`timed/src/span.rs`, que le programme mesuré et la commande partagent : un réglage qui
sortirait des 64 bits (un `T3DD_PREP_TEMPS_T1_START_INDEX` trop grand, `T3DD_PREP_TEMPS_T1_RATES=1`
avec `past_64_bits`…) est refusé par la commande avant le verrou et le build, et les groupes
placés sont écrits dans les réglages (`t1.groups_placed`).

### T2

Cadences : `24000/1001`, `30000/1001`, `60000/1001`, `120` (la demande). Pour chacune, **tous les
indices d'une journée et la première image du jour suivant**, `k = 0` à `⌈86 400 × num / den⌉`
(de 2 071 530 indices à `24000/1001` à 10 368 001 à `120`). Pour chaque `k` :

- contrôle de l'arrondi, sans la formule : `instant × num ≤ k × 10⁹ × den < (instant + 1) × num`,
  en 128 bits ;
- écart à la partie entière de la fraction exacte (l'instant que le design définit), calculée par
  une autre voie : `k = q × num + r`, la fraction vaut
  `q × 10⁹ × den` plus `r × 10⁹ × den / num`, dont seul le second terme est arrondi ;
- images perdues ou doublées, par l'inverse du design : `index_at(instant(k)) = k` et
  `index_at(instant(k + 1) − 1) = k`. Les deux comptes sont publiés à part, puis le nombre
  d'indices où l'un des deux tombe faux ; les premiers cas (5 par défaut) sont écrits avec leurs
  valeurs.

Témoins, aux points 1 h et 24 h, pour chiffrer ce qu'on évite :

| Témoin | Calcul |
|--------|--------|
| `sum_of_periods_f64_seconds` | une somme de périodes en `f64`, en secondes (`t += den / num`), ce que fait une horloge de jeu qui ajoute son pas |
| `sum_of_periods_rounded_ns` | une somme de périodes arrondies à la nanoseconde la plus proche, en entiers |
| `product_f64_seconds` | le produit `k / cadence` en `f64`, en secondes |
| `played_against` | la cadence `30` jouée contre `30000/1001` : le calcul de l'étude, environ 108 images par heure ; images d'écart au même instant, et écart en ns de la même image sous les deux cadences |

La dérive d'un témoin est mesurée à l'indice de l'image du point (`⌊T × num / den⌋`) contre
l'instant exact de cet indice, pris en entiers (partie entière et reste). L'écart est ensuite lu
en `f64` : à 24 h (8,6 × 10¹³ ns), un `f64` le lit à environ 0,016 ns près.

### T3

Formats : `24000/1001`, `24`, `25`, `30000/1001`, `30000/1001:drop`, `30`, `50`, `60000/1001`,
`60000/1001:drop`, `60`. Un code compte la cadence arrondie (30 à `30000/1001`) ; les images
sautées ne sont admises qu'à `30000/1001` (numéros 0 et 1) et à `60000/1001` (numéros 0 à 3), au
début de chaque minute qui n'est pas un multiple de dix (la règle publique, SMPTE ST 12-1, que
le design reprend). `reference_timecode_of_frame` et `reference_frame_of_timecode`
(`timed/src/timecode.rs`) l'écrivent sous sa forme la plus courte. Au-delà de 24 h, le code rend
à part le nombre de jours, jamais un code qui reboucle. Un code a les tailles du design
(`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md` §3.13) : heures, minutes et secondes sur 8 bits, images sur 16, jours sur 32, soit
12 octets ; un format qui compte plus de 65 536 images par seconde (les numéros 0 à 65 535) est
refusé.

Par format, quatre familles de numéros d'image, chacune passée par image → code → image :

| Famille | Numéros |
|---------|---------|
| `in_a_row_from_0` | 10⁶ consécutifs depuis 0 |
| `drawn_over_a_day` | 10⁶ tirés au hasard sur une journée du code (SplitMix64, graine `20261119` mêlée au nom du format) |
| `around_each_change_of_minute` | 8 numéros de chaque côté de chacun des 1 439 changements de minute de la journée |
| `around_each_change_of_day` | 8 numéros de chaque côté des 2 premiers changements de jour |

Puis : chacun des codes d'une journée qui nomme un numéro sauté (2 592 à `30000/1001`, 5 184 à
`60000/1001`) doit être refusé comme tel ; les jours doivent sortir à part, contrôlés contre une
attente calculée à part, de la seule cadence arrondie et des numéros sautés (`days_apart`) : une
journée compte `86 400 × images par seconde − sautés × 24 × 54` images ; sa dernière image est
`23:59:59` et la dernière image d'une seconde ; la première image du jour `d` (pour `d` = 1 à
`T3DD_PREP_TEMPS_T3_DAYS`) est `d` jours et `00:00:00:00` ; et les valeurs publiques ci-dessous
doivent se retrouver dans les deux sens.

Temps : la conversion image → code sur les 10⁶ numéros tirés, et code → image sur leurs codes,
préparés hors de la mesure ; 21 échantillons après 2 tours d'échauffement, les deux sens dans un
ordre tiré à chaque tour.

### Valeurs publiques (T3)

Treize valeurs, vérifiées dans les deux sens sur les formats qui tournent
(`timed/src/timecode.rs`, `PUBLISHED`) :

| Format | Image | Code |
|--------|------:|------|
| `30000/1001`, images sautées | 0 | `00:00:00;00` |
| idem | 1 799 | `00:00:59;29` |
| idem | 1 800 | `00:01:00;02` (`;00` et `;01` sautés) |
| idem | 17 981 | `00:09:59;29` |
| idem | 17 982 | `00:10:00;00` (minute multiple de dix : rien de sauté) |
| idem | 107 892 | `01:00:00;00` |
| idem | 2 589 407 | `23:59:59;29` |
| idem | 2 589 408 | un jour, puis `00:00:00;00` : la règle publique et le choix du design de compter les jours à part (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md` §3.13) ; le code de SMPTE, lui, revient à `00:00:00;00` |
| `60000/1001`, images sautées | 3 599 | `00:00:59;59` |
| idem | 3 600 | `00:01:00;04` |
| idem | 215 784 | `01:00:00;00` |
| `30000/1001`, sans images sautées | 108 000 | `01:00:00:00` |
| `24000/1001`, sans images sautées | 86 400 | `01:00:00:00` |

Sources : la règle des images sautées de SMPTE ST 12-1 ; les comptes publiés pour elle,
17 982 images par dix minutes et 107 892 par heure à 29,97 images par seconde (18 numéros
sautés par dix minutes, 108 par heure), le double à 59,94 ; sans images sautées, un code compte
la cadence arrondie, si bien que `01:00:00:00` y dure 3 603,6 s réelles. L'article « SMPTE
timecode » de Wikipédia, section « Drop-frame timecode », décrit la règle et ses comptes. **Ces sources n'ont pas été
rouvertes sur le web à l'écriture du banc** : l'agent qui l'a écrit n'y avait pas accès. Les
valeurs se déduisent de la règle et de ces comptes ; la relecture les recoupe.

## Protocole

- **Build** : le programme mesuré (`timed/`) est construit une fois, pour l'hôte lu, au niveau de
  CPU de la machine lu sur elle (`bench_runner::machine_cpu` : le nom de `native` et l'écart de
  ses extensions), avec le profil `release` du moteur redonné par `--config` (`opt-level = 3`,
  `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, sans assertions de débogage, sans
  contrôle de débordement), sans instrumentation (DEC-094) ; puis le banc vérifie ce que le
  programme dit avoir reçu (`--describe`) contre le niveau lu (`check_described`), et refuse un
  build avec assertions. Les variables qui changeraient le build derrière ce niveau et ce profil
  (`RUSTFLAGS`, `CARGO_PROFILE_*`…) sont refusées avant tout ; celles qui le situent sont
  écrites. La toolchain est celle du dépôt (1.100.0, DEC-118), lue et écrite dans le résultat.
  La ligne qui rejoue le build est écrite (`result.build`). Le journal du build va dans les
  sorties brutes (`build.log`) ; depuis le 2026-12-07, un build qui échoue arrête le banc en
  nommant ce fichier, au lieu de montrer la sortie de cargo.
- **Machine** : la partie « machine » commune (`bench/shared`) prend le verrou d'un seul banc à
  la fois, refuse si un compilateur tourne ou si l'arbre a des changements, fait une pause de
  60 s après le build, attend une machine calme (au plus 600 s), relève les conditions avant et
  après (charge, programmes les plus actifs, pression thermique, alimentation, mode d'énergie) ;
  le banc les relève aussi après chaque partie. `machine_at_rest` dit si la machine était au
  repos, et pourquoi pas.
- **Échauffement** (T1 et T3) : 2 tours, non gardés ; un tour appelle chaque forme du groupe une
  fois (T1, 10⁶ appels) ou fait les deux conversions une fois (T3). Leur durée est écrite
  (`warmup_ns`).
- **Répétitions** : 21 échantillons par forme et par groupe (T1), par sens et par format (T3) ;
  dans chaque tour, les formes (ou les deux sens) passent dans un ordre tiré à nouveau
  (SplitMix64, graine écrite), pour qu'une dérive de la machine pèse sur toutes. Statistique :
  la médiane du temps par appel, avec les quartiles et l'écart interquartile ; jamais le
  meilleur essai. Les échantillons sont écrits tels quels.
- **Bruit** : la règle commune de `bench/shared` (`noise_gap`, DEC-103), le pas de l'horloge
  donné. Un échantillon est un temps lu en pas de l'horloge : le pas d'un appel est le pas de
  l'horloge divisé par les appels de l'échantillon (`tick_ns_per_call`). Le pas de l'horloge est
  lu dans le programme mesuré (`clock_step_ns`, autant de changements que le dit le réglage
  commun `T3DD_BENCH_CLOCK_STEP_CHANGES` : `dev.bench.clock_step_changes`, 1 000 par défaut, de
  1 à 1 000 000, `bench/shared/README.md`). Un écart dans le bruit s'écrit « in the noise », sous
  l'horloge « below the clock's
  resolution » ; tout gain au-delà du bruit compte, sans seuil relatif (DEC-130).
- **Affichage** : sans objet (aucune image).

## Règle de décision, recopiée de la demande

Écrite avant la mesure (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/017-core-plan-de-tests-et-de-mesures.md` §12) ; lue par `src/rules.rs`, écrite dans `result.rules` :

1. La cadence rationnelle **reste** : c'est décidé (DEC-181), le banc ne la remet pas en cause.
2. Coût : à chaque cadence entière, `reference_rational` (avec `den = 1`) face à
   `reference_integer`, dans les familles `start` et `day_end`. S'il est plus lent **au-delà du
   bruit**, la voie `den = 1` garde la formule entière, sans changer l'interface (`core-L1` écrit
   la branche) ; le banc dit alors si `reference_rational_den1` est dans le bruit de
   `reference_integer` (sinon, la question revient à l'architecte avec les chiffres). Dans le
   bruit : une seule formule, en 128 bits. Le banc lit en deux passes : d'abord
   `reference_rational` face à `reference_integer` dans tous les cas ; puis, si un seul cas perd
   (la voie `den = 1` est alors gardée pour toutes les cadences entières),
   `reference_rational_den1` face à `reference_integer` dans **tous** les cas lus. Il écrit chaque
   cas, son verdict et son seuil de bruit, puis le verdict d'ensemble. Un groupe d'une cadence
   entière où l'une des trois formes manque n'est pas lu : il est nommé dans `cases_skipped`
   (cadence, famille, formes manquantes), et le verdict, alors partiel, le dit en tête
   (« partial, N cases skipped (<cadence> <famille>, …): … ») ; sans aucun cas lisible, « not
   measured ».
3. Dérive : la forme rationnelle doit donner **0** image perdue ou doublée et **0** ns d'écart à
   la partie entière de la fraction exacte (l'instant que le design définit) sur 24 h, aux quatre
   cadences. Code temporel : **0** aller-retour faux, tous
   les codes sautés refusés. Un seul écart est un défaut de la formule du design, revu par
   l'architecte avant la porte ; **rien ne se règle dans le banc pour qu'il passe**. Le banc écrit
   chaque écart par son nom (`gaps`) : les instants (formule avant), l'inverse du design
   (`index_at`), le code temporel (les allers-retours, les jours rendus à part, les codes sautés,
   les valeurs publiques manquées). L'inverse est nommé dès qu'une image est perdue ou doublée,
   avec ses deux comptes (« not measured » à la place d'un compte non trouvé) ; l'écart dit alors
   si les instants sont exacts (« the instants are exact ») ou non. Les instants sont en faute dès
   qu'un de leurs deux comptes connus dépasse 0. Le verdict nomme chaque formule en faute, dans cet ordre et séparées par des
   virgules : « a defect of the design's formula of the instants, the inverse (index_at), the
   timecode: back to the architect before the gate », avec seulement celles qui sont en faute
   (« … of the inverse (index_at): … » quand les instants sont exacts et le code temporel juste).
4. Publiés sans règle : le coût à `den = 1001`, celui des inverses et du code temporel, la dérive
   des témoins ; et la famille `past_64_bits`, que le banc ajoute.

## Réglages

Chaque réglage est une variable d'environnement, avec un défaut ; un réglage incompris arrête
tout avant le verrou et le build (sortie 2), y compris un réglage qui ferait sortir un groupe de
T1 des 64 bits ou un format sans image par seconde. Ceux de la partie « machine » sont dans
`bench/shared/README.md`.

Les réglages de couverture, quand ils diffèrent de leur défaut pour une partie lancée, ajoutent
leur nom court au nom du résultat, après les parties, pour qu'une mesure réduite ne prenne jamais
le nom publié, dans l'ordre où le banc les lit : `day` (`DAY_SECONDS`, si T1 ou T2 tourne),
`t1rates`, `t1families`, `t1start`, `t2checkpoints`, `t2against`, `t2rates`, `t3days`
(`T3_DAYS`), `t3window` (`T3_MINUTE_WINDOW`), `t3formats` ; le résultat les liste dans cet ordre
(`coverage_differing_from_default`). Une liste se compare à
son défaut sans tenir compte de l'ordre : les mêmes cadences dans un autre ordre gardent le nom.
Les tailles d'échantillon (`SAMPLES`, `WARMUP_ROUNDS`, `T1_CALLS`, `T3_VALUES`…) ne changent pas
le nom ; elles sont écrites dans les réglages.

| Variable | Défaut | Rôle |
|----------|--------|------|
| `T3DD_PREP_TEMPS_PARTS` | `T1,T2,T3` | parties à lancer, toujours dans cet ordre ; une partie seule écrit un autre fichier (`-t1`, `-t2t3`…), jamais le nom publié |
| `T3DD_PREP_TEMPS_SEED` | `20261119` | graine de l'ordre des formes et des numéros tirés |
| `T3DD_PREP_TEMPS_SAMPLES` | `21` | échantillons par forme (T1) et par sens (T3) ; au moins 10 hors essai (la demande) |
| `T3DD_PREP_TEMPS_WARMUP_ROUNDS` | `2` | tours d'échauffement, non gardés ; au moins 1, essai compris |
| `T3DD_PREP_TEMPS_DAY_SECONDS` | `86400` | la journée de la demande : fin de la famille `day_end` de T1, étendue de T2 ; mêmes bornes que les points de T2 quand T2 tourne |
| `T3DD_PREP_TEMPS_T1_RATES` | `60,120,1000,24000/1001,30000/1001,60000/1001` | cadences de T1 ; `num` ou `num/den`, réduites (`48/2` est `24`) ; un nombre décimal est refusé avec la fraction à écrire ; une période sous la nanoseconde est refusée |
| `T3DD_PREP_TEMPS_T1_FAMILIES` | `start,day_end,past_64_bits` | familles d'indices de T1 |
| `T3DD_PREP_TEMPS_T1_START_INDEX` | `0` | `k₀`, premier indice de la famille `start` ; refusé avant le build là où une forme de 64 bits déborderait ou un instant sortirait des 64 bits |
| `T3DD_PREP_TEMPS_T1_CALLS` | `1000000` | appels par échantillon ; au moins 10⁶ hors essai (la demande) |
| `T3DD_PREP_TEMPS_T2_RATES` | `24000/1001,30000/1001,60000/1001,120` | cadences de T2 |
| `T3DD_PREP_TEMPS_T2_CHECKPOINTS_SECONDS` | `3600,86400` | points où la dérive des témoins est lue, en secondes ; chacun au plus 9 223 372 036 s (la moitié de ce que 64 bits tiennent en nanosecondes), et au plus 2³⁶ images à chaque cadence : T2 les compte une par une |
| `T3DD_PREP_TEMPS_T2_PLAYED_AGAINST` | `30:30000/1001` | la cadence jouée contre une autre (`<cadence>:<cadence>`) |
| `T3DD_PREP_TEMPS_T2_EXAMPLES` | `5` | premiers cas d'image perdue ou doublée écrits, par cadence |
| `T3DD_PREP_TEMPS_T3_FORMATS` | `24000/1001,24,25,30000/1001,30000/1001:drop,30,50,60000/1001,60000/1001:drop,60` | formats de T3, écrits d'après la cadence réduite (`24` et `48/2` sont un seul format) ; `:drop` n'est admis qu'à `30000/1001` et `60000/1001` ; refusé sous une demi-image par seconde et au-delà de 65 536 |
| `T3DD_PREP_TEMPS_T3_VALUES` | `1000000` | numéros des familles « consécutifs » et « tirés » ; au moins 10⁶ hors essai (la demande) |
| `T3DD_PREP_TEMPS_T3_MINUTE_WINDOW` | `8` | numéros de chaque côté d'un changement de minute ou de jour : deux fois le plus de numéros qu'une minute saute (4) ; au plus les images d'une minute du format le plus rapide |
| `T3DD_PREP_TEMPS_T3_DAYS` | `2` | changements de jour traversés et contrôlés ; au plus 2³² − 1 ; deux fois les jours fois la fenêtre ne passent pas 2³⁶ |

Restent des constantes, qui ne sont pas des réglages : les comptes de la règle du code temporel
(60 secondes, 60 minutes, 24 heures, blocs de dix minutes) et les numéros sautés à chaque cadence
(`DROP_RULE` : 2 à `30000/1001`, 4 à `60000/1001`) ; les valeurs publiques ; `NANOS_PER_SECOND`
(10⁹, une conversion d'unité, écrite une fois dans `bench/shared/`) ;
`LARGEST_NOMINAL` (65 536 images par seconde : le champ des images d'un code a 16 bits et tient
les numéros 0 à 65 535) et `LARGEST_DAYS` (2³² − 1 jours : les jours que rend la conversion sont
un entier de 32 bits) : deux tailles de l'esquisse de l'interface de `t3dd_base` dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
(`Timecode`, ses images en `u16`, et les jours en `u32` que rend `Timecode::from_index`), pas des
choix du banc ; les fractions des cadences
décimales que donne le refus d'un nombre décimal (`DECIMAL_HINTS` : les cadences de la
télévision et du film, des faits ; un nombre décimal y est rapproché par sa valeur, arrondie au
nombre de chiffres tapés, et un décimal entier comme `24.0` reçoit l'entier) ; les constantes
de SplitMix64 (le générateur des tirages et des ordres, commun aux bancs,
`bench/shared/src/split_mix.rs` : le banc ne les tient pas) et de FNV-1a (l'empreinte qui mêle le nom
d'un format ou d'un groupe à la graine), qui définissent ces algorithmes publics : les changer
changerait l'algorithme, pas un réglage ; `STREAM_MIX` (`timed/src/stats.rs`), le multiplicateur
impair de l'étiquette d'une suite avant son ou exclusif avec la graine, qui sépare les suites
d'une même graine (toute valeur impaire conviendrait ; la changer changerait les tirages, pas un
réglage). La graine, elle, est un réglage
(`T3DD_PREP_TEMPS_SEED`), comme le nombre de changements de l'horloge lus pour son pas : le
réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES` (`dev.bench.clock_step_changes`, 1 000 par défaut,
de 1 à 1 000 000, `bench/shared/README.md`).

## Mesurer tout de suite sur une machine chargée (DEC-103)

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --locked --manifest-path bench/prep-temps-rationnel/Cargo.toml --target-dir target/bench/prep-temps-rationnel --
```

Le résultat dit alors `"machine_at_rest": false` et pourquoi ; la fiche des chiffres l'écrit
(« machine pas au repos », de combien). C'est l'agent qui conduit le chantier qui en décide.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `ns_per_call` (T1) | ns | temps d'un échantillon ÷ appels de l'échantillon ; médiane, quartiles, écart interquartile, plus bas, plus haut, et les échantillons ; sans échantillon, chacun `null` (non mesuré), seul `count` à 0 |
| `tick_ns_per_call` (T1) | ns | pas de l'horloge ÷ appels d'un échantillon : la résolution d'un temps par appel |
| `instants_not_the_floor` (T2) | nombre | indices dont l'instant échoue au contrôle de l'arrondi |
| `largest_gap_to_the_floor_of_the_fraction_ns` (T2) | ns | plus grand écart entre l'instant et la partie entière de la fraction exacte, calculée par l'autre voie |
| `index_at_instant_k_not_k`, `index_at_instant_k_plus_1_less_1_ns_not_k`, `images_lost_or_doubled` (T2) | nombre | indices où `index_at(instant(k)) ≠ k`, où `index_at(instant(k + 1) − 1) ≠ k`, où l'un des deux |
| `drift_ns`, `drift_images` (T2, témoins) | ns, images | instant du témoin moins instant exact, au point ; divisé par la période exacte |
| `images_apart`, `same_image_apart_ns` (T2) | images, ns | la cadence jouée moins l'autre, au même instant ; l'instant d'une même image sous la cadence jouée moins sous l'autre |
| `round_trips_wrong` (T3) | nombre | numéros dont l'aller-retour ne rend pas le numéro |
| `days_apart` (T3) | nombre, oui ou non | images d'une journée attendues et retrouvées ; dernière image d'une journée juste ; premières images d'un jour vérifiées, et fausses |
| `skipped_codes` (T3) | nombre | codes d'une journée qui nomment un numéro sauté, et ceux refusés comme tels |
| `published_values` (T3) | oui ou non | chaque valeur publique retrouvée dans les deux sens |
| `ns_per_conversion` (T3) | ns | temps d'un passage sur les numéros tirés ÷ leur nombre, par sens ; médiane, quartiles, écart interquartile ; d'une série vide, chacun `null` (non mesuré) |

## Comparaison avec l'app de référence

Sans objet : banc préparatoire, aucune scène.

## Format du résultat

Un seul JSON, écrit par la partie « machine » commune (machine, OS, commit, commande, date,
réglages, conditions avant et après, `machine_at_rest`), dont `result` porte :

- `toolchain`, `resolved_versions` (versions et licences de `serde_json` et `serde_core`),
  `cpu_level` (le niveau lu, son écart, et si le contrôle du build le distingue du niveau par
  défaut), `build` (la ligne qui rejoue le build), `compiled` (ce que le programme dit avoir
  reçu, par `bench_runner::build_description` : depuis le 2026-12-05, sa stratégie de panique
  aussi) ;
- `noise_rule` : le texte commun de la règle du bruit, avec le pas, suivi du pas par appel ;
- `rules` : les quatre points de la règle, lus ; la règle 2 écrit ses cas (`cases`) et ceux
  qu'elle n'a pas pu lire (`cases_skipped`, qui rendent son verdict partiel) ; la règle 3 ses
  écarts (`gaps`) et les valeurs qu'elle n'a pas trouvées (`not_found`, qui rendent leur point
  « not measured ») ;
- `designed_not_measured_here` : les machines que la demande nomme et que ce lancement ne mesure
  pas, chacune « blocked here » avec la raison (DEC-142, DEC-148) ;
- `t1`, `t2`, `t3` : pour chaque partie lancée, son résultat et les conditions de la machine
  relevées juste après. Aucune liste d'instants n'est gardée (la demande) ; seuls les premiers
  cas d'une image perdue ou doublée, en nombre réglé.

## Seuils

Aucun seuil de temps. Les seuils de la règle 3 sont des zéros (images perdues ou doublées, écart
à la partie entière de la fraction exacte, allers-retours faux) et « tous » (codes sautés
refusés). Une valeur que la règle cherche et ne trouve pas rend son point « not measured »,
jamais « held » (règle 6 de `docs/regles/05-criteres-chiffres.md`) ; le résultat la nomme
(`not_found`).

## Conçu, non mesurable ici

Le banc ne contient aucun chemin propre à macOS dans ce qu'il mesure ; seule la partie
« machine » commune lit ses conditions par des outils du système (voir `bench/shared`). Il se
lance tel quel sur une autre machine, qui seule en donne les chiffres. Ce lancement-ci écrit,
dans `designed_not_measured_here`, ce qu'il ne mesure pas :

- **x86-64** : la division de 128 bits y passe aussi par une fonction de la bibliothèque du
  compilateur, d'un autre coût ; le même banc, lancé sur une machine x86-64, le mesure.
- **les cœurs plus lents d'un téléphone** (Android, iOS) : le programme mesuré, construit pour le
  téléphone et lancé dessus.
- **wasm32, l'export web (P8b)** : ce banc ne construit aucune cible web ; le coût s'y mesurera
  avec l'export.

L'exactitude, elle, ne dépend d'aucune machine : T2 et T3 sont des calculs en entiers, les mêmes
partout ; elle sera aussi tenue par les tests de `core-L1` sur la CI des trois systèmes
(`rate_instants_exact_over_a_day`, `timecode_drop_frame_roundtrip`).

## Durée

Estimée sur l'essai à blanc (voir plus bas), pas mesurée : ce ne sont pas des chiffres du banc.
Aux réglages par défaut, T1 fait 114 séries (6 groupes de 8 formes aux cadences entières, 6 de 6
formes à `den = 1001`, 3 de 4 formes et 3 de 6 au-delà de 64 bits), chacune 23 tours de 10⁶
appels de 0,5 à 3,5 ns : environ 4,5 s, plus le contrôle d'accord des formes. T2 parcourt environ 2 × 10⁷
indices : moins d'une seconde. T3 fait, par format, deux fois 10⁶ allers-retours puis
2 × 23 passages de 10⁶ conversions : environ 1,5 s pour les dix formats. Soit **environ 7 s de
mesure**, plus le build du programme mesuré (quelques secondes, plus à froid), la pause de 60 s
et l'attente d'une machine calme (au plus 600 s par défaut) : environ 1 min 15 s sur une machine
calme, au plus environ 11 min 15 s.

## Pièges connus

- **Le placement du thread.** Le banc ne pose aucune classe de qualité de service : le système
  place le thread, en général sur un cœur de performance quand la machine est calme. Un passage
  sur un cœur d'efficacité ralentirait toutes les formes d'un même tour ensemble (elles y passent
  l'une après l'autre), pas l'une contre l'autre ; il élargirait les écarts interquartiles.
- **Un temps par appel de l'ordre de la nanoseconde.** Les boucles seules (`loop_alone`,
  `loop_alone_inverse`) sont publiées pour situer ce qui revient à la formule, chacune pour les
  formes de son sens. Les formes s'exécutent sans dépendance d'un
  appel au suivant (chaque indice passe par `black_box`) : c'est un débit, pas une latence, comme
  un conducteur qui calcule un instant par pas.
- **Le chemin court de la division de 128 bits.** Il dépend des valeurs (dividende sous 2⁶⁴) :
  la famille `past_64_bits` le montre ; la journée de la demande ne le quitte jamais.
- **La fréquence du processeur** monte pendant l'échauffement ; deux tours de 10⁶ appels par
  forme la précèdent. L'ordre tiré à chaque tour répartit ce qui reste.
- **Une machine pas au repos** élargit les écarts interquartiles et peut rendre un écart
  « in the noise » ; le résultat le dit (`machine_at_rest`, charge avant et après chaque partie).

## Essai à blanc

Le 2026-11-19, un essai à blanc (`--trial`) avec des réglages minimes
(`T3DD_PREP_TEMPS_T1_CALLS=1000`, `T3DD_PREP_TEMPS_SAMPLES=3`,
`T3DD_PREP_TEMPS_WARMUP_ROUNDS=1`, `T3DD_PREP_TEMPS_T3_VALUES=1000`, T2 aux défauts) a tourné de
bout en bout : build au niveau de la machine, contrôle du build, trois parties, règle lue,
résultat écrit hors du dépôt puis effacé. Le même jour, après le premier tour de relecture
complète, deux essais aux mêmes réglages, l'un avant ses corrections et l'autre après, ont rendu
les mêmes comptes de T2 et de T3 ; seuls changent ce que les corrections changent exprès : les
formes de T1 (`loop_alone_inverse`, la branche `den = 1` au-delà de 64 bits à `den = 1001`) et le
contrôle des jours de T3 (`days_apart`). Ces essais prouvent que le banc tourne ; **ce ne sont pas
des mesures**, et aucun de leurs chiffres n'est publié.
