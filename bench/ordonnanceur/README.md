# Banc — ordonnanceur (partie « tir »)

Banc du moteur, pas un banc préparatoire : il mesure le code de `crates/t3dd_tasks`. Il naît du
lot `ordonnanceur-banc-tir` (`docs/plan/P1-lots.md`), qui avance une partie
d'`ordonnanceur-L6` par la décision du mainteneur du 2026-12-02, « Mesurer d'abord » — « On
écrit d'abord une mesure d'un tir de minuteur, et on décide sur le chiffre. » Ce qu'il mesure et
la règle qui décide sont arrêtés par `docs/design/ordonnanceur.md`, amendement 34, **point 30**
(qui précise le point 19 et reprend le cadre du point 10 (2)) ; la fiche n'y ajoute rien.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `05-criteres-chiffres.md` ; la promesse du point 19 (« les mêmes instructions au retour » d'un tir de minuteur), lue « pas plus lent, mesuré » par la règle du point 30 (e), et la fusion de `tasks-fin-sans-blocage` qui en dépend |
| **Chantier d'introduction** | P1 (avant la porte, par la décision « Mesurer d'abord ») ; `ordonnanceur-L6` le reprend et le garde |
| **Commande** | depuis la racine du dépôt, arbre propre : `T3DD_ORDONNANCEUR_HEAD=<révision> cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --`, le résultat écrit cette commande sans les variables, et les variables à part (`bench_settings`) (voir « Jouer la mesure ») |
| **Sortie** | `bench/resultats/P1/ordonnanceur-tir.json` avec les réglages par défaut ; une variante prend un autre nom (voir « Réglages ») ; les sorties de chaque lancement dans `bench/resultats/brut/ordonnanceur/<date>/launch-<rang>-<bâti>.json`, ignoré par git |
| **Durée** | voir « Durée » |

**Aucun résultat n'est publié.** Le banc est écrit et a passé une seule passe courte d'essai
(`--trial`, trois lots), qui prouve qu'il tourne et ne mesure rien. Sa mesure se joue sur la
tête finale de `tasks-fin-sans-blocage`, après la relecture complète du banc (DEC-078) et sa
conformité. Ses chiffres ne vaudront que pour la machine de mesure de ce jour-là : elle n'est
pas une machine de référence (DEC-148), et un chiffre d'une plateforme ne vaut pas pour une
autre.

## La question que le banc tranche

Le code d'un tir de minuteur de la tête d'un lot est-il plus lent que celui de sa référence,
au-delà du bruit, au p50 ou au p99, sur l'un des trois chemins que la lecture du code machine
a comptés ? Pour `tasks-fin-sans-blocage`, la lecture (aarch64, `game-release`) a compté par
tir 81, 66 et 92 instructions contre 82, 67 et 101 pour la base — comptées, pas mesurées
(`.claude/worktrees/comptes-rendus/tasks-fin-sans-blocage-relais-3-compte-rendu-2026-12-01.md`).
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
une période ; plusieurs fils ; « poser puis reprendre » une tâche de la réserve (la partie à
venir du lot `ordonnanceur-banc-reprise`).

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
`t3dd_tasks` change** (point 10 (2), point 30 (c)) :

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
`t3dd_topology`, et `t3dd_alloc` pour la ligne et la page avec lesquelles la topologie se lit),
de `bench/shared` et de `serde_json` : jamais d'une crate qui emploie l'interface neuve de la
tête (`t3dd_engine`).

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
  interquartiles), **avec pour pas de l'horloge le pas lu divisé par N** : la valeur d'un lot
  est une seule différence de deux lectures en nanosecondes entières, divisée par N, et tombe à
  l'arrondi près sur des multiples de ce pas réduit, si bien que le cas « sous la résolution de
  l'horloge » ne s'y lit qu'à cette échelle. Le pas pris est **le plus grand** de ceux que les
  lancements ont lus (`clock_step_ns` de `bench/shared`, une fois par lancement, hors des lots) :
  le plus prudent. Aucun seuil relatif (DEC-130).
- **Affichage** : sans objet (aucune fenêtre).

## La règle qui décide (point 30 (e)), écrite avant la mesure

Chemin par chemin, au p50 et au p99, la tête d'abord, la référence ensuite :

| Issue | Quand | Ce qui suit (le design) |
|-------|-------|--------------------------|
| **3 — le banc ne tranche pas** | un lancement pas au repos, un lot refusé, un chemin sans valeur d'un côté, le pas de l'horloge non lu ; puis la même crate des deux côtés (le contrôle « A contre A », qui ne compare rien) ; puis une mesure sans contrôle passé ; ou, sans perte ailleurs, un écart « sous la résolution de l'horloge » | la mesure se rejoue, N relevé si c'est l'horloge (K si une ronde est plus courte qu'un pas) ; aucune lecture par défaut ; s'il ne tranche toujours pas après une reprise, la question va au mainteneur, et le lot ne fusionne pas d'ici là |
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

