# Banc — ordonnanceur

Banc du moteur, pas un banc préparatoire : il mesure le code de `crates/t3dd_tasks`. Il a six
parties ; une commande en joue une, nommée par `T3DD_ORDONNANCEUR_PART` (voir « Les parties ») :
« tir » (`fire`, le défaut), « nœuds liés » (`bound`), « grain fin » (`grain`), « vol en
rafale » (`steal`), « poser puis reprendre » (`retake`) et « fin d'une tâche » (`task-end`). Le
cadre (les deux bâtis, le
protocole, la règle du bruit, le contrôle « A contre A ») est le même pour toutes ; ce qui suit
jusqu'à « Les parties » est d'abord écrit pour « tir », la première.

## Partie « tir »

Elle naît du
lot `ordonnanceur-banc-tir` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`), qui avance une partie
d'`ordonnanceur-L6` par la décision du mainteneur du 2026-12-02, « Mesurer d'abord » — « On
écrit d'abord une mesure d'un tir de minuteur, et on décide sur le chiffre. » Ce qu'il mesure et
la règle qui décide sont arrêtés par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive), **point 30**
(qui précise le point 19 et reprend le cadre du point 10 (2)) ; la fiche n'y ajoute rien.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `docs/regles/05-criteres-chiffres.md` ; « tir » : la promesse du point 19 (« les mêmes instructions au retour » d'un tir de minuteur), lue « pas plus lent, mesuré » par la règle du point 30 (e), et la fusion de `tasks-fin-sans-blocage` qui en dépend ; les autres parties : « mesurer d'abord » des points 5 et 6 de l'ancien texte `040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology` (archive) et des constats C1 et C3 (l'ancien texte `043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs` (archive) point 3) ; « fin d'une tâche » : le saut de plus au retour de `run_pooled`, fusionné avant sa mesure par la décision du mainteneur, mesuré avant la porte de P1 (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 34) ; voir « Les parties » |
| **Chantier d'introduction** | P1 (avant la porte, par la décision « Mesurer d'abord ») ; `ordonnanceur-L6` le reprend et le garde ; les quatre parties neuves, P1, par l'ancien texte `043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs` (archive) point 3 (d) ; « fin d'une tâche », P1, avant la porte, par l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 34 (lot `ordonnanceur-banc-reprise`) |
| **Commande** | depuis la racine du dépôt, arbre propre : `T3DD_ORDONNANCEUR_PART=<partie> T3DD_ORDONNANCEUR_HEAD=<révision> cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --`, le résultat écrit cette commande sans les variables, et les variables à part (`bench_settings`) (voir « Jouer la mesure » et, pour chaque partie neuve, « Jouer la série ») |
| **Sortie** | par partie, avec ses réglages par défaut : `bench/resultats/P1/ordonnanceur-tir.json`, `…-lies.json`, `…-grain.json`, `…-vol.json`, `…-reprise-poseurs.json`, `…-reprise.json` (« fin d'une tâche ») ; une variante prend un autre nom (voir « Réglages ») ; les sorties de chaque lancement dans `bench/resultats/brut/ordonnanceur/<date>/launch-<rang>-<bâti>.json`, ignoré par git |
| **Durée** | voir « Durée » |

**Seule « tir » a un résultat publié** : `bench/resultats/P1/ordonnanceur-tir.json` (le
2026-12-06, commit du banc `7cb6bff4c`). Il garde les noms de clés de ce jour-là,
`fires_per_lot` et `clock_resolution_per_fire_ns`, sans `resolution_ns` par chemin : ce sont
`units_per_lot` et `resolution_per_unit_ns` d'aujourd'hui, et sa résolution est le pas de
l'horloge. Il n'est pas réécrit : les nouveaux noms n'y entrent qu'à la prochaine série de
« tir », qui le remplacera. Les cinq autres parties n'ont aucun résultat publié : chacune est
écrite et a passé une seule passe courte d'essai (`--trial`, trois lots, un lancement de chaque
bâti), qui prouve qu'elle tourne et ne mesure rien ; leur mesure se joue comme le dit leur
section, après la relecture complète du banc (DEC-078) et sa conformité. Leurs chiffres ne vaudront que pour la machine de mesure de ce
jour-là : elle n'est pas une machine de référence (DEC-148), et un chiffre d'une plateforme ne
vaut pas pour une autre.

## La question que le banc tranche

Le code d'un tir de minuteur de la tête d'un lot est-il plus lent que celui de sa référence,
au-delà du bruit, au p50 ou au p99, sur l'un des trois chemins que la lecture du code machine
a comptés ? Pour `tasks-fin-sans-blocage`, la lecture (aarch64, `game-release`) a compté par
tir 81, 66 et 92 instructions contre 82, 67 et 101 pour la base — comptées, pas mesurées ;
le compte rendu de cette lecture (2026-12-01) n'est pas dans le dépôt.
Le banc mesure ; la règle (point 30 (e)) décide.

## Ce que le banc mesure

**La ronde de la table des minuteurs** (`fire`, ses tirs `fire_case`, la fin de ronde), sur le
retour : aucun minuteur ne panique. Elle est jouée par `pump` sur un fil attaché de rôle
`Participant` d'un ordonnanceur **sans worker** (`task.frame_workers` et
`task.service_workers` à 0, sonde éteinte) : ce fil garde le temps, et un appel de `pump` y
joue une ronde au plus (l'échéance du gardien, puis une recherche qui ne trouve rien). Chaque
ronde tire **K** minuteurs dus ; la table a K cases (`task.max_timers` posé à K). Chaque
minuteur joue une fonction qui n'ajoute qu'un au compte des tirs du banc (une addition
atomique relâchée, la même dans les deux bâtis).

**Trois chemins, mesurés et jugés chacun à part** :

| Chemin | Nom dans le résultat | Minuteurs | Instructions par tir lues (base, lot) |
|--------|----------------------|-----------|----------------------------------------|
| périodique, tolérance donnée | `periodic-given` | période `T3DD_ORDONNANCEUR_FIRE_PERIOD_NS`, tolérance `T3DD_ORDONNANCEUR_FIRE_TOLERANCE_NS` | 82, 81 |
| à un coup | `one-shot` | une seule échéance, sans tolérance donnée (la table en dérive 0 : l'échéance est déjà passée) | 67, 66 |
| périodique, tolérance calculée | `periodic-derived` | période `T3DD_ORDONNANCEUR_FIRE_PERIOD_NS`, sans tolérance : la table prend `task.timer.tolerance_fraction` (défaut 1/8) de la période | 101, 92 |

Un minuteur périodique est armé une fois, dû tout de suite, et se retrouve dû à la ronde
suivante dès que l'horloge a avancé d'un pas : sa période par défaut est 1 ns. Les minuteurs
à un coup sont armés avant chaque lot, dus tout de suite, **hors du temps chronométré** : le
temps d'armer n'est jamais mesuré.

**Le grain** (point 30 (b)). Un lot est **R** rondes jouées d'affilée (R appels de `pump` ; R
vaut 1 pour « à un coup », un tel minuteur ne tirant qu'une fois), chronométré d'un bloc :
une lecture de l'horloge (`Instant`) avant, une après, rien entre elles que les appels. Sa
valeur est le temps du lot divisé par **N = R × K** tirs. Ce que coûtent l'appel de `pump` (et
le refus que la tête y ajoute, par appel), la recherche vide, le repos de fin de `pump` et la
fin de ronde se divise ainsi par K ; le parcours des cases et le tri des échéances, les mêmes
dans les deux bâtis, laissent jusqu'à log K par tir. Les tirs sont comptés **par les minuteurs
eux-mêmes**, jamais par `PumpReport::ran`, et **un lot qui ne les a pas tous joués est
refusé** : le chemin s'arrête sur lui, et la règle dit « ne tranche pas ».

**Ce que le banc ne mesure pas** : un minuteur qui panique (le chemin froid, hors du retour) ;
le réveil d'un worker endormi par une échéance (aucun worker ici) ; armer, désarmer, changer
une période ; plusieurs fils ; « poser puis reprendre » une tâche de la réserve (la partie
`retake`, voir « Les parties »).

## Scène ou charge

Aucune scène : la charge est la ronde ci-dessus, entièrement fixée par les réglages (voir
« Réglages ») ; rien n'y est tiré au hasard, aucune graine. Aux défauts, pour chaque lancement
du programme mesuré :

| | Valeur aux défauts |
|---|---|
| ordonnanceur | un par chemin, neuf, arrêté après lui ; aucun worker de frame ni de service, sonde éteinte, table de K cases ; le seul fil est le fil principal du programme, attaché en rôle `Participant` (voir « Réglages », les réglages du moteur) |
| minuteurs | K = 1 024, tous dus à chaque ronde ; chacun joue la tâche `bench.ordonnanceur.count_fire`, une addition atomique relâchée |
| chemins | les trois, dans l'ordre `periodic-given`, `one-shot`, `periodic-derived` |
| période, tolérance donnée | 1 ns, 0 ns |
| lot | R = 16 rondes (N = 16 384 tirs) sur un chemin périodique ; une ronde (N = 1 024) sur `one-shot` |
| lots par chemin | 50 d'échauffement, écartés, puis 500 gardés |
| lancements | 10 de chaque bâti, en alternance (20 en tout), chacun un processus neuf |
| durée d'un lancement | de l'ordre d'une à deux secondes (voir « Durée ») |

Tout cela se reconstruit à l'identique par la commande et ses réglages, écrits dans le résultat
(`bench_settings`, `scheduler_config` ; les `params` de chaque lancement sont dans ses sorties brutes).

## Le cadre commun des deux bâtis

Le même programme mesuré (`timed/`), écrit une fois, **bâti deux fois, où seule la crate
`t3dd_tasks` change** (point 10 (2), point 30 (c)). Ce cadre, la lecture des lancements, le
contrôle « A contre A » et ses conditions, et les issues sont écrits une fois dans `bench/shared`
(`bench_runner::pair`, `bench/shared/src/pair/`), que `bench/gpu-plan` emploie aussi pour la crate
`t3dd_gpu` ; ce banc n'y donne que ses données — sa crate, son programme mesuré, son profil épinglé
et la stratégie de panique qu'il exige (`src/copies.rs`) — puis ses parties et leurs
réglages, ses mots de décision, ses contrastes et les réglages de l'ordonnanceur de chaque
bâti (`src/rules.rs`) :

1. Le commit du banc est lu (`HEAD` de l'arbre qui lance la commande ; l'arbre doit être propre
   pour une mesure) avec les réglages, puis relu sous le verrou de la machine, avant les
   copies : s'il a changé entre-temps (un commit dans l'arbre mesuré), le banc s'arrête
   (sortie 1). Le commit des copies est ainsi celui que l'enveloppe écrit, et celui sur lequel
   un contrôle est jugé.
2. Dans le dossier de travail (`T3DD_ORDONNANCEUR_WORK`, hors du dépôt), un dossier de
   lancement marqué ; deux copies y sont faites par `git archive` du commit du banc lu par
   `tar` : rien n'est écrit dans le dépôt, pas même son index.
3. Dans chaque copie, `crates/t3dd_tasks` est retiré puis remis tel qu'au commit de son bâti :
   celui de la tête (`T3DD_ORDONNANCEUR_HEAD`) dans l'une, celui de la référence dans l'autre.
   Toutes les autres crates, le programme mesuré et son `Cargo.lock`, le manifeste du
   workspace, `.cargo/config.toml` et `rust-toolchain.toml` sont ceux du commit du banc, les
   mêmes dans les deux copies.
4. **La référence** est, par défaut, la base commune de la tête et de `develop`
   (`git merge-base`) : le dernier commit de `develop` que la tête a repris. Elle se donne aussi
   par `T3DD_ORDONNANCEUR_REFERENCE`.
5. **Le seul écart d'interface** entre les deux crates, le retour de `pump` (`PumpReport` à la
   référence, `Result<PumpReport, TaskError>` à la tête, point 24), se comble par **un petit
   trait privé du banc, `PumpOutcome`** (`timed/src/pump.rs`), implémenté pour les deux formes :
   la même source compile telle quelle contre l'une et l'autre crate, chaque bâti n'employant
   que l'implémentation de sa forme ; une erreur est rendue à l'appelant, qui la refuse, jamais
   avalée. Aucune option Cargo ne choisit un corps.
6. Les deux bâtis : même profil `game-release` (celui qui déroule, DEC-204 : c'est là que
   vivent les pavés de nettoyage dont parle le point 19), redonné par `--config` pour qu'aucun
   fichier de configuration ne le change ; même niveau de CPU, celui de la machine lu sur elle
   (`bench_runner::machine_cpu`, `apple-m2` sur la machine du moment, ajouté après le plancher
   de `.cargo/config.toml`) ; même commande ; `--locked`. Chaque programme bâti dit pour quoi il
   a été compilé (`--describe`) : l'architecture et les extensions du niveau (le contrôle commun
   de `bench/shared`), aucune assertion de débogage, et une stratégie de panique `unwind` ; un
   bâti qui n'est pas celui demandé arrête le banc.
7. Les deux bâtis sont lancés **en alternance**, dans la même séance : la référence puis la
   tête, puis la tête puis la référence, et ainsi de suite (l'ordre de chaque paire inversé
   d'une paire à l'autre, pour qu'une lente dérive de la machine ne favorise aucun des deux).
8. Les copies et leurs dossiers de build s'effacent avec le dossier de lancement, quelle que
   soit la fin du lancement (`RunFolder` de `bench/shared`) ; un dossier de lancement laissé par
   un lancement interrompu est effacé au lancement suivant (DEC-131).

Le banc ne dépend que de `t3dd_tasks`, des crates qu'elle tire elle-même (`t3dd_base`,
`t3dd_topology`), de `bench/timed-tasks` (ce que les programmes mesurés partagent de
l'ordonnanceur ; c'est lui qui lit la topologie, avec `t3dd_alloc` pour la ligne et la page),
de `bench/shared` (par son seul côté commun, `default-features = false`) et de `serde_json` :
jamais d'une crate qui emploie l'interface neuve de la tête (`t3dd_engine`).

**Depuis que le programme mesuré prend `bench/shared` par son seul côté commun**
(`default-features = false`, 2026-12-08), son `serde_json` n'a plus l'option `preserve_order` :
les objets qu'il imprime sortent en ordre alphabétique de leurs clés, et plus dans l'ordre où il
les écrit. La commande lit les champs par leur nom : aucun verdict ne change. Un résultat d'avant
ce changement et un d'après ne se comparent pas texte à texte ; les résultats d'avant restent
comparables entre eux seulement.

**Si la tête change ensuite `src/timer.rs` ou ce que la ronde joue, la mesure se rejoue.** Le
résultat écrit l'arbre de `crates/t3dd_tasks` de chaque bâti (`t3dd_tasks_tree`), qui le dit.

## Protocole

- **Build** : profil `game-release` (celui de `release` du moteur, T-BUILD-1, qui déroule) ;
  niveau de CPU de la machine ; commit du banc et commits des deux bâtis écrits dans le
  résultat ; sans instrumentation (règle de mesure 8, DEC-094 : aucune option du profileur).
- **Machine** (point 30 (d)) : la machine de mesure **au calme** ; **`uptime` lu d'abord** ;
  secteur, mode d'énergie le plus performant, applications fermées ; **un seul banc à la fois,
  aucun agent qui compile** ; **aucun commit dans l'arbre mesuré** pendant la mesure (DEC-124 :
  `bench/shared` range le résultat en échec si le commit change). La partie « machine » de
  `bench/shared` attend une machine calme et relève les conditions avant et après le lancement ;
  le banc relève en plus les conditions **avant et après chaque lancement** du programme mesuré
  et juge chacun « au repos » par les mêmes limites (`T3DD_BENCH_LOAD_LIMIT_PERCENT`,
  `T3DD_BENCH_THERMAL_PRESSURE_LIMIT`), aucun compilateur ni autre banc n'y tournant. **Un
  lancement pas au repos ne tranche rien** : l'issue est 3, et la mesure se rejoue.
- **Échauffement** : `T3DD_ORDONNANCEUR_WARMUP_LOTS` lots (50 par défaut) joués puis écartés,
  pour chaque chemin de chaque lancement ; ils sont comptés et refusés comme les autres.
- **Répétitions** : `T3DD_ORDONNANCEUR_EXECUTIONS` lancements de chaque bâti (10 par défaut),
  chacun de `T3DD_ORDONNANCEUR_LOTS` lots gardés (500 par défaut) par chemin. Chaque chemin
  part d'un ordonnanceur neuf, arrêté après lui.
- **Statistique** (point 30 (e), retouché le 2026-12-03) : pour chaque bâti et chaque chemin,
  **l'écart interquartile est toujours celui de la grandeur comparée**. **Au p50** : la médiane
  des valeurs de tous ses lots gardés, sur tous ses lancements, et l'écart interquartile de ces
  valeurs. **Au p99** : le p99 **de chaque lancement**, tiré de ses seuls lots gardés, puis **la
  médiane de ces p99 et leur écart interquartile** : le bruit de la queue est tiré de la queue
  elle-même, d'un lancement à l'autre, dans la même séance et en alternance. Comparer le p99 de
  tous les lots avec l'écart interquartile de tous les lots jugeait la queue avec la dispersion
  du milieu : une interruption du système de quelques microsecondes allonge un lot d'environ
  0,5 ms d'environ 1 %, bien plus que cet écart, et deux bâtis identiques pouvaient lire « plus
  lent » au p99. Quantiles interpolés entre les deux rangs voisins (`bench_runner::quantile`).
  Le résultat donne aussi le résumé de chaque lancement, et le minimum et le maximum.
- **Ce qu'il faut pour qu'un p99 se lise** : au moins un lot au-delà du p99 de chaque
  lancement, donc **au moins 100 lots gardés** par lancement ; **au moins 4 lancements** de
  chaque bâti, pour que les quartiles des p99 tombent entre des valeurs distinctes. En dessous,
  le banc refuse les réglages au départ (sortie 2), en une fois et par la vraie borne (0 lot
  est refusé « at least 100 in a measure », jamais d'abord « at least 1 ») ; un essai ne refuse
  que moins d'un lot ou d'un lancement.
- **Comparer les deux bâtis** : la règle commune du bruit (règle de mesure 9, DEC-103 :
  `noise_gap` de `bench/shared/src/noise.rs`, deux fois le plus grand des deux écarts
  interquartiles), **avec pour pas la résolution du chemin divisée par N** : la résolution
  (`resolution_ns`) est ce que le programme mesuré écrit pour chaque chemin, la plus fine lecture
  du temps d'un lot — le pas de l'horloge (`clock_step_ns` de `bench/shared`, lu une fois par
  lancement, hors des lots), ou plus pour un chemin lu par balayages (« vol en rafale »). La
  valeur d'un lot est une seule telle lecture, divisée par N, si bien que le cas « sous la
  résolution » ne s'y lit qu'à cette échelle. La résolution prise est **la plus grande** de celles
  que les lancements ont écrites pour le chemin : la plus prudente ; un chemin sans elle ne se lit
  pas (« the resolution … was not read »). Aucun seuil relatif (DEC-130).
- **Affichage** : sans objet (aucune fenêtre).

## La règle qui décide (point 30 (e)), écrite avant la mesure

Chemin par chemin, au p50 et au p99, la tête d'abord, la référence ensuite :

| Issue | Quand | Ce qui suit (le design) |
|-------|-------|--------------------------|
| **3 — le banc ne tranche pas** | un lancement pas au repos, un lot refusé, un chemin sans valeur d'un côté, la résolution d'un chemin non écrite (`resolution_ns`) ; puis la même crate des deux côtés (le contrôle « A contre A », qui ne compare rien) ; puis une mesure sans contrôle passé ; ou, sans perte ailleurs, un écart « sous la résolution de l'horloge » | la mesure se rejoue, N relevé si c'est l'horloge (K si une ronde est plus courte qu'un pas) ; aucune lecture par défaut ; s'il ne tranche toujours pas après une reprise, la question va au mainteneur, et le lot ne fusionne pas d'ici là |
| **2 — plus lent au-delà du bruit** | sur un chemin au moins, au p50 ou au p99, la tête plus lente que la référence au-delà du bruit | une perte (DEC-080) ; le lot ne fusionne pas ; l'auteur restructure `fire`, `fire_case` et leurs gardes, relit le code machine, et le banc se rejoue ; une perte qui reste va au mainteneur |
| **1 — pas plus lent** | aucun des trois chemins plus lent au-delà du bruit, ni au p50 ni au p99 (dans le bruit, ou plus rapide) | le code reste ; « les mêmes instructions au retour » du point 19 se lit « pas plus lent, mesuré » ; le lot peut fusionner sur ce point (x86-64 : point 31 (iii)) |

L'issue 3 pour un lancement pas au repos ou un lot refusé passe avant tout : même une perte n'y
est pas lue. Le contrôle et la mesure sans contrôle passé se jugent ensuite, **avant les issues
2 et 1**.

**Le contrôle « A contre A »** (point 30 (e)). Dans la même séance et **juste avant la
mesure**, un lancement dont la référence est la tête elle-même
(`T3DD_ORDONNANCEUR_REFERENCE` = la tête), aux mêmes réglages. Il ne compare rien (issue 3 par
construction), mais écrit pour chaque chemin, au p50 et au p99, sa lecture par la règle
ci-dessus. **Il passe** quand aucun chemin n'y lit un écart au-delà du bruit, ni « plus lent »
ni « plus rapide » (`decision.control.passed`, sinon `decision.control.failed_on` nomme les
chemins ; un écart « sous la résolution de l'horloge » n'est pas un écart lu, il est écrit à
part dans `decision.control.below_the_clock_on`). **S'il ne passe pas**, la règle ne tient pas
sur cette machine ce jour-là : la mesure ne se joue pas, la séance est une issue 3 (machine à
reprendre au calme, ou N relevé), et le compte rendu donne les lectures du contrôle. Son
résultat prend la partie `control` dans son nom (`ordonnanceur-tir-control.json` aux défauts) :
jamais le nom publié, que prend la mesure.

**La mesure ne tranche qu'avec un contrôle passé** (point 30 (e), et point 36 pour chaque
condition). Le fichier du contrôle est lu au départ d'une mesure dont les deux bâtis ont des
crates différentes. Il sert la mesure seulement si **les treize conditions** tiennent ; sinon la
mesure s'écrit issue 3, le banc le dit dès son départ, et le résultat donne toutes les raisons,
pas la première seulement. Chacune ne fait que refuser plus : au pire une séance rejouée, jamais
un faux verdict.

Les treize conditions sont écrites une fois, pour tous les bancs à deux bâtis, dans
`bench/shared/README.md` (« Les treize conditions d'un contrôle ») ; ici, la variable du contrôle
est `T3DD_ORDONNANCEUR_CONTROL`, celle de la référence `T3DD_ORDONNANCEUR_REFERENCE`, celle de
la tête `T3DD_ORDONNANCEUR_HEAD`, et les réglages comparés (condition 10) sont la branche de
base, le dossier de travail, les chemins, K, R, la période, la tolérance, les lots, les lots
d'échauffement, les exécutions, le budget de `pump` et la fréquence d'un cycle.

**« Juste avant » et « dans la même séance »** : le banc ne tient que ce qu'il peut vérifier (le
fichier existe au départ de la mesure, donc le contrôle la précède ; la même machine, le même
jour, le même commit du banc, la même tête et les mêmes réglages). **L'ordre de la séance reste à
qui la conduit** : le contrôle joué juste avant la mesure, dans la même séance, rien entre les
deux ; les treize conditions ne le remplacent pas, elles refusent seulement ce qui le contredit à
coup sûr. **Le résultat de la mesure garde de son contrôle ce sur quoi sa décision repose**, sans
dépendre d'un fichier qui part avec le dossier brut : `decision.control.control` recopie la date
du contrôle, son commit du banc, sa tête, sa décision et, par chemin, ses lectures au p50 et au
p99 ; `read_from` ne fait que dire d'où il a été lu pendant la séance, et `bench_settings.control`
dit où est la copie (`kept_in`). Les lancements du contrôle et ses conditions ne sont pas gardés :
ils partent avec `brut/`.
De même, un résultat dont l'enveloppe dit `"machine_at_rest": false`, ou qui est
rangé en échec par `bench/shared` (`failed.json`), ne tranche rien, quelle que soit l'issue
qu'il écrit : la mesure se rejoue. Le résultat écrit l'issue (`decision.issue`,
`decision.words`, `decision.control`) et, par chemin, les deux médianes, les p99 de chaque
lancement des deux bâtis, leurs médianes, leurs écarts interquartiles, le seuil du bruit, le pas
réduit et la lecture (`paths[].p50`, `paths[].p99`, `paths[].head.p99_of_each_execution_ns`,
`paths[].head.p99_of_the_executions`, de même pour `reference`). Un essai (`--trial`) n'est
jamais au repos : son issue est toujours 3.

## Réglages

Chaque paramètre de l'expérience est un réglage du banc, avec son défaut et sa provenance
(règle n°4, DEC-254) ; ses sources passent le contrôle des nombres en dur
(`cargo xtask call dev.hardcoded.check --args '{"paths": ["bench/ordonnanceur/src",
"bench/ordonnanceur/timed/src"]}'`). Un réglage non compris arrête le banc (sortie 2) avant le
verrou et tout build. Le programme mesuré n'a aucun défaut à lui : la commande lui donne tout.

