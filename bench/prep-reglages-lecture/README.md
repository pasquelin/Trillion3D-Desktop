# Banc — prep-reglages-lecture

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé pour `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (T-REG-5, §3.9, §3.19, §8, §12) par la seconde
passe du 2026-11-18 (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Seconde passe
(2026-11-18) : `bench/prep-reglages-lecture/` (T-REG-5) » : la demande fait foi ; ligne du banc
dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8). Il ne mesure que la bibliothèque standard et une bibliothèque
tierce, `arc-swap` ; il ne contient aucune logique du moteur et n'entre dans aucune crate. La
copie publiée y est **modélisée** : un champ ordinaire d'une structure, comme le design la décrit
(§12) ; ce n'est pas le code du moteur, qui n'existe pas encore.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; la preuve chiffrée de T-REG-5 (MUST) ; la contribution de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` à C-2 (aucune allocation par passe) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-reglages-lecture/Cargo.toml --target-dir target/bench/prep-reglages-lecture --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-reglages-lecture.json` avec les réglages par défaut ; dès qu'un réglage de la mesure diffère de son défaut, le résultat prend un autre nom (« Réglages », « Variantes ») ; sorties brutes (journal du build, un JSON par nombre de lecteurs et toutes ses passes) dans `bench/resultats/brut/prep-reglages-lecture/<date>/`, ignoré par git |
| **Durée** | **non mesurée** : estimée à une dizaine de minutes sur une machine calme, jusqu'à une vingtaine avec l'attente d'une machine calme (voir « Durée ») |

**Pas encore mesuré.** Le banc est écrit et a passé un essai à blanc ; aucun chiffre n'est publié.
Il passe d'abord la relecture complète (DEC-078) et la conformité, puis se mesure seul sur la
machine. Ses chiffres ne vaudront que pour la machine qui les aura pris : elle n'est pas une
machine de référence (DEC-148), et aucun chiffre d'une plateforme ne vaut pour une autre.

## La question que le banc tranche

Lire un réglage dans une boucle chaude par un champ de la **copie publiée** (une structure de
champs ordinaires, sans mutabilité intérieure, prise une fois par exécution du système) ne
coûte-t-il qu'un chargement mémoire, face à ses rivales : la lecture atomique (`AtomicU64`), le
verrou de lecture (`RwLock`) et `arc-swap` 1.9.5 ?

## Ce que le banc mesure

Une boucle qui parcourt une colonne de valeurs `f32` et écrit chaque valeur multipliée par le
réglage dans une seconde colonne (`y[i] = x[i] × réglage`), le réglage lu **à chaque élément**,
de six façons :

| Id | Lecture du réglage | Écritures du réglage |
|----|--------------------|----------------------|
| `R0` | témoin : une valeur dans une variable locale, passée une fois par `std::hint::black_box` avant la boucle | aucune |
| `R1` | **copie publiée** : une `&Published` prise une fois par passe, son champ lu dans la boucle (le compilateur peut le garder dans un registre : c'est ce que le design attend) | entre deux passes seulement, en exclusif, par le meneur (comme l'étape 1c, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/167-reglages-lire-sans-cout.md` §3.9) : jamais pendant une lecture |
| `R2-relaxed` | `AtomicU64::load`, ordre `Relaxed`, à chaque lecture | par un thread écrivain, pendant les lectures (`store`, ordre `Release`) ; sa toute première écriture remet la valeur déjà en place et n'est pas comptée : elle donne seulement à `arc-swap` sa place sur ce thread, hors du calendrier |
| `R2-acquire` | `AtomicU64::load`, ordre `Acquire`, à chaque lecture (pour information, comme la demande le dit) | idem |
| `R3` | `RwLock::read` à chaque lecture | idem (`RwLock::write`) |
| `R4` | `ArcSwap::load` de `arc-swap` 1.9.5 à chaque lecture | idem (`ArcSwap::store` d'une des deux valeurs préparées avant la série : aucune allocation par écriture, le meilleur cas d'`arc-swap`) |

Chaque forme a sa **boucle de référence** (`reference_*`, `timed/src/forms.rs`) : la plus
courte qui lit le réglage à sa façon, une fonction que le compilateur n'insère pas dans
l'appelant, dont les arguments sont ceux d'un système (une colonne qu'il écrit, une source qu'il
lit). Le compilateur sait donc d'elles ce qu'il saurait d'un système. La même pour toutes, au
mode de lecture près.

