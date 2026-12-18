# ordonnanceur — Partie B — Coût d'un réveil (priorité 1)
Index : [ordonnanceur.md](014-bancs-preparatoires-ordonnanceur.md)

## Partie B — Coût d'un réveil (priorité 1)

**Question tranchée.** Ce que coûte de réveiller un worker endormi, côté réveilleur et
jusqu'à ce que le worker tourne, selon la classe des deux threads ; et donc combien de
temps un worker doit tourner à vide avant de dormir (le design retient « tourner au plus
le temps que coûte un réveil ») et quelle politique de réveil adopter. Point 6 de la spec.

**Candidates** (toutes à interface sûre) :
- B1. `std::thread::park` / `Thread::unpark` (toolchain 1.99.1 : sous macOS, un sémaphore
  de libdispatch derrière un état atomique ; lu dans le source de la bibliothèque
  standard au commit `58cf8f9c35`) ;
- B2. `crossbeam_utils::sync::Parker` (verrou et variable de condition : témoin
  négatif, il prend un verrou à chaque réveil) ;
- B3. attente active pure (`std::hint::spin_loop`, qui émet `isb sy` sur aarch64 d'après
  le source de `core` au même commit) sur une valeur atomique : témoin du coût minimal,
  à CPU plein.

**Charges.** Paires réveilleur → dormeur, classes (frame → frame : interactive →
interactive ; frame → service : interactive → utilitaire ; service → frame) ; le dormeur
dort depuis 50 µs, 1 ms, 16 ms et 200 ms avant le réveil (les cœurs entrent plus ou moins
profondément au repos) ; 100 000 réveils à 50 µs, 20 000 à 1 ms, 1 250 à 16 ms et 100 à
200 ms, soit une vingtaine de secondes par cas (amendé le 2026-11-17 : 100 000 réveils de
200 ms dureraient 5 h 30 par cas). Ces nombres sont des **réglages du banc**, avec ces
défauts : `T3DD_PREP_ORDONNANCEUR_B_WAKES` (`100000,20000,1250,100`, un nombre par durée de
`T3DD_PREP_ORDONNANCEUR_B_SLEEPS_US`, dans le même ordre), et les réveils d'échauffement
`T3DD_PREP_ORDONNANCEUR_B_WARMUP_WAKES` (`100,100,10,5`). Un centile au-delà de ce que le nombre de réveils permet
de lire (le p99 de 100 réveils, le p99,9 de moins de 10 000) est publié comme
**indicatif** ; aucune règle ne le lit. Puis « rafale » : un réveilleur réveille
k ∈ {1, 2, 4, 7} dormeurs, (a) tous d'un coup, (b) en chaîne (chaque réveillé réveille le
suivant).

**Ce qui se mesure.** Durée de l'appel de réveil côté réveilleur (ns : p50, p99, max) ;
latence entre l'appel et la première instruction du réveillé (µs : p50, p99, max) ;
allocations par réveil (0 attendu) ; pour la rafale, le temps jusqu'à ce que les k
tournent.

**Règle de décision.**
- Primitive de sommeil : B1 si elle tient ≤ 5 µs au p99 côté réveilleur, sans
  allocation ; ce p99 est le pire des trois paires aux durées de 50 µs, 1 ms et 16 ms (le p99
  de 100 réveils à 200 ms est indicatif, publié à part). B2 est écartée quel que soit son temps (verrou sur le chemin d'une frame,
  `07-conventions-rust.md`). Si B1 dépasse, le design le dit et la question devient un
  dossier de crate-frontière (DEC-083), sans rien décider ici.
