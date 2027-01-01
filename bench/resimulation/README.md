# Banc — resimulation

| | |
|---|---|
| **Critères couverts** | la ligne « rafales, mesurées » de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md` ; le réglage `frame.resim.budget_permille` |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/resimulation/Cargo.toml --target-dir target/bench/resimulation --` |
| **Sortie** | `bench/resultats/P1/resimulation.json` ; une autre charge donne un autre nom ; le journal du build va dans `bench/resultats/brut/resimulation/<date>/`, ignoré par git |
| **Durée** | pas encore mesurée ; s'y ajoutent le build du programme mesuré, la pause de 60 s et l'attente d'une machine calme (600 s au plus) |

**Résultats** : aucun. Le banc est écrit, pas encore lancé.

## Ce que le banc mesure

Le banc mesure le temps d'une rafale : une piste revient en arrière, puis rejoue tous les pas depuis.

Le banc ne mesure pas :
- les allocations : un essai de la crate prouve qu'une rafale n'en fait aucune ;
- le réseau, qui décide plus tard d'une correction ;
- les effets, dont le coût a son essai de borne dans la crate.

## Charge

- Un monde de `entities` corps. Chaque corps a une place (trois `f64`) et une vitesse (trois `f32`).
- Les premiers corps portent la marque `Predicted`. Eux seuls reviennent et rejouent (portée `marked`).
- Un système prédit déplace chaque corps, qui tombe et rebondit sur un sol.
- Une piste en pause, sans cadence de temps réel. Le banc la mène par les commandes publiques.
- L'ordonnanceur a un worker de service. Le fil du banc est le conducteur.

## Protocole

- **Build** : profil `release` épinglé (`bench_runner::PINNED_RELEASE`), au niveau de processeur de
  la machine. La ligne qui le refait est dans le résultat.
- **Machine** : sur secteur, au calme, applications fermées, un seul banc à la fois (la partie
  « machine » de `bench/shared`).
- **Un tour** joue une rafale de chaque longueur (1, 12 et 24 pas), dans un ordre tiré à chaque tour,
  puis un pas ordinaire. Un monde par nombre de corps prédits.
- **Temps lu** : celui que dit `frame.resim.run` (`duration_us`), du retour à la fin du dernier pas.
  Une rafale étalée sur plusieurs lots compte ses attentes.
- **Refus** : le banc s'arrête si une rafale n'a pas rejoué les pas demandés.
- **Échauffement** : `warmup_rounds` tours non gardés.
- **Répétitions** : `rounds` tours ; la médiane, les quartiles, le 95e centile et les extrêmes sont
  publiés.

## Réglages

Le moteur tourne avec ses valeurs par défaut. Une seule diffère : le budget des commandes d'une frontière est
sans limite, pour qu'un appel ne passe jamais à la frontière suivante. Les réglages du banc sont des
variables d'environnement :

| Réglage | Variable | Défaut | Rôle |
|---------|----------|--------|------|
| `bench.resimulation.rounds` | `T3DD_RESIMULATION_ROUNDS` | 400 | tours mesurés (10 au moins, 1 en essai) |
| `bench.resimulation.warmup_rounds` | `T3DD_RESIMULATION_WARMUP_ROUNDS` | 40 | tours joués avant, non gardés (1 au moins) |
| `bench.resimulation.entities` | `T3DD_RESIMULATION_ENTITIES` | 100000 | corps du monde |
| `bench.resimulation.predicted_small` | `T3DD_RESIMULATION_PREDICTED_SMALL` | 2000 | corps prédits du premier monde |
| `bench.resimulation.predicted_large` | `T3DD_RESIMULATION_PREDICTED_LARGE` | 20000 | corps prédits du second monde |
| `bench.resimulation.rate_hz` | `T3DD_RESIMULATION_RATE_HZ` | 120 | pas par seconde de la piste |
| `bench.resimulation.workers` | `T3DD_RESIMULATION_WORKERS` | 0 | workers de frame ; 0 : toutes les unités de la machine sauf deux |
| `bench.resimulation.seed` | `T3DD_RESIMULATION_SEED` | 20270101 | graine de l'ordre des longueurs dans un tour |
| `bench.resimulation.burst_most_us` | `T3DD_RESIMULATION_BURST_MOST_US` | 4200 | budget de la rafale jugée, en microsecondes |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `cases[].burst_us` | µs | durée d'une rafale, par nombre de corps prédits (`predicted`) et par longueur (`steps`) : `median`, `q1`, `q3`, `iqr`, `p95`, `min`, `max`, `count` |
| `cases[].steps_played` | nombre | pas rejoués, échauffement compris |
| `workers` | nombre | workers de frame |

## Format du résultat

L'enveloppe de `bench/shared` (machine, système, commit, commande, date, réglages, conditions, build),
puis `bursts` : `result` (les métriques), `rules` (la règle) et `conditions_after`.

## Règle, écrite avant la mesure

| Règle | Tenue si |
|-------|----------|
| `a_burst_fits_its_budget` | le 95e centile de la rafale de 24 pas sur 2 000 corps est de 4,2 ms au plus. La spec marque cette cible « à mesurer » |

## Pièges connus

La première rafale d'une piste part entière : la boucle ne connaît pas encore le coût d'un pas.