Chaque forme autre que `R0` tourne sous trois **écrivains** : `none` (aucune écriture), `rate`
(une écriture par pas, à 120 pas par seconde par défaut, DEC-116), `continuous` (sans arrêt : le
pire cas des rivales). `R0` tourne une fois, sans écrivain : il n'a rien à écrire. Les écritures
de `R1` ne se font qu'entre deux passes ; sous `rate`, le meneur écrit entre deux passes quand
une échéance de pas est passée ; sous `continuous`, entre chaque deux passes.

Puis il lit les chiffres contre la règle de la demande (`result.readings`, voir « Règle de
décision ») : il dit si `R1` est dans le bruit de `R0`, publie `R2` à `R4` face à `R1`, et
l'effet de l'écrivain sur chaque forme. Il ne décide rien : l'architecte lit.

Il ne mesure pas : le coût d'obtenir la référence de la copie publiée (l'accès à une ressource
de l'ECS, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md` §3.10, payé une fois par exécution d'un système, mesuré par les bancs de
l'ECS ; ici un verrou du banc en tient lieu, pris hors de la mesure du temps) ; l'application
d'une version à l'étape 1c, la résolution, la bascule de profil (banc annoncé `bench/reglages`,
après l'implémentation, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/172-reglages-plan-de-tests-et-de-mesures.md` §12) ; le code du moteur.

### Le meneur, les lecteurs, l'écrivain

Une **série** est une forme sous un écrivain. Une exécution d'une série lance un thread par
lecteur, chacun sur **sa** colonne, plus, pour `R2` à `R4` sous `rate` ou `continuous`, un thread
écrivain. Qui écrit se décide en un seul endroit, d'après la forme et l'écrivain
(`Writing::of`, `timed/src/harness.rs`) : personne, le meneur, ou un thread à part. Le thread du
programme est le **meneur** : il lance chaque passe pour tous les
lecteurs à la fois et attend qu'ils l'aient finie (deux barrières `std::sync::Barrier`, où les
threads dorment au lieu de tourner : aucun cœur pris par l'attente), puis écrit `R1` s'il le faut.
Sous `rate`, l'écrivain à part dort jusqu'à son pas suivant (`park_timeout`) ; l'arrêt de la série
le réveille aussitôt (`unpark`), pour que la durée de ses écritures finisse avec la série.
Un lecteur prend sa source (la valeur de `R0`, la référence de `R1`), puis chronomètre **la boucle
seule** ; les allocations de son thread sont comptées sur toute la passe, prise de la source
comprise.

Pour `R1`, la copie publiée est derrière un verrou de lecture du banc : il tient lieu de
l'ordonnanceur du moteur, qui donne la référence à un système et tient tout écrivain dehors tant
qu'un système la tient. Le lecteur le prend une fois par passe, **hors du temps mesuré** ; le
meneur le prend en écriture entre deux passes, quand aucun lecteur ne le tient. Dans la boucle,
`R1` ne voit qu'une `&Published` ordinaire. La copie est sur une ligne de cache à elle, dans le
verrou (`RwLock<Line<Published>>`) : un lecteur qui lâche le verrou écrit son compteur, qui ne
partage donc jamais la ligne du champ qu'un autre lecteur lit encore, chronométré.

### Dépendances

| Paquet | Version | Licence | Où | Pourquoi |
|--------|---------|---------|----|----------|
| `arc-swap` | 1.9.5 | MIT OR Apache-2.0 | programme mesuré | `R4`, la rivale que la demande nomme ; **dans ce banc seulement**, jamais dans le workspace |
| `rustversion` | 1.0.23 | MIT OR Apache-2.0 | programme mesuré | tiré par `arc-swap` |
| `allocation-counter` | 0.8.1 | MIT/Apache-2.0 | programme mesuré | les allocations de chaque passe, comptées sur le thread qui les fait (la version que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` retient pour le compte par thread, Q-E2) ; il pose son propre allocateur global, sans `unsafe` chez nous |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | les deux | paramètres et résultats |
| `gdt-cpus` | 0.2606.1, sans options par défaut | MIT OR Apache-2.0 | commande | les niveaux de cœurs, lus au départ (la version de DEC-108 et des autres bancs de P1) |
| `bench-runner` | `bench/shared` | — | les deux | la partie « machine » (commande) ; le pas de l'horloge (programme mesuré) |

Licences contrôlées par `cargo deny check bans licenses sources` avec le `deny.toml` du dépôt,
dans l'étape `tools/check.sh bench`, pour la commande et pour le programme mesuré.

## Charge

- **Colonnes** : une par lecteur, de 10⁶ valeurs `f32` par défaut (la demande : « proposé »),
  tirées d'une graine (SplitMix64) dans [1, 2] ; une colonne d'écriture de même longueur, remplie
  de 1,0 (et non de zéros) pour que chacune de ses pages soit touchée avant toute mesure. Toutes
  faites une fois au lancement, avant toute série.
- **Valeurs écrites** : 1,0 puis 2,0, en alternance (constantes de la charge, ci-dessous).
- **Lecteurs** : par défaut 1, la moitié et la totalité des processeurs logiques du niveau de
  cœurs le plus rapide, **lus au départ** par `gdt-cpus` (DEC-148 ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/172-reglages-plan-de-tests-et-de-mesures.md` §12, « Question
  ouverte de la fiche de banc : réponse ») : sur le M2 Max de la mesure du moment, 1, 4 et 8, les
  valeurs du design. Une machine à un seul niveau prend tous ses cœurs ; un niveau d'un cœur donne
  1 seul. Si `gdt-cpus` ne lit pas les niveaux, tous les processeurs logiques, et le résultat le
  dit (`bench_settings.topology.read_with`).
- **Niveaux lus ou non** : `bench_settings.topology.levels_read` vaut `true` quand `gdt-cpus` a lu
  les niveaux de cœurs, `false` quand tous les processeurs logiques ont été comptés comme un seul
  niveau ; c'est lui que suivent les mots de `designed_not_measured`.
- **Caches et page, lus au départ** (DEC-148) : `gdt-cpus` lit, pour chaque genre de cœur présent,
  la taille et la ligne du cache L1 de données, du cache L1 d'instructions et du L2, et la taille
  de chaque domaine L3 (`bench_settings.topology.caches`). La ligne qui compte est
  `bench_settings.topology.cache_line_bytes` (sinon `cache_line_unread` dit pourquoi), lue selon
  le système (`cache_line_read_with`) :
  - **sur macOS, par le banc lui-même** (`sysctl -n hw.cachelinesize`, comme `prep-memoire`) :
    quand cette lecture échoue, `gdt-cpus` met 64 sans le dire (`platform/macos/cpu.rs`,
    `unwrap_or(64)`) ; le banc ne prend pas cette valeur devinée, et une lecture qui échoue, un
    texte qui n'est pas un nombre ou zéro font une ligne « non lue ». Les lignes que
    `bench_settings.topology.caches` écrit pour chaque cache viennent, elles, de `gdt-cpus` ;
  - **ailleurs, par `gdt-cpus`**, la ligne la plus large de ses caches. D'après sa source : sous
    Linux, `coherency_line_size` de chaque cache dans sysfs, 0 quand il ne se lit pas ; sous
    Windows, la taille de ligne que le système donne pour chaque cache (`LineSize`). **Un seul
    cache d'un genre de cœur présent qui donne une ligne de 0 alors que sa taille est lue suffit à
    faire une ligne « non lue »**, même si les autres caches en donnent une : la ligne manquante
    pourrait être la plus large. Un cache dont ni la taille ni la ligne ne sont lues ne dit rien ;
    si aucun cache ne donne de ligne, la ligne est non lue aussi.

  La page de la mémoire est lue par `getconf PAGESIZE`
  (`bench_settings.topology.page_bytes`, sinon `page_unread`) : écrite, aucune règle ne la lit.
  **Une ligne non lue refuse le lancement dès la lecture des réglages**, avant le verrou et le
  build (sortie 2, `line_read`). **Une ligne plus large que l'alignement des sources le refuse
  après le build**, avant toute mesure (sortie 2), comme `prep-memoire` : le programme mesuré dit
  l'alignement qu'il donne à chaque source (`--describe`, `own_line_bytes`), et la commande le
  compare à la ligne lue (`lines_hold`). Sur le M2 Max de la mesure du moment, le dernier essai à
  blanc a lu par `sysctl -n hw.cachelinesize` une ligne de 128 octets (et `gdt-cpus`, 128 octets
  pour chaque cache des deux genres de cœurs), et une page de 16 384 octets.
- **Séries** : par nombre de lecteurs, 16 (`R0` une fois, cinq formes sous trois écrivains),
  lancées dans un même processus du programme mesuré, un processus par nombre de lecteurs.
- **Tours** : les passes gardées de chaque série sont partagées en cinq tours ; chaque tour
  exécute toutes les séries dans un ordre tiré de la graine, pour qu'une dérive lente de la
  machine (chaleur, autres programmes) tombe sur toutes de la même façon, et que `R0` et `R1`
  alternent.

## Protocole

- **Build** : le programme mesuré (`timed/`) en profil `release` du dépôt, répété par `--config`
  (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = 3`, sans assertions de
  débogage), sans instrumentation (DEC-094), pour l'hôte et au niveau de CPU de la machine, tous
  deux lus sur elle (`bench_runner::machine_cpu`) : jamais supposés. Le programme dit ce pour quoi
  il a été compilé (`--describe`) ; la commande le contrôle par le contrôle commun
  (`CpuLevel::check_described`), puis par le sien (pas d'assertions de débogage). Les extensions
  contrôlées comptent `rcpc` et `lse`, qui changent les instructions des rivales atomiques sur
  aarch64. Rust 1.100.0 (`rust-toolchain.toml`, DEC-118). La ligne du build est écrite dans le
  résultat (`result.build`) et se rejoue telle quelle. Depuis le 2026-12-07, le build est celui
  commun de `bench/shared` : quand aucune extension relevée ne diffère du niveau par défaut, une
  ligne le dit sur la sortie d'erreur (« the check cannot tell native (the level … plus its
  gap) from the default: no reported feature differs ») ; ce que le programme dit avoir reçu
  (`compiled`) et le niveau lu (`cpu`) sont gardés avant le contrôle de `lines_hold`, qui refuse
  ensuite comme avant. Ce que le programme dit avoir reçu (`--describe`) porte aussi sa stratégie
  de panique (`panic`), qui ne change rien de mesuré.
- **Machine** : la partie « machine » de `bench/shared` (verrou, refus, pause de 60 s après le
  build, attente d'une machine calme, conditions avant et après, un seul JSON) ; les conditions
  sont relevées aussi après chaque nombre de lecteurs. Machine pas au repos : mesurée quand même
  si l'agent qui conduit le chantier le décide, et le résultat le dit (`machine_at_rest`, charge
  avant et après, DEC-103).
- **Échauffement** : au début de chaque exécution d'une série (chaque tour), 10 passes non
  gardées au plus, arrêtées passé 1 s depuis la première (une au moins). Il met les colonnes dans
  les caches et donne à `arc-swap` sa place sur chaque thread (sa première lecture alloue). Une
  mesure en demande une au moins (`…_WARMUP_PASSES` vaut 1 au moins) : sans elle, cette
  allocation tomberait dans une passe gardée de `R4`. Seul un essai à blanc peut s'en passer.
- **Répétitions** : 100 passes gardées par lecteur et par série, au plus, en cinq tours ; une
  série s'arrête passé 60 s de passes gardées (12 s par tour, une passe gardée au moins par tour),
  et le résultat le dit (`cut_short`, `series_cut_short`).
- **Statistique** : par série, les durées de passe de tous les lecteurs et de tous les tours,
  mises ensemble : médiane, quartiles et écart interquartile, p99, moyenne, plus petite et plus
  grande ; les mêmes rapportées à une lecture (divisées par la longueur de la colonne) ; la
  médiane de chaque lecteur. Jamais le meilleur essai.
- **Comparer deux options** : la règle du bruit commune (`bench_runner::noise_gap`, DEC-103), sur
  les médianes des durées de passe, avec le pas de l'horloge lu au début de chaque lancement
  (`clock_step_ns`, cas « sous la résolution de l'horloge » compris) ; un écart dans le bruit
  s'écrit « in the noise » ; tout écart au-delà du bruit se dit, sans seuil relatif (DEC-130).
  Le texte de la règle est écrit dans le résultat (`result.noise_rule`).
- **Affichage** : sans objet.

## Règle de décision

Écrite avant la mesure (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/172-reglages-plan-de-tests-et-de-mesures.md` §12 ; demande, « Règle de décision ») : **publié sans
seuil** ; la copie publiée ne doit coûter qu'un chargement : un écart **au-delà du bruit entre
`R1` et `R0`** se dit et se corrige avant la porte (l'architecte en cherche la cause, par exemple
un champ que le compilateur ne peut plus garder dans un registre). `R2` à `R4` sont publiés : ils
sont la preuve chiffrée que T-REG-5 demande.

Ce que le résultat en écrit (`result.readings`) :

| Champ | Ce qu'il dit |
|-------|--------------|
| `r1_costs_one_load_only` | vrai si aucune série de `R1` n'est plus lente que `R0` au-delà du bruit, à aucun nombre de lecteurs ni sous aucun écrivain ; faux sinon ; « not readable: the control R0 is suspect » dès qu'une série de `R1` est plus rapide que `R0` au-delà du bruit (`control_holds` faux : rien ne se lit contre ce témoin) ; « not measured » sans `R0` |
| `control_holds` | vrai si aucune série de `R1` n'est plus rapide que `R0` au-delà du bruit ; faux sinon : le témoin est alors faussé (rien ne coûte moins qu'une valeur dans un registre), et rien ne se lit contre lui avant que la cause soit trouvée ; « not measured » sans `R0` |
| `r1_dearer_than_r0` | les séries de `R1` plus lentes que `R0` au-delà du bruit : celles que l'architecte doit expliquer et corriger |
| `r1_cheaper_than_r0` | les séries de `R1` plus rapides que `R0` au-delà du bruit (verdict « R1 lower: the control R0 is suspect ») : le témoin à expliquer |
| `r1_against_r0` | pour chaque nombre de lecteurs et chaque écrivain de `R1` : le verdict (sur les médianes des durées de passe), les médianes par lecture, l'écart et le seuil du bruit par lecture (lus dans `read_ns`, tel que le programme mesuré l'écrit), le rapport |
| `rivals_against_r1` | chaque rivale face à `R1` sous le même écrivain : verdict et rapport |
| `writer_effect` | chaque forme sous `rate` et sous `continuous` face à elle-même sans écrivain : l'effet de l'écrivain sur les lecteurs |
| `series_with_allocations` | les séries dont une passe gardée a alloué (attendu : aucune) |
| `series_cut_short` | les séries arrêtées par leur limite de temps |

