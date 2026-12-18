# Banc — editeur-au-repos

| | |
|---|---|
| **Critères couverts** | C-5 de l'éditeur (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-sommaire-et-validation.md` §12, « éditeur au repos ») |
| **Chantier d'introduction** | P3b (pas 1 de l'éditeur, lot `editeur-vitesse`) |
| **Commande** | `cargo run --locked --manifest-path bench/editeur-au-repos/Cargo.toml --target-dir target/bench/editeur-au-repos -- [--trial] [--output <fichier>]`, depuis la racine du dépôt |
| **Sortie** | `bench/resultats/P3b/editeur-au-repos.json` |
| **Durée** | le build de l'éditeur en release, puis trois lancements de 70 s (10 s d'ouverture, 60 s de repos) |

## Ce que le banc mesure

L'éditeur ouvert en plein écran du système, sur l'écran de la machine, que rien ne touche. Pendant le
repos, il compte les images composées et les tours de la boucle réveillés par leur heure, et relève
le temps de processeur pris.

Le GPU est couvert par « 0 image composée » : une image que l'éditeur ne compose pas n'est pas
envoyée, et la carte ne travaille pas pour elle. Le temps de la carte n'est pas lu.

Le banc ne mesure ni la vue en mouvement ni une interface qui change : c'est le rôle de
`bench/editeur-interface-locale`.

## Scène ou charge

L'éditeur tel qu'il s'ouvre, avec son projet d'exemple et ses réglages par défaut, en plein écran du
système (`--full-screen`), à la définition de l'écran (4112 × 2658 sur la machine de mesure du
moment). Aucune entrée.

## Protocole

- **Build** : `cargo build --release --locked -p t3dd_editor`, au niveau de CPU de la machine, avec le
  profil `release` épinglé (`bench_runner::PINNED_RELEASE`). La ligne qui le refait est écrite dans
  le résultat (`build.replay`).
- **Machine** :
  - sur secteur, en mode d'énergie automatique ;
  - applications fermées, au calme, un seul banc à la fois (la partie « machine » de `bench/shared`) ;
  - la charge et l'état thermique relevés avant et après chaque lancement (`machine_not_at_rest`).
- **Avant tout lancement** : le pas de la lecture du temps de processeur est lu et vérifié. Sous
  Linux, c'est un tick de `CLK_TCK`, et le temps vient de `/proc/<pid>/stat` ; ailleurs, c'est ce que
  donne `ps` sur le processus du banc. Un pas qui n'est pas plus fin que `cpu_most_ms` refuse le banc.
- **Un lancement** : `t3dd-editor --full-screen --seconds <ouverture + repos> --events-log <brut>/journal-<n>.txt`.
  Le temps de processeur est lu au début du repos et une seconde avant sa fin.
- **Échauffement** : l'ouverture (`settle_s`) est laissée hors du repos.
- **Répétitions** : `rest_runs` lancements, 3 par défaut. **Chaque repos doit tenir C-5** : un seul
  dépassement fait échouer. La médiane et le pire du temps de processeur sont publiés.

## Réglages

Les réglages du banc sont des variables d'environnement, chacune avec son défaut :

| Réglage | Variable | Défaut | Rôle |
|---------|----------|--------|------|
| `bench.editeur_au_repos.settle_s` | `T3DD_EDITEUR_AU_REPOS_SETTLE_S` | 10 | secondes d'ouverture laissées hors du repos (1 au moins, `SETTLE_S_LEAST`) |
| `bench.editeur_au_repos.rest_s` | `T3DD_EDITEUR_AU_REPOS_REST_S` | 60 | secondes de repos mesurées (2 au moins, `REST_S_LEAST`) |
| `bench.editeur_au_repos.cpu_most_ms` | `T3DD_EDITEUR_AU_REPOS_CPU_MOST_MS` | 50 | temps de processeur admis pendant le repos (par raisonnement, à fixer par la première mesure) |
| `bench.editeur_au_repos.rest_runs` | `T3DD_EDITEUR_AU_REPOS_REST_RUNS` | 3 | repos mesurés (1 au moins, `REST_RUNS_LEAST`) |

L'éditeur tourne avec ses réglages par défaut.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `images_in_the_rest_most` | nombre | lignes « main: image by … » du journal pendant le repos, au pire des lancements |
| `wakes_by_time_in_the_rest_most` | nombre | lignes « loop woken by its time » pendant le repos, au pire des lancements |
| `cpu_in_the_rest_ms.median`, `.worst` | ms | temps de processeur du processus pendant le repos, médiane et pire des lancements |
| `cpu_step_ms` | ms | le plus grossier des pas de lecture de tous les lancements |

## Format du résultat

L'enveloppe de `bench/shared` (machine, système, commit, commande, date, réglages, conditions), puis :
- `build` ;
- `command` ;
- `runs` : un objet par lancement, avec ses images, ses réveils, la dernière image avant le repos,
  son temps de processeur, son pas, ses lignes de fin et `machine_not_at_rest` ;
- les métriques ci-dessus ;
- `c5` : trois booléens, `no_image`, `at_most_one_wake_after_the_last_image` et
  `processor_in_the_noise_at_every_rest`.

## Seuils

C-5 (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-sommaire-et-validation.md` §12) :
- **0 image** ;
- **au plus un réveil** par période du compteur après la dernière image, puis aucun ;
- un temps de processeur **dans le bruit d'un programme endormi** : pour **chaque** repos, son temps
  plus le pas de lecture ne dépasse pas `cpu_most_ms`. Ce qui n'est tenu qu'à l'erreur de lecture
  près n'est pas tenu, et un seul repos au-delà fait échouer, quelle que soit la médiane.

## Pièges connus

- **Thermique** : une machine chaude réveille moins vite ; l'état thermique est écrit avant et après.
- **Synchronisation** : un écran éteint, verrouillé ou couvert ne montre rien. Il faut une session
  ouverte, la fenêtre devant.
- **Tâche de fond** : une sauvegarde, une indexation ou un autre banc fausse le temps de processeur.
  La partie « machine » le refuse ou le dit.
- **Souris touchée** : un mouvement donne une image et fausse le repos. Ne touchez à rien pendant la
  mesure.
- **Journal ouvert** : le journal des événements (`--events-log`) écrit chaque fait. Une ligne passe
  par une place de son anneau et une file bornée, puis est écrite par le fil du journal : un verrou
  bref par ligne, et un peu de processeur compté dans le repos.

## Comparaison avec l'app de référence

Sans objet.
