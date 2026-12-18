# Banc — editeur-interface-locale

| | |
|---|---|
| **Critères couverts** | le coût d'un changement local de l'interface, C-6 et T-LAT-2 de l'éditeur (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-sommaire-et-validation.md` §12, §8) |
| **Chantier d'introduction** | P3b (pas 1 de l'éditeur, lot `editeur-vitesse`) |
| **Commande** | `cargo run --locked --manifest-path bench/editeur-interface-locale/Cargo.toml --target-dir target/bench/editeur-interface-locale -- [--trial] [--output <fichier>]`, depuis la racine du dépôt |
| **Sortie** | `bench/resultats/P3b/editeur-interface-locale.json` |
| **Durée** | le build de l'éditeur en release, puis 2 + 2 × 5 lancements de 10 s |

## Ce que le banc mesure

Ce que coûte à l'éditeur, en plein écran, une image de l'interface seule : un survol, ou un champ
tapé. Le banc relève deux choses :
- le temps de travail de l'image sur le fil principal ;
- les octets envoyés à la carte, qui doivent suivre les rectangles changés et jamais l'image entière.

Il mesure aussi la cadence des images que l'écran montre pendant que la caméra tourne (C-6), avec
quatre images en vol puis avec deux (T-LAT-2). Deux images en vol sont prises quand elles ne font
pas sauter une plus grande part des images que quatre : dans le bruit, ou moins.

Enfin, il regarde si l'écran tient sa cadence entre deux images demandées : la part des écarts qui
tombent sur un multiple entier de la période de l'écran.

Il ne mesure ni l'éditeur au repos (`bench/editeur-au-repos`), ni le coût de l'éditeur sur une vue
rendue par le moteur (`bench/editeur-vue-3d`, pas 10).

## Scène ou charge

L'éditeur tel qu'il s'ouvre, avec son projet d'exemple, en plein écran du système, à la définition de
l'écran (4112 × 2658 sur la machine de mesure du moment).

| Lancement | Arguments | Ce qui change à chaque image | Lancements |
|-----------|-----------|------------------------------|-----------:|
| `hover` | `--sweep hover` | le pointeur passe de la première ligne de l'arbre de la scène à la seconde, et revient | 1 |
| `type` | `--sweep type` | une lettre tapée dans la recherche de l'arbre, puis retirée | 1 |
| `spin-<many>-in-flight` | `--spin <spin_milliradians / 1000> --images-in-flight <many>` | la caméra tourne | `spin_runs` |
| `spin-<few>-in-flight` | `--spin <spin_milliradians / 1000> --images-in-flight <few>` | de même, moins d'images en vol | `spin_runs` |

Chaque lancement : `t3dd-editor --full-screen --seconds 10 <arguments> --events-log <brut>/<lancement>-<rang>.txt`.
Les deux nombres d'images en vol alternent, et l'ordre de chaque paire est retourné une fois sur deux.

## Protocole

- **Build** : `cargo build --release --locked -p t3dd_editor`, au niveau de CPU de la machine, profil
  `release` épinglé. La ligne qui le refait est dans le résultat (`build.replay`).
- **Machine** :
  - sur secteur, en mode d'énergie automatique ;
  - applications fermées, au calme, un seul banc à la fois (`bench/shared`) ;
  - la charge et l'état thermique relevés avant et après chaque lancement (`machine_not_at_rest`).
- **Échauffement** : les 2 000 premières millisecondes de chaque lancement sont laissées hors des
  chiffres des images, et les heures montrées par l'écran avant la première image remise après elles.
- **Répétitions** : chaque lancement `spin-*` est répété `spin_runs` fois (5 par défaut). La part des
  images sautées et l'écart-type de la cadence sont publiés en médiane et en écart interquartile.
- **Décision de T-LAT-2** : la règle commune du bruit (`bench/shared/src/noise.rs`, DEC-103), comme le
  design la lit (§8, amendement 11 point 8) : dans le bruit ou plus petite, la part des moins nombreuses
  (`in_flight_few`) les fait prendre ; seul un écart au-delà du bruit en faveur des plus nombreuses
  (`in_flight_many`) les garde. Un lancement `spin` dont l'éditeur ne dit pas ses images présentées et
  remplacées fait échouer le banc : aucune valeur « pas un nombre » n'est écrite.
- **Affichage** : plein écran du système, la cadence de l'écran lue par l'éditeur
  (`screen_period_ms`).
- **Échec** : le banc échoue dans trois cas, et l'état de sortie de l'éditeur est lu d'abord :
  - un lancement sans image après la mise en route ;
  - un lancement avec moins de deux heures montrées ;
  - un journal qui dit avoir perdu des lignes ou des heures.

## Réglages