Une lecture dont l'une des deux séries, ou l'un de ses chiffres, manque s'écrit partout de la même
façon : « not measured: a series or its figures absent ».

## Réglages

Chaque réglage est une variable d'environnement, avec un défaut ; posée mais incomprise, elle
arrête le lancement avant le moindre build (sortie 2). Ceux de la partie « machine » sont ceux de
`bench/shared/README.md`.

| Variable | Défaut | Rôle |
|----------|--------|------|
| `T3DD_PREP_REGLAGES_LECTURE_FORMS` | `R0,R1,R2-relaxed,R2-acquire,R3,R4` | formes mesurées |
| `T3DD_PREP_REGLAGES_LECTURE_WRITERS` | `none,rate,continuous` | écrivains (sauf pour `R0`, toujours sans écrivain) |
| `T3DD_PREP_REGLAGES_LECTURE_READERS` | `auto` | nombres de lecteurs : `auto` (1, la moitié et la totalité du niveau le plus rapide, lus) ou une liste |
| `T3DD_PREP_REGLAGES_LECTURE_COLUMN_LENGTH` | 1000000 | valeurs de la colonne de chaque lecteur |
| `T3DD_PREP_REGLAGES_LECTURE_RATE_HZ` | 120 | pas par seconde de l'écrivain `rate` (DEC-116) |
| `T3DD_PREP_REGLAGES_LECTURE_PASSES` | 100 | passes gardées par lecteur et par série, au plus ; 10 au moins pour une mesure, 1 pour un essai |
| `T3DD_PREP_REGLAGES_LECTURE_WARMUP_PASSES` | 10 | passes d'échauffement par exécution d'une série, au plus ; 1 au moins pour une mesure, 0 permis pour un essai |
| `T3DD_PREP_REGLAGES_LECTURE_WARMUP_LIMIT_MS` | 1000 | passé ce temps depuis la première passe d'échauffement, aucune autre ne part (une au moins) |
| `T3DD_PREP_REGLAGES_LECTURE_ROUNDS` | 5 | tours entre lesquels les passes gardées se partagent ; pas plus que les passes |
| `T3DD_PREP_REGLAGES_LECTURE_SERIES_LIMIT_S` | 60 | passé ce temps de passes gardées, une série ne lance plus de passe (partagé entre les tours) |
| `T3DD_PREP_REGLAGES_LECTURE_SEED` | 20261118 | graine des colonnes et de l'ordre des séries |
| `T3DD_PREP_REGLAGES_LECTURE_CLOCK_CHANGES` | la valeur de `T3DD_BENCH_CLOCK_STEP_CHANGES` (1000 par défaut) | changements de l'horloge lus pour son pas ; de 1 à 1000000, les bornes du réglage commun : une valeur hors bornes est refusée au départ (statut 2), par son nom |

