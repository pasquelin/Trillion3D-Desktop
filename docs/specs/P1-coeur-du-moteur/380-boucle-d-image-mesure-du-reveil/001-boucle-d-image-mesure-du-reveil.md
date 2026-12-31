# 380 — `frame-attente-mesure`

- **Famille** : P1
- **État** : EN COURS : la machine virtuelle est mesurée sous deux charges sur trois ; le Mac au calme reste à faire
- **Ce que c'est** : Boucle d'image : mesure du retard du réveil

## Contenu

[`frame-attente-mesure`](../../P1-coeur-du-moteur/002-boucle-d-image) (inscrit le 2026-12-19, choix du mainteneur) — mesurer le retard du réveil du conducteur (`002-boucle-d-image/002-architecture-conducteur-et-lots.md` A22.6, `014-decoupage-en-lots.md`) ; vu par `frame-echeance-au-repos-sure` : jusqu'à 100 ms de retard sous la charge de fils de même classe

**À mesurer aussi (demande 143, 2026-12-22).** Les essais ne bornent plus le retard d'une échéance servie au
repos : cette mesure revient au banc `bench/prep-frame-attente`, partie A, avec la classe du
conducteur posée. Rejoue-la aussi sur une machine macOS virtuelle. Une trace, qui n'est pas un chiffre
de banc, y a montré des attentes de 20 ms en retard de 30 à 37 ms en moyenne, sans le moteur et sans
classe posée (`park_timeout`, `sleep` et attente d'une condition de la bibliothèque standard ;
passage 50999768218). Au même passage, les services au repos du moteur avaient de 31 à 46 ms de retard
moyen, repos par repos.

## Ce que ce banc mesure

- **Choix du mainteneur (2026-12-21) : la passe en deux temps.** A22.7 promet 10⁵ attentes par voie. Le banc fait d'abord 1 000 attentes par voie, pour toutes les voies. Il fait ensuite 10⁵ attentes, seulement pour les voies qui tiennent déjà le budget à 1 000. La promesse reste ; 10⁵ attentes partout prendraient environ 4,6 jours par commande.
  - *Précision (lot `frame-attente-mesure`)* : une voie est une forme dans une classe du thread qui attend (W5 en `critical`, par exemple). Elle « tient le budget » quand Q-W1 la dit tenue (`budget_by_form`, `holds` vrai) ; un budget non mesuré ne passe pas. La deuxième passe met 10⁵ attentes dans chaque série, échéance relative et grille, sous les trois charges. Le nombre est le réglage `T3DD_PREP_FRAME_A_SECOND_PASS_WAITS`, défaut 10⁵. Durée estimée : environ 12 h 30 par voie retenue et par commande, en plus des 4 h 25 de la première passe (fiche du banc `prep-frame-attente`).
- **Choix du mainteneur (2026-12-21) : la deuxième passe porte sur la voie choisie seulement.** La durée de la passe sur toutes les voies retenues irait de 2 à 33 jours. La passe à 10⁵ attentes porte donc sur une seule voie : celle qui devient le défaut, au moindre coût parmi celles qui tiennent le budget. Elle tourne une fois, sous la charge de même classe (commande 2). Elle ajoute environ 12 h 30 aux 13 h 15 de la première passe. Ce choix remplace la précision ci-dessus pour le nombre de voies et de commandes.
  - *Précision (lot `frame-attente-mesure`)* : la commande 2 se reconnaît à sa charge : chaque thread de charge en `critical`, la classe du conducteur du moteur. Sous toute autre charge (commandes 1 et 3, mesure publiée), la deuxième passe ne lance rien ; le résultat dit pourquoi. La voie choisie se lit sur la première passe de la commande 2. La deuxième passe fait tourner seulement les échéances et les cadences que lit Q-W1 (de 1 à 33 ms). Son coût est la part d'un cœur au pas (120 Hz), la plus haute des trois charges, comme le budget de Q-W1 la lit. Chaque coût est une seule valeur, sans écart interquartile : la règle du bruit (DEC-130) les dit dans le bruit seulement s'ils sont égaux. Dans le bruit, le pire p99,9 le plus bas l'emporte, puis le pire p99 le plus bas, puis la première voie dans l'ordre demandé.
