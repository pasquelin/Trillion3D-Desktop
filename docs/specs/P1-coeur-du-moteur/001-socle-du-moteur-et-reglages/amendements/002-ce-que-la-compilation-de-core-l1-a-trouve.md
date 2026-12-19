# Ce que la compilation de `core-L1` a trouvé

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 2 de cette spec.

**Précision (2026-11-20, validé avec DEC-228)** : ce que la compilation de `core-L1` a
trouvé. Le test `monotonic_clock_never_goes_back_across_threads` échouait : `quanta` lit le
compteur du processeur sans barrière (sur aarch64 comme sur x86-64), et une lecture prise sur un
fil pouvait sortir plus petite qu'une lecture publiée avant elle par un autre fil. Le statut et
le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `MonotonicClock` lisait `quanta` : 8 fils × 100 000 lectures en `release`, 61 760 et 64 825 reculs face à une lecture publiée par un autre fil, sur deux essais, jusqu'à 959 ns ; aucun sur un même fil ; aucun avec `std::time::Instant` (environ 17 ns par lecture contre 1,3 ns) | **`MonotonicClock` lit `std::time::Instant`** : l'horloge de tout instant comparé ou trié entre fils (journal, événements, images, `WallClock::sample`) ; `start` ne fait plus d'étalonnage ; dans le navigateur seulement, `quanta` sur l'horloge de la page (origine propre à chaque fil du navigateur, corrigée par la variante à fils de P8b) | §3.3, §3.13, §3.14, §3.16 point 8, §4 |
| 2 | la lecture rapide n'avait plus de place sûre | **`ThreadStopwatch`, le chronomètre d'un fil**, lit `quanta` : `start`, `elapsed`, `lap`, et `calibrate` pour l'étalonnage au démarrage ; il ne rend que des `NanoDuration`, jamais un instant ; ni `Send` ni `Sync` (`PhantomData<Rc<()>>`, Rust sûr), donc deux de ses lectures prises sur deux fils ne se rencontrent jamais ; pour le profilage, les chronos internes, une attente bornée en temps | §3.3, §3.7, §4, §10 |
| 3 | Q-D1 lisait « monotone » sur un seul fil | **Q-D1 revue** : « monotone » se lit entre fils ; chaque source gagne sur un point, on combine (DEC-130) ; la première mesure (0 recul sur 10⁸ appels) ne comparait que des lectures d'un même fil | §3.3, §8, §11, §12 (Q-D1, « Résultats de `prep-memoire` ») |
| 4 | le journal datait chaque enregistrement retenu par une lecture rapide, puis fusionnait les anneaux des fils par instant : **une lecture rapide dans un chemin chaud dont le résultat se compare entre fils** | le journal prend ses instants de `MonotonicClock`, donnée par la façade (`set_clock`) : environ **17 ns par écriture retenue au lieu de 1,3 ns**, rien pour un enregistrement écarté ; l'ordre de l'historique devient juste | §3.5, §3.7, §4, §14 (L5, L7) |
| 5 | l'étalonnage de `quanta` tombait dans `MonotonicClock::start` | la façade le déclenche par `ThreadStopwatch::calibrate` à la même étape ; `bench/demarrage` en publie toujours la durée | §3.7, §12, §13 |

Ce que les autres designs gardent : ils nomment `MonotonicClock`, juste partout ; seul son coût
change. Deux usages d'`ordonnanceur.md` (rotation avant sommeil, boucle témoin) mesurent une
durée sur un seul fil et pourraient prendre `ThreadStopwatch` par leur propre amendement ; rien ne
les y oblige (§13). Tests ajoutés (§12) : `monotonic_clock_never_goes_back_across_threads`, qui
reste et joue sur la CI des trois systèmes ; `thread_stopwatch_never_goes_back_on_one_thread` et
deux tests de compilation qui refusent de passer ou de partager un `ThreadStopwatch` (L1) ;
`journal_merge_keeps_cross_thread_order` et `journal_clock_set_once` (L5). Alternatives pesées :
§11, quatre lignes nouvelles marquées « amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](002-ce-que-la-compilation-de-core-l1-a-trouve.md) » et celle de l'horloge de la bibliothèque
standard, reprise ; une ligne nouvelle de §8 (la lecture ordonnée du compteur,
refusée parce qu'elle demande `unsafe`). Aucun `unsafe`, aucune crate-frontière, aucune
dépendance nouvelle ; `quanta` reste la seule dépendance tierce de `t3dd_base`, version et options
inchangées. Ce qui reste à vérifier : le coût de `MonotonicClock` hors de la machine de mesure
(publié par `bench/journal` et `bench/demarrage` là où ils tournent) et l'absence de recul de
`std::time::Instant` entre fils sur Linux et Windows (le test le joue sur la CI).
