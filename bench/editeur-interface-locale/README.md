# Banc — editeur-interface-locale

| | |
|---|---|
| **Critères couverts** | le coût d'un changement local de l'interface, C-6 et T-LAT-2 de l'éditeur (`docs/design/editeur.md` §12, §8) |
| **Chantier d'introduction** | P3b (pas 1 de l'éditeur, lot `editeur-vitesse`) |
| **Commande** | `cargo run --manifest-path bench/editeur-interface-locale/Cargo.toml --target-dir target/bench/editeur-interface-locale -- [--trial] [--output <fichier>]`, depuis la racine du dépôt |
| **Sortie** | `bench/resultats/P3b/editeur-interface-locale.json` |
| **Durée** | le build de l'éditeur en release, puis quatre lancements de 10 s |

## Ce que le banc mesure

Ce que coûte à l'éditeur, en plein écran, une image de l'interface seule (un survol, un champ tapé) :
le temps de travail de l'image sur le fil principal et les octets envoyés à la carte, qui doivent
suivre les rectangles changés et jamais l'image entière ; puis la cadence des images que l'écran
montre pendant que la caméra tourne (C-6), avec quatre images en vol et avec deux (T-LAT-2 : deux sont
prises si elles ne font pas sauter plus d'images que quatre) ; et si l'écran tient sa cadence entre
deux images demandées (la part des écarts tombés sur un multiple entier de sa période). Il ne mesure
pas l'éditeur au repos (`bench/editeur-au-repos`) ni le coût de l'éditeur sur une vue rendue par le
moteur (`bench/editeur-vue-3d`, pas 10).

## Scène ou charge

L'éditeur tel qu'il s'ouvre, avec son projet d'exemple, en plein écran du système, à la définition de
l'écran (4112 × 2658 sur la machine de mesure du moment). Les quatre lancements :

| Lancement | Arguments | Ce qui change à chaque image |
|-----------|-----------|------------------------------|
| `hover` | `--sweep hover` | le pointeur passe de la première ligne de l'arbre de la scène à la seconde, et revient |
| `type` | `--sweep type` | une lettre tapée dans la recherche de l'arbre, puis retirée |
| `spin-4-in-flight` | `--spin 0.01 --images-in-flight 4` | la caméra tourne de 0,01 radian (réglages `spin_milliradians`, `in_flight_many`) |
| `spin-2-in-flight` | `--spin 0.01 --images-in-flight 2` | de même, deux images en vol (`in_flight_few`) |

Chaque lancement : `t3dd-editor --full-screen --seconds 10 <arguments> --events-log <brut>/<lancement>.txt`.
Ne touchez ni la souris ni le clavier pendant la mesure.

## Protocole

- Build : `cargo build --release --locked -p t3dd_editor`, au niveau de CPU de la machine, profil
  `release` épinglé ; la ligne qui le refait est dans le résultat (`build.replay`).
- Machine : au calme, un seul banc à la fois (`bench/shared`) ; la charge relevée avant et après
  chaque lancement (`machine_not_at_rest`).
- Échauffement : les 2 000 premières millisecondes de chaque lancement sont laissées hors des
  chiffres des images (l'ouverture, sa première image envoyée entière), et les heures montrées par
  l'écran avant la première image remise après elles.
- Échec : un lancement sans image après la mise en route, avec moins de deux heures montrées, ou
  dont le journal dit avoir perdu des lignes ou des heures, fait échouer le banc ; l'état de sortie
  de l'éditeur est lu d'abord.
- Statistique : médiane, 99e centile, moyenne et plus grande valeur de chaque série.
- Affichage : plein écran du système, la cadence de l'écran lue par l'éditeur (`screen_period_ms`).

## Réglages

| Réglage | Variable | Défaut | Rôle |
|---------|----------|--------|------|
| `bench.editeur_interface_locale.seconds` | `T3DD_EDITEUR_INTERFACE_LOCALE_SECONDS` | 10 | secondes de chaque lancement |
| `bench.editeur_interface_locale.settle_ms` | `T3DD_EDITEUR_INTERFACE_LOCALE_SETTLE_MS` | 2 000 | millisecondes d'ouverture hors des chiffres |
| `bench.editeur_interface_locale.work_most_us` | `T3DD_EDITEUR_INTERFACE_LOCALE_WORK_MOST_US` | 2 000 | seuil du travail d'une image d'interface seule (proposé par le design, à confirmer) |
| `bench.editeur_interface_locale.spin_milliradians` | `T3DD_EDITEUR_INTERFACE_LOCALE_SPIN_MILLIRADIANS` | 10 | tour de la caméra à chaque image de `--spin` |
| `bench.editeur_interface_locale.in_flight_many` | `T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_MANY` | 4 | images en vol du premier lancement de T-LAT-2 (1 à 4) |
| `bench.editeur_interface_locale.in_flight_few` | `T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_FEW` | 2 | images en vol du second (1 à 4) |

`settle_ms` doit rester sous la durée d'un lancement, sans quoi le banc refuse de partir.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `images.work_ms` | ms | temps de travail de chaque image remise, sur le fil principal (journal « main: image by …, X ms, handed over ») |
| `images.bytes_sent` | octets | octets copiés dans l'anneau et envoyés à la carte par image |
| `images.images_sent_whole` | nombre | images envoyées entières après l'ouverture ; un changement local : 0 |
| `cadence.standard_deviation_ms` | ms | écart-type du temps entre deux images montrées par l'écran (journal des images) ; C-6 : < 0,5 |
| `cadence.slowest_one_percent_mean_ms` | ms | moyenne du 1 % des écarts les plus longs ; C-6 : au plus la moyenne ÷ 0,9 |
| `cadence.gaps_beyond_one_and_a_half_periods` | nombre | écarts au-delà de 1,5 période de l'écran ; C-6 : 0 |
| `cadence.gaps_on_the_period_of_the_screen` | nombre | écarts à moins d'un quart de période d'un multiple entier de la période : l'écran a tenu sa cadence |
| `presented_and_replaced` | nombres | images présentées, et remplacées avant d'être montrées (ligne de fin de l'éditeur) |
| `share_skipped` | part | images remplacées ÷ (présentées + remplacées) |
| `few_in_flight_skip_no_larger_share_than_many` | booléen | T-LAT-2 : moins d'images en vol ne font pas sauter une plus grande part des images |

## Comparaison avec Unreal

Sans objet.
