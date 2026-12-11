# Banc — editeur-au-repos

| | |
|---|---|
| **Critères couverts** | C-5 de l'éditeur (`docs/design/editeur.md` §12, « éditeur au repos ») |
| **Chantier d'introduction** | P3b (pas 1 de l'éditeur, lot `editeur-vitesse`) |
| **Commande** | `cargo run --manifest-path bench/editeur-au-repos/Cargo.toml --target-dir target/bench/editeur-au-repos -- [--trial] [--output <fichier>]`, depuis la racine du dépôt |
| **Sortie** | `bench/resultats/P3b/editeur-au-repos.json` |
| **Durée** | le build de l'éditeur en release, puis un lancement de 70 s (10 s d'ouverture, 60 s de repos) |

## Ce que le banc mesure

L'éditeur ouvert en plein écran du système, sur l'écran de la machine, que rien ne touche : pendant le
repos, le nombre d'images qu'il compose, le nombre de tours de sa boucle réveillés par leur heure, et
le temps de processeur qu'il prend. Il ne mesure ni la vue en mouvement ni une interface qui change
(`bench/editeur-interface-locale`).

## Scène ou charge

L'éditeur tel qu'il s'ouvre, avec son projet d'exemple et ses réglages par défaut, en plein écran du
système (`--full-screen`), à la définition de l'écran (4112 × 2658 sur la machine de mesure du
moment). Aucune entrée : ne touchez ni la souris ni le clavier pendant la mesure.

## Protocole

- Build : `cargo build --release --locked -p t3dd_editor`, au niveau de CPU de la machine, avec le
  profil `release` épinglé (`bench_runner::PINNED_RELEASE`) ; la ligne qui le refait est écrite dans
  le résultat (`build.replay`).
- Machine : au calme, un seul banc à la fois (la partie « machine » de `bench/shared`) ; la charge et
  l'état relevés avant et après le lancement (`machine_not_at_rest`).
- Le lancement : `t3dd-editor --full-screen --seconds <ouverture + repos> --events-log <brut>/journal.txt` ;
  le temps de processeur lu par `ps -o time=` (ses formes BSD et POSIX) au début du repos et une
  seconde avant sa fin ; un journal qui dit avoir perdu des lignes ou des heures fait échouer le banc.
- Échauffement : l'ouverture (`settle_s`) est laissée hors du repos.
- Répétitions : une ; C-5 est un compte, pas une durée.

## Réglages

Les réglages du banc sont des variables d'environnement, chacune avec son défaut :

| Réglage | Variable | Défaut | Rôle |
|---------|----------|--------|------|
| `bench.editeur_au_repos.settle_s` | `T3DD_EDITEUR_AU_REPOS_SETTLE_S` | 10 | secondes d'ouverture laissées hors du repos |
| `bench.editeur_au_repos.rest_s` | `T3DD_EDITEUR_AU_REPOS_REST_S` | 60 | secondes de repos mesurées (2 au moins) |
| `bench.editeur_au_repos.cpu_most_ms` | `T3DD_EDITEUR_AU_REPOS_CPU_MOST_MS` | 50 | temps de processeur admis pendant le repos (par raisonnement, à fixer par la première mesure) |

L'éditeur tourne avec ses réglages par défaut.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `images_in_the_rest` | nombre | lignes « main: image by … » du journal pendant le repos ; C-5 : 0 |
| `wakes_by_time_in_the_rest` | nombre | lignes « loop woken by its time » pendant le repos ; C-5 : au plus une (le compteur, une période après la dernière image) |
| `cpu_in_the_rest_ms` | ms | temps de processeur du processus pendant le repos, lu sous Linux dans `/proc/<pid>/stat`, ailleurs par `ps` ; C-5 : dans le bruit d'un programme endormi |
| `cpu_step_ms` | ms | le plus grossier des pas des deux lectures, vérifié avant tout lancement : un pas qui n'est pas plus fin que `cpu_most_ms` refuse le banc ; C-5 n'est tenu que si `cpu_in_the_rest_ms + cpu_step_ms <= cpu_most_ms` |
| `last_image_before_the_rest_ms` | ms | heure de la dernière image avant le repos, depuis l'ouverture |

## Comparaison avec Unreal

Sans objet.