1. **Un fichier est nommé** par `T3DD_ORDONNANCEUR_CONTROL`.
2. **Il se lit** : il existe et c'est du JSON ; son chemin se lit depuis le dossier courant,
   comme `--output`.
3. **C'est un résultat de ce banc** (`bench` vaut `ordonnanceur`).
4. **Il a tourné au même commit du banc que la mesure** (son `commit`) ; la mesure relit le sien
   sous le verrou de la machine, et s'arrête s'il a changé depuis ses réglages.
5. **Il dit « contrôle passé »** : `result.decision.control.passed` vaut exactement vrai.
6. **`bench/shared` ne l'a pas rangé en échec** : `integrity_problems` est une liste vide (une
   liste non vide dit que le commit ou l'arbre a changé, ou qu'un autre banc ou un programme
   mesuré tournait, pendant son lancement : `failed.json`) ; une enveloppe sans ce champ est
   refusée aussi.
7. **Son lancement était au repos** selon `bench/shared` (`machine_at_rest` vrai) : ce verdict
   s'écrit après la décision du banc, si bien qu'un contrôle peut dire « passé » sans avoir été
   au repos ; un essai (`--trial`) ne sert donc jamais de contrôle.
8. **Il écrit ses réglages par variable** (`bench_settings.settings_by_variable` est un objet) ;
   sans eux, une seule raison est donnée, pas une par réglage.
9. **Sa référence est sa tête** : `T3DD_ORDONNANCEUR_REFERENCE` y est écrit et vaut
   `T3DD_ORDONNANCEUR_HEAD`, deux commits résolus. C'est plus strict que « la même crate des deux
   côtés », qui fait d'un lancement un contrôle : un lancement dont la référence est un autre
   commit à la même crate se joue comme un contrôle, mais ne sert pas à une mesure.
10. **Tous ses autres réglages par variable valent ceux de la mesure**, sauf
    `T3DD_ORDONNANCEUR_REFERENCE` et `T3DD_ORDONNANCEUR_CONTROL` : la tête (donc « une autre
    tête »), la branche de base, le dossier de travail, les chemins, K, R, la période, la
    tolérance, les lots, les lots d'échauffement, les exécutions, le budget de `pump`, la
    fréquence d'un cycle ; chacun tel qu'en vigueur (un défaut écrit comme sa valeur ; la tête et
    la référence en commits, la branche de base sous son nom) ; un réglage absent d'un côté s'y
    lit nul.
11. **Les réglages de la partie « machine » valent ceux de la mesure** (`settings` de
    l'enveloppe, contre ceux en vigueur au départ de la mesure : le facteur du bruit, la limite
    de charge et les niveaux de cœurs, l'attente, la limite thermique, les compilateurs admis).
12. **Il est du jour de la mesure, en UTC** : le jour de son `date_utc` est le jour UTC du départ
    de la mesure (voir « Jouer la mesure »).
13. **Il a tourné sur la même machine que la mesure** : le champ `machine` de son enveloppe,
    entier (le modèle, la puce, les cœurs de performance et d'efficacité, la mémoire, le
    système, sa version et sa construction), vaut ce que `bench/shared` lit de cette machine au
    départ de la mesure, par la même fonction que celle qui écrit l'enveloppe
    (`bench_runner::machine_facts`). Une mise à jour du système entre le contrôle et la mesure
    suffit donc à refuser le contrôle.

Ce que la mesure lit en clair (ses réglages par variable, ceux de la partie « machine », sa
machine) est comparé **sous le même masquage que l'enveloppe écrite** (`hide_personal` : le
dossier personnel, le nom d'utilisateur, le dossier temporaire), sans quoi un dossier de travail
ou une valeur relevée qui les contient ferait refuser toute mesure.

**« Juste avant » et « dans la même séance »** : le banc ne tient que ce qu'il peut vérifier (le
fichier existe au départ de la mesure, donc le contrôle la précède ; la même machine, le même
jour, le même commit du banc, la même tête et les mêmes réglages). **L'ordre de la séance reste à
qui la conduit** : le contrôle joué juste avant la mesure, dans la même séance, rien entre les
deux ; les treize conditions ne le remplacent pas, elles refusent seulement ce qui le contredit à
coup sûr. **Le résultat de la mesure garde son contrôle entier**, sans dépendre d'un fichier
qui part avec le dossier brut : `decision.control.control` (et `bench_settings.control.control`)
recopie la date du contrôle, son commit du banc, sa tête, sa décision et, par chemin, ses
lectures au p50 et au p99 ; `read_from` ne fait que dire d'où il a été lu pendant la séance.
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
(`launches[].paths[].scheduler_config`, la forme `Debug` de `SchedulerConfig`), et une fois par
bâti (`scheduler_config.head`, `scheduler_config.reference`), avec `same_in_both_builds` : le
banc ne change que la crate, et un défaut qui diffère entre les deux crates s'y voit.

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

