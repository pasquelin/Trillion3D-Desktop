# Banc — frame-pipeline

| | |
|---|---|
| **Critères couverts** | F1.11 et F1.15 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` (C-10) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/frame-pipeline/Cargo.toml --target-dir target/bench/frame-pipeline --` |
| **Sortie** | `bench/resultats/P1/frame-pipeline.json` ; un autre nombre de nœuds donne un autre nom (`frame-pipeline-nodes64.json`) ; le journal du build va dans `bench/resultats/brut/frame-pipeline/<date>/`, ignoré par git |
| **Durée** | la mesure prend moins d'une seconde ; s'y ajoutent le build du programme mesuré, la pause de 60 s et l'attente d'une machine calme (600 s au plus) |

**Résultats** : `bench/resultats/P1/frame-pipeline.json`, le 2026-12-31, commit `ca5710070c`, Apple M2 Max,
macOS 27.2.1, machine au repos. Les deux règles sont tenues. Les chiffres valent pour cette seule machine.

| Mesure (médianes, 2 000 tours) | Valeur | Limite |
|---|---|---|
| retard d'un échange de graphe | 2 458 ns, bruit 7 748 ns | budget 10 000 ns |
| coût quand aucun graphe n'attend | 42 ns (un pas d'horloge), bruit 4 082 ns | dans le bruit |

Les deux écarts sont dans le bruit : la mesure prouve qu'ils restent sous leur limite, pas leur valeur exacte.

## Ce que le banc mesure

Le scénario « graphe remplacé en marche » : ce que le conducteur de la boucle d'image paie quand un
module change le graphe d'un étage pendant que les images continuent.

- **F1.11** : un échange de graphe retarde son cycle de moins de 10 µs.
- **F1.15** : une image ne paie rien quand aucun graphe n'attend.

Le banc ne mesure pas :
- la fabrication d'un graphe, ni son dépôt : le module les fait hors de l'image ;
- ce que le graphe dessine : ses nœuds sont vides ;
- la libération de l'ancien graphe, faite sur un worker de service ;
- les scénarios de A39.9 (« étage ajouté en marche », « deux sorties sur un appareil ») et les
  autres scénarios du lot `frame-L8` : ils restent à écrire.

## Charge

- Un ordonnanceur avec un worker de frame et un worker de service. Le fil du banc est le conducteur.
- Quatre étages dessinés à la demande, sans cadence, dans cet ordre : jamais remplacé, remplacé,
  remplacé, jamais remplacé. Le conducteur parcourt les étages dans leur ordre : la place d'un étage
  peut donc coûter. Les deux paires, en miroir, jouent un tour sur deux chacune.
- Chaque étage remplacé reçoit un échange avant le premier tour.
- Chaque graphe a `nodes` nœuds exclusifs vides, du même nom.
- Un registre de commandes reçoit les événements, comme dans un jeu : chaque échange en envoie un.

## Protocole

- **Build** : profil `release` épinglé (`bench_runner::PINNED_RELEASE`), au niveau de processeur de
  la machine. La ligne qui le refait est dans le résultat.
- **Machine** : sur secteur, au calme, applications fermées, un seul banc à la fois (la partie
  « machine » de `bench/shared`). Le banc demande trois unités de calcul au moins.
- **Un tour** joue un cycle de chaque sorte, dans un ordre tiré à chaque tour :

| Sorte | Ce que fait le cycle mesuré |
|-------|-----------------------------|
| `never_replaced` | il lance une image de l'étage dont le graphe n'a jamais changé |
| `none_waiting` | il lance une image de l'étage dont le graphe a déjà changé, aucun n'attend |
| `exchange` | il échange le graphe déposé, puis lance l'image avec lui |

- **Temps lu** : l'appel du cycle seul (`FrameConductor::cycle`). Le retour de l'image est attendu
  hors du temps, avant le cycle suivant.
- **Refus** : le banc s'arrête si le cycle mesuré ne lance pas une image, ou n'échange pas le graphe.
- **Échauffement** : `warmup_rounds` tours non gardés.
- **Répétitions** : `rounds` tours ; la médiane, les quartiles, le 95e centile et les extrêmes sont
  publiés.

## Réglages

Chaque réglage est une variable d'environnement, avec son défaut :

| Réglage | Variable | Défaut | Rôle |
|---------|----------|--------|------|
| `bench.frame_pipeline.rounds` | `T3DD_FRAME_PIPELINE_ROUNDS` | 2000 | tours mesurés (10 au moins, 1 en essai) |
| `bench.frame_pipeline.warmup_rounds` | `T3DD_FRAME_PIPELINE_WARMUP_ROUNDS` | 200 | tours joués avant, non gardés (1 au moins) |
| `bench.frame_pipeline.nodes` | `T3DD_FRAME_PIPELINE_NODES` | 32 | nœuds du graphe d'une image (1 au moins) |
| `bench.frame_pipeline.seed` | `T3DD_FRAME_PIPELINE_SEED` | 20261230 | graine de l'ordre des sortes dans un tour |
| `bench.frame_pipeline.exchange_most_ns` | `T3DD_FRAME_PIPELINE_EXCHANGE_MOST_NS` | 10000 | budget d'un échange, en nanosecondes (F1.11) |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `cycle_ns.<sorte>` | ns | durée du cycle mesuré, par sorte : `median`, `q1`, `q3`, `iqr`, `p95`, `min`, `max`, `count` |
| `cycle_ns_by_pair[<paire>].<sorte>` | ns | les mêmes durées, pour une paire d'étages seule. Paire 0 : étages 1 (jamais remplacé) et 2 (remplacé). Paire 1 : étages 4 (jamais remplacé) et 3 (remplacé). L'écart entre les paires montre ce que coûte la place |
| `exchanges` | nombre | échanges faits : les deux d'avant les tours, et l'échauffement, compris |
| `tick_ns` | ns | pas de l'horloge |

## Format du résultat

L'enveloppe de `bench/shared` (machine, système, commit, commande, date, réglages, conditions, build),
puis `graph_replaced` : `result` (les métriques), `rules` (les deux règles) et `conditions_after`.

## Règles, écrites avant la mesure

Le bruit suit la règle commune (DEC-103, `bench/shared/src/noise.rs`).

| Règle | Tenue si |
|-------|----------|
| `an_exchange_delays_its_cycle` (F1.11) | la médiane de `exchange` moins celle de `none_waiting` est sous le budget ; non mesurée si le bruit seul atteint le budget |
| `no_cost_when_none_waits` (F1.15) | `none_waiting` n'est pas plus lent que `never_replaced` au-delà du bruit |