Le résultat écrit tous les réglages effectifs, ceux du banc (`bench_settings`) et ceux de la
partie « machine » (`settings`), les niveaux de cœurs lus (`bench_settings.topology`) et les
variables d'environnement du build (`bench_settings.build_environment`) ;
une variable qui changerait le build derrière son niveau et son profil (`RUSTFLAGS`,
`CARGO_PROFILE_*`…) est refusée.

**Variantes.** Le résultat ne prend jamais le nom du résultat publié dès qu'un réglage de la
mesure diffère de son défaut. Ces réglages changent le nom, dans cet ordre :

| Réglage | Partie du nom |
|---------|---------------|
| `…_FORMS` (pas toutes) | les formes, `-r0-r1` |
| `…_WRITERS` (pas tous) | les écrivains, `-none` |
| `…_READERS` (posé, pas `auto`) | `-readers-1-8` |
| `…_COLUMN_LENGTH` | `-column-<valeur>` |
| `…_RATE_HZ` | `-rate-<valeur>` |
| `…_SEED` | `-seed-<valeur>` |
| `…_PASSES` | `-passes-<valeur>` |
| `…_ROUNDS` | `-rounds-<valeur>` |
| `…_WARMUP_PASSES` | `-warmup-<valeur>` |
| `…_WARMUP_LIMIT_MS` | `-warmup-limit-<valeur>` |
| `…_SERIES_LIMIT_S` | `-series-limit-<valeur>` |

