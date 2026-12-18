# ordonnanceur — Dépouillement de la mesure (2026-11-18) … À remesurer
Index : [ordonnanceur.md](014-bancs-preparatoires-ordonnanceur.md)

## Dépouillement de la mesure (2026-11-18)

Écrit par l'agent de mesures, sur deux résultats lancés par le mainteneur dans son Terminal. Les
chiffres de cette section sont ceux de ces deux fichiers et d'eux seuls ; **aucun n'est une
valeur de l'architecte ni du banc annoncé**. Chaque chiffre vaut pour la machine de mesure
seulement (DEC-148) : Windows, Linux, Android, iOS et les consoles restent conçus, non mesurés.

### Ce qui a tourné

| | Mesure principale | E2 (mode basse consommation actif) |
|---|---|---|
| Résultat versé | `bench/resultats/P1/prep-ordonnanceur.json` | `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` |
| Commande | `cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --` | `T3DD_PREP_ORDONNANCEUR_PARTS=E2 cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --` |
| Parties | A, A5, B, B4, C, D, E, F | E2 |
| Commit mesuré | `51bdf39d766c43b3efd22ffcb25472ad7f087a15` (arbre détaché) | le même |
| Date | 2026-11-18, de 22:00 à 22:33 (heure locale), dont 31 min de mesure | 2026-11-18, de 22:45 à 22:48, dont 2 min de mesure |
| Machine | MacBook Pro `Mac14,6`, Apple M2 Max, 8 cœurs performance et 4 cœurs efficacité (12 processeurs logiques), 96 Gio, macOS 27.0 (26A428) | la même |
| Compilateur | Rust 1.100.0 (`0ef1bc386`, LLVM 23.1.5), programme mesuré en `release`, `apple-m2`, LTO complet, `panic = "abort"` ; la partie F en profil `dev` | le même |
| Secteur | **secteur** (`AC Power`), batterie à 80 % | **batterie** (`Battery Power`, 78-80 %, en décharge) |
| Mode d'énergie relevé | `pmset` : `powermode 2` ; `NSProcessInfo` : mode basse consommation **inactif** ; pression thermique 0, état « nominal » au début, à la fin et à la construction | `pmset` : `powermode 1` ; mode basse consommation **actif** ; pression thermique 0, « nominal » |
| Intégrité | `integrity_problems` vide, `trial` faux, aucun compilateur ni cargo avant ou après | idem |

Le banc relève donc **aussi le mode de puissance** (`pmset powermode`, 2 = haute puissance, 1 = basse
consommation) à côté du mode basse consommation de `NSProcessInfo` et de la source d'alimentation. La
partie A de la mesure principale tourne en mode haute puissance, comme la demande le prévoit.

**Machine au repos (DEC-103) : non.** Le champ `machine_at_rest` du banc dit « vrai », mais sa limite
est 400 % d'un cœur (un tiers de la machine, 1 200 % en tout) et il ne la lit qu'au départ et à la fin.
D'autres sessions du mainteneur travaillaient pendant la mesure. Charge des autres programmes au
départ de chaque partie : A 314 %, A5 154 %, B 345 %, B4 148 %, C 172 %, D 125 %, E 427 %, F 417 % ;
charge moyenne (1 min) de 4,3 au départ à 16,0 à la fin ; processus les plus gourmands : `node`
(jusqu'à 298 %), la machine virtuelle du système (jusqu'à 50 %), Chrome, Warp, un `git`. Pour E2 :
157 % au départ, 347 % à la fin, une machine virtuelle à 172 % à la fin. **Tout chiffre ci-dessous est
donc pris sous charge étrangère** ; la partie A en dépend le plus (la demande le dit : elle mesure le
placement *sous cette charge*), et elle se relance sur une machine calme au rapport de P1.

