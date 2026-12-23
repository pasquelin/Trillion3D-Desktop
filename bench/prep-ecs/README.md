# Banc — prep-ecs

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` le 2026-11-17. La demande fait
foi : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`. Le banc ne contient aucune logique du
moteur et n'entre dans aucune crate : les témoins T0, T1 et T1-B sont des **boucles de
référence** écrites dans le banc (prototypes de mesure), en Rust sûr.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-ECS1 à Q-ECS11 de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`[à mesurer : banc préparatoire prep-ecs, Q-ECS…]`) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs --`, le second tour (DEC-128) : ses parties, `A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E`, et sa sortie sont celles par défaut ; toutes les parties, dans un résultat à part (sans `--output`, le nom de chaque partie s'ajoute à `prep-ecs-tour2`) : `T3DD_PREP_ECS_PARTS=A1,A2,A3,A4,A5,A6,A7,A8,B1,B2,C,D,E,F cargo run --locked --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs -- --output bench/resultats/P1/prep-ecs-toutes-les-parties.json` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-ecs-tour2.json` par défaut (le second tour ; avec d'autres parties, leurs noms s'ajoutent : `prep-ecs-tour2-B2.json` pour B2 seule) ; le premier tour, `bench/resultats/P1/prep-ecs.json`, reste tel quel ; la commande « toutes les parties » écrit dans le fichier donné à `--output`, et la fiche propose `bench/resultats/P1/prep-ecs-toutes-les-parties.json` ; sorties brutes (logs des builds, paramètres et JSON de chaque lancement, logs de la partie D, et après un échec `partial-summary.json`, ce qui a passé) dans `bench/resultats/brut/prep-ecs/<date>/`, ignoré par git |
| **Durée** | le premier tour, toutes les parties, mesuré : 1 092 s de mesure (18 min 12 s, `seconds.run` de `bench/resultats/P1/prep-ecs.json`) et 203 s de builds, de pause et d'attente (3 min 23 s) ; le second tour, estimé, pas mesuré : 15 à 20 minutes, l'estimation de la demande (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), plus l'attente d'une machine calme (voir « Durée ») |

**Résultats.** Le premier tour est mesuré : `bench/resultats/P1/prep-ecs.json` (commit
`4979a19`, lu dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §12). **Le second tour (DEC-128) n'est pas encore
mesuré** : aucun de ses chiffres n'est publié avant la mesure réelle, lancée après la
relecture complète du code (DEC-078) et la conformité ; voir « Second tour ».

## Ce que le banc mesure