Exemple : `bench/resultats/P1/prep-reglages-lecture-r0-r1-none-readers-1-8-passes-40.json`. Seul
`…_CLOCK_CHANGES` garde le nom publié : il décrit l'horloge, pas la mesure. Les réglages de la
partie « machine » (`T3DD_BENCH_*`) le gardent aussi : ils disent quand la mesure part, pas ce
qu'elle mesure, et le résultat les écrit.

### Constantes de la charge

| Constante | Valeur | Pourquoi ce n'est pas un réglage |
|-----------|--------|----------------------------------|
| valeurs écrites (`forms::WRITTEN`) | 1,0 puis 2,0 | deux puissances de deux : la colonne, dans [1, 2], reste normale et finie une fois multipliée, et aucune valeur de la boucle ne prend le chemin lent d'un flottant sous-normal ; elles ne changent rien de ce que le banc lit tant qu'elles gardent la colonne normale |
| intervalle des valeurs de la colonne | [1, 2] | même raison |
| alignement des sources (`forms::Line`) | 128 octets | chaque source seule sur sa ligne de cache. Une constante du type (`repr(align)` prend un littéral), qui ne suppose rien de la machine : la ligne est lue au départ, et une ligne plus large (certaines puces aarch64 de serveur ont des lignes de 256 octets) ou non lue refuse le lancement (« Charge », « Caches et page ») |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| durée d'une passe (`pass_ns`) | ns | `Instant::now()` après la boucle moins avant, sur un lecteur, pour toute la colonne ; médiane, quartiles, écart interquartile, p99, moyenne, plus petite, plus grande, sur toutes les passes gardées de tous les lecteurs ; sans passe, chacun `null` (non mesuré), seul `count` à 0 |
| durée d'une lecture (`read_ns`) | ns | les mêmes, divisées par la longueur de la colonne : ce que coûte un élément, lecture du réglage comprise |
| médiane par lecteur (`pass_p50_ns_per_reader`) | ns | la médiane de chaque lecteur : un lecteur placé sur un cœur plus lent s'y voit |
| allocations par passe (`allocations`) | nombre | comptées par `allocation-counter` sur le thread du lecteur, sur toute la passe : passes, passes avec au moins une allocation, total, plus grand nombre dans une passe ; attendu : 0 |
| allocations de l'écrivain (`allocations.writer_after_its_first_write`) | nombre | sur le thread écrivain de `R2` à `R4`, après sa première écriture |
| écritures (`writes`) | nombre, par seconde | celles de l'écrivain ou du meneur, sur la durée de l'exécution |
| pas de l'horloge (`clock_step_ns`) | ns | lu au début de chaque lancement (`bench_runner::clock_step_ns`) |