| Variable | Clé | Défaut | Bornes | Provenance |
|----------|-----|--------|--------|------------|
| `T3DD_ORDONNANCEUR_HEAD` | `bench.ordonnanceur.head` | **aucun : à donner** | une révision de ce dépôt qui a `crates/t3dd_tasks` | le bâti mesuré change à chaque emploi : un défaut serait faux |
| `T3DD_ORDONNANCEUR_REFERENCE` | `bench.ordonnanceur.reference` | la base commune de la tête et de `T3DD_ORDONNANCEUR_MAINLINE` | une révision de ce dépôt | point 30 (c) : le commit de `develop` que la tête a repris en dernier |
| `T3DD_ORDONNANCEUR_MAINLINE` | `bench.ordonnanceur.mainline` | `develop` | une révision | la branche d'où partent et où fusionnent les lots |
| `T3DD_ORDONNANCEUR_WORK` | `bench.ordonnanceur.work` | le dossier temporaire du système | hors du dépôt (refusé dedans) | les copies et leurs builds, effacés à la fin ; le banc y prend son dossier `t3dd-ordonnanceur` |
| `T3DD_ORDONNANCEUR_FIRE_PATHS` | `bench.ordonnanceur.fire.paths` | les trois chemins | `periodic-given`, `one-shot`, `periodic-derived` | point 30 (a) : les trois sont jugés |
| `T3DD_ORDONNANCEUR_FIRE_TIMERS` | `bench.ordonnanceur.fire.timers` | 1 024 (K) | 1 à 1 024 (`task.max_timers`) | la borne de `task.max_timers`, le plus qu'une ronde tienne : elle divise au plus le coût de `pump` autour de la ronde, et fait N le plus grand sur « à un coup », où N = K |
| `T3DD_ORDONNANCEUR_FIRE_ROUNDS` | `bench.ordonnanceur.fire.rounds` | 16 (R) | au moins 1 | un lot de 16 × 1 024 tirs, assez long pour que N mette le pas de l'horloge loin sous un cycle, assez court pour que peu de lots soient coupés par le système |
| `T3DD_ORDONNANCEUR_FIRE_PERIOD_NS` | `bench.ordonnanceur.fire.period_ns` | 1 | au moins 1 | point 30 (a) : le plus petit pas qui rend chaque minuteur dû à la ronde suivante dès que l'horloge a avancé d'un pas ; une ronde plus courte qu'un pas laisse l'appel suivant sans ronde, et le lot est refusé : K est alors relevé |
| `T3DD_ORDONNANCEUR_FIRE_TOLERANCE_NS` | `bench.ordonnanceur.fire.tolerance_ns` | 0 | au moins 0 | point 30 (a) : l'échéance du gardien est posée à l'échéance plus la tolérance ; une tolérance plus longue qu'une ronde laisserait des appels de `pump` sans ronde |
| `T3DD_ORDONNANCEUR_LOTS` | `bench.ordonnanceur.lots` | 500 | au moins 100 en mesure (borne de structure), 1 en essai | le 1 % le plus lent d'un lancement, que son p99 lit, tient cinq lots ; 100 au moins, pour qu'un lot au moins soit au-delà du p99 de chaque lancement (point 30 (e)) |
| `T3DD_ORDONNANCEUR_WARMUP_LOTS` | `bench.ordonnanceur.warmup_lots` | 50 | au moins 1 en mesure, 0 en essai | un dixième des lots gardés ; la table, l'arène et les caches sont chauds bien avant |
| `T3DD_ORDONNANCEUR_EXECUTIONS` | `bench.ordonnanceur.executions` | 10 | au moins 4 en mesure (borne de structure), 1 en essai | le même nombre pour les deux bâtis, en alternance ; la médiane de plusieurs exécutions (règle de mesure 5) ; 4 au moins, pour que les quartiles des p99 des lancements tombent entre des valeurs distinctes (point 30 (e)) |
| `T3DD_ORDONNANCEUR_CONTROL` | `bench.ordonnanceur.control` | **aucun** | un résultat de contrôle de ce banc, relatif au dossier courant | le résultat du contrôle « A contre A » de la séance, lu au départ d'une mesure ; absent, la mesure s'écrit issue 3 ; sans objet pour le contrôle lui-même (voir « La règle qui décide ») |
| `T3DD_ORDONNANCEUR_PUMP_BUDGET_NS` | `bench.ordonnanceur.pump_budget_ns` | 1 000 000 000 (1 s) | au moins 1 | bien plus long qu'une ronde : un appel ne s'arrête jamais sur lui ici, sa recherche ne trouvant rien après la ronde |
| `T3DD_ORDONNANCEUR_CYCLE_MHZ` | `bench.ordonnanceur.cycle_mhz` | 3 696 | au moins 1 | voir ci-dessous |
| `T3DD_ORDONNANCEUR_PART` | `bench.ordonnanceur.part` | `fire` | `fire`, `bound`, `grain`, `steal`, `retake`, `task-end` | la première partie du banc : une commande qui n'en nomme pas joue ce qu'elle jouait avant les autres |
| `T3DD_ORDONNANCEUR_WORKERS` | `bench.ordonnanceur.workers` | 4 | de 1 à 2³² − 1 ; le programme mesuré lit les unités de la machine à chaque lancement et refuse plus de fils occupés qu'elle n'en a (« nœuds liés » : les workers, le conducteur, et le poseur d'un chemin de boîte ; « grain fin » : les workers et le conducteur ; « vol en rafale » : les workers et le fil qui pose, workers + 1, sans conducteur) | `bound`, `grain`, `steal` : un défaut du banc, pas un trait de machine (DEC-148) : assez peu pour que les fils occupés d'un chemin restent peu nombreux ; vérifié au lancement, chaque série peut donner le sien |
| `T3DD_ORDONNANCEUR_BOUND_PATHS` | `bench.ordonnanceur.bound.paths` | les trois chemins | `bound-nodes`, `inbox-waiting`, `inbox-away` | les trois se lisent ensemble (voir « Partie « nœuds liés » ») |
| `T3DD_ORDONNANCEUR_BOUND_NODES` | `bench.ordonnanceur.bound.nodes` | 64 (C) | au moins 1 | chaque exécution pose 64 nœuds liés dans la boîte du conducteur : le départ et la fin d'une exécution, qui ne sont pas un nœud lié, se divisent par 64 |
| `T3DD_ORDONNANCEUR_BOUND_ROUNDS` | `bench.ordonnanceur.bound.rounds` | 16 (R) | au moins 1 | N = 16 × 64 = 1 024 nœuds liés, le N du chemin « à un coup » de « tir », qui met le pas de l'horloge sous un cycle |
| `T3DD_ORDONNANCEUR_BOUND_POSTS` | `bench.ordonnanceur.bound.posts` | 1 024 (K) | au moins 1 | le même N que `bound-nodes` ; la boîte et la réserve en prennent leur taille |
| `T3DD_ORDONNANCEUR_GRAIN_BLOCKS` | `bench.ordonnanceur.grain.blocks` | les workers × 64 (B ; 256 à 4 workers), dérivé | de 1 aux workers × 64, refusé au-delà avant tout build | le plus de blocs qu'une exécution tienne en lots d'un bloc : les workers × la borne haute de `task.batches_per_participant` (64), que le programme mesuré revérifie contre la crate bâtie |
| `T3DD_ORDONNANCEUR_GRAIN_ROUNDS` | `bench.ordonnanceur.grain.rounds` | 16 (R) | au moins 1 | N = 16 × B lots (4 096 à 4 workers, où B vaut 256) |
| `T3DD_ORDONNANCEUR_STEAL_PATHS` | `bench.ordonnanceur.steal.paths` | les trois chemins | `burst-urgent`, `burst-frame`, `burst-stolen` | les trois se lisent ensemble (voir « Partie « vol en rafale » ») |
| `T3DD_ORDONNANCEUR_STEAL_TASKS` | `bench.ordonnanceur.steal.tasks` | 16 384 (K) | au moins 1 ; K + les workers au plus 1 048 576 (les places d'une étagère globale), refusé au-delà avant tout build | environ quatre mille prises par worker aux workers par défaut : l'ouverture des portes et la fin de la rafale, qui ne sont pas une prise, se divisent par 16 384 ; le N d'un lot d'un chemin périodique de « tir » |
| `T3DD_ORDONNANCEUR_STEAL_SWEEP_NS` | `bench.ordonnanceur.steal.sweep_ns` | 1 000 | au moins 1 ; au plus la limite d'attente divisée par 1 000 (`LEAST_SWEEPS_IN_A_WAIT`), refusé au-delà avant tout build | le temps entre deux balayages des compteurs pendant une rafale : la ligne d'un worker est lue au plus une fois par microseconde, une fois toutes les quelques dizaines de ses prises ; la durée d'une rafale ne se lit qu'à un balayage près : c'est la résolution du chemin (voir `resolution_ns`), 1 µs ÷ 16 384, environ 0,06 ns par prise, que la règle du bruit et le contrôle de N emploient au lieu du pas de l'horloge quand il est plus grand |
| `T3DD_ORDONNANCEUR_RETAKE_POSTERS` | `bench.ordonnanceur.retake.posters` | `1,4,8` | des entiers de 1 à 64 (la borne haute de `task.attached_participants_max`), refusés au-delà avant tout build ; rangés du plus petit au plus grand ; au plus les unités de la machine, refusé au lancement | les comptes de poseurs de l'ancien texte `043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs` (archive) point 2 (d) ; un chemin `retake-<P>` par compte, chacun comparé au plus petit ; `task-end` ne le lit pas : un participant seul, toujours |
| `T3DD_ORDONNANCEUR_RETAKE_CHAIN` | `bench.ordonnanceur.retake.chain` | 16 384 (N) | au moins 1 | `retake` et `task-end` ; le N d'un lot d'un chemin périodique de « tir » (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 10 (2) : N assez grand pour l'horloge) |
| `T3DD_ORDONNANCEUR_WAIT_LIMIT_MS` | `bench.ordonnanceur.wait_limit_ms` | 10 000 | au moins 1 | le plus qu'une attente du banc hors du temps d'un lot dure (une porte prise, une boîte vidée, une exécution tenue ouverte qui démarre) : des microsecondes sur une machine calme ; au-delà, le chemin s'arrête, jamais un lancement qui ne finit pas |

Et ceux de la partie « machine » (`bench/shared/README.md`), dont
`T3DD_BENCH_CLOCK_STEP_CHANGES` (les changements de l'horloge lus pour son pas, dans chaque
lancement) et `T3DD_BENCH_NOISE_IQR_PERMILLE` (le facteur de la règle du bruit).

**Les réglages du moteur.** L'ordonnanceur de chaque chemin tourne avec les valeurs par défaut
de la crate bâtie (`SchedulerConfig::default()`, celles de la tête dans un bâti, de la
référence dans l'autre), sauf ces quatre, que le banc change :

| Réglage du moteur | Valeur du banc | Pourquoi |
|-------------------|----------------|----------|
| `task.frame_workers` | 0 | aucun worker de frame : le fil attaché garde le temps et joue la ronde lui-même (point 30 (a)) |
| `task.service_workers` | 0 | aucun worker de service, pour la même raison |
| la sonde de l'étranglement (`task.throttle.probe`) | éteinte | rien d'autre ne tourne pendant un lot |
| `task.max_timers` | K (`T3DD_ORDONNANCEUR_FIRE_TIMERS`) | la table a K cases, autant que de minuteurs dus à chaque ronde |

Les chemins `periodic-derived` et `one-shot` lisent en plus `task.timer.tolerance_fraction`,
laissé au défaut de la crate bâtie (sur le délai nul de `one-shot`, la tolérance reste nulle). Le résultat écrit **tous** les réglages effectifs de l'ordonnanceur, ceux que le
banc change et ceux laissés au défaut, pour chaque chemin de chaque lancement
(`launches[].paths[].scheduler_config`, la forme `Debug` de `SchedulerConfig`, puis les valeurs
que l'ordonnanceur en a résolues et laisse lire : ses workers, les places de son arène, d'une
étagère globale et de ses participants), et une fois par
bâti (`scheduler_config.head`, `scheduler_config.reference`), avec `same_in_both_builds` : le
banc ne change que la crate, et un défaut qui diffère entre les deux crates s'y voit, comme une
règle qui résout autrement une de ces valeurs laissée à la crate (`Auto`). Une autre valeur
laissée à la crate, que l'ordonnanceur ne laisse pas lire, s'écrit comme demandée : `same_in_both_builds`
ne dit rien de ce qu'elle devient.

**N face au pas de l'horloge** (point 30 (b)). N doit être assez grand pour que 1,5 fois
(`ONE_STEP_FACTOR`, `bench/shared/src/clock.rs`) le pas de l'horloge, divisé par N, reste sous
l'écart d'une instruction, comptée pour un cycle. La fréquence prise est la plus haute des cœurs
rapides de la machine de mesure du moment, un M2 Max : **3 696 MHz**, la plus courte durée d'un
cycle, donc le contrôle le plus strict. Deux sources : la table des états de fréquence de ces
cœurs que la machine publie dans son registre d'appareils, lisible sans droit d'administrateur
(`ioreg -l -w0 | grep voltage-states5-sram` : des paires de mots de 32 bits, fréquence en Hz
puis tension, la dernière à 3 696 000 000), lue sur la machine de mesure le 2026-12-02 ; et la
fiche du M2 Max de Notebookcheck (« Clock Rate 2424 - 3696 MHz »,
https://www.notebookcheck.net/Apple-M2-Max-Processor-Benchmarks-and-Specs.682771.0.html). Les
3,49 GHz souvent cités sont ceux du M2 simple, pas du M2 Max. Un cycle y vaut 0,271 ns.

**D'où vient la fréquence, et ailleurs.** Le défaut vient d'une seule machine : le MacBook Pro
M2 Max de la mesure du moment (`Mac14,6`, puce « Apple M2 Max » pour le système). Ce n'est pas
une machine de référence (DEC-148) : sur une autre machine, `T3DD_ORDONNANCEUR_CYCLE_MHZ` se
donne, avec sa source. Si on ne la donne pas, le banc prend quand même le défaut, mais il le
dit : il lit au départ le nom de la puce que donne le système (`sysctl -n
machdep.cpu.brand_string`) ; s'il n'est pas « Apple M2 Max », ou ne se lit pas (Linux,
Windows), une ligne d'avertissement le dit sur la sortie d'erreur, et le résultat l'écrit
(`bench_settings.cycle` : la fréquence, si elle a été donnée, la puce d'où vient le défaut, la
puce lue ici, et `warning`). La mesure n'est pas refusée pour autant : sur une puce plus
rapide, le contrôle de N se fait alors sur un cycle trop long, donc plus lâche, ce que le
résultat dit.

Le banc lit le pas de l'horloge à son départ, prend pour chaque chemin sa résolution (ce pas, ou
le balayage de « vol en rafale » quand il est plus grand) et **refuse une mesure** (sortie 2)
dont un chemin ne tient pas la condition, sa résolution divisée par N ; un essai l'écrit seulement (`resolution_at_the_start`). Aux défauts, avec le pas de
41,67 ns de l'horloge de 24 MHz de la machine du moment :

| Chemin | N | 1,5 pas ÷ N | Un cycle à 3 696 MHz |
|--------|---|-------------|----------------------|
| `periodic-given`, `periodic-derived` | 16 × 1 024 = 16 384 | 0,0038 ns | 0,271 ns |
| `one-shot` | 1 024 | 0,061 ns (environ 0,23 cycle : le rapport atteint sur ce chemin, où N = K est au plus 1 024) | 0,271 ns |

**Le nom d'une variante.** Un lancement qui ne joue pas les trois chemins, ou qui change K, R,
la période, la tolérance, les lots, les lots d'échauffement ou les lancements (`lots<n>`,
`warmup<n>`, `executions<n>` : ils ne changent que la précision des chiffres, mais une mesure à
d'autres nombres ne prend pas pour autant le nom publié), prend un autre nom que le nom publié
(`ordonnanceur-tir-<chemins>-timers<K>-rounds<R>….json`) : une mesure plus étroite ne prend jamais le
nom publié. **Depuis le cadre commun** (`bench_runner::pair::differing`), chaque réglage entre dans
le nom avec sa valeur (`timers2048`, et non plus `timers`), et les lots, l'échauffement et les
lancements y entrent aussi : ces noms remplacent l'ancienne forme, qu'aucun résultat versé ne
portait. Un contrôle « A contre A » (la même crate des deux côtés) prend en plus la partie
`control` (`ordonnanceur-tir-control.json` aux défauts). Pour rejouer la mesure publiée sur une
autre tête, donner `--output`. Les autres parties suivent la même règle à partir de leur nom
publié : leurs chemins quand une partie ne les joue pas tous, puis leurs réglages qui changent
les chiffres et diffèrent du défaut, chacun avec sa valeur (`workers<n>`, `nodes<n>`,
`rounds<n>`, `posts<n>`, `blocks<n>`, `tasks<n>`, `sweep<n>`, `posters-<comptes>` (par exemple
`posters-2-6`), `chain<n>`), puis `control` (`ordonnanceur-lies-control.json` pour « nœuds liés » aux
défauts, la tête contre elle-même). Pour « nœuds liés » et « poser puis reprendre », dont le
code n'existe pas encore, le contrôle joué sur `develop` (la tête et la référence sont `develop`)
est publié tel quel comme chiffre d'avant, sous ce nom de contrôle :
`ordonnanceur-lies-control.json` et `ordonnanceur-reprise-poseurs-control.json`. Le nom
`ordonnanceur-reprise.json` est celui de « fin d'une tâche » (`task-end`), que le plan donne au
lot `ordonnanceur-banc-reprise`.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| valeur d'un lot | ns par tir | temps du lot (une lecture d'`Instant` avant, une après) divisé par N = R × K |
| `p50_ns`, `p99_ns`, `iqr_ns` (de `head`, `reference`) | ns par tir | 50ᵉ et 99ᵉ centiles et écart interquartile (3ᵉ moins 1ᵉʳ quartile) des valeurs de tous les lots gardés de tous les lancements d'un bâti, pour un chemin ; la règle lit au p50 la médiane et cet écart |
| `p99_of_each_execution_ns` | ns par tir | le p99 de chaque lancement d'un bâti, tiré de ses seuls lots gardés |
| `summary` (de chaque chemin d'un lancement) | ns par tir | `count`, `p50_ns`, `p99_ns`, `q1_ns`, `q3_ns`, `iqr_ns`, `min_ns`, `max_ns` des lots gardés de ce lancement ; sans lot, chacun `null` (non mesuré), seul `count` à 0 |
| `p99_of_the_executions` | ns par tir | la médiane (`p50_ns`) et l'écart interquartile (`iqr_ns`) de ces p99 : ce que la règle lit au p99 |
| `threshold_ns` | ns par tir | seuil de la règle du bruit entre les deux bâtis (`noise_threshold`) |
| `tick_ns` | ns par unité | la résolution du chemin divisée par N |
| `resolution_ns` (de chaque chemin, dans un lancement et dans la lecture) | ns | ce que le programme mesuré écrit pour chaque chemin, la seule source que lit la règle : la plus fine lecture du temps d'un lot, le plus grand du pas de l'horloge et du `read_within_ns` du chemin (le balayage de « vol en rafale ») ; la lecture prend la plus grande des valeurs des lancements ; un chemin qui ne l'écrit pas ne se lit pas |
| `decision.issue` | 1, 2 ou 3 | l'issue du point 30 (e) |
| `decision.control` | | pour le contrôle : `passed`, `failed_on`, `below_the_clock_on` ; pour une mesure : `accepted`, `read_from` (d'où il a été lu), et `control` (ce qu'elle en garde : date, commit, tête, décision, lectures par chemin) ou `why_not` s'il ne sert pas |
| `launches[].paths[].table` | nombres | ce que la table a compté après le chemin (rondes, tirs, périodes sautées) : un contrôle, pas une mesure ; pour les autres parties, la forme du chemin (paires, exécutions, blocs, tâches, poseurs, workers) |
| `units_per_lot` | entier | N, les unités par lesquelles le temps d'un lot se divise : les tirs de « tir », les nœuds liés de `bound-nodes`, les poses d'un chemin de boîte, les lots d'un bloc de `fine-grain`, les tâches d'une rafale, les tâches de la chaîne d'un poseur de `retake-<P>` ; les valeurs des autres parties sont en ns par cette unité |
| `decision.head_faster_on` | chemins | à l'issue 1 seulement (vide sinon) : les chemins où la tête est plus rapide au-delà du bruit, au p50 ou au p99. Une partie neuve dit que son changement paie seulement si l'un des chemins qui le prouvent y est (`bound-nodes` ou `inbox-waiting` ; `fine-grain` ; `burst-frame` ; un `retake-<P>`) ; plus rapide ailleurs seulement, ses mots disent que cela ne dit pas s'il paie |
| `contrasts[]` | ns par unité | deux chemins d'un même bâti (`first`, `second`, `build`), lus par la même règle du bruit au p50 et au p99, la plus grosse des deux résolutions par unité (résolution ÷ N) ; `first_slower` : le premier plus lent au-delà du bruit ; `below_the_clock` : l'écart sous le pas de l'horloge ; `not_read_because` (la liste des raisons) au lieu d'un verdict quand l'un des deux chemins ne se lit pas sur ce bâti : un lancement pas au repos (dit une fois pour la paire), un lot refusé, un chemin pas joué, aucun lot gardé, des N différents, une résolution non écrite |

## Format du résultat

L'enveloppe commune de `bench/shared` (`t3dd.bench-run.v1` : machine, système, commit,
commande, date, réglages, `machine_at_rest`, conditions avant et après), et le résultat du banc :
`decision`, `part`, `paths` (par chemin : `head`, `reference`, `p50`, `p99`, ou
`not_read_because`), `contrasts` (vide pour « tir », « grain fin » et « vol en rafale »),
`noise_rule`, `clock_step_ns`, `bench_commit`, `toolchain`, `cpu_level`, `build` (la ligne de
build, à rejouer depuis la racine d'une copie), `profile`, `compiled` (ce que chaque bâti dit
avoir reçu), `launch_order`, `launches` (rang, bâti, au repos ou pourquoi pas, résumé de chaque
chemin, lot refusé), `designed_not_measured_here`. Les réglages du banc (`bench_settings`)
écrivent les deux révisions (nom, commit, arbre de `crates/t3dd_tasks`), si les deux bâtis ont
la même crate (`same_crate_both_sides` : le contrôle « A contre A », qui ne doit lire que du
bruit), le contrôle (`control`), la partie jouée (`part`) et ce que reçoit le programme mesuré
(`params`), et chaque réglage du banc par sa variable, tel qu'en vigueur, ceux de toutes les
parties, sauf `T3DD_ORDONNANCEUR_RETAKE_POSTERS`, lu et écrit seulement quand la partie jouée
est « poser puis reprendre » (`settings_by_variable`, ce que la mesure compare à son contrôle) ;
les défauts (`defaults`) sont ceux de toutes les parties, sans les poseurs pour « fin d'une
tâche ».

## Seuils

Aucun seuil chiffré : la règle du bruit (DEC-103) et aucun seuil relatif (DEC-130). Le budget du
§5 du design (≤ 15 ns la paire, sur la file) ne porte pas sur ce banc.

## Conçu, non mesurable ici (DEC-142, DEC-148)

- **x86-64** : le même banc, lancé sur une machine x86-64, la mesure ; la machine du moment est
  un Mac à puce d'Apple. La lecture du code machine sur x86-64 (point 31) n'est pas une mesure et
  ne la remplace pas. Le résultat le dit (`designed_not_measured_here`).
- **Windows** : le banc emploie `git` et `tar` (présent depuis Windows 10) ; il n'y a pas été
  lancé.

## Jouer la mesure

Sur la tête finale de `tasks-fin-sans-blocage` (après sa reprise de `develop` et ses
corrections des points 33 et 35), **avant sa fusion** : une fois la tête fusionnée dans
`develop`, la base commune de la tête et de `develop` serait la tête elle-même, et la
référence par défaut ne serait plus la bonne. Depuis la racine d'un arbre propre au commit du
banc, la machine au calme, **dans la même séance, le contrôle d'abord, puis la mesure** :

```
uptime
# 1. Le contrôle « A contre A » : la tête contre elle-même, aux réglages de la mesure.
T3DD_ORDONNANCEUR_HEAD=lot/P1-tasks-fin-sans-blocage \
T3DD_ORDONNANCEUR_REFERENCE=lot/P1-tasks-fin-sans-blocage \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur -- \
  --output "bench/resultats/brut/ordonnanceur/controle-$(date -u +%Y-%m-%d).json"
# 2. La mesure, seulement si le contrôle a passé (decision.control.passed : true).
T3DD_ORDONNANCEUR_HEAD=lot/P1-tasks-fin-sans-blocage \
T3DD_ORDONNANCEUR_REFERENCE="$(git merge-base lot/P1-tasks-fin-sans-blocage develop)" \
T3DD_ORDONNANCEUR_CONTROL="bench/resultats/brut/ordonnanceur/controle-$(date -u +%Y-%m-%d).json" \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --
```

Le contrôle s'écrit dans `bench/resultats/brut/` (ignoré par git) : un fichier neuf ailleurs
dans le dépôt laisserait l'arbre modifié, et `bench/shared` refuserait la mesure. Si le
contrôle ne passe pas, la mesure ne se joue pas : la séance est une issue 3, et le compte rendu
donne les lectures du contrôle (`paths[].p50`, `paths[].p99`, `decision.control`).

**Le jour d'une séance est le jour UTC.** Le contrôle et la mesure doivent partir le même jour
UTC (`date_utc` du contrôle, l'heure de départ de la mesure) : à Paris, une séance qui passe
1 h du matin l'hiver (2 h l'été) voit sa mesure refusée (issue 3, jamais un verdict faux) ; la
rejouer entière, contrôle compris. Les deux commandes ci-dessus nomment le fichier du contrôle
par ce même jour UTC (`date -u`).

**Un contrôle à rejouer le même jour** (raté, ou arrêté) : effacer d'abord son fichier
(`rm "bench/resultats/brut/ordonnanceur/controle-$(date -u +%Y-%m-%d).json"`) ; `bench/shared`
n'écrit jamais sur un résultat qui existe et refuserait le lancement (« the result exists
already »).

La référence est donnée par la même règle que son défaut, pour qu'elle reste écrite telle
quelle dans les variables du résultat (`environment`) ; son commit est de toute façon écrit dans
les réglages (`bench_settings.reference.commit`). Les deux bâtis (référence et tête) sont faits
et joués par chaque commande. Le résultat versé (il garde de son contrôle ce sur quoi sa décision repose), effacer
`bench/resultats/brut/ordonnanceur/`, le fichier du contrôle compris, et
`target/bench/ordonnanceur/` (DEC-131) ; les copies et leurs builds sont déjà effacés.

## Durée

Estimée, pas mesurée. Les deux builds (`game-release`, LTO entière, chacun dans son dossier) ont
pris environ 80 s ensemble pendant la passe courte d'essai, sur une machine chargée (charge des
autres programmes vers 950 %) et sous `nice -n 19` : sur une machine au calme, sans doute moins.
Puis la pause de `bench/shared` (60 s), l'attente d'une machine calme (au plus 10 min par
défaut), et les 20 lancements : chacun joue 550 lots par chemin, un lot périodique d'environ
16 384 tirs, un lot « à un coup » de 1 024 tirs après avoir armé ses 1 024 minuteurs, soit de
l'ordre d'une à deux secondes par lancement, plus la lecture des conditions de la machine
autour de chacun. **En tout, de l'ordre de 4 à 5 minutes par lancement de la commande sur une
machine au calme, jusqu'à 15 minutes si elle doit attendre le calme ; la séance joue la
commande deux fois (le contrôle, puis la mesure) : de l'ordre de 10 minutes, jusqu'à 30.**

## Pièges connus

- **Un lancement dans un arbre modifié** : en mesure, `bench/shared` refuse ; en essai, les copies
  prennent le **commit** du banc, pas les fichiers modifiés de l'arbre : un changement non
  committé du programme mesuré n'est pas essayé.
- **La ronde plus courte qu'un pas de l'horloge** : l'appel suivant de `pump` n'a pas de ronde,
  le lot est refusé (issue 3) ; relever K.
- **Une tolérance donnée ou une période plus longue qu'une ronde** : même effet.
- **Le système qui coupe un lot** (une interruption, un autre programme) : il allonge ce lot,
  que le p99 voit ; c'est pourquoi la machine doit être au calme et chaque lancement jugé au
  repos.
- **La dérive thermique** : l'alternance, l'ordre inversé de paire en paire, et la pression
  thermique relevée autour de chaque lancement.
- **La référence après la fusion de la tête** : voir « Jouer la mesure ».

## Essai à blanc

`--trial` prouve que le banc tourne ; ce n'est pas une mesure. Il accepte un arbre modifié et un
compilateur en cours, abaisse les nombres minimaux (1 lot, 0 lot d'échauffement, 1 lancement par
bâti : sous 100 lots et 4 lancements, ses p99 ne se lisent pas, et il ne tranche rien), ne
refuse pas un N trop petit (il l'écrit), et n'est jamais au repos : son issue est 3, et un
contrôle joué en essai ne passe jamais.

## Les parties

Une commande joue une partie, nommée par `T3DD_ORDONNANCEUR_PART`. Les quatre parties neuves
sont demandées par l'ancien texte `043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs` (archive) point 3 du design (« mesurer d'abord » les points 5 et 6 de
l'ancien texte `040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology` (archive), et les constats C1 et C3 de l'audit du 2026-12-05), écrites par le rôle
`mesures` (point 3 (d)). Chacune garde tout le cadre de « tir » : les deux bâtis où seule
`crates/t3dd_tasks` change, l'alternance, le profil `game-release`, le niveau de CPU de la
machine, le contrôle « A contre A » et ses treize conditions, la règle du bruit au p50 et au p99,
les issues 1, 2 et 3 (les mots des issues 1 et 2 disent le changement de la partie :
`decision.words`, `decision.head_faster_on`). Le programme mesuré (`timed/src/`) a un fichier
par partie ; ce qu'elles partagent est dans `timed/src/common.rs`. La sixième, « fin d'une
tâche », est demandée par l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 34 (lot `ordonnanceur-banc-reprise`) : elle joue
le programme de « poser puis reprendre » à un seul participant, sans fichier à elle dans
`timed/src/`.

**D'où se jouent les séries.** Depuis `develop`, une fois le banc fusionné : le commit du banc
est celui de l'arbre qui lance la commande, et ses copies prennent de lui toutes les crates sauf
`crates/t3dd_tasks`, remise depuis la tête et la référence. Ce commit doit donc contenir les
autres crates dont la tête mesurée a besoin (celles de `develop` au jour de la série) ; une tête
dont la crate ne se bâtit plus avec elles arrête le build, jamais une mesure fausse.

| Partie | `PART` | Ce qu'elle tranche | Chemins | Fichier publié |
|--------|--------|--------------------|---------|----------------|
| « tir » | `fire` | le point 19 (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 30) | `periodic-given`, `one-shot`, `periodic-derived` | `ordonnanceur-tir.json` |
| « nœuds liés » | `bound` | le point 5 (d) de l'ancien texte `040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology` (archive) : le mot d'emprunt de la boîte de réception paie-t-il dans l'attente du conducteur ? | `bound-nodes`, `inbox-waiting`, `inbox-away` | `ordonnanceur-lies.json` |
| « grain fin » | `grain` | le point 6 (d) : le coût par lot d'un nœud parallèle à grain fin | `fine-grain` | `ordonnanceur-grain.json` |
| « vol en rafale » | `steal` | le constat C1 : le regard `is_empty` avant `pop`, cas vide et cas plein | `burst-urgent`, `burst-frame`, `burst-stolen` | `ordonnanceur-vol.json` |
| « poser puis reprendre » | `retake` | le constat C3 (l'ancien texte `043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs` (archive) points 1 et 2 (d)) : la file globale des places libres de la réserve coûte-t-elle, à 1, 4 et 8 poseurs ? | `retake-1`, `retake-4`, `retake-8` | `ordonnanceur-reprise-poseurs.json` |
| « fin d'une tâche » | `task-end` | l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 34 : le saut de plus au retour de `run_pooled`, fusionné avant sa mesure, coûte-t-il ? | `retake-1` | `ordonnanceur-reprise.json` |

**Ce que chaque partie neuve règle dans le moteur.** Comme « tir », chaque chemin part d'un
ordonnanceur neuf, arrêté après lui, aux défauts de la crate bâtie (`SchedulerConfig::default()`),
sauf : la sonde de l'étranglement éteinte ; aucun worker de service ; `task.frame_workers` à
`T3DD_ORDONNANCEUR_WORKERS` (0 pour « poser puis reprendre ») ; et ce que dit la section de la
partie. La commande refuse, avant tout build, ce qui ne dépend pas de la machine : B au-delà des
workers × 64, plus de 64 poseurs, une rafale et ses portes au-delà des places d'une étagère, une
valeur au-delà de 32 bits. Le programme mesuré refuse, à chaque lancement, ce qui en dépend : il
vérifie que l'ordonnanceur démarré a bien ces workers, revérifie les bornes contre la crate bâtie,
et refuse plus de fils occupés que d'unités de la machine lues sur elle (« nœuds liés » : les
workers, le conducteur, et le poseur d'un chemin de boîte, `bound-nodes` en comptant un de moins ;
« grain fin » : les workers et le conducteur ; « vol en rafale » : les workers et le fil qui pose,
workers + 1, sans conducteur ; « poser puis reprendre » : les poseurs ; un
ordonnanceur sans worker est refusé pour « nœuds liés », « grain fin » et « vol en rafale »). Le
résultat écrit tous les réglages effectifs, comme pour « tir » (`scheduler_config`).

**Le compte, sans fausser la mesure.** Une tâche ou un lot du banc se compte sur le compteur du
participant qui le joue : une ligne de cache à lui (128 octets), écrite par lui seul, une lecture
et une écriture relâchées, jamais une lecture-écriture atomique sur une ligne qu'un autre fil
écrit. Le compte d'un lot est la somme des compteurs, lue hors de son temps ; un lot dont les
unités ne sont pas toutes là est refusé, et le chemin s'arrête sur lui (issue 3).

### Partie « nœuds liés » (`bound`)

**La question** (l'ancien texte `040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology` (archive) point 5 (d)). Le conducteur, un fil attaché en rôle `Main`, tourne
en attente sur `has_work`, qui emprunte sa boîte de réception à chaque tour (deux
lectures-écritures sur le mot d'emprunt) ; chaque poseur de nœud lié écrit le même mot. Le point 5
ne se code que si le banc montre que l'attente paie ce mot, le chiffre d'avant pris d'abord, sur
le code d'aujourd'hui.

**Ce qui est mesuré** (`timed/src/bound.rs`). Le fil du programme est le conducteur, attaché en
`Main` (il ne joue que ce qui lui est lié) ; W workers de frame.

| Chemin | Ce qu'il joue | N | Ce qu'il dit |
|--------|---------------|---|--------------|
| `bound-nodes` | un graphe de C paires : un nœud libre d'un bloc, puis, après lui, un nœud d'un bloc lié au conducteur ; un worker qui finit un nœud libre pose le nœud lié dans la boîte pendant que le conducteur attend la fin de l'exécution ; un lot est R exécutions, lancées et attendues par le conducteur | R × C nœuds liés | le coût de l'attente du conducteur sur des nœuds liés, de bout en bout : le chiffre que le point 5 change |
| `inbox-waiting` | un fil du banc pose K tâches à charge fixe dans la boîte du conducteur (`spawn_fixed_to`), l'une après l'autre, pendant que le conducteur attend une exécution tenue ouverte par un nœud exclusif sur un worker, en tournant ; il joue les tâches à mesure. Hors du temps, d'abord : le poseur attend que le nœud tenu ouvert tourne, puis pose une tâche et attend que le conducteur l'ait jouée — s'il s'était endormi parce que le nœud tardait, c'est elle qui paie son réveil, pas la première pose chronométrée ; le lot compte donc K + 1 tâches. Le poseur chronomètre ensuite ses K poses | K poses | une pose dans la boîte d'un conducteur qui attend |
| `inbox-away` | les mêmes K poses, le conducteur attaché mais hors de l'ordonnanceur : il attend la réponse du poseur sur une variable de condition du système, que le réveil envoyé à son fil par chaque pose (`Thread::unpark`) ne termine pas — une attente sur un canal, qui endort le fil par ce même réveil, le ferait sortir à chaque pose ; rien ne lit sa boîte pendant les poses ; il les joue après, hors du temps | K poses | une pose dans la boîte d'un conducteur absent |

**Réglages du moteur de la partie** : `task.attached_inbox_slots` au plus grand de C (ou K) et du
bas de sa borne (16) : la boîte tient tout un lot ; pour les chemins de boîte,
`task.fixed_task_slots` à K plus le bas de sa borne (64) : la réserve tient les K poses en vol
pendant que le conducteur est absent.

**La règle de lecture**, écrite avant la mesure.

1. **Sur le code d'aujourd'hui** (`develop`), la série est un contrôle « A contre A » (la tête et
   la référence sont `develop`) : issue 3 par construction ; il doit passer (aucun chemin ne lit
   d'écart entre les deux bâtis). Il publie le chiffre d'avant : `bound-nodes`, p50 et p99, en ns
   par nœud lié.
2. Il lit, dans chaque bâti, `contrasts` : `inbox-waiting` contre `inbox-away`, au p50 et au p99,
   par la même règle du bruit. **Ce qui décide** :
   - `first_slower` faux **et** `below_the_clock` faux, au p50 et au p99, **dans les deux
     bâtis** : l'attente du conducteur ne coûte rien de lisible à une pose ; le point 5 ne peut
     pas y gagner : **il reste écrit, non codé**, et le rapport le dit (point 5 (d)) ;
   - `below_the_clock` vrai quelque part : l'écart est sous le pas de l'horloge, le contraste ne
     tranche pas ; la série se rejoue, K relevé ;
   - `first_slower` vrai au p50 ou au p99 **dans les deux bâtis** : l'attente coûte à une pose.
     L'écart lu est **une borne haute** de ce que le point 5 peut gagner : il compte le mot
     d'emprunt, mais aussi les lignes de la file que le conducteur vide en même temps, et la file
     des places libres de la réserve, que ses fins de tâches remplissent pendant que le poseur y
     prend ; le point 5 peut alors se coder, et seule la série suivante dit sa part ;
   - les deux bâtis en désaccord, ou un contraste non lu : la série se rejoue.
3. **Le point 5 codé**, la même partie se joue en mesure, la tête (le lot du point 5) contre sa
   référence : issue 1 avec `bound-nodes` ou `inbox-waiting` dans `decision.head_faster_on` : il
   paie ; issue 1 sans : il ne gagne rien de lisible, et ne fusionne pas pour ce gain ; issue 2 :
   une perte (DEC-080).

**Ce que le contraste ne couvre pas** : la réaction du conducteur, le temps entre une pose et
son exécution par lui. `inbox-waiting` chronomètre le poseur ; `bound-nodes` compte la réaction
dans le temps d'une exécution entière, sans l'isoler. Le point 5 (d) la fait mesurer par le banc
`bench/prep-frame-attente` (la latence du réveil du conducteur en fin d'image) : sa série se joue
avant le lot du point 5 et après, par la commande de sa propre fiche, en plus de celle-ci.

**Jouer la série** (sur `develop`, la machine au calme, `uptime` lu d'abord ; puis la série de
`bench/prep-frame-attente`, selon sa fiche) :

```
uptime
T3DD_ORDONNANCEUR_PART=bound T3DD_ORDONNANCEUR_HEAD=develop T3DD_ORDONNANCEUR_REFERENCE=develop \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --
```

Résultat : `bench/resultats/P1/ordonnanceur-lies-control.json`.

### Partie « grain fin » (`grain`)

**La question** (l'ancien texte `040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology` (archive) point 6 (d)). Chaque lot d'un nœud parallèle paie aujourd'hui
trois lectures-écritures sur la ligne du nœud (`unclaimed`, `batches`, `units_left`) ; le point 6
n'en laisse qu'une là où la règle des derniers lots ne tourne pas. Son code existe
(`b26d126c3`, sur `lot/P1-audit-ordonnanceur-mesure`) : la mesure le compare à son parent.

**Ce qui est mesuré** (`timed/src/grain.rs`). Un chemin, `fine-grain` : W workers de frame, aucun
de service, et le conducteur attaché en `Participant`, qui prend des lots pendant qu'il attend.
Le graphe est un nœud parallèle de B blocs (par défaut W × 64, le plus qu'une exécution tienne
en lots d'un bloc) qui ne font que se compter ; ses lots font un bloc chacun. Un lot du banc est R exécutions, lancées et attendues par le conducteur ; N = R × B lots
du nœud. Un lot du nœud de plus d'un bloc, ou un lot manquant, refuse le lot du banc.

**Réglages du moteur de la partie** : `task.batches_per_participant` à sa borne haute (64) et
`task.min_blocks_per_batch` à sa borne basse (1), B au plus W × 64 : chaque exécution a
exactement B lots d'un bloc ; `task.service_helps_frame` éteint (sans worker de service, il ne
peut pas aider) : la règle des derniers lots est éteinte dans chaque exécution des deux bâtis,
quels que soient les niveaux de la machine — le cas où le point 6 retire deux lectures-écritures
par lot. **Le verdict vaut « règle des derniers lots éteinte »**, et `decision.words` le dit. Le
cas à deux niveaux, la règle allumée (un worker de service qui aide la frame ; une
lecture-écriture de moins, pas deux), n'est pas mesuré : le résultat l'écrit dans
`designed_not_measured_here`.

**La règle de lecture.** La mesure, après son contrôle passé : issue 1 avec `fine-grain` dans
`decision.head_faster_on` : le point 6 paie, mesuré ; issue 1 sans : il ne gagne rien de lisible
sur cette machine, il reste hors de `develop` (son code est sur
`lot/P1-audit-ordonnanceur-mesure`) ; issue 2 : une perte. Le contrôle, joué sur la tête,
publie aussi le chiffre de chaque bâti.

**Jouer la série** (le contrôle, puis la mesure, le même jour UTC ; la tête est le commit du
point 6 seul, la référence son parent : le constat C1, codé après lui, n'y entre pas) :

```
uptime
T3DD_ORDONNANCEUR_PART=grain T3DD_ORDONNANCEUR_HEAD=b26d126c3 T3DD_ORDONNANCEUR_REFERENCE=b26d126c3 \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur -- \
  --output "bench/resultats/brut/ordonnanceur/controle-grain-$(date -u +%Y-%m-%d).json"
T3DD_ORDONNANCEUR_PART=grain T3DD_ORDONNANCEUR_HEAD=b26d126c3 T3DD_ORDONNANCEUR_REFERENCE=b26d126c3^ \
T3DD_ORDONNANCEUR_CONTROL="bench/resultats/brut/ordonnanceur/controle-grain-$(date -u +%Y-%m-%d).json" \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --
```

La crate `t3dd_tasks` de `b26d126c3^` est identique à celle de `develop` d'aujourd'hui (le même
arbre, `7e78cf4fa`, relu au commit `81e77b3a4` de `develop`) : le lot `P1-audit-ordonnanceur` a
été fusionné sans le point 6 ni C1, défaits par leurs deux `revert`. La référence est donc le
code de `develop`, la tête ce code plus le seul point 6. Résultat :
`bench/resultats/P1/ordonnanceur-grain.json`.

### Partie « vol en rafale » (`steal`)

**La question** (constat C1). Un worker de frame cherche bande par bande, de la plus haute : sa
file, puis l'étagère globale de la bande, puis le tour des voleurs. Aujourd'hui, une prise sur
une étagère vide paie une barrière complète ; C1 regarde d'abord (`is_empty`, deux lectures dans
l'ordre total) et ne paie la barrière que sur une étagère qui tient quelque chose — au prix de ce
regard sur une étagère pleine. Son code existe (`fc9aee041`, sur
`lot/P1-audit-ordonnanceur-mesure`, dont la tête a la même crate `t3dd_tasks`) : la mesure le
compare à son parent, le commit du point 6. Cette référence est juste : entre `b26d126c3` et
`fc9aee041`, la crate `t3dd_tasks` ne change que dans `src/queue/global.rs` (C1) ; le point 6 ne
change que `src/graph/{run,body,api}.rs`, que ni la prise sur une étagère ni le vol ne touchent
(`git diff --stat b26d126c3 fc9aee041 -- crates/t3dd_tasks` : un fichier ;
`git diff --stat b26d126c3^ b26d126c3 -- crates/t3dd_tasks` : les trois du graphe). La crate de
`fc9aee041` est celle de la tête de `lot/P1-audit-ordonnanceur-mesure`.

**Ce qui est mesuré** (`timed/src/steal.rs`). W workers de frame, aucun de service ; le fil du
programme poste sans participer. Un lot : chaque worker tenu dans une porte (une tâche du banc
qui tourne jusqu'à l'ouverture des portes de son lot), jusqu'à ce que chacun en tienne une ; les
K tâches posées sur l'étagère, hors du temps (un seul poseur donnerait sinon le pas à la rafale) ;
les portes ouvertes, chronométré de là jusqu'à ce que les K tâches soient comptées. Pendant la
rafale, le fil du programme ne lit que son horloge, et balaie les compteurs une fois toutes les
`T3DD_ORDONNANCEUR_STEAL_SWEEP_NS` (1 µs) seulement : la ligne d'un worker n'est lue qu'une fois
par balayage, pas sans pause pendant qu'il l'écrit ; la limite d'attente se vérifie à chaque tour, pas seulement à un balayage ; la fin de la rafale se voit à un balayage
près (aux défauts, environ 0,06 ns par prise, le même pour les deux bâtis). Ce balayage est la
résolution du chemin : le programme mesuré l'écrit (`read_within_ns`, puis `resolution_ns`, le
plus grand du pas de l'horloge et du balayage), et la règle du bruit comme le contrôle de N au
départ divisent cette résolution par N, pas le seul pas de l'horloge. N = K.

| Chemin | Étagère de la rafale | Ce que paie chaque prise |
|--------|----------------------|---------------------------|
| `burst-urgent` | celle de la bande `Urgent`, la plus haute | un regard sur une étagère pleine, seul : **le cas plein** |
| `burst-frame` | celle de la bande `Frame`, sous `Urgent` vide | un regard sur l'étagère `Urgent` vide (**le cas vide**), puis la prise sur `Frame` (le cas plein) |
| `burst-stolen` | aucune : les K tâches sont dans la file propre d'un worker, posées par lui depuis sa porte (le premier entré), hors du temps ; il reste tenu pendant la rafale, et les autres les lui volent ; toutes les étagères globales sont vides | les regards sur les étagères `Urgent` et `Frame` vides, puis le tour des voleurs : **le cas principal de C1**, le cas vide seul, payé en chemin vers un vol |

Pour `burst-stolen`, `task.local_queue_slots` prend la puissance de deux au-dessus de K (K au
plus 65 536, la borne de ce réglage, refusé au-delà avant tout build), pour que rien ne déborde
sur une étagère ; il faut deux workers au moins, refusé sinon avant tout build. Ce n'est pas le
fil du programme qui pose, mais le worker de la première porte, depuis elle ; il reste tenu, et
W − 1 workers seulement prennent la rafale, par des vols : **sa valeur par tâche ne se compare
pas à celle de `burst-frame`** (ni à `burst-urgent`) ; elle se lit tête contre référence, chemin
par chemin. Si une porte n'est pas prise à temps, le worker qui pose la rend sans poser : le
chemin s'arrête sans attendre.

**Réglages du moteur de la partie** : `task.global_queue_slots` et `task.fixed_task_slots` à
K + W, au moins le bas de leur borne : les étagères et la réserve tiennent la rafale et les
portes.

**La règle de lecture.** La mesure, après son contrôle passé :

- `burst-urgent` plus lent (issue 2, nommé) : **le regard coûte sur le cas plein** au-delà du
  bruit ; C1 tel quel est une perte là, il n'est pas gardé tel quel ;
- issue 1 avec `burst-frame` ou `burst-stolen` dans `decision.head_faster_on` : le gain du cas
  vide passe le coût du cas plein ; **C1 paie**, mesuré ;
- issue 1 sans chemin plus rapide : C1 ne gagne rien de lisible sur cette machine, ni sur la
  prise d'étagère ni sur le vol ; il reste hors de `develop` (son code est sur
  `lot/P1-audit-ordonnanceur-mesure`).

**Jouer la série** :

```
uptime
T3DD_ORDONNANCEUR_PART=steal T3DD_ORDONNANCEUR_HEAD=fc9aee041 T3DD_ORDONNANCEUR_REFERENCE=fc9aee041 \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur -- \
  --output "bench/resultats/brut/ordonnanceur/controle-vol-$(date -u +%Y-%m-%d).json"
T3DD_ORDONNANCEUR_PART=steal T3DD_ORDONNANCEUR_HEAD=fc9aee041 T3DD_ORDONNANCEUR_REFERENCE=b26d126c3 \
T3DD_ORDONNANCEUR_CONTROL="bench/resultats/brut/ordonnanceur/controle-vol-$(date -u +%Y-%m-%d).json" \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --
```

Résultat : `bench/resultats/P1/ordonnanceur-vol.json`.

### Partie « poser puis reprendre » (`retake`)

**La question** (constat C3, l'ancien texte `043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs` (archive) points 1 et 2 (d) ; la mesure de l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive)
point 10 (2)). Chaque tâche à charge fixe passe deux fois par la file globale des places libres
de la réserve, que tous les participants partagent : C3 (a) garderait quelques places par
participant, C3 (b) lirait le mot de l'attendeur avant de l'échanger. Aucun des deux n'est codé :
la partie se joue d'abord sur `develop`.

**Ce qui est mesuré** (`timed/src/retake.rs`). Un chemin par compte de poseurs P
(`retake-<P>`, les comptes rangés du plus petit au plus grand ; chacun est comparé au plus petit),
sur un ordonnanceur sans worker ; P fils du banc, chacun attaché en
`Participant`. Un lot : chaque poseur pose le premier maillon de sa chaîne dans sa propre boîte,
hors du temps ; puis, tous ensemble (une barrière), chacun joue sa chaîne par un seul appel de
`pump`, chronométré d'un bloc : N tâches vides, chacune posant la suivante dans sa propre file
avant de revenir (`put`, la prise, `run_pooled`, `finish`), en série, sans réveil. Sa valeur est
la somme des P temps divisée par P × N : le temps d'une tâche pour un poseur, P posant à la fois.
Les P × N tâches sont comptées par elles-mêmes ; un lot où il en manque est refusé.

**Ce que le contraste compte, en plus de la file des places libres** : « coûte » ne désigne pas
la file globale en propre. (a) Un poseur dont la file est vide vole celle des autres (le tour des
voleurs) : le résultat écrit, par poseur, les maillons qu'il a joués d'une autre chaîne que la
sienne, sur les seuls lots gardés (`table.foreign_links`). (b) Chaque pose et chaque prise écrit le masque de la bande, que
tous les participants partagent (`insert_owned`, `remove_owned`). (c) Les poseurs ne sont pas
épinglés et peuvent tomber sur des cœurs de niveaux différents : sur une machine d'un seul
niveau, `table.posters_on_one_level` le dit ; sinon le niveau de chaque poseur n'est pas lu (le
système ne donne le cœur d'un fil que par un appel que ce banc ne fait pas), et
`table.posters_level_why` le dit. Les poseurs se retrouvent à une barrière qui tourne au lieu de
dormir, son attente bornée par la limite d'attente : une barrière qui dort ferait partir chaque
poseur après son propre réveil, et les chaînes se chevaucheraient moins.

**Réglages du moteur de la partie** : aucun worker ; `task.attached_participants_max` au plus
grand de son défaut et de P.

**La règle de lecture**, écrite avant la mesure.

1. **Sur `develop`**, la série est un contrôle « A contre A » : il doit passer. Il publie le
   chiffre d'avant de chaque chemin, et les `contrasts` : `retake-4` contre `retake-1`,
   `retake-8` contre `retake-1`, dans chaque bâti.
2. **Ce qui décide** (point 2 (d) : le magasin ne se code que si la file globale coûte au-delà du
   bruit) : `first_slower` faux **et** `below_the_clock` faux, au p50 et au p99, dans les deux
   bâtis, pour 4 et pour 8 poseurs : partager la réserve ne coûte rien de lisible à une tâche ;
   **C3 (a) reste écrit, non codé**. `first_slower` vrai dans les deux bâtis (au p50 ou au p99) :
   le partage coûte ; l'écart est une **borne haute** de ce que C3 (a) peut gagner (il compte la
   file des places libres, mais aussi toute autre ligne que les poseurs partagent : les vols de
   (a), le masque de (b), les niveaux de (c) ; lire `foreign_links` et `posters_level_why` avec
   lui) ; C3 (a) peut
   se coder, et la mesure tête contre référence de la même partie dit sa part. Les deux bâtis en
   désaccord, un contraste non lu (`not_read_because`), ou `below_the_clock` vrai : la série se
   rejoue (N relevé pour l'horloge).
3. **C3 (b)** (l'ancien texte `043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs` (archive) point 1 (e)) se reprend avec ce chiffre : le temps d'une tâche à un
   poseur, `retake-1`, dit ce que coûte la fin d'une tâche ; une forme codée se mesure ensuite tête
   contre référence, par la même partie.

**Jouer la série** :

```
uptime
T3DD_ORDONNANCEUR_PART=retake T3DD_ORDONNANCEUR_HEAD=develop T3DD_ORDONNANCEUR_REFERENCE=develop \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --
```

Résultat : `bench/resultats/P1/ordonnanceur-reprise-poseurs-control.json`.

### Partie « fin d'une tâche » (`task-end`)

**La question** (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 34 ; ses termes, ceux du point 10 (2) ; au p99, la lecture
du point 30 (e)). Le lot `tasks-fin-sans-blocage` a fait de la fin d'une tâche de la réserve un
garde : une tâche qui panique rend sa place et réveille son attendeur. Sur le chemin d'une tâche
à charge fixe jouée sans nœud, le retour de `run_pooled` a gardé une instruction de plus (un saut)
que l'ancien code. Le mainteneur a choisi le 2026-12-02 « Fusionner, mesurer plus tard
(Recommandé) » — « Le lot est fusionné dès qu'il est relu. Ce point est mesuré dans la série de
mesures de nuit, au calme, avant la porte de P1 ; s'il coûte, on le corrige. » Cette partie est
cette mesure : ce saut coûte-t-il, au p50 ou au p99, au-delà du bruit ?

**Ce qui est mesuré.** Le programme de « poser puis reprendre » (`timed/src/retake.rs`), à un
seul poseur, sans autre fichier : un seul chemin, `retake-1`. Un ordonnanceur sans worker, la
sonde éteinte ; un fil du banc attaché en `Participant`, seul. Un lot : le premier maillon posé
dans sa boîte, hors du temps ; puis un seul appel de `pump`, chronométré d'un bloc (une lecture
de l'horloge avant, une après) : une chaîne de N tâches à charge fixe vides (`spawn_fixed`),
chacune posant la suivante dans la file locale du participant avant de revenir (`put`, la prise,
`run_pooled`, `finish`), en série, sans réveil. Les N tâches se comptent elles-mêmes (une ligne
de compteur au participant), jamais par `PumpReport::ran` ; un lot où il en manque est refusé
(issue 3). Sa valeur est le temps du lot divisé par N : ce que coûtent l'appel de `pump` et son
refus depuis une tâche (point 24) se divise par N, et le pas de l'horloge aussi
(`resolution_at_the_start` : 1,5 pas ÷ 16 384, environ 0,004 ns, sous un cycle de 0,271 ns). Le
seul écart d'interface des deux crates (le retour de `pump`) se comble par le trait privé de
`timed/src/pump.rs`. Le nombre de poseurs n'est pas un réglage de cette partie : « un participant
seul » est la forme que le point 10 (2) écrit ; `T3DD_ORDONNANCEUR_RETAKE_POSTERS` n'y est ni lu
ni écrit dans les réglages du résultat (`settings_by_variable`). Le résultat nomme la partie
`task-end` (`params.part`, `decision.part`) ; le programme mesuré reçoit à part la partie qu'il
joue (`params.program_part`, `retake`). Avec un seul poseur, la barrière de « poser puis
reprendre » ne fait rien attendre, et aucun maillon n'est joué hors de sa chaîne
(`table.foreign_links` vaut `[0]`).

**Les deux bâtis, fixes** (point 34 (b)) : **la tête** prend `crates/t3dd_tasks` au commit de
fusion de `tasks-fin-sans-blocage` dans `develop`, `1f911d2d9e00f16cb9bb3d25e9c58de17acf4c0f` ;
**la référence**, au premier parent de ce commit (le `develop` d'avant la fusion),
`11f3678b787a3f274c449886e2e9c315a6e5e34f`. Un lot fusionné ensuite qui touche `t3dd_tasks` ne
change rien à cette mesure, qui juge ce lot seul ; les autres crates sont celles du commit du
banc, dans les deux bâtis. **Le banc refuse** (sortie 2, avant le verrou et tout build), avec
toutes les raisons à la fois :
- un lancement de `task-end` sans `T3DD_ORDONNANCEUR_REFERENCE` donnée, contrôle comme mesure
  (un essai à blanc excepté) : la référence par défaut, la base commune de la tête et de
  `develop`, serait la tête elle-même une fois fusionnée, et la mesure deviendrait un contrôle
  sans le dire ;
- une tête qui n'est pas le commit `1f911d2d9e00f16cb9bb3d25e9c58de17acf4c0f` lui-même, essai
  à blanc compris ;
- pour la mesure seulement, une référence dont l'arbre de `crates/t3dd_tasks` n'est pas celui de
  `11f3678b787a3f274c449886e2e9c315a6e5e34f` (le contrôle ne compare aucune référence).

Ces deux commits sont écrits dans le banc (`TASK_END_HEAD`, `TASK_END_REFERENCE`,
`src/settings.rs`), avec leur provenance : le point 34 (b) les fixe. Un résultat sous le nom
publié ne peut donc venir que de ces deux crates. Les deux crates se bâtissent avec les autres
crates de `develop` du 2026-12-08 (`2d5ce452d`) : vérifié par l'essai à blanc du lot, qui a bâti
et joué les deux.

**La règle qui décide** : celle du banc (« La règle qui décide »), sur `retake-1` : au p50, la
médiane des valeurs de tous les lots de toutes les exécutions de chaque bâti et leur écart
interquartile ; au p99, la médiane des p99 des exécutions et l'écart interquartile de ces p99 ;
deux fois le plus grand écart interquartile, au pas de l'horloge divisé par N ; aucun seuil
relatif (DEC-130) ; un contrôle « A contre A » passé dans la même séance. **Ce que fait le
chiffre** (point 34 (c)) : **issue 1** (dans le bruit, ou plus rapide, au p50 et au p99) :
l'écart suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` depuis la fusion de `tasks-fin-sans-blocage` se ferme, et
le rapport de P1 donne les deux médianes, les deux p99 et leurs écarts interquartiles
(`paths[0]`) ; **issue 2** (plus lent au-delà du bruit, au p50 ou au p99) : une perte (DEC-080),
qui rouvre `run_pooled` avant la porte de P1 : un lot de correction le restructure (une forme qui
n'allonge aucun autre chemin ; celles du point 7 (3) déjà essayées ne comptent pas), relit son
code machine et rejoue cette mesure ; une perte qui reste va au mainteneur, par questionnaire
(DEC-088), et la porte de P1 ne se franchit pas sur une perte non tranchée ; **issue 3** (un lot
refusé, une exécution pas au repos, un contrôle absent ou refusé, le cas « sous la résolution de
l'horloge ») : la séance se rejoue au calme, contrôle compris. Un « plus rapide » ne prouve rien
ici : la partie juge un coût, pas un gain (`decision.head_faster_on` est écrit, sans autre
lecture).

**Jouer la mesure** : dans la série de mesures de nuit, au calme, avant la porte de P1 (les mots
du mainteneur), avec `ecs-L9` et `frame-L8`, **un seul banc à la fois**. Depuis la racine d'un
arbre propre de `develop` où ce banc est fusionné, `uptime` lu d'abord, **dans la même séance,
le contrôle d'abord, puis la mesure** :

```
uptime
# 1. Le contrôle « A contre A » : la tête contre elle-même, aux réglages de la mesure.
T3DD_ORDONNANCEUR_PART=task-end \
T3DD_ORDONNANCEUR_HEAD=1f911d2d9e00f16cb9bb3d25e9c58de17acf4c0f \
T3DD_ORDONNANCEUR_REFERENCE=1f911d2d9e00f16cb9bb3d25e9c58de17acf4c0f \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur -- \
  --output "bench/resultats/brut/ordonnanceur/controle-fin-$(date -u +%Y-%m-%d).json"
# 2. La mesure, seulement si le contrôle a passé (decision.control.passed : true).
T3DD_ORDONNANCEUR_PART=task-end \
T3DD_ORDONNANCEUR_HEAD=1f911d2d9e00f16cb9bb3d25e9c58de17acf4c0f \
T3DD_ORDONNANCEUR_REFERENCE=11f3678b787a3f274c449886e2e9c315a6e5e34f \
T3DD_ORDONNANCEUR_CONTROL="bench/resultats/brut/ordonnanceur/controle-fin-$(date -u +%Y-%m-%d).json" \
  cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --
```

Résultat : `bench/resultats/P1/ordonnanceur-reprise.json` (le nom publié de la partie, aux
défauts). Le jour UTC, un contrôle à rejouer, et l'effacement du dossier brut et de
`target/bench/ordonnanceur/` une fois le résultat versé : comme pour « tir » (« Jouer la
mesure »). **Durée** : estimée, pas mesurée ; comme « poser puis reprendre » à un seul chemin,
de l'ordre de 5 minutes par commande sur une machine calme, jusqu'à 15 si elle attend le calme ;
deux commandes : de l'ordre de 10 minutes, jusqu'à 30.

### Durée des parties neuves

Estimée, pas mesurée. Comme « tir » : les deux builds (environ 80 s ensemble sur une machine
chargée), la pause et l'attente du calme de `bench/shared`, puis vingt lancements. Un lot dure
de l'ordre de la demi-milliseconde (`bound-nodes` : 16 exécutions de 64 nœuds liés ;
`fine-grain` : 16 exécutions de 256 lots ; une rafale de 16 384 prises ; une chaîne de 16 384
tâches), plus, hors du temps, la mise en place de chaque lot (les portes, la boîte vidée, la
barrière des poseurs) : de l'ordre d'une à quelques secondes par lancement. **De l'ordre de 5
minutes par commande sur une machine calme, jusqu'à 15 si elle attend le calme ; « grain fin »,
« vol en rafale » et « fin d'une tâche » jouent deux commandes (le contrôle, puis la mesure) ;
« nœuds liés » et « poser puis reprendre » une seule.** Une partie à la fois, un banc à la fois.

### Pièges des parties neuves

- **Un worker lent à voir sa porte s'ouvrir** (« vol en rafale ») : les portes d'un lot s'ouvrent
  quand le compteur des lots ouverts dépasse le rang du lot, et ce compteur ne fait que croître :
  un worker en retard n'est jamais renfermé par le lot suivant (il prend sa porte suivante après).
- **Un réveil jugé inutile** : une pose ne réveille un worker que si le réveil semble valoir la
  peine ; tenu par une porte, un worker n'en réveille aucun autre ; le banc réveille donc les
  dormeurs (`prewake`), hors du temps, jusqu'à ce que chaque porte soit tenue.
- **Les compteurs du banc** sont un par place de participant (1 024 places) : un ordonnanceur qui
  en a plus est refusé au départ, jamais joué avec deux participants sur un compteur. Un balayage
  ne lit que les places de l'ordonnanceur du chemin.
- **Un conducteur absent qui attendrait sur un canal** serait réveillé par chaque pose : une pose
  dans sa boîte réveille son fil (`Thread::unpark`), et un canal endort le fil par ce réveil. Il
  attend donc sur une variable de condition du système, que ce réveil ne termine pas.
- **Des poseurs qui se volent** (« poser puis reprendre ») : voir `table.foreign_links` ; des
  vols nombreux disent que le contraste mesure aussi le tour des voleurs.
- **Le contraste n'est pas le gain** : `inbox-waiting` contre `inbox-away`, et `retake-<P>` contre
  `retake-1`, bornent un gain ; seule la tête codée contre sa référence le mesure.
- **Des poseurs donnés à une autre partie** : `T3DD_ORDONNANCEUR_RETAKE_POSTERS` n'est lu et
  contrôlé que pour « poser puis reprendre » (`retake`) ; donné pour une autre partie, « fin
  d'une tâche » comprise, il n'est ni lu ni contrôlé, et le résultat ne l'écrit pas.
