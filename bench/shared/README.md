# La partie « machine » des bancs — `bench-runner`

Ce que tout banc qui tourne seul sur la machine de référence doit faire, écrit une fois, en
Rust (DEC-100 : aucun nouvel outil hors de Rust ; seuls les trois scripts bash existants
sont admis jusqu'à leur portage). Une bibliothèque, pas un banc : elle ne mesure rien.

## Comment un banc s'en sert

1. Son projet dépend d'elle par chemin : `bench-runner = { path = "../shared" }`.
2. Son programme implémente le trait `Bench` (nom, fichier de résultat par défaut, commande
   de lancement, `build`, `run` qui rend un `serde_json::Value`) et appelle
   `bench_runner::main(&mut mon_banc)`.
3. Il se lance depuis la racine du dépôt :
   `cargo run --manifest-path bench/<nom>/Cargo.toml --target-dir target/bench/<nom> -- [--trial] [--output <fichier>]`.

Exemple complet : `bench/prep-maths/src/main.rs`.

## Ce qu'elle fait, dans l'ordre

1. Lit la ligne de commande : `--trial`, `--output <fichier>` (défaut : celui du banc).
2. Prend le verrou de la machine, un dossier `/tmp/t3dd-bench.lock` qui contient son numéro
   de processus, créé d'un coup ou pas du tout ; refuse si un autre banc le tient, ou si le
   banc de temps de build de P0 tient le sien (`/tmp/t3dd-build-time-bench.lock`). Le
   verrou est rendu à la fin, même en erreur ; un arrêt forcé le laisse, et le lancement
   suivant dit comment le retirer.
3. Refuse si un compilateur, Cargo ou l'outil de build tourne (`rustc`, `cargo`,
   `clippy-driver`, `xtask`), sauf ceux qui ont lancé le banc (le `cargo run` de la
   commande) ; refuse si l'arbre de travail a des changements : une mesure se prend sur un
   commit.
4. Appelle `build` du banc : un compilateur peut y tourner, rien n'est encore mesuré.
5. Attend une machine calme : la charge totale des autres programmes (somme des `%cpu` de
   `ps`, en part d'un cœur) sous une limite, au plus une attente maximale ; puis refait
   les refus du point 3.
6. Relève les conditions (charge, `pmset -g batt`, mode d'énergie de `pmset -g`,
   `pmset -g therm`, les programmes les plus actifs), appelle `run`, relève les conditions
   à nouveau.
7. Écrit un seul JSON : banc, essai ou non, date, commit, propreté de l'arbre, commande,
   variables `T3DD_*` posées, machine et OS, réglages, attente, conditions avant et après,
   compilateurs vus avant et après, durées, et le résultat du banc. Le dossier personnel y
   est écrit `<home>`, le nom d'utilisateur `<user>`. Si `run` échoue, le JSON va dans le
   dossier brut (`failed.json`), pas à la place du résultat.

Les sorties brutes d'un lancement vont dans `bench/resultats/brut/<banc>/<date>/`, ignoré
par git (`Context::raw`).

## Essai à blanc (`--trial`)

Il prouve qu'un banc tourne ; ce n'est pas une mesure. Il n'attend pas, accepte un arbre
modifié et un compilateur en cours (son résultat les liste), écrit `"trial": true`, et
refuse d'écrire sous `bench/resultats/` ailleurs que dans `brut/`.

## Réglages

| Variable | Défaut | Rôle |
|----------|--------|------|
| `T3DD_BENCH_LOAD_LIMIT_PERCENT` | 400 | charge des autres programmes sous laquelle la mesure part, en % d'un cœur |
| `T3DD_BENCH_WAIT_LIMIT_SECONDS` | 600 | attente maximale ; passée, la mesure part et son résultat dit `"quiet": false` |
| `T3DD_BENCH_POLL_SECONDS` | 10 | pause entre deux lectures de la charge |

Les mêmes noms et les mêmes défauts que `bench/temps-de-build/measure.sh`, pour la même
raison (la machine a 12 cœurs dont 4 d'efficacité ; plus bas, le fond de la machine
retiendrait la plupart des séries jusqu'au bout de l'attente).

Codes de sortie : 0 mesuré ; 1 le banc a échoué ; 2 ligne de commande ou réglage
incompris ; 3 refusé ; 4 charge illisible.

## Ce qu'elle reprend du banc de P0

Les principes de `bench/temps-de-build/measure.sh`, réécrits en Rust, pas son code : un
verrou en dossier avec le numéro du processus, les refus (compilateur, arbre modifié), la
lecture de la charge par `ps` en locale C, l'attente avec limite, le relevé des conditions
avant et après, le masquage du dossier personnel. Ce qui diffère : le script de P0 exige
un dossier de résultats hors du dépôt (il copie l'arbre à mesurer) ; ici le résultat va
dans `bench/resultats/`. Ce qui manque : le piège des signaux du script (un arrêt par
Ctrl-C laisse le verrou ; en Rust sans `unsafe`, il faudrait une dépendance de plus).