## Comparaison avec l'app de référence

Sans objet : banc préparatoire.

## Format du résultat

Le JSON de `bench/shared` (machine, OS, commit, commande, date, réglages, conditions avant et
après, `machine_at_rest`), et sous `result` :

| Champ | Contenu |
|-------|---------|
| `toolchain`, `resolved_versions` | `rustc`, `cargo`, et la version et la licence de `arc-swap`, `allocation-counter`, `rustversion`, `serde_json` |
| `cpu_level`, `build`, `compiled` | le niveau de CPU lu et la ligne du build ; ce pour quoi le programme a été compilé |
| `noise_rule` | le texte de la règle du bruit commune, puis ce qui est propre au banc |
| `readings` | la lecture de la règle de décision (ci-dessus) |
| `designed_not_measured` | ce que cette machine ne peut pas mesurer (ci-dessous), chaque entrée `measured: false` |
| `launches` | un par nombre de lecteurs : `readers`, `result.clock_step_ns`, `result.series` (une entrée par série, les métriques ci-dessus, `warmup_passes_per_run`, `kept_passes_per_reader`, `cut_short`, `written_by`), et les conditions de la machine après le lancement |

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| `R1` face à `R0` | aucun seuil : un écart au-delà du bruit se dit et se corrige avant la porte | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/172-reglages-plan-de-tests-et-de-mesures.md` §12 ; DEC-103, DEC-130 |
| `R2` à `R4` | aucun : publiés | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/172-reglages-plan-de-tests-et-de-mesures.md` §12 |
| allocations par passe | 0 attendu ; un écart est listé, pas jugé ici | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/172-reglages-plan-de-tests-et-de-mesures.md` §12 (C-2) |

## Conçu, non mesurable ici

Écrit dans le banc, et dit dans le résultat comme non mesuré (`result.designed_not_measured`,
DEC-142, DEC-148) :

- **x86-64** (l'architecture que la machine n'a pas) : l'ordre de la mémoire y diffère ; la copie
  publiée ne dépend d'aucun ordre (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/169-reglages-le-multijoueur-par-defaut-reglage.md` §3.19), les rivales atomiques si. Le banc se
  construit et tourne tel quel **sur un Mac x86-64**. Sur un autre système (Linux, Windows), le
  programme mesuré et la commande sont portables, mais la partie « machine » de `bench/shared` lit
  des outils de macOS (`sysctl`, `pmset`, `notifyutil`) : il faudrait d'abord lire autrement la
  charge, l'alimentation et la pression thermique. C'est la limite, et le texte du résultat la
  nomme. Aucune machine x86-64 ne l'a lancé.
