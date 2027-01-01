# Banc — demarrage

| | |
|---|---|
| **Critères couverts** | Q-7 (budget du démarrage) et le critère de fin de la spec 172 |
| **Chantier d'introduction** | P1 (lot `demarrage-etalonnage`) |
| **Commande** | `cargo run --locked --manifest-path bench/demarrage/Cargo.toml --target-dir target/bench/demarrage -- [--trial] [--output <fichier>]`, depuis la racine du dépôt |
| **Sortie** | `bench/resultats/P1/demarrage.json` |
| **Durée** | le build du programme mesuré, puis 61 lancements courts ; à relever à la première série |

## Ce que le banc mesure

Le banc mesure la durée du démarrage du moteur. Il date la fin des deux mesures que le démarrage
laisse aux tâches de fond : l'étalonnage du chronomètre et la saturation des copies. Il mesure enfin
le coût du chronomètre, avant et après son étalonnage.

Il ne mesure pas :

- le démarrage de `p1-simulation` avec tous ses modules : le jeu du banc n'a qu'un module ;
- le chargement d'une scène, ni une fenêtre, ni la carte graphique ;
- le temps que le système met à charger le programme, avant son entrée.

## Charge

| Cas | Ce que le programme fait |
|-----|--------------------------|
| `first_start` | un jeu livré démarre ; son dossier de cache est vide |
| `start_with_the_kept_measure` | le même jeu démarre ; son dossier de cache tient la mesure des copies |
| `stopwatch` | le chronomètre seul, dans un processus sans moteur |

Le jeu s'arrête quand les deux mesures sont finies. Un lancement non compté remplit d'abord le
dossier de cache du deuxième cas.

## Protocole

- Build : profil `release` du moteur, au niveau de processeur de la machine.
- Machine : au repos, relevée avant et après chaque lancement par `bench-runner`.
- Échauffement : aucun. Un démarrage se mesure à froid, dans un processus neuf.
- Répétitions : 20 tours. Chaque tour lance chaque cas une fois, dans un ordre tiré.
- Statistique : la médiane et les quartiles de chaque chiffre.
- Le banc échoue si une mesure de fond n'est pas finie dans la limite d'attente.

## Réglages

Le moteur tourne avec ses valeurs par défaut. Le banc lui donne seulement son dossier de cache, par
`--fact=os.user_cache_dir=<dossier>`.

| Variable | Défaut | Bornes | Sens |
|----------|--------|--------|------|
| `T3DD_DEMARRAGE_RUNS` | 20 (essai : 1) | 1 au moins | tours |
| `T3DD_DEMARRAGE_WAIT_LIMIT_MS` | 60000 | 1 au moins | attente la plus longue des deux mesures de fond |
| `T3DD_DEMARRAGE_CALLS` | 1000000 (essai : 10000) | 1 au moins | appels du chronomètre par échantillon |
| `T3DD_DEMARRAGE_SAMPLES` | 11 | 1 au moins | échantillons par sorte d'appel et par lancement |
| `T3DD_DEMARRAGE_SEED` | 20270101 | tout entier | graine de l'ordre des lancements |
| `T3DD_DEMARRAGE_BUDGET_MS` | 20 | 1 au moins | budget du démarrage (Q-7), sur la machine de mesure seulement |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `declared_ms` | ms | de l'entrée du programme à la déclaration de son module |
| `installed_ms` | ms | de l'entrée du programme à l'installation de son module |
| `served_ms` | ms | de l'entrée du programme au premier service de son module : le démarrage est fini |
| `served_within_budget` | vrai ou faux | la médiane de `served_ms` tient dans le budget |
| `calibrated_ms` | ms | de l'entrée du programme à l'étalonnage vu fini, à 2 ms près |
| `copies_ms` | ms | de l'entrée du programme à la saturation des copies dite par `engine.info`, à 2 ms près |
| `copies_threads` | fils | nombre de fils au-delà duquel une copie ne gagne plus, dit par `engine.info` |
| `calibration_ms` | ms | durée de l'étalonnage, sur le fil qui le fait |
| `before.start_elapsed_ns`, `after.start_elapsed_ns` | ns | un `start` et un `elapsed`, avant et après l'étalonnage |
| `before.lap_ns`, `after.lap_ns` | ns | un `lap`, avant et après l'étalonnage |

Le critère de la spec 172 tient si `served_ms` ne contient plus la durée `calibration_ms`, et si
`served_within_budget` est vrai sur la machine de mesure.