- **Choix du mainteneur (2026-12-21) : l'énergie par image se mesure sans droits d'administrateur.** Le banc lit l'énergie de son propre processus. Il passe par une crate déjà sûre, de licence admise. Sans telle crate, il passe par la crate-frontière de la plateforme, avec le dossier de l'`unsafe`. La promesse B8 reste.
  - *Précision (lot `frame-attente-mesure`)* : aucune crate sûre ne convient (recherche du 2026-12-21 : `libproc`, `darwin-libproc`, `macpow`, `mxmon`, `tricord`, `prock`). La crate-frontière `t3dd_apple_process_energy` lit `ri_energy_nj` par `proc_pid_rusage` en version 6 ; son dossier de l'`unsafe` est dans sa documentation. Le banc lit l'énergie avant et après chaque passage d'une série et la divise par ses attentes (une attente, une image). C'est l'énergie du processus entier : sous charge, elle comprend les threads de charge. Hors de macOS, la série dit « not measured here » (DEC-148) : `libc` déclare `proc_pid_rusage` pour macOS seulement. Un système qui ne compte pas l'énergie (le champ vaut 0) donne aussi « not measured », jamais un zéro. Les fichiers de la crate : `crates/t3dd_apple_process_energy/**`, sa ligne de `tools/crates.tsv` et la carte des crates (`docs/regles/16-decoupage-en-crates.md`).

## Où en est la mesure

**Rien n'est mesuré sur le Mac au 2026-12-31.** Le banc est écrit. Il attend un Mac au calme.