- **Plus de lecteurs que le plus grand nombre lancé** : l'entrée part du plus grand nombre de
  lecteurs que ce lancement a fait, et non du niveau lu. Par défaut, c'est la totalité du niveau
  rapide (8 sur le M2 Max de la mesure du moment) ; avec `…_READERS=1,16`, c'est 16. Ses mots
  suivent la lecture des cœurs (`bench_settings.topology.levels_read`) : « le niveau le plus rapide
  lu » quand `gdt-cpus` a lu les niveaux, « tous les processeurs logiques comptés comme un seul
  niveau » sinon.

  La demande écrit « plus de 12 processeurs logiques » : ce sont les 12 de toute la machine du
  moment, cœurs rapides et économes ensemble. Les deux se lisent ensemble ainsi : par défaut, rien
  n'est mesuré au-delà de 8 lecteurs ; de 9 à 12, cette machine peut les lancer (`…_READERS`
  posé), et les lecteurs en trop tombent alors sur les cœurs économes ; au-delà de 12, il faut une
  autre machine. Le texte du résultat le dit de même : « this machine can launch more, up to its
  12 logical processors, by setting T3DD_PREP_REGLAGES_LECTURE_READERS (the readers past its
  fastest level then run on its other cores); past its 12 logical processors, a machine with more
  measures them ».

Rien dans le code n'en dépend : aucune partie n'est sautée sur cette machine.

## Durée

**Non mesurée.** Estimée d'après les trois essais à blanc (colonne de 10⁴ valeurs, trois passes,
machine chargée : ce ne sont pas des mesures ; « Essai à blanc »), ramenés à 10⁶ valeurs et aux
limites d'échauffement et de série :

| Essai | Une lecture de `R3` (1 ; 4 ; 8 lecteurs) | Une lecture de `R4` sous `continuous` | Séries, estimées |
|-------|------------------------------------------|----------------------------------------|------------------|
| premier (commit `edfacd1`) | 46 à 55 ns ; 0,29 à 0,43 µs ; 0,94 à 1,7 µs | 15 à 75 ns | environ 7 min |
| deuxième (`33725e8` et les changements de `5b08e3f`) | 20 à 51 ns ; 24 à 261 ns ; 0,44 à 0,63 µs | 67 à 167 ns | environ 5 min |
| troisième, sur le code final (`c653ea9` et les changements du commit qui verse cette fiche) | 18 à 24 ns ; 0,29 à 0,44 µs ; 1,4 à 1,9 µs | 20 à 63 ns | environ 6 à 7 min |