**Changement de commit pendant la mesure (DEC-124) : rien de mis de côté.** Des documents ont été
commités sur `develop` dans le dépôt principal pendant la mesure ; l'arbre mesuré est un arbre
détaché à part. Le banc a enregistré, dans les deux résultats : `commit` = `51bdf39d…` (relu à la fin :
le contrôle « le commit a changé pendant la mesure » n'a rien levé), `tree_changes` = `{ start: [], end: [] }`
(arbre propre au départ et à la fin), `integrity_problems` = `[]`, `publication_note` absent. Aucune
note de publication n'est donc nécessaire. Le résultat n'est pas « mis de côté ».

**Première tentative de E2 (22:42)** : refusée par le banc, comme prévu, parce que le mode basse
consommation n'était pas actif au lancement. Elle a laissé un dossier d'échec (`failed.json`), effacé
et non publié (DEC-131). Les chemins de E2 sont masqués : `E2_MAIN_RESULT` pointait vers le dossier
temporaire de la session, il est écrit `<temp>/mesures/resultats/prep-ordonnanceur.json` dans le résultat
versé ; le résultat principal est `bench/resultats/P1/prep-ordonnanceur.json`.

**Ce que ce lancement ne contenait pas (non mesuré).** Le banc au commit `51bdf39` ne porte ni
`forte`, ni `bevy_tasks`, ni les charges C4 et C5 (aucun des deux paquets dans ses `Cargo.toml`, la
liste `D_CANDIDATES` du résultat est `sequential, rayon-core, rayon-core-scope, chili`, aucun réglage
C4/C5). La « seconde passe » de cette page (D élargie, file à blocs contre Chase et Lev) est donc
**non mesurée** : voir la fin de cette section.

**Lecture « DEC-130 »** : le banc la publie à côté de la règle écrite pour Q-S1, Q-S4 et Q-S5 (champ
`dec_130`) ; pour **Q-S2 il ne la publie pas** (sa règle écrite porte un seuil de 3 %, que DEC-130
retire) : je l'ai appliquée moi-même sur les chiffres qu'il publie, et je le dis à l'endroit voulu.
Les budgets absolus ne changent pas. Règle de bruit : un écart ne compte que s'il dépasse deux fois
le plus grand écart interquartile des deux séries (DEC-103).

### Verdicts

| Question | Réponse en une ligne |
|----------|----------------------|
| Q-S1 classe de frame | interactive reste le défaut (DEC-108) ; le tourniquet 47 remplit la condition : chiffre publié |
| Q-S2 classe de service | **DEC-130 : arrière-plan** (la règle écrite, avec son seuil de 3 %, disait utilitaire) ; l'utilitaire n'oriente pas le service sur les cœurs efficacité : risque |
| Q-S3 réveil et rotation | `park`/`unpark` **manque** le budget de 5 µs au p99 ; plafond 1/256 gardé ; rotation du service : 0 |
| Q-S4 politique de réveil | dans le bruit : repli, **en chaîne** |
| Q-S5 files | file locale et file globale à nous confirmées ; budget de 20 µs de la file bornée **manqué** à 12 producteurs |
| Q-S6 barre de vitesse | publiée ; `rayon-core` (`join`) fixe presque toute la barre, `chili` celle des petites tâches |
| Q-S7 cadence de relecture | **2 000 ms**, relecture complète (2,96 µs au p99) |
| Q-S8 poids | publié ; (c) ajoute 0,18 s au build à froid, dans le bruit, sous les 3 s |
| Q-S9 étalonnage de la rotation | dans le bruit : gardé ; mais il mesure 1,2 µs là où B1 dit 7,5 µs : à amender |
| Q-S10 processus bridé | la classe relue ne suffit pas : détection du bridage à ajouter |
| E2 | le mode basse consommation ne change pas le nombre de cœurs ; il ralentit les cœurs performance de 16,5 % |

### Partie A — placement des threads par classe

**Étalonnage.** Les deux premières méthodes (un thread seul, chaîne puis noyau de débit) ne séparent
pas les cœurs : rapports 0,9998 et 0,980 (seuil 1,5). Un thread seul en arrière-plan tourne donc
aussi vite qu'un thread interactif : confirmation de l'hypothèse de l'essai à blanc (le système ne
met un thread sur un cœur lent que si la machine est occupée). La troisième (saturée, noyau de débit,
12 threads) sépare à 4,03 : référence « performance » 503,2 M itérations par seconde, « efficacité »
124,9 M. Les parts ci-dessous sont lues avec elle. `pose_failures` = 0 partout ; chaque classe posée
est relue égale au début et à la fin, sauf le tourniquet 47, relu « défaut » (il sort le thread des
classes, comme la demande le dit).

**Part sur cœur performance et vitesse p10 par thread, N = 8** (une série de 10 s par mode, les modes
tirés dans un ordre au hasard, sous une charge étrangère qui varie d'une série à l'autre) :

| Mode | part perf. | p10 par thread (M it/s) | migrations apparentes |
|------|-----------:|-----------------------:|----------------------:|
| aucune classe | 0,839 | 125 | 11 921 |
| interactive (0) | 0,906 | 342 | 15 510 |
| interactive (−4) | 0,859 | 125 | 8 600 |
| initiée par l'utilisateur | 0,953 | 490 | 5 533 |
| défaut | 0,772 | 123 | 9 596 |
| utilitaire | 0,602 | 122 | 50 683 |
| arrière-plan | 0,237 | 13 | 91 |
| tourniquet 47 | 0,993 | 499 | 366 |

