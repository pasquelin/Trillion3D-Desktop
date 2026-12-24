# 380 — `frame-attente-mesure`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : Boucle d'image : mesure du retard du réveil

## Contenu

[`frame-attente-mesure`](../../P1-coeur-du-moteur/002-boucle-d-image) (inscrit le 2026-12-19, choix du mainteneur) — mesurer le retard du réveil du conducteur (`002-boucle-d-image/002-architecture-conducteur-et-lots.md` A22.6, `014-decoupage-en-lots.md`) ; vu par `frame-echeance-au-repos-sure` : jusqu'à 100 ms de retard sous la charge de fils de même classe

**À mesurer aussi (#143, 2026-12-22).** Les essais ne bornent plus le retard d'une échéance servie au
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

**Rien n'est mesuré à ce jour (2026-12-23).** Le banc est écrit. Il attend un Mac au calme.

| Ce que la spec demande | État |
|------------------------|------|
| la partie A avec la classe du conducteur posée (A1, #143) | écrit : W1 en `critical`, face à `unset` ; pas mesuré |
| les voies A2, A2' et A4' de A22.7 | écrit : W3 en `critical`, W5, puis W1, W3 et W5 en `fifo` ; pas mesuré |
| au repos, cœurs saturés, charge de même classe, charge mêlée | écrit : trois charges, trois commandes ; pas mesuré |
| la deuxième passe à 10⁵ attentes, sur la voie choisie | écrit ; pas mesuré |
| l'énergie par image (B8) | écrit ; pas mesuré |
| la partie A sur une machine macOS virtuelle (#143) | écrit : contrôle `wake delay` de GitHub, sur demande ; pas lancé |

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
  conducteur, sous les trois sortes de charge. Il ajoute l'échéance de 20 ms de la trace de #143. Ces
  chiffres disent d'où vient le retard ; ils ne choisissent aucune voie.
- **Pour finir la spec** : lancer les trois commandes, lancer la machine virtuelle, verser les résultats,
  puis donner la voie au lot `frame-attente-precise` (spec 381). Aucune voie, témoins à part, ne tient le
  budget : la question va au mainteneur, chiffres à l'appui.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