Avec 10⁶ valeurs, une passe de `R3` à huit lecteurs dure donc d'une demi-seconde à près de deux.
**De 5 à 7 min de séries**, plus le build (moins d'une minute), la pause de 60 s et l'attente d'une
machine calme (jusqu'à 10 min par défaut) : **une dizaine de minutes sur une machine calme, une
vingtaine au plus.** Aux coûts du premier et du troisième essai, les séries de `R3` à huit lecteurs
seraient coupées par leur limite (de l'ordre de 40 passes gardées par lecteur au lieu de 100) ;
aux coûts du deuxième, elles tiendraient leurs 100 passes ou presque. Le résultat dira ce qu'il en
est (`series_cut_short`).

## Mesurer tout de suite sur une machine chargée

DEC-103 : si l'agent qui conduit le chantier le décide,
`T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant la commande ; le résultat
dit alors `"machine_at_rest": false` et pourquoi.

## Pièges connus

- **Cœurs de deux niveaux** : sur une puce à cœurs rapides et économes, le système place les
  threads ; aucun n'est épinglé (macOS ne le permet pas), et aucune classe de qualité de service
  n'est posée. À huit lecteurs, plus le meneur et l'écrivain, un lecteur peut passer sur un cœur
  économe : sa médiane le montre (`pass_p50_ns_per_reader`), et l'écart interquartile mis en
  commun grandit.
- **L'écrivain prend un cœur** : sous `rate` et `continuous`, l'écrivain de `R2` à `R4` est un
  thread de plus ; à huit lecteurs, il tourne à côté de tout le niveau rapide.
- **Mémoire** : à 10⁶ valeurs, chaque lecteur parcourt 8 Mo par passe ; à huit lecteurs, la
  boucle de `R0` et `R1` peut buter sur le débit de la mémoire plutôt que sur la lecture du
  réglage : c'est le cas réel d'un système sur une grande colonne, et `R0` le subit de même.
- **Barrières** : les lecteurs dorment entre deux passes ; un réveil décalé de quelques dizaines
  de microsecondes laisse un lecteur seul au début d'une passe. Il pèse surtout sur les passes
  courtes (`R0`, `R1`, `R2`), autant pour `R0` que pour `R1`.
- **`R3` sous un écrivain sans arrêt** : un verrou que l'écrivain reprend sans cesse peut faire
  attendre chaque lecture. La limite de série n'agit qu'entre deux passes : une passe commencée
  va toujours jusqu'au bout, et une série dure au plus sa limite plus une passe par tour (plus
  l'échauffement, borné de même entre deux passes). Dans les essais à blanc, une passe de `R3` à
  huit lecteurs, ramenée à 10⁶ valeurs, durait d'une demi-seconde à près de deux ; si une passe
  devenait bien plus longue, rien ne la couperait, et la série durerait d'autant.
- **Limitation thermique**, **tâches de fond** : relevées avant et après, et après chaque nombre de
  lecteurs.

## Essai à blanc

Trois essais, le 2026-11-19, sur le M2 Max de la mesure du moment, machine chargée, avec les mêmes
réglages minimes (`T3DD_PREP_REGLAGES_LECTURE_COLUMN_LENGTH=10000`, `…_PASSES=3`, `…_ROUNDS=1`,
`…_WARMUP_PASSES=1`, `…_SERIES_LIMIT_S=2`, `--trial`, résultat écrit hors du dépôt puis effacé) :

- le premier, sur le commit `edfacd1`, le banc tel qu'écrit ;
- le deuxième, sur l'arbre au commit `33725e8` avec les changements alors non committés de
  `5b08e3f` (la reprise de la conformité), la ligne de cache lue alors par `gdt-cpus` ;
- le troisième, **sur le code final** : l'arbre au commit `c653ea9` avec les changements, alors
  non committés, du commit qui verse cette version de la fiche (le résultat de l'essai liste ces
  changements à côté du commit lu). La ligne de cache y est lue par le banc, `sysctl -n
  hw.cachelinesize` : 128 octets (`cache_line_read_with` le dit), qui tiennent dans l'alignement
  des sources (128) ; la page lue est de 16 384 octets ; le build passe son contrôle (`apple-m2`,
  `bf16` et `i8mm` distinguent le niveau du défaut) ; les trois nombres de lecteurs (1, 4, 8) et
  leurs 16 séries tournent ; aucune passe gardée n'alloue ; la lecture de la règle s'écrit dans
  les deux sens (`r1_costs_one_load_only` vrai, `control_holds` vrai, aucune série dans
  `r1_cheaper_than_r0` ni `r1_dearer_than_r0`).

Ce ne sont pas des mesures : aucun chiffre ne s'en publie.

## Nettoyage

Les sorties brutes de `bench/resultats/brut/prep-reglages-lecture/` s'effacent dès que le
résultat est versé ; le dossier de build (`target/bench/prep-reglages-lecture*`) après la mesure
versée (DEC-131).