À N = 1, tous les modes tiennent plus de 99 % de tranches sur cœur performance (l'arrière-plan aussi :
99,4 %) ; à N = 4, plus de 92 % sauf l'arrière-plan (26 %, donc 74 % sur cœurs efficacité) ; à N = 12
et 16, entre 52 % et 81 %
(les 4 cœurs efficacité sont occupés par force : 8 cœurs performance sur 12). Le classement des
classes entre elles (par exemple « initiée par l'utilisateur » devant « interactive (0) » à N = 8)
**n'est pas lu** : les séries se suivent sous une charge étrangère qui change, et aucune règle ne le lit.

**Q-S1.** Règle écrite : tourniquet 47 seulement s'il tient au moins autant de tranches sur cœur
performance à 8 threads et un p10 meilleur d'au moins 10 % au-delà du bruit ; même alors la classe du
système reste le défaut (DEC-108).
- Réponse du banc : part 0,993 contre 0,906 ; p10 par thread 499,4 M contre 342,2 M (+45,9 %) ; écart
  157,2 M, bruit (deux fois le plus grand écart interquartile : 39,1 M) ; hors du bruit.
- Verdict DEC-130 (publié par le banc, `dec_130.round_robin_meets_the_condition` = vrai) : le
  tourniquet remplit la condition, quel que soit le gain. **`task.frame_class` reste interactive (0)**
  (DEC-108) ; le chiffre va au rapport de P1 et le manuel dit ce que `fixed_realtime` fait gagner
  (p10, part) et perdre (le thread sort des classes du système, il est relu « défaut »).
- Ouvert : sous charge étrangère, le tourniquet l'emporte en partie parce qu'il passe devant les autres
  programmes ; à N = 4 et N = 1 les deux sont à égalité (p10 497 M contre 494 M ; 479 M contre 477 M). À
  remesurer sur machine calme. E2 donne le même profil (voir plus bas).

**Q-S2.** Règle du design : utilitaire si, dans le mélange (8 threads de frame + 4 de service), la
vitesse des threads de frame ne baisse pas au-delà du bruit à côté des 4 de service ; sinon
arrière-plan, si ses threads avancent (au moins une tranche par seconde).
- Réponse du banc : les 8 threads de frame, médiane de leurs médianes, 502,52 M it/s seuls et
  502,10 M avec 4 threads utilitaires : −0,083 %. Écart 417 562 it/s, bruit 5 020 : **hors du bruit**.
  Avec 4 threads d'arrière-plan : 503,04 M des deux côtés, écart nul ; les threads d'arrière-plan
  avancent (au moins 2 564 tranches par seconde, seuil 1). Hors médiane : part des tranches de frame
  sur cœur performance 0,834 avec l'utilitaire (0,939 seuls) contre 0,904 avec l'arrière-plan (0,927
  seuls) ; p10 par thread de frame 125 M avec l'utilitaire (496 M seuls) contre 406 M avec
  l'arrière-plan (493 M seuls). Les 4 threads utilitaires prennent donc des cœurs performance à la
  frame une partie du temps ; ceux d'arrière-plan n'en prennent pas (part du service sur cœur
  performance : 0,264 contre 0,000).
- Le banc publie « utilitaire » parce que sa règle écrite garde un seuil de 3 % ; DEC-130 le retire.
- **Verdict DEC-130 : arrière-plan.** La vitesse des threads de frame baisse au-delà du bruit à côté
  du service utilitaire, et les threads d'arrière-plan avancent. Réserve à dire : l'écart de −0,083 %
  vaut quatre pas de l'horloge (une tranche de 200 µs se lit à 41,7 ns près, soit 0,02 % par pas) et le
  bruit mesuré est presque nul parce que les médianes sont quantifiées ; l'architecte confirme la
  lecture, appuyée par le p10 et la part de tranches, qui vont dans le même sens et sont bien plus
  grands.
- **Lecture de l'architecte (2026-11-19)** : confirmée. Écart 417 562 it/s, bruit 2 × 2 510 = 5 020,
  le cas d'horloge de `bench/shared/src/noise.rs` ne s'applique pas (un écart interquartile n'est pas
  nul) : hors du bruit, la règle donne `idle`. Le design (`ordonnanceur.md` §3.25 point 1, §13
  question 7) le porte au mainteneur, en recommandant d'appliquer la règle ; garder `economy` serait
  un écart à DEC-130. La question se tranche sur la remesure au calme (tranches de 2 000 µs pour A,
  1 000 µs pour Aservice).
- Ce que la classe dit au système : à N = 4, **7,3 %** seulement des tranches utilitaires tombent sur
  les cœurs efficacité (seuil 90 %) : l'utilitaire **n'oriente pas** le service sur cette machine ;
  le design l'écrit comme un risque. L'arrière-plan, lui, tient 100 % du service sur les cœurs
  efficacité dans le mélange (74 % à N = 4 seul).
- Ouvert : l'arrière-plan à N = 12 et 16 tient la vitesse p50 des threads à 90 M et 67 M it/s, avec
  1 244 tranches par seconde au pire : il avance, mais lentement ; le design doit dire que le service
  en arrière-plan est lent par construction. À remesurer calme.

**Q-S10 / A5.** Le processus du banc lancé sous `taskpolicy -c utility` (puis `-b`), mélange 8 + 4,
une série chacune.

| Plafond | classe relue des workers (début, fin) | part perf. de frame | p10 de frame (M it/s) | classe du thread principal |
|---------|---------------------------------------|--------------------:|----------------------:|----------------------------|
| `taskpolicy -c utility` | interactive, interactive | 0,318 | 112,5 (cœurs efficacité : ~125) | utility |
| `taskpolicy -b` | interactive, interactive | 0,000 | 8,3 (**15 fois** sous la référence efficacité) | interactive |

- Règle : si les threads relisent « interactive » alors que leur vitesse tombe à celle des cœurs
  efficacité, le design ajoute la détection du bridage. **C'est le cas des deux bridages** : la classe
  relue ne suffit pas.
- Observation utile : sous `-c utility`, la classe du thread principal du processus se lit « utility »
  (indice de bridage) ; sous `-b` elle se lit « interactive » : aucun indice par la classe. Une
  détection par la vitesse (sonde) est donc nécessaire dans le second cas.
- Ouvert : une série par plafond ; sous charge étrangère.

### Partie B — réveil, rotation, étalonnage

Tous les cas de la demande ont tourné (3 primitives × 3 paires × 4 durées de sommeil) avec 0 allocation
par réveil. Le p99,9 d'un cas de moins de 10 000 réveils est indicatif ; les cas à 200 ms le sont aussi.

**Q-S3, primitive de sommeil.** Règle : `park`/`unpark` si le p99 côté réveilleur ≤ 5 µs, sans
allocation, le pire des trois paires à 50 µs, 1 ms et 16 ms.
- Réponse : p99 de l'appel de réveil entre **6,96 µs** (frame → service, 50 µs) et **83,8 µs**
  (service → frame, 50 µs) ; aucun des neuf cas lus ne tient 5 µs (p50 de 0,46 à 4,5 µs). Allocations :
  0. À titre de comparaison, `Parker` : p99 de 6,8 à 402 µs (écartée de toute façon, verrou) ; attente
  active : p99 de 0,13 à 3,5 µs, à CPU plein.
- **Verdict : manqué.** Le design le dit ; la question devient un dossier de crate-frontière (DEC-083),
  rien n'est décidé ici. Réserve : ce p99 vient d'une machine chargée (345 % au départ de B) ; avant
  d'ouvrir un dossier d'`unsafe`, remesurer B sur machine calme.

**Q-S3, plafond de rotation.** Le plafond (1/256 de la période d'image à 120 images par seconde)
vaut 32,55 µs ; le p99 d'un réveil après 1 ms de sommeil (frame → frame) est de 29,38 µs. **Il est
au-dessus : 1/256 reste.** La marge est de 3,2 µs. Réserve : à 50 µs de sommeil (le cas que la rotation
arbitre, B4), le p99 est de 660 µs, très au-dessus du plafond ; la règle lit 1 ms.

**Q-S3, rotation du service.** Latence de réveil p50 du service au pire de 13,1 µs, bien sous 1 ms :
**0** (le service ne tourne pas à vide).

**Q-S4, politique de réveil.** Sept dormeurs, 5 000 tours : temps jusqu'à ce que les 7 tournent, p50
16,29 µs d'un coup (écart interquartile 7,93 µs), 20,50 µs en chaîne (5,67 µs) ; rapport 1,26 ; écart
4,2 µs contre un bruit de 15,9 µs.
- Verdict DEC-130 (publié par le banc) : **dans le bruit : repli, en chaîne.** La règle écrite
  (seuil de 20 %) aurait donné « d'un coup » ; DEC-130 le lit autrement.
- Autres tailles (p50) : 1 dormeur 8,1 µs d'un coup, 7,8 en chaîne ; 4 dormeurs 14,1 et 13,9. Coût côté
  réveilleur à 7 dormeurs : 9,7 µs d'un coup, 1,0 µs en chaîne.

**Q-S9 / B4, étalonnage au démarrage.** 30 démarrages par cas, 200 puis 400 allers et retours.
- Machine « calme » du banc (sa limite : moins de 400 %) : valeur étalonnée 1,17 µs (200 allers et
  retours ; écart interquartile 42 ns), 1,13 µs (400) ; durée 0,60 ms (p50, max 1,7 ms), 1,09 ms ; 100 %
  des démarrages sous 20 ms ; le repli au 10ᵉ centile n'est jamais pris. Machine chargée : 2,88 µs ;
  durée p50 1,4 ms (max 33 ms), 96,7 % des démarrages sous 20 ms à 200 allers et retours, 100 % à 400.
- Référence B1 frame → frame : 7,50 µs après 50 µs de sommeil, 8,25 µs après 1 ms. L'étalonnage tombe
  **6,3 µs sous B1** (−84 %) ; **0 %** des démarrages à ± 30 % de B1.
- Règle appliquée : l'écart (6,3 µs) ne dépasse pas deux fois l'écart interquartile de B1 (3,29 µs,
  soit 6,58 µs) : **dans le bruit, repli : gardé** (durée sous 20 ms dans 100 % des démarrages calmes).
  Le banc publie à côté, sans verdict, la lecture sans la règle du bruit : elle donnerait « manqué »
  (0 % à ± 30 %).
- Ouvert, et à dire : le verdict « gardé » tient à la largeur de l'écart interquartile de B1, qui vient
  de la charge de la machine ; l'écart de 6,3 µs est à 0,3 µs de la limite du bruit. Passer à
  400 allers et retours ne change rien (1,13 µs). Ce que l'étalonnage mesure (un aller-retour à
  chaud) n'est pas le réveil d'un thread qui vient de s'endormir (7,5 µs) : amendement à examiner.
  À remesurer sur machine calme.

### Partie C — files

**Q-S5.** Règle : le design garde sa file fixe et sa file globale bornée si la file qui grandit alloue
en régime établi (au moins une allocation sur les frames gardées) à n = 200 ou 1 000, et si
l'`Injector` alloue pour tout nombre de producteurs.
- C1 (`crossbeam-deque`, 7 voleurs, 10 000 frames) : **n = 200 : 6,0 allocations par frame** (9 939
  frames sur 10 000 en ont) ; **n = 1 000 : 19,8 par frame** (9 993 frames) ; n = 32 et 64 : 0 (publiés, non lus).
- C2 (`Injector`) : 15,9 (1 producteur), 24,0 (4), 27,7 (12) allocations par 1 000 éléments ; le premier
  chiffre est 1 000 ÷ 63 (un bloc tous les 63 éléments, comme lu dans la source).
- **Verdict : confirmé, le design garde sa file fixe et sa file globale bornée** (DEC-130 ne change pas
  cette partie : c'est un compte).
- Références pour le banc annoncé (médianes de C1, horloge retirée, par élément et par vol réussi, et
  écart interquartile de C1 ; DEC-130, sans marge : la file du moteur ne doit pas être plus lente
  que C1 au-delà du bruit) :

| n | poussée (ns) | retrait (ns) | poussée + retrait (ns, écart interq.) | vol réussi (ns, écart interq.) | vol à vide (ns, horloge comprise) |
|--:|-----:|-----:|-------:|-------:|-----:|
| 32 | 133,0 | 255,9 | 388,9 (47,0) | 344,8 (20,7) | 63,6 |
| 64 | 150,5 | 281,4 | 431,9 (255,2) | 367,6 (115,9) | 78,5 |
| 200 | 131,2 | 191,8 | 323,0 (53,8) | 331,7 (24,8) | 56,9 |
| 1 000 | 142,4 | 253,3 | 395,7 (86,1) | 352,5 (38,5) | 62,5 |

  Le banc publie aussi les seuils de la règle écrite (110 % de ces médianes) : 427,8 / 379,3 ns à
  n = 32, 475,0 / 404,3 à 64, 355,3 / 364,9 à 200, 435,3 / 387,8 à 1 000 (poussée + retrait / vol).
  C2 et C3 par opération (médiane, horloge retirée) : C2 retrait 283-341 ns, poussée 12-290 ns selon
  les producteurs ; C3 retrait 364-1 474 ns, poussée 170-645 ns.
- **C3 (`ArrayQueue`, 12 producteurs, 8 consommateurs)** : p99,9 de la poussée **278,5 µs**, du retrait
  143,4 µs (max de l'opération 4,2 ms) ; à 4 producteurs 44 et 80 µs ; même à 1 producteur le retrait
  est à 53 µs au p99,9. Budget : 20 µs. **Manqué** : le design ajoute une file globale par famille de
  workers et réduit le nombre de producteurs par file (règle écrite). Réserve forte : 12 producteurs
  et 8 consommateurs font 20 threads sur 12 processeurs, sous charge étrangère ; ces queues de
  distribution viennent peut-être de la préemption, pas de la file. À remesurer calme avant de
  rien changer.

### Partie D — bibliothèques de tâches (barre de vitesse)

Toutes les candidates ont un pool dans la classe interactive (relue avant et après) : aucune n'est
écartée de la barre. Temps de frame (p50 ; p99) en µs ; « seq. » = le témoin séquentiel ; les allocations
par frame sont celles de `stats_alloc` en régime établi. Le p50 de la meilleure candidate est la barre.

| Charge, threads | `rayon-core` (join) | `chili` | seq. | barre p50 / p99 |
|-----------------|--------------------|---------|------|-----------------|
| D1, 1 | 1 480 ; 1 668 | 1 489 ; 1 612 | 1 476 | 1 480 (rayon) / 1 612 (chili) |
| D1, 4 | 376 ; 399 | 1 472 ; 14 638 | | 376 / 399 (rayon) |
| D1, 8 | 231 ; 347 | 479 ; 753 | | 231 / 347 (rayon) |
| D1, 12 | 314 ; 889 | 512 ; 635 | | 314 (rayon) / 635 (chili) |
| D2, 8 | 673 ; 1 111 | 1 218 ; 1 870 | 4 435 | 673 / 1 111 (rayon) |
| D2, 12 | 764 ; 1 164 | 1 215 ; 1 526 | | 764 / 1 164 (rayon) |
| D3, 8 | 8,6 ; 47,3 | 0,8 ; 1,0 | 0,1 | 0,75 / 1,0 (chili) |
| D3, 12 | 15,2 ; 38,0 | 0,8 ; 1,8 | | 0,83 / 1,8 (chili) |
| D4, 8 | 823 ; 4 344 | 1 306 ; 2 304 | 4 549 | 823 (rayon) / 2 304 (chili) |
| D4, 12 | 871 ; 2 416 | 1 297 ; 2 985 | | 871 / 2 416 (rayon) |

La barre complète (1, 2, 4, 8 et 12 threads, D1 à D4, p50 et p99) est dans `Q-S6_speed_bar.bars` du
résultat. `rayon-core` avec `scope` (D3 seulement) : 5,6 à 40,8 µs et **200 allocations par frame**.
- Efficacité à 8 threads (accélération ÷ 8) : `rayon-core` D1 **79,8 %**, D2 **82,4 %**, D4 69,1 %,
  D3 0,12 % ; `chili` D1 38,5 %, D2 45,5 %, D4 43,6 %, D3 1,4 %.
- Allocations par frame : `rayon-core` (`join`) **0** sur D1 à D4 ; `chili` de 4,3 (D1, 1 thread) à 75,7
  (D2, 12 threads) sur D1, D2, D4, et 0,006 à 0,009 sur D3 ; `rayon-core` `scope` 200.
- D4 : temps jusqu'à ce que 8 threads travaillent, p50 : `rayon-core` 64 µs (8 threads) et 86 µs
  (12) ; `chili` 352 et 338 µs. `rayon-core` n'y arrive pas dans 36 frames sur 1 000 à 8 threads
  (p99 de la frame : 4,3 ms).
- `chili` à 4 threads sur D1 : 1 472 µs au p50, aussi lent que le témoin séquentiel, p99 14,6 ms : à
  surveiller (le fil de battement sous charge étrangère ?).
- **Verdict** : publié, comme la demande le dit. La barre du banc annoncé est le meilleur des
  candidates comparables, par charge et par centile, avec **zéro allocation par frame** (que
  `rayon-core` `join` atteint, `scope` et `chili` non). Repli dans le bruit : aucun changement de
  choix. Le choix « bibliothèque de tâches ou notre boucle » reste au mainteneur (DEC-102), sur le
  banc annoncé.
- Ouvert : toutes ces vitesses sont prises sous charge étrangère ; à N = 12 les 12 processeurs sont
  partagés avec d'autres programmes ; à remesurer calme (D1, D2 à 12 threads, p99 en particulier).

### Partie E — relecture de la topologie, E2

**Q-S7.** Coût (µs, p50 ; p99), allocations par lecture :

| Lecture | p50 | p99 | allocations |
|---------|----:|----:|------------:|
| relecture complète (clés des deux niveaux, état thermique, mode basse consommation) | 2,67 | **2,96** | 10 |
| `hw.perflevel0.logicalcpu` seule | 1,29 | 1,58 | 5 |
| `activeProcessorCount` | 0,34 | 0,37 | 0 |
| `available_parallelism` | 0,29 | 0,33 | 0 |
| relecture de la classe d'un thread | 0,035 | 0,036 | 0 |
| état thermique ; mode basse consommation | 0,034 ; 0,033 | 0,035 | 0 |
| `gdt_cpus::CpuInfo::detect()` (au démarrage seulement) | 43,9 | 50,4 | 105 |
| toutes les clés `hw.perflevel*` par `sysctl` (au démarrage) | 33,1 | 36,5 | 132 |

- Règle : 2 000 ms si la relecture complète coûte au plus 50 µs au p99. **Verdict : 2 000 ms**, la
  relecture complète (2,96 µs, soit 6 % du budget). Allocations : jamais sur le chemin d'une frame
  (tâche de service).
- Ouvert : la machine était chargée (427 % au départ de E) ; le coût est tellement sous le budget que la
  réserve n'y change rien. `CpuInfo::detect()` frôle 50 µs : sans conséquence, il ne s'exécute qu'au démarrage.

**E2 (mode basse consommation actif).** Le banc a refusé le lancement tant que le mode n'était pas
actif ; mode relu actif au départ, à la construction et à la fin.
- **Nombre de cœurs disponibles : inchangé.** `activeProcessorCount` 12 dans les deux modes ;
  `hw.perflevel0.logicalcpu` 8 et `logicalcpu_max` 8, `hw.perflevel1.logicalcpu` 4 ; `gdt-cpus` : 8
  cœurs performance, 4 efficacité. **Le design l'écrit** : le mode basse consommation ne change pas
  le nombre de cœurs ; la relecture garde l'état thermique pour le journal (règle de E).
- **Vitesse : changée.** Référence « performance » de la partie A : **420,2 M it/s** en mode basse
  consommation contre 503,2 M dans la mesure principale (**−16,5 %**) ; référence « efficacité » :
  125,2 M contre 124,9 M (inchangée). Le nombre de cœurs ne le dit pas : seule la lecture du mode
  basse consommation (ou un étalonnage) le voit.
- **Réserve de lecture : E2 a tourné sur batterie** (la mesure principale, sur secteur). Le mode
  basse consommation et la batterie sont deux changements à la fois : les −16,5 % ne se rapportent pas
  au seul mode. À remesurer secteur branché, mode actif.
- **Répartition de la partie A à N = 8** (E2, avec ses propres références ; la charge étrangère
  n'est pas celle de la mesure principale : 157 % puis 347 %) : part sur cœur performance, p10 par
  thread (M it/s) : interactive 0,871 ; 125 | tourniquet 47 0,996 ; 417 | aucune classe 0,968 ; 415 |
  utilisateur 0,977 ; 415 | défaut 0,958 ; 414 | utilitaire 0,918 ; 286 | arrière-plan 0,246 ; 11. Le
  profil des classes **ne change pas** : le tourniquet tient les cœurs performance, l'arrière-plan
  reste sur les cœurs efficacité (75 %), l'interactive a une queue de tranches sur cœurs efficacité.
  Le détail des parts entre les deux mesures ne se compare pas (charges différentes, source
  d'alimentation différente) ; la ligne « interactive » (0,871 contre 0,906) et le p10 de 125 M
  (contre 342 M) vont dans le même sens que la mesure principale, sans qu'on puisse en tirer plus.

### Partie F — poids des dépendances (dev, 5 constructions à froid par variante)

| Variante | build à froid (s, p50 ; écart interq.) | incrémental (s, p50) | build release (s) | exécutable release |
|----------|---------------------------------------:|---------------------:|------------------:|-------------------:|
| (a) `sysctl` | 5,68 ; 0,39 | 0,136 | 4,45 | 302 704 o |
| (b) + `gdt-cpus` | 5,64 ; 0,34 | 0,138 | 4,35 | 336 176 o (+33 472) |
| (c) + `objc2-foundation` | 5,86 ; 0,11 | 0,191 | 4,64 | 353 488 o (+50 784, +16,8 %) |

- Règle : publiée ; (c) ajouterait plus de 3 s au build à froid du moteur → signalé au rapport de P1.
  **(c) contre (a) : +0,18 s** (dans le bruit : 2 × 0,39 = 0,78 s), très sous 3 s ; (b) est même 0,04 s
  sous (a). **Rien à signaler.** Le build incrémental coûte 0,05 s de plus avec `objc2-foundation` (0,191 s contre 0,136 s).
- Ouvert : la machine était chargée (417 % au départ) ; la release est une seule construction (pas de
  dispersion).

### Seconde passe de la demande : non mesurée

**`forte`, `bevy_tasks`, file à blocs, `st3`, charges C4 et C5 : non mesurés.** Le banc du commit
`51bdf39` ne les contient pas (voir « Ce qui a tourné »). Le seuil de T-NON-11 (« ne pas changer Chase et
Lev ») n'est donc ni confirmé ni infirmé ; la barre de la partie D n'est celle que de `rayon-core` et
`chili`. Pour les mesurer : un lot du banc (écriture par un agent de mesures sur `opus`, relecture complète
DEC-078), puis un lancement. Les questions ouvertes 1 et 2 de la seconde passe (file à blocs publiée,
version de `forte`) attendent ce lot.

### Amendements que ces mesures imposent à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`

(Proposés, pas appliqués. Chaque amendement attend la confirmation de l'architecte, et les remesures
sur machine calme sont listées plus bas.)

| # | Section visée | Valeur ou choix | Chiffre |
|--:|---------------|-----------------|---------|
| 1 | §9 `task.service_class` (règle dérivée), §12 ligne A | par défaut, sur une machine à niveaux plus lents : arrière-plan (`idle`), non plus `economy` ; lecture confirmée par l'architecte le 2026-11-19, portée au mainteneur (question 7 du design), tranchée sur la remesure au calme | Q-S2 : écart 0,083 % hors du bruit (417 562 it/s contre 5 020) ; p10 125 M avec l'utilitaire, 406 M avec l'arrière-plan ; arrière-plan avance (2 564 tranches/s) |
| 2 | §13, risque « la classe n'oriente pas le service » | écrire le risque pour l'utilitaire ; l'arrière-plan oriente | 7,3 % sur cœurs efficacité à N = 4 (seuil 90 %) ; 100 % en arrière-plan dans le mélange |
| 3 | §3.3 / §9 `task.frame_class` | inchangé (interactive) ; manuel : ce que gagne `fixed_realtime` | p10 499 M contre 342 M, part 0,993 contre 0,906, à N = 8 |
| 4 | §3.3, processus bridé | ajouter la détection du bridage aux faits lus ; la classe relue ne suffit pas ; l'indice du thread principal n'existe que sous `-c utility` | A5 : workers relus « interactive » à 0,318 (p10 112 M) et 0,000 (p10 8,3 M) |
| 5 | §3.9 primitive de sommeil | écrire que `park`/`unpark` manque 5 µs au p99 sur la machine de mesure ; dossier DEC-083 ou remesure calme d'abord | 6,96 à 83,8 µs ; 0 allocation |
| 6 | §3.9 / §9 plafond de rotation | `1/256` gardé ; noter la marge de 3,2 µs et le p99 de 660 µs à 50 µs | 32,55 µs contre 29,38 µs |
| 7 | §9 `task.spin_before_sleep_ratio.service` | 0 | latence p50 du service au pire 13,1 µs |
| 8 | §9 `task.wake_policy` | défaut en chaîne (repli, dans le bruit) | 20,5 µs contre 16,3 µs, bruit 15,9 µs |
| 9 | §3.9, étalonnage au démarrage (B4) | gardé par le repli du bruit, mais examiner un étalonnage qui mesure un réveil après un court sommeil (aujourd'hui 1,17 µs contre 7,5 µs) | 0 % des démarrages à ± 30 % ; 400 allers et retours : 1,13 µs |
| 10 | §3.6, §10 files | confirmation chiffrée : file fixe et file globale à nous | C1 : 6,0 et 19,8 allocations par frame ; C2 : 15,9 à 27,7 par 1 000 |
| 11 | §10, file globale bornée | la règle « fewer producers par file » est déclenchée mais à confirmer d'abord sur machine calme | C3 : p99,9 278,5 µs à 12 producteurs (budget 20 µs) |
| 12 | §10, tableau des bibliothèques ; §12 « coûts par opération » | barre chiffrée (tableau D ci-dessus ; fichier de résultat pour le détail) ; préciser que l'allocation de `rayon-core` est celle de `scope`, pas de `join` (0 allocation) ; `chili` alloue (4 à 76 par frame) | D : efficacité `rayon-core` 79,8 % (D1) et 82,4 % (D2) à 8 threads |
| 13 | §9 `task.topology.reread_interval_ms` | défaut 2 000 ms | relecture complète 2,96 µs au p99 |
| 14 | §3.3 mode basse consommation | écrire que le nombre de cœurs ne change pas ; la relecture garde l'état thermique ; ajouter que la vitesse des cœurs performance peut changer (−16,5 % relevé, sur batterie) | E2 : 12, 8, 4 des deux côtés ; 420,2 M contre 503,2 M it/s |
| 15 | §12 ligne F | (c) +0,18 s au build à froid : rien à signaler au rapport de P1 | 5,86 s contre 5,68 s ; +50 784 octets |

### À revoir par le mainteneur

- **Le choix entre une bibliothèque de tâches et notre boucle** (DEC-102, critère « rapide ») : les
  chiffres de `rayon-core` et `chili` sont la barre ; le choix attend le banc annoncé, mais
  `rayon-core` `join` n'alloue pas et atteint 80 % d'efficacité à 8 threads, ce qui tranche moins
  net que le texte du design (demande, partie D : « verrous au réveil, allocations, fil caché »). La lecture du design écarte
  déjà `rayon-core` pour ses verrous et pour `scope.spawn` (200 allocations par frame mesurées).
- **L'ouverture d'un dossier d'`unsafe`** pour une primitive de réveil (Q-S3) : ne pas l'ouvrir avant
  la remesure de B sur machine calme.
- **La classe du service** (Q-S2) : le défaut dérivé passe, selon DEC-130, de l'utilitaire à
  l'arrière-plan.

### À remesurer

1. **Machine calme (DEC-103), secteur branché, aucun autre programme** : parties A, A5, B, B4, C, D
   (surtout A, B, C3 et le p99 de D). Les verdicts sensibles : Q-S2, Q-S3 (5 µs), Q-S9, C3 (20 µs).
2. **E2 secteur branché**, mode basse consommation actif : séparer l'effet du mode de celui de la batterie.
3. **Seconde passe** (`forte`, `bevy_tasks`, file à blocs, C4, C5) : le banc n'a pas ces parties.
4. **Rapport entre niveaux de la sonde** (demandé par l'architecte le 2026-11-19, `ordonnanceur.md`
   §3.25 point 3) : le design remplace le défaut fixe `task.throttle.assumed_level_ratio` = 4 par une
   règle dérivée qui mesure le rapport au démarrage, par la méthode saturée, **avec la boucle de la
   sonde**. Le banc, qui lit aujourd'hui ce réglage comme `PROBE_ASSUMED_LEVEL_RATIO` = 4, devra :
   mesurer ce rapport par la méthode saturée avec la boucle de la sonde, sur
   `task.throttle.level_calibration_ms` (20 ms par défaut), après l'étalonnage de la rotation et jamais
   avec lui, et s'en servir pour le facteur ; **retirer `PROBE_ASSUMED_LEVEL_RATIO` sans le remplacer** :
   le design n'a plus de repli numérique (décision de l'agent qui conduit, 2026-11-19 ; DEC-142,
   DEC-105 point 1, DEC-148 point 2) ; quand la coupure ne sépare pas, le banc publie la sonde
   **« bloquée »** (raison `level_ratio_unmeasured`), sans verdict de bridage ; publier le rapport
   mesuré, sa durée et sa dispersion sur plusieurs démarrages, comparée par la règle commune à un
   étalonnage saturé de 10 s ; rejouer A5 et le taux de fausses alertes avec ce facteur.
   **Ouvert** : sous `-b` posé après le départ, la sonde n'a rien signalé à l'essai chargé (note du
   banc) ; la mesure au calme de cette nuit dit si c'est la charge ou la méthode.