| Réglage | Variable | Défaut | Rôle |
|---------|----------|--------|------|
| `bench.editeur_interface_locale.seconds` | `T3DD_EDITEUR_INTERFACE_LOCALE_SECONDS` | 10 | secondes de chaque lancement |
| `bench.editeur_interface_locale.settle_ms` | `T3DD_EDITEUR_INTERFACE_LOCALE_SETTLE_MS` | 2 000 | millisecondes d'ouverture hors des chiffres (sous la durée d'un lancement) |
| `bench.editeur_interface_locale.work_most_us` | `T3DD_EDITEUR_INTERFACE_LOCALE_WORK_MOST_US` | 2 000 | seuil du travail d'une image d'interface seule (proposé par le design, à confirmer) |
| `bench.editeur_interface_locale.spin_milliradians` | `T3DD_EDITEUR_INTERFACE_LOCALE_SPIN_MILLIRADIANS` | 10 | tour de la caméra à chaque image de `--spin` |
| `bench.editeur_interface_locale.in_flight_many` | `T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_MANY` | 4 | images en vol de l'option en place (1 à 4) |
| `bench.editeur_interface_locale.in_flight_few` | `T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_FEW` | 2 | images en vol comparées, moins nombreuses (1 à 4) ; refusé s'il n'est pas plus petit que `in_flight_many` |
| `bench.editeur_interface_locale.spin_runs` | `T3DD_EDITEUR_INTERFACE_LOCALE_SPIN_RUNS` | 5 | lancements de chaque nombre d'images en vol (2 au moins) |

Le facteur de la règle du bruit se règle par `T3DD_BENCH_NOISE_IQR_PERMILLE` (`bench/shared`).

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `images.work_ms` | ms | temps de travail de chaque image remise, sur le fil principal (journal : « main: image by …, X ms, handed over ») |
| `images.bytes_sent` | octets | octets copiés dans l'anneau et envoyés à la carte par image |
| `images.images_sent_whole` | nombre | images envoyées entières après l'ouverture |
| `cadence.standard_deviation_ms` | ms | écart-type du temps entre deux images montrées par l'écran (journal des images) |
| `cadence.slowest_one_percent_mean_ms` | ms | moyenne du 1 % des écarts les plus longs |
| `cadence.gaps_beyond_one_and_a_half_periods` | nombre | écarts au-delà de 1,5 période de l'écran |
| `cadence.gaps_on_the_period_of_the_screen` | nombre | écarts à moins d'un quart de période d'un multiple entier de la période : l'écran a tenu sa cadence |
| `share_skipped` | part | images remplacées ÷ (présentées + remplacées), pour un lancement |
| `t_lat_2.share_skipped` | part | médiane, écart interquartile et valeurs, pour chaque nombre d'images en vol |
| `t_lat_2.take_the_few` | booléen | vrai quand les moins nombreuses sont prises ; absent quand l'écart n'est pas mesuré |
| `t_lat_2.verdict` | texte | verdict de la règle du bruit, en mots |

## Format du résultat

L'enveloppe de `bench/shared` (machine, système, commit, commande, date, réglages, conditions), puis :
- `build` ;
- `launches` : un objet par lancement, avec `launch`, `command`, `screen_period_ms`, `images`,
  `cadence`, `presented_and_replaced`, `share_skipped`, `end_lines` et `machine_not_at_rest` ;
- `t_lat_2` : `in_flight`, `share_skipped`, `standard_deviation_ms`, `noise_rule`, `take_the_few` et
  `verdict`.

## Seuils

- **Changement local** : jamais l'image entière après l'ouverture ; le travail médian d'une image
  d'interface seule sous `work_most_us`, 2 ms ici (proposé par le design, à confirmer).
- **C-6** :
  - un écart-type du temps entre deux images montrées sous 0,5 ms ;
  - la moyenne du 1 % le plus lent au plus la moyenne ÷ 0,9 ;
  - aucun écart au-delà de 1,5 période.
- **T-LAT-2** : deux images en vol sont prises si elles ne sautent pas une plus grande part des images
  que quatre (dans le bruit, ou moins) ; quatre restent seulement quand elles en sautent moins,
  au-delà du bruit.

## Pièges connus

- **Thermique** : une machine chaude ralentit le processeur ; l'état thermique est écrit avant et
  après chaque lancement.
- **Synchronisation** : un écran éteint, verrouillé ou couvert ne présente plus rien. Le banc échoue
  alors faute d'heures montrées. Il faut une session ouverte, la fenêtre devant.
- **Tâche de fond** : un autre programme qui prend le processeur fausse le travail des images et la
  cadence. La partie « machine » le refuse ou le dit.
- **Souris touchée** : `--sweep` déplace le pointeur lui-même ; une main sur la souris s'y mêle. Ne
  touchez à rien pendant la mesure.
- **Journal ouvert** : chaque lancement ouvre le journal des événements, dont il lit ses chiffres.
  Une ligne passe par une place de son anneau et une file bornée, puis est écrite par le fil du
  journal : un verrou bref par ligne, compté dans le travail des images.

## Comparaison avec l'app de référence

Sans objet.