Le banc mesure, sur la machine de mesure, le temps des opérations d'un stockage de
composants (nos témoins en Rust sûr, `bevy_ecs`, `hecs`), le coût de la taille d'un bloc et
du marquage des changements, des dispositions de positions en `f64`, le temps de
compilation de trois dérivations de réflexion, un parcours parallèle et une somme de
flottants ; il ne mesure ni le moteur (aucune de ses crates n'y entre), ni une scène, ni
l'image, ni une autre machine.

Pour chaque question, le banc calcule ce que la règle de la demande compare
(`result.questions`) et dit où un écart est dans le bruit ; il ne réécrit pas le design :
l'agent de mesures lit la réponse que donne la règle, l'architecte l'amende.

| Question | Ce qu'elle tranche | Parties |
|----------|--------------------|---------|
| Q-ECS1 | le stockage des composants s'écrit-il chez nous, en Rust sûr, ou se prend-il à une bibliothèque (DEC-114) | A1, A2, A3, A7 (chaudes), A4, A5 (structure) |
| Q-ECS2 | la fraction du cache L1 de données que vise un bloc (`ecs.chunk.l1_fraction`) | B1 |
| Q-ECS3 | la tranche suivie par défaut, le marquage par ligne par défaut (`ecs.change.default_tracking`) | B2 |
| Q-ECS4 | la détection de changement à plusieurs niveaux tient-elle ses promesses | A6 |
| Q-ECS5, Q-ECS6 | blocs par lot, plages contiguës ou blocs entrelacés (information pour `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | E |
| Q-ECS7 | positions `f64` en une colonne ou en trois | C |
| Q-ECS8 | budget de compilation de notre dérivation de réflexion | D |
| Q-ECS9 | mémoire par entité | A8 |
| Q-ECS10 | coût des emprunts vérifiés à l'exécution (forme B) | A1, A7, B1, E |
| Q-ECS11 | coût d'une somme de flottants qui ne dépend pas de la taille des blocs | F |

### Règles de décision (recopiées de la demande)

| Question | Règle |
|----------|-------|
| Q-ECS1 | **D'abord la capacité** (table du design, §10) : aucune bibliothèque ne gagne sur sa seule vitesse. Puis, **décidé (DEC-114)** : T1 est retenu s'il est **à 10 % près** de la meilleure sur chaque opération chaude ; au-delà, **le seul stockage est pris à une bibliothèque éprouvée** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §10, « Si le seul stockage bascule »), sans question au mainteneur et sans `unsafe` chez nous. **Lectures de l'architecte, à confirmer par le mainteneur** (DEC-114 ne les dit pas) : (a) T1 doit aussi être **à 25 % près** sur les changements de structure, et au-delà la même bascule s'applique ; (c) avant la bascule, l'agent qui conduit le chantier fait optimiser le témoin et remesure une fois, puis la bascule prend la candidate admissible la plus rapide sur l'opération en cause, si elle n'est pas plus lente de plus de 10 % sur les autres ; (b) si aucune candidate admissible ne fait mieux que le témoin optimisé, notre stockage reste et l'écart est publié. Pour cela, le banc mesure `hecs` aussi dans la forme qu'aurait la bascule : accès concurrent par `&World`, parcours par paquets sur nos workers. **Lue depuis avec DEC-128 et DEC-130** : le témoin optimisé et remesuré (le second tour), puis `hecs` pris s'il est plus rapide que la meilleure forme de T1 au-delà du bruit sur une opération courante, sauf si une combinaison garde les gains des deux ; un gain lisible de `hecs` (ou de `bevy_ecs`) sur un changement de structure ne fait pas basculer le stockage à lui seul : il se traite par une combinaison (son idée reprise dans notre application des changements, ou, en cas de bascule, nos changements appliqués par `hecs/insert-remove`) ; plus de seuil de 10 % ni de 25 % (voir plus bas) |
| Q-ECS2 | la plus **petite** fraction dont A1 et A2 sont à 5 % du meilleur temps, si A4 n'y est pas plus de 10 % au-dessus du meilleur ; c'est le défaut de `ecs.chunk.l1_fraction` (la taille en octets en sort sur chaque machine) |
| Q-ECS3 | (1) la **tranche suivie** est la forme par défaut des boucles par tranche si son écrivain coûte au plus 10 % de plus que la tranche brute, **ou** si la somme écrivain + lecteur aval est plus petite que celle de la tranche brute à 1 % et à 10 % ; sinon, la tranche brute reste la forme par défaut et la tranche suivie se déclare ; (2) le marquage par ligne est le défaut si la ligne par ligne coûte au plus 10 % de plus que sans marques ; sinon le défaut devient le marquage par bloc, et le marquage par ligne reste déclaré pour les composants répliqués et spatiaux ; (3) publié : à 100 %, ce que la tranche suivie coûte de plus que la tranche brute |
| Q-ECS4 | à 0 % de lignes modifiées, le lecteur de T1 coûte **moins d'1 µs pour 1 000 000 d'entités** (il saute colonnes et blocs) ; à 1 %, il fait au moins aussi bien que `bevy_ecs` avec son résumé par colonne. Sinon, la forme des marques est revue avant la porte |
| Q-ECS5 | information pour `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`tasks.min_blocks_per_batch`) : le plus petit nombre qui atteint 90 % de l'efficacité du plus grand, à chacune des deux tailles de bloc |
| Q-ECS6 | information pour `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` : plages contiguës (son découpage) sauf si l'entrelacement est **plus rapide de 5 %** hors du bruit |
| Q-ECS7 | une colonne (`[f64; 3]` par ligne) sauf si les trois colonnes sont **au moins 1,3 fois plus rapides** sur deux des trois boucles à 1 048 576 ; dans ce cas la dérivation de composant offre une disposition « champs séparés » pour les positions. Le surcoût `f64` face à `f32` est publié, sans seuil |
| Q-ECS8 | information : le temps par type de `serde` (a) devient le budget de notre dérivation, vérifié après l'implémentation par le banc annoncé `bench/macros-expansion` ; le nombre de versions de `syn` est publié |
| Q-ECS9 | information : publié pour les quatre formes |
| Q-ECS10 | la forme B reste si elle coûte **au plus 1 %** du temps de la boucle à la taille de bloc et de tâche retenue ; sinon, la prise du magasin passe au nœud (une fois par exécution) par amendement, et l'écart est publié |
| Q-ECS11 | (b) doit être identique au bit près dans les quatre configurations (sinon, défaut de conception, revu avant la porte) ; (b) reste la forme de `ReduceInOrder` si elle coûte au plus **1,5 fois** (a) par ligne sur un thread ; au-delà, le design garde (b) pour ce qui entre dans le monde, et la somme en suite reste offerte pour ce qui n'y entre pas (statistiques, affichage), le choix étant écrit dans la documentation ; l'erreur relative de (a) et de (b) est publiée |

Un écart entre deux médianes ne se lit que s'il dépasse **deux fois le plus grand écart
interquartile** des deux ; sinon le résultat dit `in the noise`, et le design applique sa
règle de repli (DEC-103). C'est la règle commune des bancs, écrite une fois dans
`bench/shared` (`bench_runner::noise_gap`, `docs/regles/05-criteres-chiffres.md`, règle 9),
avec son cas de l'horloge : quand les deux écarts interquartiles sont nuls et que les médianes
s'écartent de moins de 1,5 pas de l'horloge, le résultat dit `below the clock's resolution`,
qui ne départage rien non plus. Le pas est celui de `Instant` sur la machine, lu par
`bench_runner::clock_step_ns` (`result.clock_step_ns`) et ramené à l'unité des échantillons :
un échantillon est une durée en nanosecondes entières divisée par ses passes et par les unités
d'une passe, il bouge donc par le pas divisé par ce nombre, celui de l'échantillon le plus
grossier (les passes les moins nombreuses des lancements) : `clock_tick_ns`, à côté de la
médiane de chaque grandeur (`cases[].metrics[].ns_per_unit`) et de chaque statistique publiée.
Ce pas est celui que lit la règle, pas l'erreur d'un échantillon : une charge chronométrée d'un
bloc sur toutes ses passes n'a qu'une lecture de l'horloge à chaque bout, son erreur est d'un pas
par échantillon ; une charge chronométrée passe par passe puis additionnée (B2 : écrivain,
lecteur et leur somme ; A5 : création et destruction à part ; le lecteur de A6 quand il écrit)
fait deux lectures par passe, et son erreur va jusqu'à un pas par passe, soit jusqu'à un pas
divisé par les unités d'une passe dans l'unité de l'échantillon. Contre un
seuil, le pas de l'autre est multiplié par le facteur, comme sa médiane et son écart
interquartile ; entre deux statistiques, la règle lit le plus grand des deux pas. Le premier
tour (`bench/resultats/P1/prep-ecs.json`) a été lu par la règle propre au banc d'alors, la même
sans le cas de l'horloge (`noise_rule` y est l'ancien texte, sans `clock_step_ns` ni
`clock_tick_ns`) : il reste tel quel. Depuis le lot de nettoyage du 2026-11-19, `noise_rule`
commence par le texte commun de `bench/shared` (`noise_rule_text_with_the_clock` : « DEC-103,
the noise rule of bench_runner between two medians (noise_gap), the step of the clock given: a
gap is read only past 2 times the larger interquartile range of the two; otherwise: in the
noise; both ranges zero and the gap under 1.5 steps of the clock: below the clock's resolution »),
puis « . A step (a tick) is in the unit of the samples: … », la suite inchangée ; avant, le
début disait « DEC-103, the rule of bench_runner between two medians (noise_gap): a gap is read
only past twice the larger … under 1.5 ticks of the clock … A tick is in the unit … ». Les
comptes « in the noise » et « below the clock's resolution » du Q-ECS1 lisent les mots communs
(`IN_THE_NOISE`, `BELOW_THE_CLOCK`) : les mêmes mots, aucun verdict ne change.

**Toutes les règles se lisent avec DEC-130 (2026-11-18)** : tout gain lisible compte ;
l'option plus rapide au-delà du bruit est prise, quelle que soit la taille du gain ; un écart
dans le bruit garde l'option en place ; quand chacune gagne sur un point différent, on cherche
à combiner. La table ci-dessus est celle du premier tour ; la consigne du second tour
(« La règle de décision (DEC-128, lue avec DEC-130) » et « Les autres règles de cette demande,
lues avec DEC-130 ») fait foi. Ce que le banc publie pour elle :

- **Q-ECS1** : chaque ligne compare la meilleure forme de T1 (premier tour ou corrigée) à la
  meilleure forme de `hecs`, la bibliothèque admissible (`rows[].t1_against_hecs` : rapport,
  `t1_iqr`, `hecs_iqr`, `gap`, `margin`, `verdict`) ; `hot_rows_against_hecs` compte les lignes
  courantes gagnées au-delà du bruit par chacun et dit le cas de la règle (2 : `hecs` pris ;
  3 : combinaison d'abord ; 4 : notre stockage reste ; `null` quand aucune ligne courante n'a
  été comparée à `hecs`, par exemple un lancement de B2 seule) ; `structural_rows_against_hecs`,
  de même, pour information (la structure ne fait pas basculer le stockage à elle seule). La
  meilleure de `bevy_ecs` et `hecs` (`library_best`) reste publiée, comme au premier tour. Les
  seuils de 10 % (DEC-114) et de 25 % (DEC-128) ne décident plus : ils ne restent écrits que
  pour comparaison avec le premier tour (`Q_ECS1_FIRST_ROUND_MARGINS`, voir « Seuils ») ; une
  marge ne se pose que par réglage (`T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN`,
  `T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN`, de 0 à 10), **0 par défaut**, et **en essai
  seulement** (`--trial`) : la consigne n'en demande pas, et avec une marge, un gain au-delà
  du bruit ne serait plus compté, contre DEC-130 : sur une ligne courante, un gain de `hecs`,
  dans le cas de la règle ; sur une ligne de structure, un gain de `hecs` ou de `bevy_ecs`,
  comme gain à combiner ; une mesure qui en pose une s'arrête avant tout build, sur un message
  (sortie 2). La marge ne joue que du côté de la bibliothèque (elle n'épargne que T1) : T1
  plus rapide se lit au bruit seul (`t1 faster beyond the noise`) ;
  `hecs` plus rapide au-delà du bruit l'est aussi au-delà de la marge (`hecs faster beyond the
  noise and the margin`, le seul qui compte pour la règle) ou en deçà (`hecs faster beyond the
  noise, within the margin`, jamais sans marge) ; sinon les mots de la règle commune,
  `in the noise` ou `below the clock's resolution` (chacun compté à part, `in_the_noise` et
  `below_the_clocks_resolution`), et `gap` (le bruit seul) dit toujours la même chose que
  `verdict`.
- **Q-ECS2** : `dec_130.unbeaten_by_load` (les fractions qu'aucune autre ne bat au-delà du
  bruit, charge par charge ; `null` pour une charge mesurée à aucune fraction) et
  `unbeaten_on_every_load` (`null` quand l'une des quatre charges manque, par exemple sans B1).
- **Q-ECS3 (1)** : `rows[].dec_130` (les formes qui marquent dont écrivain plus lecteur
  aval n'est battu par aucune au-delà du bruit ; tranche suivie contre tranche brute).
- **Q-ECS4** : à 1 %, la comparaison au résumé de `bevy_ecs`, déjà sans marge ; 1 µs à 0 %
  est un budget absolu, gardé.
- **Q-ECS5, Q-ECS6** : `q_ecs5_dec_130_smallest_unbeaten` (le plus petit lot minimal
  qu'aucun autre ne bat au-delà du bruit), `interleaved_faster_beyond_the_noise`.
- **Q-ECS7** : `rows[].winner_beyond_the_noise` et `dec_130` (les boucles et tailles que
  chaque disposition gagne au-delà du bruit).
- **Q-ECS10** : le `noise` de T1-B contre T1 (A1, B1), `cost_of_the_borrows_beyond_the_noise`
  (A7 : emprunts contre envoi seul ; E : emprunts contre ordonnancement seul).

Les constantes de seuil relatif (« Seuils ») ne décident plus rien : les champs qui les lisent
(`within…`, `meets_the_rule`, `reaches_90_percent`…) restent publiés **pour comparaison avec
le premier tour**, et chaque question le dit (`thresholds`, `first_round_rule`). Une
exception, que le Q-ECS1 seul nomme (`run_margin_fields`, auquel son `thresholds` renvoie) :
ses champs `margin`, `within_margin`, `noise_against_the_margin`,
`library_faster_beyond_the_noise_and_the_margin`, `t1_against_hecs.margin` et
`t1_against_hecs.verdict`, ceux des comptes de ce verdict dans `hot_rows_against_hecs` et
`structural_rows_against_hecs` qui lisent la marge (`hecs_faster_beyond_the_noise_and_the_margin`,
`hecs_faster_beyond_the_noise_within_the_margin`) et le `case_of_the_rule` qui s'en déduit
suivent la marge réglée pour le lancement (0 par défaut), pas celle du premier tour
(`margin: 0.1` dans `bench/resultats/P1/prep-ecs.json`) : ils ne se comparent pas à lui.
`library_faster_beyond_the_noise_and_the_margin` (contre `library_best`) et
`t1_against_hecs.verdict` lisent la marge du seul côté de la bibliothèque : elle n'épargne que
T1. `noise_against_the_margin` (contre `library_best`) garde seul le sens d'un seuil :
`a faster` y dit T1 sous la meilleure bibliothèque augmentée de la marge, ce qui, avec une
marge non nulle, peut contredire `noise`, et `gap` quand l'écart est dans le bruit. Ce qui se
compare au premier tour, ce sont `first_round_margin` (10 % sur une ligne courante, 25 % sur
une ligne de structure), `within_the_first_round_margin` et
`noise_against_the_first_round_margin`.

## Candidates

| Candidate | Version résolue | Options | Licence |
|-----------|-----------------|---------|---------|
| `bevy_ecs` | 0.20.1 | `default-features = false`, `features = ["std"]` ; `+ "multi_threaded"` dans le build de A7 seulement (variante `bevy-multi-threaded`) | MIT OR Apache-2.0 |
| `bevy_tasks` | 0.20.1 | `default-features = false` : le réservoir de `bevy_ecs` (`ComputeTaskPool`), dimensionné par le banc pour A7 | MIT OR Apache-2.0 |
| `hecs` | 0.11.2 | `default-features = false`, `features = ["std"]` | MIT OR Apache-2.0 |
| témoin T1 | écrit dans le banc (`loops/src/t1.rs`) | — | — |
| témoin T1-B | écrit dans le banc (`loops/src/t1b.rs`, `loops/src/pool.rs`) ; `atomic_refcell` 0.1.14 | — | Apache-2.0 OR MIT |
| témoin T0 | écrit dans le banc (`loops/src/worlds.rs`) | — | — |
| `flecs_ecs` | **écartée** | — | MIT |
| `gdt-cpus` | 0.2606.1 | `default-features = false` : pose la qualité de service des threads de A7, par son interface sûre (la version de DEC-108 et du banc `prep-ordonnanceur`) | MIT OR Apache-2.0 |
| `objc2-foundation`, `objc2` | 0.3.2, 0.6.5 | `default-features = false` ; `std`, `NSThread`, `NSObjCRuntime` : relit la qualité de service d'un thread (`NSThread::qualityOfService`), sous macOS seulement | MIT |

`flecs_ecs` 0.2.2 est écartée, comme la demande le prévoit : sa construction compile la
bibliothèque Flecs en C par son script de build (`flecs_ecs_sys`, qui demande un
compilateur C du système et tire `bindgen` et `clang-sys` dans ses dépendances de build) ;
elle demande donc quelque chose hors de Cargo. Le résultat le dit (`result.absent`).

Outils du banc : `glam` 0.34.3 (partie C, `features = ["std", "f64"]`), `memory-stats`
1.2.0 (A8), `stats_alloc` 0.1.10 (compte des allocations : build `count-allocations`, et
les tests, où il est une dépendance de test), `serde_json` 1.0.157 ; `atomic_refcell` sert
aussi aux tampons par worker de la partie F ; `bevy_tasks` sert aussi au réservoir à part de la forme `iter-batched-pool` de
`hecs` en A7. Partie D : `serde` 1.0.229 (`derive`), `bevy_reflect` 0.20.1
(`default-features = false`, `std`), `facet` 0.46.5 (`default-features = false`, `std`,
comme `bevy_reflect` : sans `helpful-derive` ni `doc`, qui garderait dans sa description
les commentaires de documentation de chaque type et de chaque champ ; dernière version
stable : les suivantes sont des `0.50.0-rc`). Toutes épinglées (`=`), figées par les
`Cargo.lock` committés (celui de `derive/` refait sans options par défaut de `facet` :
`strsim`, que tirait `helpful-derive`, en est sorti ; rien d'autre n'a changé). L'ajout de
`gdt-cpus` et d'`objc2-foundation` à `loops/` n'a fait qu'ajouter des paquets à son
`Cargo.lock` (`gdt-cpus`, `objc2`, `objc2-encode`, `objc2-foundation`, et, pour d'autres
systèmes que macOS, `raw-cpuid` et les paquets `windows`), aucune version déjà figée n'a
bougé. **Licences** : `cargo deny check bans licenses sources` avec le `deny.toml` du dépôt
(`cargo-deny` 0.21.0), **toutes options activées** (`--all-features`), sur les trois projets
(voir « Essai à blanc » pour la date du dernier contrôle) : `bans ok, licenses ok, sources
ok`. `tools/check.sh bench` refait le contrôle avec les options par défaut.

**Ce que `tools/check.sh bench` ne vérifie pas** : il passe `clippy` et les tests sur les
options par défaut de chaque projet ; il ne construit ni les variantes `bevy-multi-threaded`
et `count-allocations` de `loops/`, ni les options `serde`, `reflect` et `facet` de
`derive/`. Seul l'essai à blanc les construit toutes ; avant chaque commit du banc, lancer
aussi `cargo clippy --all-targets --features <variante> -- -D warnings` dans `loops/` pour
chaque variante, et dans `derive/` pour chaque option.

## Les témoins

Écrits à neuf, au plus court, sur la forme que décrit la demande ; `unsafe_code = "forbid"`
pour tout le banc.

- **T1** (`loops/src/t1.rs`) : un magasin par type de composant (`Box<dyn ErasedStore>`,
  retrouvé par conversion vers `dyn Any` puis vers le type concret), une colonne par
  archétype dans chaque magasin, chaque colonne faite de blocs `Vec<T>` de capacité fixe
  (une puissance de deux de lignes, règle de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md` §3.5 : la plus grande puissance de
  deux dont les lignes tiennent dans la taille visée, bornée par `min_rows`, `max_rows` ; la
  taille réelle, qui peut différer des réglages, est publiée dans chaque cas, `chunk_layout`) ;
  déplacement d'une ligne entre deux colonnes par `<[T]>::get_disjoint_mut`, retrait par
  échange avec la dernière ligne ; un bloc vidé gardé en réserve (`spare_per_column`) ;
  colonne de marques de version par ligne (`u32`, décalage depuis l'époque du bloc, avec
  rebasage), `changed` et `bulk_changed` par bloc, version par colonne et par magasin ;
  file différée (`DeferredQueue`, un `Vec` gardé d'une passe à l'autre, appliqué dans
  l'ordre) ; table des entités par index et génération ; arêtes d'archétype. Les étiquettes
  n'ont pas de colonne. Sans taille visée (B1, « sans blocs »), une colonne est un seul
  `Vec` qui grandit.
- **T1-B** (`loops/src/t1b.rs`) : le monde de T1 converti, chaque magasin derrière un
  `AtomicRefCell` pris en partagé **une fois par tâche**, avant ses blocs, chaque bloc
  derrière le sien, pris en exclusif (écrit) ou en partagé (lu) par `try_borrow…` : un
  conflit est une erreur rendue, jamais une attente. Chaque cellule de bloc est seule sur sa
  ligne de cache (128 octets, `pool::CacheLine`) : deux workers qui prennent deux blocs
  voisins n'écrivent jamais la même ligne. Les versions de la colonne et du magasin sont
  posées une fois par passe, après elle, par celui qui l'a lancée. Tâches `'static` sur des
  **workers persistants** (`loops/src/pool.rs` : créés une fois, chacun nourri par sa file
  d'une tâche ; une tâche partagée par un `Arc` cloné à chaque envoi, sans allocation),
  monde partagé par un seul `Arc`.
- **T0** : un `Vec<T>` par type, un seul archétype, aucune table, aucun bloc.

Le parallélisme de T1 et T0 en A7 passe par `std::thread::scope` (la demande), sur des
plages contiguës de blocs (T1) ou de lignes (T0) : sur k threads, k − 1 threads créés à
chaque passe et la dernière plage sur le thread appelant (à k = 1, aucun thread créé).

## Second tour (DEC-128, lu avec DEC-130)

Consigne : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Second tour (DEC-128) ». Les trois
corrections de la maquette T1 au design, **chacune mesurée à côté de la forme du premier
tour**, qui reste sous son nom ; la règle lit la meilleure forme de T1 (`t1_best` du Q-ECS1,
`by_load[…][…].form` du Q-ECS2), et chaque forme est publiée (`every_form`,
`by_load_every_form_of_t1`).

| Correction | Formes nouvelles | Où | Ce qu'elles font |
|------------|------------------|----|------------------|
| 1, lecture par handle | `t1/get-prepared`, `t1b/get-prepared` | A3 aux quatre tailles ; `t1/get-prepared` aussi en B1 A3, à chaque taille de bloc | la requête préparée : une fois par passe, hors de la boucle de lecture mais **dans le temps de la passe**, une table indexée par archétype donne la liste des blocs de sa colonne et leur décalage, ou « absent » ; chaque lecture fait table des entités → table préparée → bloc → ligne, la génération toujours comparée. La table garde sa place d'une passe à l'autre (le `Vec` vidé est recollecté en place par la bibliothèque standard : même disposition, une autre durée de vie ; un test vérifie que la place reste). T1-B : un emprunt partagé par bloc à chaque lecture, comme `t1b/get` |
| 2, rangement des blocs | `t1/slices-raw-segmented` (A1, A2 aux quatre tailles, B1 A1 et A2 à chaque fraction) ; `t1/scope-segmented` (A7) | `loops/src/segmented.rs` | les blocs d'une colonne côte à côte dans des **segments** de `T3DD_PREP_ECS_SEGMENT_BLOCKS` blocs (16 par défaut, une puissance de deux ; 1 redonne un bloc par allocation) : un segment est un seul `Vec<T>` de capacité fixe, jamais réalloué ; un bloc est une plage de son segment, atteinte par `chunks_mut` ; la colonne grandit d'un segment ; marques des lignes en segments à côté, versions par bloc. Aucun parcours de ces formes ne lit ni n'écrit les marques des lignes, comme `t1/slices-raw`, leur jumelle, laisse celles de T1 : elles restent pour que la colonne tienne ce que tient celle de T1 et ce que garde celle du design (les marques d'un magasin suivi), et que la comparaison mesure le rangement seul, pas un monde plus léger. Le monde est celui de T1 converti (lignes copiées dans l'ordre, table des entités gardée), comme T1-B l'est. En A7, les plages contiguës de blocs sont celles de `t1/scope` (même nombre de blocs par thread) : une plage est la fin d'un segment entamé, des segments entiers, le début du suivant, coupés par `split_at_mut` ; les vitesses sont découpées de même, en lecture seule (`ReadCuts`, jumeau de `Cuts`, aux mêmes endroits), et parcourues avec les positions, comme dans `t1/scope` |
| 3, structure | `t1/deferred-kept-blocks` (A4 aux quatre tailles, B1 A4) ; `t1/batch` (A5 aux quatre tailles) | `loops/src/t1.rs` | **mémoire gardée** : tout bloc vidé reste dans la réserve de sa colonne, sans plafond. **Création par lots** (`World::create_batch`) : les handles pris dans l'ordre en une passe sur la table des entités (places libérées d'abord), puis chaque magasin pousse ses lignes d'un coup (le dernier bloc rempli, puis des blocs de réserve ou neufs, une copie de tranche chacun). **Destruction groupée** (`World::destroy_batch`) : les entités à détruire tirées comme dans les autres formes, puis le plan (en séquence, gardé d'une fois à l'autre) place chaque entité et range ses lignes par archétype, de la dernière à la première ; chaque magasin les retire par échange dans cet ordre, en lisant la ligne dans les paires du plan, sans les recopier, puis la colonne des entités : la ligne qu'un échange déplace est toujours la dernière, jamais une à retirer ; un handle mort ou donné deux fois est refusé avant tout changement |

- **Mémoire gardée**, par la règle des blocs : le monde de ces deux formes est construit avec
  `spare_per_column` à `usize::MAX` (aucun plafond), le reste de la règle inchangé.
- **`trim`** : le banc n'en a pas. Il ne l'appellerait jamais pendant les passes d'un groupe,
  et le monde d'un groupe est rendu en entier quand le groupe finit, ce qui en tient lieu.
- **0 allocation attendue, et contrôlée** : `t1/deferred-kept-blocks` et `t1/batch` portent
  dans leur `config` `allocations_expected_per_pass: 0` ; le compte des allocations (build
  `count-allocations`) dit pour chacune si ses allocations **et** réallocations par passe
  valent 0 après l'échauffement (`allocations[].allocations_as_expected`), et le résultat en
  fait le bilan (`result.allocations_expected`, `every_one_held`). Un écart est publié, il
  n'arrête pas la mesure.
- **`hecs/insert-remove`** (A4, aux quatre tailles) : la forme qu'aurait la bascule,
  `World::insert_one` puis `World::remove_one::<Mass>` sur `&mut World`, entité par entité
  dans l'ordre de la liste, sans tampon de commandes ; chronométrée, et ses allocations,
  réallocations et octets par passe comptés comme ceux de `hecs/one-by-one` et `hecs/batch`
  en A5 (le compte des allocations prend tous les cas de A4 et A5).
- **Partie E à la taille par défaut** : `T3DD_PREP_ECS_E_FRACTIONS` vaut par défaut la plus
  petite et la plus grande fraction de B1 **et** `T3DD_PREP_ECS_CHUNK_FRACTION` (½, 64 Kio sur
  la machine de mesure), pour que la règle de Q-ECS10 se lise à la taille retenue.
- **Ce qui n'a pas été fait : T1-B rangé par segments.** Un segment de T1 est un seul `Vec`,
  un bloc une plage de lui, de longueur connue à l'exécution : un emprunt vérifié à
  l'exécution **par bloc** y demanderait une cellule sur une partie d'une allocation
  (`AtomicRefCell` tient une valeur entière : sur un `Vec`, un emprunt par segment, pas par
  bloc ; des drapeaux par bloc à côté du segment demanderaient de rendre une tranche `&mut`
  d'une donnée partagée, donc `unsafe`). En Rust sûr, ce n'est possible qu'avec une forme
  **par taille de bloc** : un segment `Box<[AtomicRefCell<[T; R]>]>`, `R` les lignes d'un
  bloc en constante, une cellule par bloc dans une seule allocation ; or `R` sort de la
  machine et des réglages (une puissance de deux de `T3DD_PREP_ECS_MIN_ROWS` à
  `T3DD_PREP_ECS_MAX_ROWS`, neuf tailles possibles par défaut, de 64 à 16 384), donc neuf
  formes compilées à choisir à l'exécution. Non faite : T1-B garde ses blocs séparés, et la
  règle de Q-ECS10 se lit au même rangement, sur sa forme actuelle
  (`t1b/slices-raw` contre `t1/slices-raw`, même rangement ; le banc ne compare plus T1-B
  qu'à cette forme de T1, `Q_ECS10_T1_FORM` dans `src/stats.rs`).
- **Partie C remesurée** (Q-ECS7, rouverte par DEC-130), sans changement de ses formes.
- **Ce qui ne se remesure pas** (la consigne) : A8, D, F ; la commande du second tour ne les
  lance pas. Q-ECS3 (2) et Q-ECS4 à 0 % sortent quand même de B2 et de A6, republiés.
- **B2 se relance** si Q-ECS2 change de fraction au second tour : voir « Pièges connus ».
- **Code machine** : les formes rangées par segments appellent la même boucle par bloc que
  `t1/slices-raw` (`t1::integrate_chunk`, une fonction à part) ; leur code machine n'a pas été
  relevé (« Code généré »).

## Charge

Composants : `Position { x, y, z: f32 }`, `Velocity { x, y, z: f32 }`, `Health(f32)`,
`Mass(f32)`, 64 étiquettes vides `Tag0` … `Tag63`, et pour B2 `PoseF64 { position: [f64; 3],
rotation: [f32; 4] }`. `Flags(u32)`, que nomme la demande, n'est lu par aucune charge : il
n'est pas écrit. `HealthSummarised` est `Health` avec `#[component(summary_tick)]`, pour
`bevy_ecs` en A6.

Formes d'entités : « mobiles » (`Position`, `Velocity` : A1, A7, B1 A1), « vivantes »
(`Position`, `Velocity`, `Health` : A4, A5, A6, A8), « étiquetées » (les mêmes et une
étiquette de 64 tirée au hasard : A2, A3, B1 A2 et A3, 64 archétypes).

Données pseudo-aléatoires (SplitMix64, graine `20261117` par défaut, un flux par charge),
générées avant toute mesure ; **toutes les candidates reçoivent les mêmes valeurs dans le
même ordre de création**. Coordonnées de position de magnitude dans [1, 1000], vitesse
dans [1, 10], bornes comprises (l'arrondi en `f32` peut donner la borne haute), signe tiré
(aucun `-0.0` : une ligne qui récrit sa valeur la garde au bit près). Le pas `dt` = 1/60,
**de signe alterné d'une passe à l'autre** : les positions restent près de leur départ quel
que soit le nombre de passes, et une ligne mobile change toujours de valeur.

### Constantes de la charge

Ce qui reste écrit dans le code et ne se règle pas, voulu, chacune avec sa raison :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `POSITION_RANGE`, `VELOCITY_RANGE` (`loops/src/data.rs`) | magnitudes [1, 1000] et [1, 10], signe tiré | loin de zéro : aucun `-0.0`, aucune vitesse nulle hors de B2 (une ligne mobile change toujours) ; publiées dans `protocol_of_the_inputs` |
| `HEALTH_RANGE` (`data.rs`) | [1, 100] | une santé positive, que l'écrivain de A6 augmente de 1 ; publiée de même |
| `STEP` (`loops/src/components.rs`) | 1/60, signe alterné | le pas d'une image à 60 Hz ; l'alternance garde les positions près de leur départ ; publié de même |
| `TAGS` (`components.rs`) | 64 | les 64 étiquettes de la demande |
| `mass_of` (`loops/src/part_a.rs`) | 1 à 7 | une valeur de `Mass` qui ne compte pas : seule sa présence est contrôlée |
| `CHECKED_ENTITIES` (`loops/src/kernel.rs`) | 64, et la dernière | assez pour toucher chaque bloc des petits mondes et les deux bouts de chaque monde, assez peu pour que le rejeu de chaque passe reste court ; hors de la mesure |
| `A7_THREADS` (`src/main.rs`) | 1, 2, 4, 6, 8 | la liste de la demande (son défaut, réglable par `T3DD_PREP_ECS_A7_THREADS`) |
| `F_EXPONENT_MOST` (`src/main.rs`) | 11 | la borne de `T3DD_PREP_ECS_F_EXPONENT` que tient la somme exacte sur 128 bits |
| `pool::CacheLine` (`loops/src/pool.rs`) | 128 octets | la ligne de cache de la machine de mesure (la plus grande de ses niveaux) |
| `REBASE_SPAN` (`loops/src/t1.rs`) | 2³¹ versions | la moitié de l'étendue d'une marque de 32 bits |
| `SEGMENT_BLOCKS_MOST` (`src/main.rs`) | 1024 blocs | la borne de `T3DD_PREP_ECS_SEGMENT_BLOCKS` : **avec les réglages par défaut** (16 384 lignes au plus par bloc, `T3DD_PREP_ECS_MAX_ROWS`), 1024 blocs de `Position` font jusqu'à 192 Mio en une allocation ; la borne compte des blocs, pas des octets : un `MAX_ROWS` plus grand fait un segment plus grand encore |
| `Q_ECS1_MARGIN_MOST` (`src/main.rs`) | 10 | la borne des marges du Q-ECS1 (`T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN`, `…_STRUCTURE_MARGIN`) : T1 admis à onze fois le temps de `hecs`, bien au-delà des 10 % et 25 % du premier tour ; une borne du réglage, pas une règle |
| `ADMISSIBLE_LIBRARY` (`src/stats.rs`) | `hecs` | la bibliothèque dont la bascule de DEC-114 prendrait le stockage (DEC-128) : celle contre qui le Q-ECS1 lit chaque ligne (`t1_against_hecs`) |
| `Q_ECS10_T1_FORM` (`src/stats.rs`) | `slices-raw` | la forme de T1 que le Q-ECS10 compare à T1-B : un bloc par allocation, le rangement de T1-B (T1-B n'est pas rangé par segments, voir « Second tour ») |
| `LOG_TAIL_LINES` (`src/derive.rs`) | 20 lignes | la fin de la sortie d'un build raté de la partie D, mise dans le message quand son journal ne peut pas s'écrire : de quoi lire l'erreur du compilateur, assez peu pour un message ; hors de la mesure |

Les changements de l'horloge que lit `bench_runner::clock_step_ns` pour trouver son pas ne sont
pas une constante : c'est le réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES`
(`dev.bench.clock_step_changes`, 1 000 par défaut, de 1 à 1 000 000, `bench/shared/README.md`).
Au défaut, assez pour voir les deux lectures d'un pas qui n'est pas un nombre entier de
nanosecondes (41 et 42 ns pour 41,67), dont la moyenne est le pas ; la lecture dure autant de pas
de l'horloge (au moins), soit environ 42 µs au défaut sur la machine de mesure du moment (un pas
de 41,67 ns), une fois les lancements finis.

Le point et la distance de C2, la taille visée au plus par un bloc deviennent des réglages
(`T3DD_PREP_ECS_C2_POINT`, `T3DD_PREP_ECS_C2_RADIUS`, `T3DD_PREP_ECS_CHUNK_CEILING_BYTES`) ;
ceux de C sont aussi dans la `config` de chaque cas.

### Partie A — stockage et parcours (un thread, sauf A7)

N ∈ {10 000, 100 000, 1 000 000, 4 000 000} pour A1 à A5.

| # | Charge | Formes mesurées | Métrique |
|---|--------|-----------------|----------|
| A1 | `p += v * dt`, un archétype | T0 tranches ; T1 `slices-raw` (bloc marqué d'un coup), `slices-tracked` (tranche suivie), `rows` (ligne par ligne, marquée seulement si écrite) ; T1-B `slices-raw` (emprunts compris) ; `bevy_ecs` `rows` (`QueryState::iter_mut`, chaque ligne marquée par `Mut`), `slices` (`contiguous_iter_mut`, toutes les lignes marquées) ; `hecs` `rows` (`PreparedQuery::query_mut`, `&mut World`), `rows-shared` (`PreparedQuery::query` sur `&World` : la forme de la bascule), `slices-shared` (colonnes de chaque archétype par `Archetype::get` sur `&World`) | ns par entité |
| A2 | la même, 64 archétypes | les mêmes | ns par entité |
| A3 | lire `Health` de N handles dans un ordre mélangé (le même pour tous), entités comme A2 | T1 `get` (table des entités → colonne du magasin → bloc → ligne) ; T1-B (bloc emprunté en partagé à chaque lecture) ; T0 index ; `bevy_ecs` `Query::get` ; `hecs` `view` (`PreparedQuery::view_mut`) et `view-shared` (`World::view`, la forme de la bascule) | ns par lecture |
| A4 | ajouter puis retirer `Mass` à 10 % des entités (tirées une fois), par la file différée de chaque candidate appliquée en une fois | T1 `DeferredQueue` ; `bevy_ecs` `commands` (`Commands` sur un `CommandQueue`, une commande par entité, `CommandQueue::apply`) et `commands-batch` (les ajouts par un seul `Commands::insert_batch`, qui prend sa liste par valeur et `'static` : la liste gardée derrière un `Arc`, lue par un itérateur qui la tient avec un indice, rien n'est copié, comme T1 et `hecs` gardent la leur ; les retraits par entité) ; `hecs` `CommandBuffer`, `run_on` | ns par changement (ajout ou retrait) ; allocations par passe |
| A5 | créer 100 000 entités puis en détruire 100 000 tirées au hasard parmi les vivantes, en régime établi (la population revient à N) | T1 `spawn` un par un (il n'a pas de création par lot) ; `bevy_ecs` et `hecs` `one-by-one` et `batch` (`spawn_batch`) ; `despawn` par entité partout | ns par création, ns par destruction (chronométrées à part) ; allocations par passe |
| A6 | 1 000 000 d'entités ; un écrivain (non chronométré) change `Health` sur 1 % des lignes (tirées une fois) ou sur 0 % ; le lecteur (chronométré) trouve les lignes changées depuis son dernier passage, les copie dans un tampon et les somme | T1 (versions du magasin, puis des colonnes, des blocs, puis marques de ligne) ; `bevy_ecs` `Changed<Health>` ; `bevy_ecs` `summary_tick` (requête contiguë sur `Ref<T>`, table sautée par son résumé) ; `hecs` `ChangeTracker` | ns par entité du monde (`reader`) ; à 0 %, aussi `writer-alone` (les mêmes passes de l'écrivain seul, voir « Chronométrage partiel ») ; le JSON donne aussi ns par passe |
| A7 | A1 à 1 000 000 et 4 000 000 sur k threads, k ∈ {1, 2, 4, 6, 8} (autre machine : jusqu'au nombre de cœurs du niveau le plus rapide, lu) | T0 et T1 `scope` (k − 1 threads créés, la dernière plage sur le thread appelant) ; T1-B `workers` et `workers-borrows-only` (emprunts seuls, magasins pris dans chaque tâche) ; `hecs` `iter-batched-scope` (`iter_batched`, un paquet par thread fait de blocs entiers de T1, dans `std::thread::scope`, le dernier sur le thread appelant) et `iter-batched-pool` (les mêmes paquets, chacun une tâche sur un réservoir de threads persistants à lui, `bevy_tasks::TaskPool` réglé à k : la forme de la bascule sur des workers) ; `bevy_ecs` `par_iter_mut` et `contiguous_par_iter_mut` sur son `ComputeTaskPool` réglé à k ; trois témoins de surcoût : `scope-empty` (le scope de k − 1 threads qui posent la qualité de service et ne font rien d'autre), `scope-empty-unposed` (le même scope, mêmes réglages, tiré dans le même ordre que les autres cas, sans la pose) et `workers-empty` (un envoi aux workers qui ne font rien) ; **chaque thread qui calcule, dans chaque forme, en qualité de service « interactive pour l'utilisateur »** (voir « Protocole ») | ns par entité ; accélération et efficacité (accélération ÷ k) de chaque forme par rapport à la même forme à k = 1 (`questions.Q-ECS1.a7_scaling`), sans les témoins de surcoût, qui ne font rien à accélérer ; la qualité de service posée et relue dans chaque thread (`result.thread_classes`) |
| A8 | 1 000 000 d'entités vivantes | T0 (copie exacte des `Vec` tirés), T1, T1-B (`World::reserve` du témoin, puis création une par une : la table des entités, la liste des entités de l'archétype et les listes de blocs de ses colonnes réservées une fois, exactement ; blocs de capacité fixe ; T1-B, ensuite mis derrière ses cellules, garde ses archétypes et leurs listes d'entités à côté pendant la lecture de la mémoire, comme un monde T1-B entier), `bevy_ecs`, `hecs` (`World::spawn_batch` : colonnes réservées une fois, exactement), chacune dans **un processus neuf** | octets résidents par entité (`memory-stats`, différence avant et après la création, les entrées déjà tirées ; le `Vec` des handles que garde le banc est compté) |

### Partie B — taille de bloc et marquage

**B1**, T1 à 1 000 000 d'entités, à chaque taille de bloc : fractions 1/8, 1/4, 1/2, 1, 2 du
cache L1 de données **lu sur la machine** (`hw.perflevel0.l1dcachesize`, le niveau de cœurs
le plus rapide ; à défaut `hw.l1dcachesize`, ou sous Linux `/sys/…/cache/index0/size` ; ou le
réglage), la taille en octets étant la plus grande puissance de deux sous fraction × cache,
bornée entre la page (lue : `getconf PAGESIZE`) et 1 Mio ; et T1 sans blocs. Charges : A1 (T1 et
T1-B, pour Q-ECS10), A2, A3, A4. Le résultat publie le cache lu et chaque taille
(`result.machine_facts_for_the_rules`) ; sur la machine de mesure, 128 Kio, donc 16 à
256 Kio. Cette taille, celle de l'étiquette du cas (`0.5xL1=65536B`), est la taille **visée** :
un bloc tient la plus grande puissance de deux de lignes qui y tient, soit, pour les entités
de A1 (24 octets par ligne) à 64 Kio, 2 048 lignes, 48 Kio ; ce qu'il tient vraiment est publié
dans chaque cas (`chunk_layout`). Aucune seconde machine n'est mesurée.

**B2**, T1 à la taille par défaut (`T3DD_PREP_ECS_CHUNK_FRACTION`, ½ comme le défaut proposé
du design ; si B1 en retient une autre, relancer B2 avec ce réglage : voir « Pièges
connus »), 1 000 000 d'entités,
une fraction des lignes **réellement** modifiées (vitesse non nulle, réparties dans tous les
blocs ; les autres récrivent la même valeur) à 1 %, 10 % et 100 % :

| Forme | Ce qu'elle fait |
|-------|-----------------|
| `unmarked` | la boucle par tranche, aucune colonne de marques (témoin) |
| `raw-slice` | la boucle par tranche, le bloc marqué en une fois |
| `tracked-slice` | la boucle compare ancienne et nouvelle valeur (champ par champ, sans branche) et pose la marque par une sélection sans branche |
| `rows` | ligne par ligne, une ligne écrite et marquée seulement si sa valeur change |
| `enabled-runs` | sous un commutateur (un bit par ligne, allumé **exactement** pour les lignes mobiles : le meilleur cas de la forme, dit dans `how` et `config.toggles`), une tranche suivie par suite de lignes allumées (mots de 64 bits, comptage des zéros) |
| `pose-unmarked`, `pose-raw-slice`, `pose-tracked-slice` | les mêmes sur `PoseF64` (`f64` × 3 et un quaternion) |

Pour chaque forme : (a) le temps de l'écrivain, (b) celui d'un **lecteur aval** qui saute
magasin, colonnes et blocs non marqués et copie les lignes marquées dans un tampon (un
magasin sans marques ne dit rien : tout est copié), (c) la somme, mesurée dans la même passe.
Le contrôle vérifie que le lecteur trouve exactement ce qu'il doit : toutes les lignes pour
`unmarked` et les tranches brutes, les seules lignes mobiles pour les formes suivies.

### Partie C — positions du monde en `f64`

N ∈ {65 536, 1 048 576}, un thread, vitesse `glam::Vec3` en `f32` :

| # | Boucle | Formes |
|---|--------|--------|
| C1 | `p += v * dt` | `dvec3-one-column` (`glam::DVec3`), `f64-three-columns`, `vec3-f32` |
| C2 | distance au carré à un point, comptage sous un seuil (point et distance réglés : `T3DD_PREP_ECS_C2_POINT`, `T3DD_PREP_ECS_C2_RADIUS`, publiés dans `config`) | mêmes formes |
| C3 | copie de la position dans un tampon contigu de `f64` | mêmes formes |

### Partie D — coût de compilation d'une dérivation de réflexion

Le crate `derive/` : 150 structures de 5 champs scalaires (`f32`, `f64`, `u32`, `i64`,
`bool`) et 50 énumérations de 4 variantes dont 2 à données (`#[repr(u8)]`, qu'exige
`facet`), dérivées par (a) `serde` (`Serialize`, `Deserialize`), (b) `bevy_reflect`
(`Reflect`), (c) `facet` (`Facet`), (d) aucune. Son `src/lib.rs` est généré par la commande
(`src/derive.rs`), un test vérifie qu'il est identique. La commande le copie, pour chaque
option, sous `target/bench/prep-ecs-derive/<option>/` (hors de l'arbre suivi : la
modification d'un type ne salit pas le dépôt), en récupère les dépendances au build
(`cargo fetch --locked`, non chronométré), puis, à chacune des 5 répétitions et pour chaque
option à tour de rôle (ordre décalé à chaque répétition) :

- **build à froid** : dossier `target/` de la copie supprimé, `cargo build --locked
  --offline [--features …]` chronométré (le crate et toutes ses dépendances) ;
- **build incrémental** : le nom d'un champ d'une seule structure changé, même commande.

Profil dev **du workspace du moteur**, redit dans `derive/Cargo.toml` (`opt-level = 1`,
`debug = "line-tables-only"`, `incremental = true`, dépendances en `opt-level = 3` sans
débogage) ; la copie, sous la racine du dépôt, reçoit aussi le niveau de CPU plancher de
`.cargo/config.toml` (`apple-m1`), comme un build dev du moteur, et pareil pour chaque
option. Médiane de 5, comme `bench/temps-de-build/`. Publiés : médiane et écart
interquartile de chaque build, temps par type de chaque dérivation au-dessus du témoin, à
froid (`(froid médian − froid médian sans dérivation) ÷ nombre de types`, 200 par défaut :
surtout la compilation des dépendances, payée une fois) et en incrémental (`(incrémental
médian − incrémental médian sans dérivation) ÷ nombre de types` : le coût qui croît avec
chaque type, **le chiffre que lit le budget du Q-ECS8** ; le choix final revient à
l'architecte), et le graphe de chaque option par
`cargo tree -e normal,build` : versions majeures de `syn` (vu à l'essai : `serde` tire
`syn` 3, `bevy_reflect` tire `syn` 2 **et** 3 et `unsynn`, `facet` tire `unsynn`), présence
d'`unsynn`, nombre de crates. Les conditions de la machine sont relevées juste avant et
juste après la partie D : une mesure de temps de compilation est très sensible à la charge
(DEC-103).

### Partie E — plages contiguës ou blocs entrelacés

A1 à 1 000 000 d'entités, 8 threads (autre machine : le nombre de cœurs du niveau le plus
rapide, lu), aux deux tailles de bloc extrêmes de B1. Les blocs sont atteints par leurs
cellules (T1-B) sur les workers persistants : c'est la forme de l'ordonnanceur du design
(tâches `'static` sur des workers créés une fois), où des blocs se distribuent à la demande
entre threads qui volent (une plage prise par un curseur atomique, la cellule du bloc
prouvant que deux workers ne tiennent jamais le même). Ce n'est pas la seule façon en Rust
sûr : une file de références aux blocs, partagée dans un `std::thread::scope`, le
permettrait sans cellules, mais sur des threads créés à chaque passe, ce que l'ordonnanceur
du design n'est pas. La demande dit « T1 » : le stockage et la boucle sont ceux de T1, les
cellules en plus.

- Répartition `contiguous` : chaque worker a une plage contiguë de lots, puis vole dans les
  plages des autres, dans l'ordre, une fois la sienne finie.
- Répartition `interleaved` : le lot `b` va au worker `b mod k` (tourniquet), même vol.
- Lot d'au moins `m` blocs, m ∈ {1, 2, 4, 8, 16} (`tasks.min_blocks_per_batch`).
- Deux sondes, en plages contiguës : `borrows-only` (le même ordonnancement et les mêmes
  emprunts, sans la boucle) et `claims-only` (l'ordonnancement seul) : pour Q-ECS10, le
  coût des emprunts se lit net de l'ordonnancement.
- Chaque tâche prend les magasins une fois, avant ses lots ; les versions de la colonne et
  du magasin sont posées une fois après la passe. Le vol se fait par l'avant, sur le curseur
  du propriétaire du lot : un choix d'ordonnanceur (celui de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` peut voler par
  l'arrière), le même pour les deux répartitions.
- La référence d'efficacité : **le même ordonnanceur sur un seul worker** (plages contiguës,
  son envoi et ses emprunts payés comme sur k), à la même taille de bloc. Efficacité =
  (temps sur un worker) ÷ (k × temps sur k workers). À k = 1, le cas contigu sur k workers
  est ce worker unique. Les sondes n'ont pas d'efficacité (elles laissent la boucle de côté) :
  seul leur temps est publié, que lit le Q-ECS10.
- **Le Q-ECS5 lit une référence commune** : le worker unique au **plus grand** lot minimal
  m_max. L'efficacité de m vaut alors un(m_max) ÷ (k × s(m)), et m atteint 90 % de celle du
  plus grand quand **s(m) ≤ s(m_max) ÷ 0,9** (s : le temps sur k workers). Pourquoi : avec
  une référence par m, le coût propre des petits lots, payé sur un worker comme sur k,
  s'effaçait des deux côtés du rapport, et un m plus lent de 67 % en temps pouvait passer.
  L'efficacité de chaque m rapportée au worker unique à son propre m reste publiée à côté,
  sans verdict ; celle par rapport à T1 sur un thread, sans cellule (`1-thread@…`), aussi.

### Partie F — somme de flottants indépendante de la taille des blocs

Une colonne `f32` de 1 000 000 et 4 000 000 lignes (signe tiré, exposant décimal tiré dans
[−6, 6)), sur un thread et sur 8 (autre machine : le nombre de cœurs du niveau le plus
rapide), aux deux tailles de bloc extrêmes de B1, rapportées à des lignes de 4 octets, sans
les bornes `min_rows` et `max_rows` des archétypes (une colonne nue n'en est pas un :
l'étiquette dit les octets réellement pris) : sur la machine de mesure, 4 096 et 65 536
lignes (16 et 256 Kio).

- (a) `a-sequential` : ligne après ligne par bloc, puis les blocs dans l'ordre ;
- (b) `b-pairwise-simple` : par paires alignées sur le rang de ligne, par moitiés
  récursives ; `b-pairwise-levels` : le même arbre, niveau par niveau (addition de voisins
  que le compilateur vectorise) ; chaque bloc calcule le nœud qui le couvre, puis les nœuds
  des blocs sont combinés par le même arbre ; une ligne absente laisse passer l'autre
  branche sans addition ;
- (c) `c-sequential-f64` : la somme en suite en `f64`.

En parallèle, chaque worker calcule les nœuds d'une plage contiguë de blocs dans une case
par bloc, lue ensuite dans l'ordre. Référence de précision : la **somme exacte** (chaque
valeur en entier de la plus petite unité présente, additionnée sur 128 bits, arrondie une
fois en `f64`), non chronométrée ; (c) est chronométrée comme une troisième somme et son
erreur publiée comme les autres. Publiés : ns par ligne ; erreur relative de chaque somme
à la somme exacte ; pour (b), **l'égalité au bit près** sur les quatre configurations (et
les deux écritures) ; pour (a), l'écart entre les deux tailles de bloc. Chaque cas est
contrôlé : (b) doit rendre, au bit près, l'arbre calculé directement sur toute la colonne
sans connaître les blocs.

## Protocole

- **Où vit le banc.** Trois projets Cargo autonomes, chacun avec sa table `[workspace]`,
  hors du workspace du moteur, chacun avec son `Cargo.lock` committé et les lints du
  workspace (`unsafe_code = "forbid"`) :
  - `bench/prep-ecs/` : la commande ; elle ne dépend que de `bench/shared/` (la partie
    « machine » commune : verrou, refus, attente, conditions, masquage des chemins, un seul
    JSON) et de `serde_json` ; elle porte tous les réglages et leurs défauts ;
  - `bench/prep-ecs/loops/` : les charges et les candidates, construites une fois par
    variante ; elles reçoivent leurs paramètres de la commande (un fichier JSON) ;
  - `bench/prep-ecs/derive/` : le crate de la partie D.
- **Machine.** Alimentation secteur, mode d'énergie, état thermique (pression thermique) et
  charge sont relevés avant la mesure, après chaque lancement, avant et après la partie D,
  et après la mesure, par la partie « machine » commune : `bench/shared/README.md`,
  section « Ce qu'elle fait, dans l'ordre » (`pmset -g batt`, `pmset -g`, `notifyutil -g
  com.apple.system.thermalpressurelevel`, `vm.loadavg`, `ps`). Les applications ne sont pas
  fermées : la machine travaille à côté (DEC-103), le résultat le dit.
- **Toolchain.** Rust 1.100.0 (DEC-118 ; la demande dit encore 1.99.1 : un écart à la
  demande, la toolchain du dépôt ayant changé depuis), `rust-version = "1.100"` dans les
  trois manifestes, avec `[lints.cargo] unused_dependencies = "deny"`
  (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §15.6).
- **Build.** Profil `release` du moteur redit dans `loops/Cargo.toml` (`opt-level = 3`,
  `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`), sans
  instrumentation, et **redit à chaque build par `--config`** comme dans `prep-maths`
  (un test exige chaque clé du manifeste dans les `--config`) ; niveau de CPU `apple-m2`
  par `--config 'target."<hôte>".rustflags=["-C","target-cpu=apple-m2"]'` (l'hôte lu sur la machine par le compilateur, `aarch64-apple-darwin` sur celle de la mesure, jamais écrit dans le banc ; le niveau est lu avec les réglages, avant le verrou et tout build, par `CpuLevel::named_by_setting` : un niveau que le compilateur ne connaît pas, `native`, ou un niveau dont une extension manque à la machine est refusé en sortie 2, le message nommant `T3DD_PREP_ECS_CPU` ; un compilateur illisible est un échec, sortie 1)
  (réglable : `T3DD_PREP_ECS_CPU`). Les variables qui changeraient un build (`RUSTFLAGS`,
  `CARGO_PROFILE_*`…) sont refusées, celles qui le situent relevées, triées par nom (les
  listes de `bench-runner`, les seules, que `xtask` prend aussi, comme dans `prep-maths`). Après
  chaque build, le programme dit pour quoi il a été compilé (`--describe`) : le contrôle
  commun par niveau de processeur (`CpuLevel::check_release_with`, voir
  `bench/shared/README.md`), au niveau de `T3DD_PREP_ECS_CPU`, lu sur la machine avant tout
  build (DEC-148) ; puis les bonnes options ; sinon arrêt, avec la raison.
- **Trois variantes**, chacune dans `target/bench/prep-ecs-loops/<variante>` :

  | Variante | Options | Sert |
  |----------|---------|------|
  | `main` | — | A1 à A6, A8, B, C, E, F |
  | `bevy-multi-threaded` | `bevy_ecs/multi_threaded` | A7 seulement (la demande) ; toutes les candidates de A7 y tournent, pour qu'elles se comparent dans le même processus |
  | `count-allocations` | un allocateur compteur (`stats_alloc`) devant celui du système | les allocations de A4 et A5, non chronométrées : ses compteurs atomiques, touchés par chaque allocation, ne pèsent sur aucun temps publié |

- **Lancements.** Chaque tour (`T3DD_PREP_ECS_RUNS`, 3 par défaut) fait : un lancement
  `main`, un lancement A7 par nombre de threads (le réservoir de `bevy_ecs` est global et
  ne se règle qu'une fois par processus), et pour A8 des lancements d'un processus neuf par
  candidate (10 par candidate en tout, répartis entre les tours), **par manches** : une
  manche lance chaque candidate une fois (t0, t1, …, puis t0, t1, …). L'ordre d'un tour —
  les lancements chronométrés et les manches de A8 — et l'ordre des candidates dans chaque
  manche sont **tirés de la graine d'ordre** du tour (la graine plus le numéro du tour).
  Les conditions de la machine sont relevées après chaque lancement (`result.runs`). Puis,
  une fois, le compte des allocations (build `count-allocations`), puis la partie D.
- **Un échec.** Un lancement qui échoue, un cas qui rate son contrôle (sortie 1 : sa sortie
  est lue et le nom du cas dit), un compte d'allocations ou une partie D qui échoue arrêtent
  la mesure : la commande sort en erreur et rien n'est publié comme résultat valide. Avant,
  elle met ensemble ce qui a passé (cas fusionnés et leurs statistiques, A8, journal des
  lancements, avec `noise_rule` et `clock_step_ns`, d'où viennent les `clock_tick_ns` des cas) et
  l'écrit dans le dossier brut, `partial-summary.json`.
- **Groupes et alternance.** Dans un lancement, un groupe est une charge à une taille ;
  toutes ses candidates et formes sont construites ensemble, sur les mêmes entrées, puis
  échauffées et calibrées une à une, puis échantillonnées par tours : un échantillon de
  chaque cas par tour, dans un ordre mélangé à chaque tour, **chaque échantillon précédé
  d'une passe non chronométrée** de son cas. Le groupe est rendu avant le suivant.
- **Échauffement.** Par cas, dans chaque lancement : une première passe, froide, puis des
  lots de passes doublés (1, 2, 4…), un au moins, coupés pour finir près de
  `T3DD_PREP_ECS_WARMUP_MS` (300 ms par défaut) au rythme de l'horloge murale : la chauffe dure
  le plus long du réglage et de la passe froide, plus une passe chaude au plus (la boucle de
  chauffe commune, `timing::warm_up_runs`, `ColdPass::ApartThenWarm`). Le nombre de passes
  d'un échantillon sort du rythme **chronométré** des passes qui suivent la froide (ce que lit l'horloge, que dit chaque
  charge : la somme de ses métriques, ou en B2 `writer+reader` seul, qui contient les deux
  autres), pour que la partie chronométrée d'un échantillon dure au moins
  `T3DD_PREP_ECS_SAMPLE_MS` (20 ms) ; le rythme mural ne sert que si rien n'a été
  chronométré.
- **Échantillons.** `T3DD_PREP_ECS_SAMPLES` (21 par défaut, au moins 10 pour une mesure),
  répartis entre les tours ; un échantillon = temps de ses passes ÷ (passes × unités par
  passe). Statistique : médiane, quartiles, écart interquartile de tous les échantillons de
  tous les lancements ; jamais le meilleur. Échantillons bruts publiés.
- **Cadre de mesure : diffère de la demande**, comme `prep-maths` et pour les mêmes
  raisons : ni `criterion` 0.8.2 ni `divan` 0.1.21 n'alternent les candidates échantillon
  par échantillon, ne fusionnent les échantillons de plusieurs processus, ni ne contrôlent
  les sorties dans le même JSON. Chronométrage maison (`calibrate` et `measure` de
  `loops/src/main.rs`, horloge monotone `Instant`), statistiques dans `src/stats.rs`
  (testées). **Le compteur d'allocations de `divan` n'est pas utilisé** : il n'est lisible
  que par le harnais de `divan` (ses compteurs sont privés à la crate, lu dans son source
  0.1.21) ; `stats_alloc` 0.1.10 (MIT) en tient lieu, dans un build à part.
- **Chronométrage partiel.** A5 chronomètre création et destruction à part dans la même
  passe ; A6 ne chronomètre que le lecteur, l'écrivain ne l'est pas — **sauf à 0 %** : les
  passes sont alors chronométrées d'un bloc, chacune avec son écrivain qui n'écrit rien mais
  avance la version (T1 : `next_version`, `bevy_ecs` : `World::clear_trackers`, `hecs` :
  rien), pour qu'un lecteur qui saute tout (quelques nanosecondes pour T1 et `summary-tick`)
  ne soit pas noyé dans la résolution de l'horloge (41,7 ns sur la machine de mesure :
  l'horloge monotone avance au rythme du compteur du système, `hw.tbfrequency` = 24 000 000
  Hz, lu par `sysctl`, soit un pas de 1/24 MHz) ; les
  lecteurs qui comparent chaque ligne (`Changed<Health>`, `ChangeTracker`) prennent, eux, de
  l'ordre de la milliseconde. Ce bloc contient donc l'écrivain vide : une seconde métrique,
  `writer-alone`, chronomètre les mêmes passes de l'écrivain seul, et le Q-ECS4 publie le
  lecteur net de l'écrivain à côté du bloc. B2 chronomètre écrivain, lecteur et leur somme
  dans la même passe.
- **Équité.** Mêmes entrées, même ordre de création, même arithmétique dans le même ordre
  d'opérations (`Position::integrated`, sans contraction en FMA) pour toutes les
  candidates, mêmes handles dans le même ordre mélangé, mêmes entités changées ; chaque
  candidate dans sa meilleure forme offerte, et aussi dans la forme de la bascule pour
  `hecs` ; la barrière `black_box` par passe ; aucune génération dans une passe. Les
  boucles des témoins par bloc sont des fonctions `#[inline(never)]` (un appel par bloc de
  64 lignes au moins), pour se lire par leur nom dans le code machine.
- **A8 : l'ordre de remplissage, vérifié (2026-11-18).** Rien n'avantage une candidate.
  (1) Chaque candidate reçoit la même population, tirée de la même graine et du même flux,
  et crée ses entités dans le même ordre, celui du tirage ; le test
  `part_a::tests::a8_fills_every_candidate_with_the_same_rows_in_the_same_order` vérifie, rang
  par rang, que l'entité de chaque rang porte la même position, la même vitesse et la même
  santé dans les cinq, et qu'elle est à la ligne de son rang dans T0 et T1. (2) Les façons de
  remplir diffèrent (copie pour T0, réserve puis création une par une pour T1 et T1-B,
  `spawn_batch` pour `bevy_ecs` et `hecs`, chacune la meilleure qu'elle offre, toutes
  réservées une fois, exactement) : c'est la méthode, pas l'ordre. (3) La mémoire d'avant est
  lue après le tirage et avant tout remplissage, dans un processus neuf par candidate ; après
  le remplissage, seule la mémoire résidente est lue, aucune ligne : il n'y a pas de « lignes
  lues ensuite » que l'ordre pourrait favoriser. (4) L'ordre des lancements est tiré par la
  graine, par manches de toutes les candidates (voir « Lancements »), pas décalé d'un cran :
  il ne garantit pas que chaque candidate occupe chaque place autant de fois, mais une place
  ne compte pas ici (un processus neuf ne garde rien du précédent). Au premier tour, les 10
  processus de chaque candidate donnent un écart interquartile d'au plus 0,05 octet par entité
  (trois pages de 16 Kio sur 1 000 000 d'entités ; `bench/resultats/P1/prep-ecs.json`,
  commit 4979a19), quelle que soit leur place, quand les candidates diffèrent d'au moins 0,17 octet par entité. Rien n'est changé.
- **A7 : ce qui alloue dans la passe chronométrée.** Rien dans notre code : ni les boucles, ni
  les emprunts de T1-B, ni le découpage en plages (rangement par segments compris), ni la
  requête de `hecs` sur `&World` et son `iter_batched` (son cache de requête est fait à la
  première passe, puis réutilisé). Ce qui alloue, c'est la bibliothèque standard quand elle
  crée les threads d'un `std::thread::scope` : 1 allocation par passe pour le scope lui-même,
  et 3 par thread créé (vu au test sur la machine de mesure, Rust 1.100.0 : 7 par passe à
  3 threads ; le test ne suppose pas ce nombre). Toutes les formes `scope` et
  `scope-empty` la paient de la même façon, et `scope-empty` la mesure à part ; elle fait
  partie de la forme que la demande impose (des threads créés à chaque passe), elle ne
  peut pas sortir du chronomètre sans changer la forme. Les workers de T1-B n'allouent rien
  par passe (0, comme `workers-empty`). Le réservoir de `bevy_tasks` (forme
  `iter-batched-pool` de `hecs`) et celui de `bevy_ecs` allouent dans leur propre appel :
  c'est leur coût, mesuré comme tel. **Preuve** : le test
  `part_a7::tests::a_timed_pass_allocates_no_more_than_its_witness` relance le programme de
  test sur lui-même, seul, avec un compteur d'allocations (le test compté,
  `passes_counted_alone`, est marqué « ignoré » et ne tourne que dans ce processus), et
  vérifie que chaque forme alloue exactement ce qu'alloue son témoin (`scope-empty` ou
  `workers-empty`), à 1 et à 3 threads. Chaque compte garde **chaque** fenêtre de 8 passes,
  5 fenêtres après 3 passes d'échauffement : toutes les fenêtres de la forme et de son témoin
  doivent être égales. Le test échoue aussi si un compte manque, ou si une fenêtre de
  `scope-empty` à 3 threads ne compte aucune allocation (le compteur serait éteint). Les files
  de la bibliothèque standard, qui portent l'envoi aux workers, allouent 2 ou 3 fois de temps en temps quand la machine
  est chargée (vu avec douze tests lancés ensemble, dans la forme comme dans son témoin) : une
  forme et son témoin sont alors recomptés, 5 fois au plus, jusqu'à un compte stable des
  deux. **Ce que le test attrape** : une allocation régulière de la forme, qui revient au
  moins une fois toutes les 40 passes après l'échauffement, est dans chacune des cinq
  tentatives et fait échouer le test (vérifié : une allocation ajoutée exprès toutes les 20
  passes de `t1/scope` le fait échouer). Une allocation de la forme qui dépend du moment
  (de l'ordre où les threads tournent) pourrait passer, si une seule des cinq tentatives
  tombe stable : un cas rare, noté, et le test reste tel quel. Chaque forme est comptée seule
  dans le processus. Pourquoi seule : créer un thread alloue un peu plus quand d'autres
  threads vivent dans le processus (vu : 9 à 11 allocations par passe au lieu de 7 avec neuf
  threads au repos à côté, quelle que soit la forme) ; dans un lancement, toutes les formes
  d'un groupe vivent ensemble et paient ce surplus de la même façon. Cause probable, non lue
  dans le source de la bibliothèque standard : ce qu'elle garde sur chaque thread vivant.
- **Le type `&'static mut` des requêtes gardées.** Les requêtes gardées d'un cas nomment le
  type `&'static mut Position`, écrit tel quel : le contrôle de conformité lit le Rust en
  jetons et ne le prend pas pour un élément `static mut` (DEC-224, réponse A6). L'alias qui
  contournait l'ancien script bash est retiré (lot `core-LT4`).
- **Contrôles, hors région chronométrée.** Chaque cas est contrôlé après ses échantillons ;
  un échec arrête le lancement (sortie 1) et la commande refuse de fusionner. Intégrations :
  64 entités rejouées depuis leur départ pour autant de passes que la candidate en a faites,
  identiques au bit près. Lectures : la somme identique au bit près à celle calculée
  directement. A4 : après les ajouts, exactement les entités choisies portent `Mass`, plus
  aucune après les retraits. A5 : la population revenue à N, chaque handle vivant valide ; pour `t1/batch`, en plus, chaque
  handle vivant à la ligne de son archétype que donne la table des entités, chaque entité d'un
  archétype là où la table la place, et chaque colonne de chaque magasin aussi longue que son
  archétype (lignes comptées dans ses blocs et compte gardé, `World::layout_error`).
  A6 et B2 : le lecteur trouve exactement les lignes écrites. C : rejeu, copie vérifiée,
  comptage de C2 comparé à celui calculé directement sur les positions tirées, sans les
  boucles mesurées. E : rejeu ; les sondes, qui n'écrivent rien, et les témoins de surcoût de
  A7 ne contrôlent que la réponse de chaque passe (un emprunt refusé, un worker perdu : la
  passe échoue). F : résultat identique au bit près au calcul direct.
- **A7, qualité de service « interactive pour l'utilisateur » : posée à toutes les
  candidates et à tous les témoins**, sans `unsafe` chez nous : par `gdt-cpus` 0.2606.1
  (`set_thread_priority(Highest)`, la classe `USER_INTERACTIVE` à sa propre priorité, lu dans
  son source ; l'appel au système, `pthread_set_qos_class_self_np`, est dans cette
  bibliothèque, et le `unsafe` interne d'une bibliothèque tierce n'est pas le nôtre,
  `docs/regles/07-conventions-rust.md` ; c'est celle que retient DEC-108), relue sur
  le même thread par `objc2-foundation` (`NSThread::qualityOfService`), `loops/src/class.rs`.
  Un thread créé par `std::thread` part dans la classe par défaut, pas dans celle du thread
  qui le crée (vu sur la machine de mesure, et vérifié par un test) : **chaque thread qui
  calcule la pose lui-même, à son début**. Le thread appelant, une fois au début du lancement
  de A7, avant qu'aucun thread soit créé (il calcule la dernière part des formes `scope` et
  prend des paquets dans les réservoirs de `bevy_tasks`), sa classe relue avant et après la
  pose (`read_before`, `read_after`) : lancé depuis un terminal, il a déjà la classe
  interactive, et la relecture d'après ne prouverait pas la pose à elle seule ; les workers
  de T1-B et de `workers-empty`, une fois à leur création ; les threads des réservoirs de `bevy_tasks`
  (`ComputeTaskPool` de `bevy_ecs` et réservoir de `hecs` `iter-batched-pool`), une fois à
  leur création, par le crochet de démarrage de thread de `bevy_tasks`
  (`TaskPoolBuilder::on_thread_spawn`) ; les threads d'un `std::thread::scope` (T0, T1,
  `hecs` `iter-batched-scope`, et `scope-empty`), **à chaque passe**, puisqu'ils sont créés à
  chaque passe : ce coût est dans leur temps, alors que les formes à réservoir le paient une
  fois, à la création. `scope-empty` mesure la création des k − 1 threads **et** la pose ;
  `scope-empty-unposed`, le même travail sans la pose, mesure la création seule ; leur
  différence est la pose. Chaque ligne A7 du Q-ECS1 publie, à côté de `t1/scope`, ces trois
  coûts dans l'unité de la ligne et par passe, et les formes qui les paient à chaque passe
  (`questions.Q-ECS1.rows[].scope_threads_per_pass`) ; **le verdict du Q-ECS1 garde la
  pose**, comme le veut la demande (« chaque thread qui calcule »), et T1 la paie face à des
  bibliothèques qui ne la paient qu'une fois, ce que ne paierait pas l'ordonnanceur du design
  (workers créés une fois). **Question à l'auteur de la demande** : le verdict du Q-ECS1 en
  A7 garde-t-il la pose dans le temps de `t1/scope`, ou la retire-t-il (le temps de
  `t1/scope` moins la pose publiée) ? Le banc ne tranche pas. Chaque thread relit sa classe
  juste après l'avoir posée : à leur création pour les threads d'un réservoir, pendant une
  passe non chronométrée avant l'échauffement de chaque cas pour ceux d'un scope ;
  l'étalonnage, qui fixe le nombre de passes d'un échantillon, se fait relecture éteinte
  (aucune passe chronométrée ni d'étalonnage ne paie la lecture). Le résultat publie, cas
  par cas et lancement par lancement, ce qui a été posé, combien de threads ont relu quelle
  classe, les poses refusées ou dégradées (`cases[].thread_classes_by_launch`), la classe
  du thread appelant de chaque lancement (`result.runs[].calling_thread_class`), et le
  bilan (`result.thread_classes`, `every_a7_thread_read_the_class_asked`, `null` quand
  aucun cas de A7 n'a tourné ; `scope-empty-unposed`, qui ne pose rien exprès, n'y entre
  pas). Hors de A7, rien n'est posé (la demande ne le demande pas) : le thread de mesure
  garde la classe que le système lui donne, relue et publiée de même.
- **Un thread sur un cœur performance : non garanti.** Le système de la machine de
  référence ne fixe pas un thread sur un cœur : sur Apple Silicon, le noyau refuse la
  politique d'affinité (`THREAD_AFFINITY_POLICY`), et `gdt-cpus` le rend en
  `Error::Unsupported` sous macOS (`set_thread_affinity`, lu dans son source 0.2606.1).
  Aucun `unsafe` n'y changerait rien. Le seul levier est la qualité de service, qui oriente
  le système vers les cœurs performance sans l'y obliger : posée en A7 ; ailleurs, le thread
  de mesure a la classe que le système lui donne (relue dans le résultat). Sur une machine
  chargée, un échantillon peut tomber sur un cœur efficacité ; les charges relevées entre
  les lancements disent dans quelle mesure c'était possible.
- **Affichage** : sans objet (aucune image).
- **A7, nombre de threads.** Sur k threads, chaque forme calcule sur k threads au plus.
  `std::thread::scope` (T0, T1, `hecs` `iter-batched-scope`) crée k − 1 threads à chaque
  passe et fait la dernière part sur le thread appelant (à k = 1, aucun thread créé) : leur
  coût est mesuré à part (`scope-empty`, k − 1 threads vides qui posent la classe ;
  `scope-empty-unposed`, les mêmes sans la pose). Les k workers de T1-B sont
  créés une fois, le thread appelant attend (`workers-empty` mesure un envoi à vide) : **à
  k = 1, T1-B contient donc un envoi** à un worker, que les autres formes n'ont pas. Le
  réservoir de `bevy_ecs` est réglé à k (`TaskPoolBuilder::num_threads`) ; son `par_iter`
  coupe la requête en k paquets, que prennent ses k threads et le thread appelant, qui
  travaille pendant qu'il attend (`bevy_tasks` 0.20.1, `scope`) : k paquets, donc k cœurs au
  plus, pas k + 1 ; à k = 1, il parcourt en série sur le thread appelant (son `par_iter` le
  fait sous 2 threads de réservoir). La forme `iter-batched-pool` de `hecs` passe par le même
  mécanisme sur son réservoir à lui. La fiche le dit, le banc ne le corrige pas.

### Code généré

Relevé le 2026-11-17 sur le commit `c07be57`, en Rust 1.99.1 (avant DEC-118), par
`objdump -d` d'un build `release` à
`apple-m2` de la variante `bevy-multi-threaded` (qui contient toutes les boucles) gardant
ses symboles (`--config profile.release.strip=false`) :

- `t1::integrate_chunk` (la tranche brute) : **vectorisée** (`fmul.4s`, `fadd.4s`).
- `t1::integrate_chunk_tracked` (tranche suivie, `Position`, `f32` × 3) : **vectorisée**
  (`ld3.4s`, quatre lignes à la fois, comparaison et sélection vectorielles) — **à
  condition** de comparer les champs sans court-circuit (`(a.x != b.x) | …`,
  `t1::position_differs`) ; avec le `PartialEq` dérivé (`!=` sur la structure, qui
  s'arrête au premier champ différent), la boucle restait scalaire. La forme mesurée est la
  forme vectorisée.
- `t1::integrate_pose_chunk_tracked` (`PoseF64`, `f64` × 3 et quaternion `f32` × 4) :
  **vectorisée d'une ligne à l'autre** depuis que `t1::pose_differs` compare les motifs de
  bits (`to_bits()`) : la rotation recopiée n'est plus comparée à elle-même (une
  comparaison de flottants `x != x` restait, vraie pour un NaN, et gardait la boucle
  scalaire). Huit lignes par tour : vitesses par `ld3.4s`, élargies par `fcvtl`/`fcvtl2`,
  `fmul.2d`, `fadd.2d`, comparaison par `cmeq.2d`, marques posées par `bit.16b` ; les
  positions, de pas 40 octets, se chargent voie par voie (`ld1.d`). La même pose sans
  marques (`integrate_pose_chunk`) l'est aussi (`ld3.4s`, `fcvtl`, `fmul.2d`).
- `t1::integrate_chunk_rows` (ligne par ligne) : scalaire, une branche par ligne.
- `part_f::pair_level` (addition de voisins, (b) par niveaux) : **vectorisée** par un
  chargement désentrelacé puis une addition verticale (`ld2.4s` puis `fadd.4s`) ;
  **l'addition par paires `faddp` n'apparaît pas** : le compilateur obtient le même
  résultat, au bit près, par l'autre forme. La somme en suite `f32` (a) reste scalaire
  (l'ordre des additions l'impose).
- `hecs` en A7, le paquet parcouru par `for_each`, dans les deux formes (`iter-batched-scope`
  sur un thread de la portée, `iter-batched-pool` dans la tâche du réservoir) :
  **vectorisé**, quatre lignes de `Position` et `Velocity` par tour (`ldp q`, `fmul.4s`,
  `fadd.4s`, `stp q`), la fin du paquet ligne par ligne.

À refaire sur le commit mesuré, en Rust 1.100.0 : le code peut changer d'un commit et d'une
version du compilateur à l'autre. Il n'est pas refait ici : seul l'essai à blanc a tourné en
1.100.0.

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ne s'applique, et
aucun niveau de rendu. Ses propres réglages, chacun avec un défaut, tous lus et vérifiés
avant le verrou et le premier build ; les valeurs effectives sont écrites dans le résultat
(`bench_settings`), les variables `T3DD_*` posées aussi (`environment`). Une liste de nombres
est lue triée, chaque valeur une fois (une valeur répétée ferait deux cas du même nom), sauf
le point de C2, lu dans son ordre ; un réglage d'un seul nombre refuse une liste :

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_ECS_PARTS` | `A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E` (le second tour, DEC-128, dont le résultat est la sortie par défaut) | parties et charges à lancer, parmi `A1,A2,A3,A4,A5,A6,A7,A8,B1,B2,C,D,E,F` (toutes, au premier tour) |
| `T3DD_PREP_ECS_SIZES` | `10000,100000,1000000,4000000` | entités de A1 à A5 |
| `T3DD_PREP_ECS_SAMPLES` | 21 | échantillons par cas, sur tous les tours ; au moins 10 hors essai |
| `T3DD_PREP_ECS_RUNS` | 3 | tours ; au plus les échantillons |
| `T3DD_PREP_ECS_SAMPLE_MS` | 20 | durée minimale d'un échantillon (ms) |
| `T3DD_PREP_ECS_WARMUP_MS` | 300 | échauffement de chaque cas dans chaque lancement (ms) |
| `T3DD_PREP_ECS_SEED` | 20261117 | graine des données et de l'ordre des échantillons |
| `T3DD_PREP_ECS_CPU` | `apple-m2` | niveau de CPU des builds ; refusé (sortie 2, le réglage nommé) quand le compilateur ne le connaît pas, quand c'est `native` ou quand une de ses extensions manque à la machine |
| `T3DD_PREP_ECS_L1D_BYTES` | lu sur la machine | cache L1 de données du niveau de cœurs le plus rapide |
| `T3DD_PREP_ECS_PAGE_BYTES` | lue sur la machine | page mémoire (borne basse d'un bloc) ; une puissance de deux, sinon refus (les lignes d'un bloc de F, ses octets ÷ 4, le restent) |
| `T3DD_PREP_ECS_FAST_CORES` | lu sur la machine | cœurs du niveau le plus rapide |
| `T3DD_PREP_ECS_CHUNK_FRACTION` | 0.5 | fraction du cache visée par un bloc hors de B1 (défaut proposé du design) |
| `T3DD_PREP_ECS_CHUNK_CEILING_BYTES` | 1048576 | taille visée au plus par un bloc, une puissance de deux, pas sous la page (la borne basse ; règle du design) |
| `T3DD_PREP_ECS_MIN_ROWS` | 64 | lignes au moins par bloc (`ecs.chunk.min_rows`), portée à la puissance de deux supérieure (100 donne 128), qui ne doit pas dépasser `MAX_ROWS` ; la taille réelle est publiée (`chunk_layout`, voir « Métriques ») |
| `T3DD_PREP_ECS_MAX_ROWS` | 16384 | lignes au plus par bloc (`ecs.chunk.max_rows`) ; une valeur qui n'est pas une puissance de deux est ramenée à celle du dessous (100 donne 64) ; multipliée par `T3DD_PREP_ECS_SEGMENT_BLOCKS`, cette puissance de deux reste sous 2³² (une ligne est comptée sur 32 bits), sinon la commande refuse |
| `T3DD_PREP_ECS_SPARE_PER_COLUMN` | 1 | blocs vides gardés par colonne (`ecs.chunk.spare_per_column`), hors des formes corrigées de A4 et A5, qui les gardent tous |
| `T3DD_PREP_ECS_SEGMENT_BLOCKS` | 16 | blocs côte à côte dans un segment des formes rangées par segments (second tour), une puissance de deux, au plus 1024 |
| `T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN` | 0 | part dont T1 peut perdre sur une opération courante avant que le Q-ECS1 le compte (DEC-130 : aucune), de 0 à 10 ; autre que 0 en essai seulement (`--trial`), refusée dans une mesure |
| `T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN` | 0 | la même sur un changement de structure (DEC-130 : aucune), de 0 à 10 ; autre que 0 en essai seulement (`--trial`), refusée dans une mesure |
| `T3DD_PREP_ECS_B1_FRACTIONS` | `0.125,0.25,0.5,1,2` | fractions de B1 (la colonne sans blocs s'y ajoute) |
| `T3DD_PREP_ECS_B_ENTITIES` | 1000000 | entités de B1, B2 et E |
| `T3DD_PREP_ECS_A4_FRACTION` | 0.1 | entités changées en A4 (et B1 A4) |
| `T3DD_PREP_ECS_A5_CHURN` | 100000 | créations et destructions par passe en A5 |
| `T3DD_PREP_ECS_A6_ENTITIES` | 1000000 | entités de A6 |
| `T3DD_PREP_ECS_A6_FRACTIONS` | `0.01,0` | lignes écrites avant chaque lecteur de A6 |
| `T3DD_PREP_ECS_A7_SIZES` | `1000000,4000000` | entités de A7 |
| `T3DD_PREP_ECS_A7_THREADS` | 1, 2, 4, 6, 8 jusqu'au nombre de cœurs rapides, et ce nombre | threads de A7 ; 1 en fait partie (l'accélération se lit sur un thread) |
| `T3DD_PREP_ECS_A8_ENTITIES` | 1000000 | entités de A8 |
| `T3DD_PREP_ECS_A8_SAMPLES` | 10 | processus par candidate en A8 sur tous les tours ; au moins 10 hors essai |
| `T3DD_PREP_ECS_B2_FRACTIONS` | `0.01,0.1,1` | lignes réellement changées en B2 |
| `T3DD_PREP_ECS_C_SIZES` | `65536,1048576` | positions de C |
| `T3DD_PREP_ECS_C2_POINT` | `100,-200,300` | le point de C2, trois coordonnées |
| `T3DD_PREP_ECS_C2_RADIUS` | 800 | la distance sous laquelle C2 compte une position |
| `T3DD_PREP_ECS_E_THREADS` | cœurs rapides | threads de E |
| `T3DD_PREP_ECS_E_FRACTIONS` | la plus petite et la plus grande de B1, et `T3DD_PREP_ECS_CHUNK_FRACTION` | tailles de bloc de E |
| `T3DD_PREP_ECS_E_BATCHES` | `1,2,4,8,16` | blocs au moins par lot en E |
| `T3DD_PREP_ECS_F_SIZES` | `1000000,4000000` | lignes de F |
| `T3DD_PREP_ECS_F_THREADS` | cœurs rapides | threads de F (en plus d'un ; à 1, un seul cas par somme) |
| `T3DD_PREP_ECS_F_FRACTIONS` | la plus petite et la plus grande de B1 | tailles de bloc de F |
| `T3DD_PREP_ECS_F_EXPONENT` | 6 | exposants décimaux des valeurs de F, dans [−x, x) ; au plus 11 (au-delà, la somme exacte ne tient plus dans ses 128 bits à 4 000 000 de lignes) |
| `T3DD_PREP_ECS_ALLOCATION_WARMUP` | 3 | passes avant le compte des allocations de A4 et A5 |
| `T3DD_PREP_ECS_ALLOCATION_PASSES` | 3 | passes comptées |
| `T3DD_PREP_ECS_D_STRUCTS` | 150 | structures de D |
| `T3DD_PREP_ECS_D_ENUMS` | 50 | énumérations de D |
| `T3DD_PREP_ECS_D_REPEATS` | 5 | builds à froid et incrémentaux par option en D |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

Options de la commande : `--trial` (essai à blanc, `bench/shared/README.md`) et
`--output <fichier>`. La commande tourne **sous macOS** (relevés de `bench/shared`).

## Mesurer tout de suite sur une machine chargée (DEC-103)

Depuis la racine, sur un commit, l'arbre propre, et **aucun commit dans l'arbre pendant la
mesure**, même de documents : le banc refuse son résultat quand le commit change pendant
qu'il tourne (DEC-124, `bench/README.md`) :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --locked --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs --
```

Le résultat dit alors `"machine_at_rest": false` et pourquoi, avec la charge avant, après
chaque lancement, avant et après la partie D, et après la mesure. Un autre banc, ou un
programme `prep-ecs-loops` laissé par un lancement interrompu, fait toujours refuser.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `cases[].metrics[].ns_per_unit.median`, `q1`, `q3`, `iqr`, `samples` | ns | sur tous les échantillons d'un cas, tous lancements ; l'unité (`unit`) est l'entité, la lecture, le changement, la création, la destruction, la ligne ou la position, selon la charge |
| `cases[].metrics[].samples_ns_per_unit` | ns | chaque échantillon |
| `cases[].passes_per_sample` | nombre | par lancement |
| `cases[].config.chunk_layout.rows_per_chunk`, `row_bytes` | lignes, octets | les lignes qu'un bloc de T1 tient **vraiment** pour l'archétype de la charge (T1-B et la forme rangée par segments, convertis de T1, ont les mêmes), et les octets d'une de ses lignes ; `null` sans blocs. Les réglages ne font que les borner : une puissance de deux, la taille visée et `MAX_ROWS` arrondis vers le bas, `MIN_ROWS` vers le haut. Ces nombres sont lus dans un monde de T1 construit avec la même règle (`worlds::chunk_layout`), pas recalculés à part ; un test les compare à la règle et aux colonnes d'un monde entier. En A4, `chunk_layout_with_mass` pour l'archétype où passent les entités changées ; en A7, `hecs_rows_per_batch`, les lignes d'un paquet de `hecs` (des blocs entiers de T1, pour qu'il parcoure les mêmes parts) ; en A8, `memory[].chunk_layout` pour T1 et T1-B. B2 et F publient déjà `rows_per_chunk` |
| `allocations[].allocations.allocations_per_pass`, `reallocations_per_pass`, `bytes_allocated_per_pass` | nombre, octets | A4 et A5, après `T3DD_PREP_ECS_ALLOCATION_WARMUP` passes, sur `T3DD_PREP_ECS_ALLOCATION_PASSES` passes |
| `allocations[].allocations_as_expected`, `allocations_expected.every_one_held` | oui ou non | les formes corrigées de T1 en A4 et A5 : 0 allocation et 0 réallocation par passe |
| `questions.Q-ECS1.rows[].t1_over_library`, `t1_iqr`, `library_iqr`, `gap` | rapport ; ns ; `beyond the noise`, `in the noise` ou `below the clock's resolution` | DEC-130 : chaque ligne, sans seuil ; `margin`, `within_margin`, `noise_against_the_margin` et `library_faster_beyond_the_noise_and_the_margin` lisent les réglages de marge (0 par défaut) et ne se comparent pas au premier tour ; `first_round_margin`, `within_the_first_round_margin` et `noise_against_the_first_round_margin` lisent ses 10 % et 25 % |
| `memory[].bytes_per_entity` | octets | A8, un processus par valeur |
| `part_d.options[].cold_seconds`, `incremental_seconds` | s | médiane et quartiles de 5 builds |
| `part_d.options[].cold_seconds_per_type_over_none` | s | (froid médian − froid médian du témoin) ÷ nombre de types |
| `part_d.options[].incremental_seconds_per_type_over_none` | s | (incrémental médian − incrémental médian du témoin) ÷ nombre de types : le budget du Q-ECS8 |
| `cases[].thread_classes_by_launch` | nombre de threads | A7 : par lancement, la classe demandée, qui l'a posée, quand, combien de threads ont relu chaque classe, les poses refusées et dégradées ; bilan dans `thread_classes` |
| `questions.Q-ECS1.rows[].scope_threads_per_pass` | ns par entité ; ns par passe (`per_pass_ns`) | A7, à chaque nombre de threads : `made_and_posed` (`scope-empty`), `made_unposed` (`scope-empty-unposed`), `pose` (leur différence, avec le plus grand écart interquartile des deux), `threads_made_per_pass` (k − 1), `paid_by` (les cas qui créent et posent leurs threads à chaque passe) |
| `questions` | — | pour chaque Q-ECS, les chiffres que lit sa règle, rapports de médianes et verdict de bruit de **chaque** comparaison qu'elle lit (contre un seuil : la médiane, l'écart interquartile et le pas de l'autre multipliés par le facteur du seuil ; pour une différence de médianes, le plus grand écart interquartile et le plus grand pas de ses termes) |
| `clock_step_ns` | ns | le pas de l'horloge (`Instant`), lu par `bench_runner::clock_step_ns` sur la machine, une fois les lancements finis |
| `cases[].metrics[].ns_per_unit.clock_tick_ns`, `clock_tick_ns` de chaque statistique | ns par unité | ce pas dans l'unité des échantillons : divisé par les passes de l'échantillon le plus grossier et par les unités d'une passe (`null` sans le pas) ; la règle du bruit le lit |

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces et des témoins.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-ecs-tour2.json` par défaut (le premier tour :
`bench/resultats/P1/prep-ecs.json`, de même format, sans `allocations_expected`) : l'enveloppe de `bench/shared/` (banc,
essai ou non, machine au repos ou non et pourquoi, date, commit, changements de l'arbre,
commande rejouable, réglages, machine et OS, conditions avant et après, durées), puis
`result` : `toolchain`, `resolved_versions`, `builds` (commande de build rejouable et ce
que chaque variante dit avoir compilé), `machine_facts_for_the_rules` (cache, page, cœurs
lus, tailles de bloc qui en sortent), `protocol_of_the_inputs`, `thread_classes` (A7 : la
qualité de service posée et relue dans chaque thread, voir « Protocole »), `absent` (les cases sans
mesure et pourquoi), `noise_rule`, `clock_step_ns` (le pas de l'horloge que lit la règle du
bruit), `runs` (ordre des lancements, conditions, classe du
thread appelant),
`questions`, `allocations`, `allocations_expected` (les formes qui ne doivent rien allouer, et
si elles l'ont tenu), `memory`, `part_d`, `cases` (chaque cas : identifiant
`partie/charge/n=…/candidate/forme`, configuration, comment la candidate fait la charge,
métriques, faits). Chemins personnels écrits `<home>`, nom d'utilisateur `<user>`.

## Cases sans mesure

| Charge | Candidate | Pourquoi |
|--------|-----------|----------|
| toutes | `flecs_ecs` | construction hors de Cargo (C, voir « Candidates ») |
| A4, A5, A6 | T0 | un seul archétype, ni structure, ni handles, ni détection de changement |
| A4, A5 | T1-B | les changements de structure prennent le magasin en exclusif et atteignent ses blocs par `get_mut`, sans opération atomique : le code de T1 |
| A6 | T1-B | les mêmes marques que T1 ; le lecteur prend le magasin en partagé une fois |
| A1, A2, A7, B1 | T1-B rangé par segments | un emprunt par bloc dans un segment ne se fait en Rust sûr qu'avec une forme par taille de bloc (neuf tailles possibles par défaut) ; non faite, Q-ECS10 se lit au même rangement (voir « Second tour ») |
| B1 | `t1/slices-raw-segmented` sans blocs | une colonne sans blocs est déjà un seul `Vec` : rien à ranger |
| A7 | `hecs` sur **nos** workers (`loops/src/pool.rs`) | une tâche `'static` ne peut pas tenir un paquet de `iter_batched` (il emprunte la requête) ; la forme de la bascule sur des workers persistants est mesurée sur un réservoir à portée (`iter-batched-pool`, `bevy_tasks::TaskPool` à part), et par les requêtes sur `&World` en A1 à A3 |
| C | `bevy_ecs`, `hecs`, témoins | la partie C compare des dispositions de données, pas des bibliothèques d'ECS |

## Seuils

Aucun seuil de critère. **Depuis DEC-130, aucun seuil relatif ne décide** : seuls la règle du
bruit et le budget absolu de Q-ECS4 restent des seuils ; les autres constantes ci-dessous
sont celles du premier tour, gardées pour que leurs champs se comparent à lui, et marquées
comme telles dans le résultat (`thresholds`, `first_round_rule`). Chacune est écrite une fois,
en constante nommée de `src/stats.rs`, avec sa question en commentaire ; source : la demande
(`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), table « Ce que chaque mesure tranche, et la règle qui décidera », et sa tête pour
la règle du bruit :

| Constante | Valeur | Question | Ce que dit la demande |
|-----------|--------|----------|-----------------------|
| `noise_iqrs()` (le réglage `dev.bench.noise_iqr_permille`, en millièmes), `ONE_STEP_FACTOR` (de `bench/shared`, la règle commune) | 2 par défaut ; 1,5 | toutes | un écart lisible seulement au-delà de deux fois le plus grand écart interquartile (DEC-103) ; les deux écarts nuls et les médianes à moins de 1,5 pas de l'horloge : sous sa résolution |
| (réglages) `T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN`, `…_STRUCTURE_MARGIN` | 0, 0 | Q-ECS1 | DEC-130 : plus de seuil de 10 % (DEC-114) ni de 25 % (DEC-128) ; tout gain au-delà du bruit compte ; une marge ne se pose que par réglage, en essai seulement (`--trial` : une mesure la refuse, sortie 2), et ne joue, dans la décision, que du côté de `hecs` (`noise_against_the_margin`, publié à part, garde le sens d'un seuil) |
| `Q_ECS1_FIRST_ROUND_MARGINS` | 0,10 ; 0,25 | Q-ECS1 | le premier tour : T1 à 10 % de la meilleure bibliothèque sur chaque opération courante (DEC-114), 25 % sur la structure (lecture de l'architecte) ; ne décide plus (`first_round_margin`) |
| `Q_ECS2_TRAVERSAL_FACTOR` | 1,05 | Q-ECS2 | A1 et A2 à 5 % du meilleur temps |
| `Q_ECS2_CHANGES_FACTOR` | 1,10 | Q-ECS2 | A4 pas plus de 10 % au-dessus du meilleur |
| `Q_ECS3_WRITER_FACTOR` | 1,10 | Q-ECS3 | (1) écrivain de la tranche suivie au plus 10 % au-dessus de la tranche brute ; (2) ligne par ligne au plus 10 % au-dessus de sans marques |
| `NO_MARGIN` | 1 | Q-ECS3, Q-ECS4 | (1) somme écrivain + lecteur plus petite ; à 1 %, « au moins aussi bien » que `bevy_ecs` ; et les rapports publiés sans seuil |
| `Q_ECS4_READER_NS`, `Q_ECS4_ENTITIES` | 1 000 ns, 1 000 000 | Q-ECS4 | à 0 %, moins d'1 µs pour 1 000 000 d'entités (rapporté à la taille mesurée) |
| `Q_ECS5_SHARE_OF_THE_LARGEST` | 0,9 | Q-ECS5 | 90 % de l'efficacité du plus grand |
| `Q_ECS6_INTERLEAVED_FACTOR` | 0,95 | Q-ECS6 | l'entrelacement plus rapide de 5 % |
| `Q_ECS7_THREE_COLUMNS_SPEEDUP` | 1,3 | Q-ECS7 | trois colonnes au moins 1,3 fois plus rapides |
| `Q_ECS10_BORROWS_SHARE` | 0,01 | Q-ECS10 | la forme B au plus 1 % du temps de la boucle |
| `Q_ECS11_PAIRWISE_FACTOR` | 1,5 | Q-ECS11 | (b) au plus 1,5 fois (a) par ligne sur un thread |

## Durée

Estimée sur la construction du banc, puis **mesurée** au premier tour, toutes les parties :
1 092 s de mesure (18 min 12 s, `seconds.run` de `bench/resultats/P1/prep-ecs.json`) et 203 s
de builds, de pause et d'attente (3 min 23 s, `seconds.build_cooldown_and_wait`), sous
l'estimation qui suit. Par lancement `main`, 304 cas (A1
et A2 : 10 formes ; A3 : 6 ; A4 : 4 ; A5 : 5, chacune à 4 tailles ; A6 : 8 ; B1 : 30 ;
B2 : 24 ; C : 18 ; E : 52 ; F : 32), chacun environ 0,3 s d'échauffement et 7 échantillons
dont la partie chronométrée dure au moins 20 ms : 3 à 4 minutes, plus la construction des
mondes (jusqu'à 4 000 000 d'entités, une par une pour `bevy_ecs` et `hecs` à cause des
étiquettes) : 1 à 2 minutes. A7 : 22 cas par nombre de threads, cinq lancements, 1 à 2
minutes par tour. A8 : 50 processus d'environ 1 s. Allocations : moins d'une minute. Soit
20 à 30 minutes pour trois tours. S'y ajoutent les trois builds en LTO complète (environ 2
minutes à l'essai), la pause après les builds (60 s), l'attente réglée, et la partie D :
4 options × 5 × (froid + incrémental), soit environ 5 à 10 minutes selon la charge. **Au
total : 30 à 45 minutes.** Mémoire : jusqu'à 1 à 2 Gio au plus fort (A1 à 4 000 000
d'entités, dix mondes à la fois). La durée réelle est dans `seconds` du résultat.

**Second tour, estimé, pas mesuré.** Le premier tour a pris 18 min 12 s de mesure, dont la
partie D (environ 5 minutes) et A8 (environ 1 minute), et 3 min 23 s de builds et de pause.
Sans A8, D et F, avec C, le lancement `main` passe de 304 cas à 348 (A1 à A5 : 28 de plus,
aux quatre tailles ; B1 : 22 de plus ; E : 26 de plus, à une troisième taille ; F : 32 de
moins), A7 de 22 à 24 cas par nombre de threads, et le compte des allocations prend 3 cas de
plus par taille. Soit environ **12 à 16 minutes de mesure, plus 3 à 4 minutes de builds (trois
variantes en LTO complète) et de pause, 15 à 20 minutes en tout**, l'estimation de la demande
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Conditions et durée »), plus l'attente d'une machine calme. Mémoire au plus fort : un peu plus qu'au premier tour (A1 à 4 000 000 d'entités, onze
mondes à la fois, dont un rangé par segments).

## Pièges connus

- La machine qui travaille à côté (DEC-103) : un écart dans le bruit ne tranche rien.
- La baisse de vitesse à chaud : la mesure dure longtemps (voir « Durée » : 18 min 12 s de
  mesure pour toutes les parties au premier tour, mesurées ; 15 à 20 minutes estimées pour le
  second tour), dont de longues suites sur
  tous les cœurs performance (A7, E, F) ; la pression thermique est relevée avant, après
  chaque lancement et après, et l'ordre tiré des lancements, l'alternance des cas et des
  candidates dans chaque groupe répartissent une dérive sur toutes les candidates au lieu
  de la faire porter à l'une.
- La partie D est très sensible à la charge : ses conditions sont relevées juste avant et
  juste après elle.
- A7 et E sur une machine chargée : un thread posé sur un cœur efficacité ralentit toute la
  passe ; l'efficacité en souffre plus que les temps sur un thread.
- `bevy_ecs` parcourt en série à k = 1 ; à k ≥ 2, son thread appelant prend des paquets avec
  son réservoir, k paquets en tout, donc k cœurs au plus ; T1-B contient un envoi même à
  k = 1 (voir « Protocole »).
- A6 à 0 % : quelques nanosecondes par passe pour T1 et `summary-tick`, de l'ordre de la
  milliseconde pour `Changed<Health>` et `ChangeTracker` ; le bloc chronométré contient
  l'écrivain vide, mesuré seul à côté (`writer-alone`) ; voir « Chronométrage partiel ».
- B2 se mesure à la taille de bloc par défaut ; si Q-ECS2 en retient une autre, relancer B2
  à celle-là, dans un résultat à part (la commande refuse d'écrire sur un résultat qui
  existe), et le rapport le dit :

  ```
  T3DD_PREP_ECS_PARTS=B2 T3DD_PREP_ECS_CHUNK_FRACTION=… \
    cargo run --locked --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs \
    -- --output bench/resultats/P1/prep-ecs-b2.json
  ```

## Essai à blanc

Le 2026-11-18, sur la machine de mesure, en Rust 1.100.0, sur le commit `06579f5` (sortie
hors du dépôt, non committée), toutes les parties, à tailles réduites :
`T3DD_PREP_ECS_SAMPLES=1`, `RUNS=1`, `SIZES=10000`, 20 000 entités pour B, E, A6, A7 et A8,
`C_SIZES=4096`, `F_SIZES=20000`, `A5_CHURN=1000`, 1 ms par échantillon et d'échauffement,
`A8_SAMPLES=1`, partie D réduite (`D_STRUCTS=10`, `D_ENUMS=4`, `D_REPEATS=1`). Il a montré
que les trois variantes se construisent en 1.100.0 avec le profil redit, ont le niveau et les
options demandés, sans assertion de débogage ; que chaque cas de chaque candidate passe son
contrôle (224 cas : 174 dans `main`, 10 par nombre de threads en A7, à 1, 2, 4, 6 et 8) ; que
les lancements d'un tour sortent dans un ordre tiré, ceux de A8 en une manche des cinq
candidates ; que le compte des allocations et les quatre options de la partie D tournent ;
que le JSON a tous ses champs et chaque question sa table. Il a montré aussi la qualité de
service de A7 : **dans les cinq lancements de A7, chaque thread de chaque candidate et de
chaque témoin a relu la classe interactive** (`every_a7_thread_read_the_class_asked` vrai,
aucune pose refusée ni dégradée) : le thread appelant de chaque lancement, les k workers de
T1-B et de `workers-empty`, les k threads du réservoir de `bevy_ecs` et de celui de `hecs`
`iter-batched-pool`, et chaque thread créé par les formes `scope` pendant l'échauffement. Le
thread du lancement `main`, où rien n'est posé, a relu lui aussi la classe interactive : un
programme lancé depuis un terminal la reçoit du système. Durée : 2 min 22 s, dont 1 min 51 s
de builds. Les essais précédents, en Rust 1.99.1, sur `aeb9843`, `2af6d15`, `c07be57`,
`481bf90` et avant, avaient tourné de même (224, 224, 224, 208 et 198 cas). Licences :
`cargo deny check bans licenses sources --all-features` sur les trois projets, le 2026-11-18,
`bans ok, licenses ok, sources ok`.

Le 2026-11-18, en Rust 1.100.0, sur le commit `60503d7` (arbre propre, sortie hors du dépôt,
non committée), A7 seul, à tailles réduites (`T3DD_PREP_ECS_PARTS=A7`, `SAMPLES=2`, `RUNS=1`,
`A7_SIZES=20000`, 2 ms par échantillon et d'échauffement), pour vérifier les corrections de
la dernière relecture : 55 cas (11 par nombre de threads, à 1, 2, 4, 6 et 8), chacun passe
son contrôle ; `scope-empty-unposed` tourne à chaque nombre de threads, ne pose ni ne relit
rien, et reste hors du bilan, qui reste vrai (`every_a7_thread_read_the_class_asked`) ;
chaque ligne A7 du Q-ECS1 porte `scope_threads_per_pass`, dont `paid_by` nomme T0 et T1
`scope` et `hecs` `iter-batched-scope` ; le thread appelant de chaque lancement a relu la
classe interactive **avant** la pose comme après (`read_before`, `read_after`) : la
relecture d'après ne prouve donc pas la pose à elle seule, comme le dit « Protocole » ; le
nombre de passes par échantillon de `scope-empty` est du même ordre que celui de
`scope-empty-unposed` à chaque nombre de threads (l'étalonnage ne paie plus la relecture) ;
les textes des règles et de la règle du bruit sont identiques, mot pour mot, à ceux du
commit précédent.

**Second tour.** Le 2026-11-18, en Rust 1.100.0, sur le commit `a1fa51e` (arbre propre, sortie
dans le dossier brut, supprimée ensuite), deux essais à tailles réduites (un échantillon, un
tour, 1 ms par échantillon et d'échauffement). Le premier, sur les parties de la commande du
second tour (`A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E`, petites tailles), a montré que chaque forme
nouvelle se construit et tourne : `t1/get-prepared` et `t1b/get-prepared` (A3, B1 A3),
`t1/slices-raw-segmented` (A1, A2, et B1 A1 et A2 à chaque fraction, pas sans blocs),
`t1/scope-segmented` à chaque nombre de threads de A7, `t1/deferred-kept-blocks` (A4, B1 A4),
`t1/batch` (A5), `hecs/insert-remove` (A4), et E à trois tailles de bloc ; que chaque cas passe
son contrôle (égalité au bit près des intégrations rejouées, sommes des lectures, présence de
`Mass`, population et handles de A5) ; que chaque thread de A7 a relu la classe demandée ; que
le résultat porte, pour chaque question, sa lecture DEC-130 et ses champs du premier tour
marqués comme tels. Le second, A4 et A5 seuls, au brassage réel de A5 et à deux des tailles
réelles, a montré que les deux formes corrigées n'allouent ni ne réallouent rien par passe en
régime établi (`every_one_held` vrai), là où les formes du premier tour allouent encore, et
compté `hecs/insert-remove`, `hecs/one-by-one` et `hecs/batch`. Licences : `tools/check.sh
bench` le même jour, `bans ok, licenses ok, sources ok`.

**Corrections de l'audit (taille réelle d'un bloc, allocations de A7, ordre de A8).** Le
2026-11-18, en Rust 1.100.0, trois essais à tailles réduites, sortie hors du dépôt, effacée
ensuite avec le dossier brut, sur les commits `bd54b25`, `b416d60` puis `7d8f541` (le code du
commit final ; seuls ce paragraphe, des remises à la ligne et le code d'un test ont changé
depuis), par la même commande, depuis la racine :

```
T3DD_PREP_ECS_PARTS=A1,A3,A4,A5,A6,A7,A8,B1,E T3DD_PREP_ECS_SAMPLES=1 T3DD_PREP_ECS_RUNS=1 \
  T3DD_PREP_ECS_SIZES=10000 T3DD_PREP_ECS_B_ENTITIES=20000 T3DD_PREP_ECS_A6_ENTITIES=20000 \
  T3DD_PREP_ECS_A7_SIZES=20000 T3DD_PREP_ECS_A8_ENTITIES=20000 T3DD_PREP_ECS_A8_SAMPLES=1 \
  T3DD_PREP_ECS_SAMPLE_MS=1 T3DD_PREP_ECS_WARMUP_MS=1 T3DD_PREP_ECS_A5_CHURN=1000 \
  T3DD_PREP_ECS_A7_THREADS=1,3 T3DD_PREP_ECS_E_BATCHES=1,2 \
  cargo run --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs -- \
  --trial --output <fichier hors du dépôt>
```

Chacun a montré 148 cas qui passent tous leur contrôle ; `chunk_layout` dans chaque cas de T1
et de T1-B (2 048 lignes par bloc à la taille par défaut, de 512 à 8 192 aux fractions de B1,
`null` sans blocs ; 24 octets par ligne pour A1, 28 pour les entités vivantes, 32 avec
`Mass`), dans `memory[]` pour T1 et T1-B, et `hecs_rows_per_batch` en A7 ; `every_one_held`
vrai. Machine pas au repos dans les trois (`machine_at_rest` faux : un essai n'attend pas une
machine calme ; aux deux premiers, un compilateur ou Cargo a aussi été vu avant ou après le
lancement).

**La règle commune du bruit.** Le 2026-11-19, en Rust 1.100.0, sur le commit `311fddc` (arbre
propre, sortie hors du dépôt, effacée ensuite avec le dossier brut), un essai à tailles réduites,
depuis la racine :

```
T3DD_PREP_ECS_PARTS=A1,A6 T3DD_PREP_ECS_SAMPLES=3 T3DD_PREP_ECS_RUNS=1 T3DD_PREP_ECS_SIZES=10000 \
  T3DD_PREP_ECS_A6_ENTITIES=20000 T3DD_PREP_ECS_SAMPLE_MS=1 T3DD_PREP_ECS_WARMUP_MS=1 \
  cargo run --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs -- \
  --trial --output <fichier hors du dépôt>
```

Il a montré que le résultat porte le texte de la règle commune (`noise_rule`), le pas de
l'horloge lu par `bench_runner::clock_step_ns` (`clock_step_ns`, environ 41,67 ns), et un
`clock_tick_ns` dans chaque `ns_per_unit` et chaque statistique publiée (le pas divisé par les
passes de l'échantillon et les 10 000 unités d'une passe en A1, multiplié par les entités pour
le bloc de Q-ECS4) ; que les verdicts de Q-ECS1 et de Q-ECS4 sont ceux de la règle commune, et
que `hot_rows_against_hecs` compte `below_the_clocks_resolution`. Machine pas au repos (un
essai n'attend pas une machine calme ; d'autres sessions compilaient). Ce n'est pas une mesure :
aucun chiffre publié.

La machine n'était au repos pendant aucun essai de cette section : pendant ceux d'avant les
corrections de l'audit, d'autres sessions compilaient et faisaient leurs essais ; ceux des
corrections sont décrits juste au-dessus. Aucun de ces essais n'est une mesure : aucun
chiffre publié.