| Ce que la spec demande | État |
|------------------------|------|
| la partie A avec la classe du conducteur posée (A1, demande 143) | écrit : W1 en `critical`, face à `unset` ; pas mesuré |
| les voies A2, A2' et A4' de A22.7 | écrit : W3 en `critical`, W5, puis W1, W3 et W5 en `fifo` ; pas mesuré |
| la voie A3 de A22.7, sans `unsafe` | écrit : W6 ; pas mesuré |
| au repos, cœurs saturés, charge de même classe, charge mêlée | écrit : trois charges, trois commandes ; pas mesuré |
| la deuxième passe à 10⁵ attentes, sur la voie choisie | écrit ; pas mesuré |
| l'énergie par image (B8) | écrit ; pas mesuré |
| la partie A sur une machine macOS virtuelle (demande 143) | mesuré le 2026-12-31 sous les charges `unset` et `critical` ; charge mêlée pas mesurée (GitHub n'a pas donné de machine) |

- *Précision (lot `frame-attente-mesure`, 2026-12-23)* : la mesure se coupe en morceaux, de 2 à 70 min
  environ (estimés). Chaque morceau fini est gardé, et la même commande reprend les autres. Le résultat
  s'écrit quand tous les morceaux d'un même commit sont là. Il nomme chaque morceau autour duquel le Mac
  n'était pas au calme. Les commandes, l'état du Mac et la lecture du résultat sont dans la fiche du banc,
  « La lancer en morceaux ».
- *Précision (même lot, 2026-12-24)* : la commande 2 passe la dernière. Elle s'arrête une fois avant la
  deuxième passe, et nomme la voie choisie et les morceaux pris hors du calme. La personne vérifie la voie
  dans les résultats des commandes 1 et 3, puis relance la même ligne. Deux morceaux pris sous une autre
  version du système, une autre source de courant ou un autre mode d'énergie ne se mêlent pas.
- *Précision (même lot, 2026-12-24)* : un témoin n'est jamais la voie choisie. Les témoins sont W2, W4 et
  la classe `unset`. Aucun autre thread ne réveille W2 ni W4. Les voies de A22.7 posent la classe du
  conducteur ; `unset` sert à les comparer. Le banc publie quand même le budget de chaque témoin.
- *Précision (même lot)* : sur la machine virtuelle, le banc rejoue W1 et W2, avec et sans la classe du
  conducteur, sous les trois sortes de charge. Il ajoute l'échéance de 20 ms de la trace de la demande 143. Ces
  chiffres disent d'où vient le retard ; ils ne choisissent aucune voie.
- *Précision (lot `reveil-boucle`, 2026-12-31)* : le banc mesure une forme de plus, W6 : la minuterie stricte du
  noyau d'Apple (A3), par une fonction sûre de `nix`. La machine virtuelle la joue aussi.
- *Précision (même lot)* : une mesure courte, en une commande d'environ 50 min (estimée), compare W1, W3-500, W5 et
  W6 en `critical`, sous la charge de même classe. Elle donne la voie. Elle ne remplace pas les trois commandes.

### La machine macOS virtuelle (demande 143), 2026-12-31

Passage `wake delay` 52960260785 (archive), commit `84ec614d99`, machine `VirtualMac2,1`, macOS 26.7.3. Le banc dit la
machine au repos dans les deux résultats (`machine_at_rest` vrai). Résultats :
`bench/resultats/P1/prep-frame-attente-machine-virtuelle-charge-unset.json` et `…-charge-critical.json`.

Retard de W1 et de W6 en `critical`, en ms, sur les 11 séries de chaque charge (échéances de 1 à 33 ms,
relatives et en grille). Chaque case donne la série la plus basse et la plus haute.

| Charge | Résultat | W1, p50 | W1, p99 | W6, p50 | W6, p99 |
|--------|----------|---------|---------|---------|---------|
| au repos | `unset` | 5,84 à 84,91 | 11,04 à 160,06 | 0,05 à 2,55 | 1,59 à 10,15 |
| au repos | `critical` | 4,03 à 87,02 | 6,60 à 160,11 | 0,05 à 3,89 | 0,58 à 10,52 |
| 8 threads | `unset` | 6,81 à 72,06 | 8,08 à 150,05 | 0,02 à 0,05 | 0,09 à 1,22 |
| 8 threads | `critical` | 6,81 à 72,83 | 8,13 à 150,03 | 0,02 à 0,05 | 0,08 à 0,99 |
| 3 threads (un par cœur) | `unset` | 6,79 à 65,32 | 10,59 à 150,05 | 0,05 à 0,09 | 3,05 à 4,06 |
| 3 threads (un par cœur) | `critical` | 6,70 à 75,96 | 10,86 à 150,05 | 0,03 à 0,08 | 3,06 à 4,08 |

- La classe du conducteur ne change rien sur cette machine : `unset` et `critical` donnent les mêmes ordres
  de grandeur, pour chaque forme.
- W2 (`sleep`) suit W1. Le retard de la trace de la demande 143 vient donc aussi sans le moteur.
- Sous 8 threads, le p99 de W1 vaut 8 fois l'attente demandée, jusqu'à un plafond de 150 ms : 8 ms pour 1 ms,
  32 ms pour 4 ms, 133 ms pour 16,7 ms. W6, demandée sans marge, n'a pas ce retard. Lecture probable, pas
  prouvée : le système de cette machine regroupe les minuteries ordinaires.
- Aucune forme n'y tient le budget de Q-W1, W6 comprise. Aucune n'accumule de retard sur les grilles.
- Ces chiffres ne choisissent aucune voie : la machine est virtuelle et partagée.

- **Pour finir la spec** : lancer les trois commandes, jouer la charge mêlée de la machine virtuelle, verser les résultats,
  puis donner la voie au lot `frame-attente-precise` (spec 381). Aucune voie, témoins à part, ne tient le
  budget : la question va au mainteneur, chiffres à l'appui.

## Rapport

Écrit le 2026-12-31. La spec n'est pas finie : la mesure sur le Mac au calme manque.

- Le banc mesure les voies A1, A2, A2', A3 et A4' de A22.7, l'énergie par image et la deuxième passe. Son contrôle
  (format, lints, essais) passe sous macOS, Linux et Windows ; sous macOS, un essai à blanc passe aussi.
- La machine virtuelle est mesurée sous deux charges sur trois (tableau ci-dessus).
- Aucun chiffre du Mac n'est publié. La machine n'était pas au calme le 2026-12-31.