Le banc lit le pas de l'horloge à son départ et **refuse une mesure** (sortie 2) dont un chemin
ne tient pas la condition ; un essai l'écrit seulement (`resolution_at_the_start`). Aux défauts, avec le pas de
41,67 ns de l'horloge de 24 MHz de la machine du moment :

| Chemin | N | 1,5 pas ÷ N | Un cycle à 3 696 MHz |
|--------|---|-------------|----------------------|
| `periodic-given`, `periodic-derived` | 16 × 1 024 = 16 384 | 0,0038 ns | 0,271 ns |
| `one-shot` | 1 024 | 0,061 ns (environ 0,23 cycle : le rapport atteint sur ce chemin, où N = K est au plus 1 024) | 0,271 ns |

**Le nom d'une variante.** Un lancement qui ne joue pas les trois chemins, ou qui change K, R,
la période ou la tolérance, prend un autre nom que le nom publié
(`ordonnanceur-tir-<chemins>-timers-rounds….json`) : une mesure plus étroite ne prend jamais le
nom publié. Un contrôle « A contre A » (la même crate des deux côtés) prend en plus la partie
`control` (`ordonnanceur-tir-control.json` aux défauts). Pour rejouer la mesure publiée sur une
autre tête, donner `--output`.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| valeur d'un lot | ns par tir | temps du lot (une lecture d'`Instant` avant, une après) divisé par N = R × K |
| `p50_ns`, `p99_ns`, `iqr_ns` (de `head`, `reference`) | ns par tir | 50ᵉ et 99ᵉ centiles et écart interquartile (3ᵉ moins 1ᵉʳ quartile) des valeurs de tous les lots gardés de tous les lancements d'un bâti, pour un chemin ; la règle lit au p50 la médiane et cet écart |
| `p99_of_each_execution_ns` | ns par tir | le p99 de chaque lancement d'un bâti, tiré de ses seuls lots gardés |
| `summary` (de chaque chemin d'un lancement) | ns par tir | `count`, `p50_ns`, `p99_ns`, `q1_ns`, `q3_ns`, `iqr_ns`, `min_ns`, `max_ns` des lots gardés de ce lancement ; sans lot, chacun `null` (non mesuré), seul `count` à 0 |
| `p99_of_the_executions` | ns par tir | la médiane (`p50_ns`) et l'écart interquartile (`iqr_ns`) de ces p99 : ce que la règle lit au p99 |
| `threshold_ns` | ns par tir | seuil de la règle du bruit entre les deux bâtis (`noise_threshold`) |
| `tick_ns` | ns par tir | le pas de l'horloge (le plus grand lu) divisé par N |
| `decision.issue` | 1, 2 ou 3 | l'issue du point 30 (e) |
| `decision.control` | | pour le contrôle : `passed`, `failed_on`, `below_the_clock_on` ; pour une mesure : `accepted`, `read_from` (d'où il a été lu), et `control` (ce qu'elle en garde : date, commit, tête, décision, lectures par chemin) ou `why_not` s'il ne sert pas |
| `launches[].paths[].table` | nombres | ce que la table a compté après le chemin (rondes, tirs, périodes sautées) : un contrôle, pas une mesure |

## Comparaison avec Unreal

Sans objet : le banc compare deux états du code du moteur.

## Format du résultat

L'enveloppe commune de `bench/shared` (`t3dd.bench-run.v1` : machine, système, commit,
commande, date, réglages, `machine_at_rest`, conditions avant et après), et le résultat du banc :
`decision`, `paths` (par chemin : `head`, `reference`, `p50`, `p99`, ou `not_read_because`),
`noise_rule`, `clock_step_ns`, `bench_commit`, `toolchain`, `cpu_level`, `build` (la ligne de
build, à rejouer depuis la racine d'une copie), `profile`, `compiled` (ce que chaque bâti dit
avoir reçu), `launch_order`, `launches` (rang, bâti, au repos ou pourquoi pas, résumé de chaque
chemin, lot refusé), `designed_not_measured_here`. Les réglages du banc (`bench_settings`)
écrivent les deux révisions (nom, commit, arbre de `crates/t3dd_tasks`), si les deux bâtis ont
la même crate (`same_crate_both_sides` : le contrôle « A contre A », qui ne doit lire que du
bruit), le contrôle (`control`) et chaque réglage du banc par sa variable, tel qu'en vigueur
(`settings_by_variable`, ce que la mesure compare à son contrôle).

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
et joués par chaque commande. Le résultat versé (il garde son contrôle entier), effacer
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