- Durée de rotation avant sommeil : **le design ne la fixe plus par un nombre** (DEC-105) ;
  il l'**étalonne au démarrage** sur la machine où il tourne (§3.9 du design), et la plafonne
  par une fraction de la période d'image visée (1/256 par défaut). Ce banc dit si ce plafond
  est au-dessus du p99 d'un réveil (la rotation ne serait sinon jamais assez longue pour
  éviter un sommeil), **à la période de 120 images par seconde** (DEC-116 : 1/256 donne
  33 µs) ; s'il est dessous, le défaut passe à 1/128 (`ordonnanceur.md` §9,
  `task.spin_before_sleep_max_fraction`). Ce banc
  dit si l'étalonnage est juste : voir B4 ci-dessous. Pour les workers de service sur une
  machine à cœurs lents : 0 (aucune rotation) sauf si leur latence de réveil dépasse 1 ms
  au p50.
- Politique de réveil (`task.wake_policy`) : « en chaîne » si le temps pour que 7
  workers tournent n'est pas plus long que « d'un coup » au-delà du bruit (DEC-130) ; sinon « d'un coup »
  jusqu'au nombre de tâches poussées.
- **Repli si dans le bruit** : B1, étalonnage gardé pour la frame et 0 pour le service,
  réveil en chaîne (la politique la plus économe : l'exposé d'Apple demande de ne réveiller
  que ce que le travail justifie).

**B4 — l'étalonnage au démarrage (ajout de la seconde passe).** Ce n'est que la
bibliothèque standard : deux threads fraîchement créés, de classe interactive, se réveillent
l'un l'autre 200 fois par `park`/`unpark` (aller et retour) ; la valeur étalonnée est la
médiane d'un réveil, plafonnée par la fraction de la période d'image visée (pour le banc :
1/256 de la période d'image, 33 µs à 120 images par seconde, DEC-116) ; si le p90 dépasse 4 fois la médiane, le design prend le 10ᵉ centile au
lieu de la médiane. Ces trois nombres (200, 4, 10ᵉ centile) sont des réglages du design ;
le banc dit s'ils conviennent. À mesurer : durée totale de l'étalonnage (ms) ; valeur étalonnée sur
30 démarrages, machine calme et machine chargée, avec 200 **et** 400 allers et retours à
chaque démarrage (la règle se lit sans relancer) ; la valeur comparée est celle **d'avant le
plafond** (le plafond de 33 µs cacherait l'écart), la valeur plafonnée est publiée à côté ;
écart entre la valeur étalonnée et la médiane mesurée par B1 frame → frame **après 50 µs de
sommeil** (et, publié à côté, après 1 ms) ; part des démarrages où le repli se déclenche.

Pourquoi 50 µs et non 1 ms (amendé le 2026-11-17, sur l'essai à blanc du banc : un
aller-retour à chaud se réveille en environ 1 µs, B1 après 1 ms de sommeil en environ 8 µs ;
chiffres indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`), qui ne fondent pas la règle : c'est le raisonnement qui suit qui la fonde).
Un aller-retour enchaîné ne laisse jamais le cœur s'enfoncer dans le repos : il mesure le
réveil d'un thread qui vient de s'endormir. C'est le cas que la rotation arbitre (un worker
qui vient de finir de tourner et s'endort), et B1 à 50 µs est la mesure la plus proche ; le
réveil après 1 ms dit autre chose (le coût du réveil d'un cœur au repos, que la rotation ne
peut pas éviter). **Règle d'origine, remplacée le 2026-11-19 par celle de `ordonnanceur.md` §3.25
point 5** (gardée ici pour mémoire : elle a été manquée, 0 % des démarrages) : l'étalonnage est gardé si, sur machine calme, il tombe à
± 30 % de la médiane de B1 frame → frame après 50 µs dans 90 % des démarrages et dure moins
de 20 ms ; sinon le design passe à 400 allers et retours ; si cela ne suffit pas, le design
le dit par amendement, avec l'écart mesuré à 50 µs et à 1 ms. Le banc publie aussi
la part des démarrages où le 10ᵉ centile a remplacé la médiane, et l'écart entre ce centile
et la médiane de B1. **Repli si dans le bruit** : étalonnage gardé.

