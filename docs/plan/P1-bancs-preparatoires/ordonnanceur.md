# Demande de bancs préparatoires — design `docs/design/ordonnanceur.md` (P1)

Demandeur : architecte de `ordonnanceur.md`, 2026-11-17 ; révisée le même jour pour la
seconde passe du design (DEC-105 : le moteur ne suppose jamais la machine ; les nombres de
workers sont une règle, rejouée quand le matériel disponible change), puis après la
relecture de conformité du design (rotation plafonnée par une fraction de la période
d'image, cas du processus bridé, plus de nombre de workers de service décidé ici) ; amendée
encore le 2026-11-17 sur les écarts signalés par l'auteur du banc (étalonnage de A, nombre
de réveils de B, référence de B4, règle de C, un JSON par commande). Statut du design :
SOUMIS. Chaque règle de décision ci-dessous est reprise en une phrase dans le
design (§12, tableau « Bancs préparatoires demandés »).
Règle : `docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la porte ». Ce banc ne
porte que sur des **bibliothèques tierces** et des **appels de la plateforme passés par
elles** : il ne contient aucune logique du moteur (ni graphe de frame, ni file de
travail écrite par nous, ni boucle de worker à nous) et aucun `unsafe` écrit dans le
banc. Ce qui demande le code de l'ordonnanceur (sa file fixe, son graphe, son sommeil)
est mesuré plus tard par le banc annoncé `bench/ordonnanceur`, dans le même harnais que
la partie D ci-dessous, pour que les chiffres se comparent.

Un seul banc : `bench/prep-ordonnanceur/`, projet Cargo autonome hors du workspace,
découpé en parties lancées chacune par sa commande. Il passe la relecture complète et la
conformité avant toute mesure, comme les autres bancs préparatoires de P1.

## Contraintes communes

- Machine de référence (M2 Max, macOS 27.0), secteur, mode haute performance. **DEC-103** :
  la mesure part dès que le banc est prêt, même si d'autres sessions compilent ; aucun
  agent de ce chantier ne compile pendant la mesure ; un seul banc à la fois. Chaque
  résultat porte la charge de la machine avant et après (charge moyenne, les cinq
  processus qui prennent le plus le processeur), l'état thermique (`thermalState` de
  `NSProcessInfo`, lu par `objc2-foundation`), le mode basse consommation, et la fiche dit
  que la machine n'était pas au repos et de combien.
- **Attention propre à ce banc** : le placement des threads par le système dépend de la
  concurrence pour les cœurs. Sous une charge étrangère, la partie A mesure le placement
  *sous cette charge*, pas le comportement à vide. La fiche le dit ; la partie A se
  relance sur une machine calme au rapport de P1 (DEC-103 le permet).
- Profil `release`, `-C target-cpu=apple-m2` (bancs d'exécution) ; profil `dev` pour la
  partie F (compilation). Médiane et dispersion (p50, p90, p99, max, écart
  interquartile) publiées, jamais le meilleur essai. Un résultat JSON par commande, comme les
  autres bancs (amendé le 2026-11-17) : `bench/resultats/P1/prep-ordonnanceur.json` pour la
  mesure principale, `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` pour la
  seconde moitié de la partie E (E2) ; chacun avec machine, commande exacte, commit et
  réglages.
- **Règle de bruit (DEC-103)** : un écart qui ne dépasse pas deux fois le plus grand
  écart interquartile des deux séries comparées s'écrit « dans le bruit », et le design
  applique alors la **règle de repli** écrite pour chaque question, sans trancher sur ce
  chiffre.
- Toolchain 1.99.1, édition 2024, `unsafe_code = "forbid"` dans le banc.

Versions à épingler (relevées sur crates.io le 2026-11-17 ; `cargo deny` 0.21.0 passe avec
le `deny.toml` du dépôt sur la chaîne des dépendances que le design retient : 38 paquets) :

| Paquet | Version | Options | Licence | Rôle dans le banc |
|--------|---------|---------|---------|-------------------|
| `gdt-cpus` | 0.2606.1 | `default-features = false` | MIT OR Apache-2.0 | poser la classe de qualité de service d'un thread (interface sûre) ; lire la topologie |
| `objc2-foundation` | 0.3.2 | `default-features = false`, `std`, `NSThread`, `NSObjCRuntime`, `NSProcessInfo` | MIT | relire la classe d'un thread (`NSThread::currentThread().qualityOfService()`), état thermique, mode basse consommation |
| `objc2` | 0.6.5 | `std` | MIT | pool d'autorelease autour des lectures |
| `sysctl` | 0.7.1 | défaut | MIT | clés `hw.perflevel*`, `hw.nperflevels`, `hw.cachelinesize` |
| `rayon-core` | 1.13.0 | défaut | MIT OR Apache-2.0 | candidate « bibliothèque de tâches » (témoin de vitesse) |
| `chili` | 0.2.1 | défaut | MIT OR Apache-2.0 | candidate « fork-join par battement » (témoin de vitesse) |
| `crossbeam-deque` | 0.8.8 | défaut | MIT OR Apache-2.0 | file de vol de référence (témoin) |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | file globale bornée retenue (`ArrayQueue`) |
| `crossbeam-utils` | 0.8.23 | défaut | MIT OR Apache-2.0 | `Parker` (témoin de réveil) |
| `stats_alloc` | 0.1.10 | défaut | MIT | compter les allocations de tout le processus (aucun `unsafe` écrit dans le banc : vérifié dans le projet d'essai du design) |

L'agent de mesures refait `cargo deny check licenses bans sources` sur le banc complet et
écrit le résultat dans la fiche.

**Fait vérifié par l'architecte, à confirmer par le banc** (projet d'essai hors du dépôt,
2026-11-17) : une classe posée par `gdt_cpus::set_thread_priority` se relit par
`NSThread::currentThread().qualityOfService()` ; une priorité POSIX relue par
`pthread_getschedparam` (crate `thread-priority`) vaut 31 quelle que soit la classe : elle
ne sert pas à vérifier. `NSThread::setQualityOfService` sur un thread déjà lancé reste
sans effet (la relecture rend « défaut »).

Correspondance des niveaux de `gdt-cpus` avec les classes du système (lue dans son
source, version ci-dessus) : `Highest` → interactive pour l'utilisateur, décalage 0 ;
`AboveNormal` → interactive, décalage −4 ; `Normal` → initiée par l'utilisateur ;
`BelowNormal` → défaut ; `Lowest` → utilitaire ; `Background` → arrière-plan ;
`TimeCritical` → politique à tourniquet POSIX de priorité 47, qui sort le thread des
classes pour de bon.

---

## Partie A — Où le système place un thread selon sa classe (priorité 1)

**Question tranchée.** Quelle classe donner aux workers de frame, aux workers de service
et aux travaux de fond pour que (1) le travail de frame tourne sur les cœurs
performance, (2) le travail de service tourne sur les cœurs efficacité sans gêner la
frame ? Et la politique à tourniquet (que l'exposé technique d'Apple « Tune CPU job
scheduling for Apple silicon games » conseille pour des workers de frame) fait-elle mieux
que la classe interactive ? Points 1, 5 et 6 de la liste « À mesurer » de la spec
`core-taches-threads.md` 6.9.

**Méthode sans `unsafe` (le numéro du cœur courant n'a pas d'interface sûre).** On
reconnaît le type de cœur à la vitesse : chaque thread exécute une boucle de calcul
dépendante et calibrée (une chaîne de multiplications-additions flottantes dont chaque
résultat dépend du précédent : sa vitesse suit la fréquence et le cœur, pas la mémoire),
par tranches de 200 µs, et note le nombre d'itérations de chaque tranche.
- Étalonnage, en début de série, par trois méthodes essayées dans cet ordre (amendé le
  2026-11-17 sur l'écart signalé par l'auteur du banc) ; la première qui sépare les deux
  références d'au moins un facteur 1,5 est gardée, et toutes celles essayées sont publiées
  avec leurs vitesses, leur dispersion et la méthode retenue :
  1. un thread seul en classe interactive (référence « performance ») et un thread seul en
     classe arrière-plan (référence « efficacité »), avec la chaîne dépendante ci-dessus ;
  2. les mêmes références avec un **noyau de débit** (des multiplications-additions
     indépendantes tenues en registres, dont la vitesse suit les unités de calcul du cœur,
     pas la seule latence) ;
  3. un étalonnage **saturé** avec ce noyau : autant de threads interactifs que de
     processeurs logiques ; les vitesses des tranches sont coupées en deux groupes (la
     coupure qui laisse le moins de dispersion dans chacun, sur le logarithme de la
     vitesse) ; la médiane du groupe rapide est la référence « performance », celle du
     groupe lent la référence « efficacité » ; la part du groupe lent est publiée.

  Pourquoi : l'hypothèse de départ (« un thread seul en arrière-plan reste sur les cœurs
  efficacité », observations tierces) n'a pas tenu à l'essai à blanc du banc : seul, un tel
  thread a tourné aussi vite qu'un thread interactif (rapport 1,00), et ne s'est séparé
  (rapport de 3,8 à 4,0) que tous cœurs occupés — chiffres indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`). D'où une **hypothèse tirée
  de l'essai à blanc, à confirmer par la partie A** : le système ne placerait un thread sur
  un cœur lent que si la machine est occupée. Aucun de ces chiffres ne fonde une règle ; ils
  ne justifient que l'ordre des trois méthodes. Le noyau et le nombre de threads saturants sont des réglages du banc ;
  réglés sur « chaîne » et 0, ils rendent la première méthode seule. Si aucune ne sépare,
  la partie A s'arrête et le dit (la méthode ne distingue pas les cœurs), et le repli
  s'applique.
- Chaque tranche est classée « performance » ou « efficacité » par la référence la plus
  proche.

**Charges.** N threads identiques, N ∈ {1, 4, 8, 12, 16}, pendant 10 s après 2 s
d'échauffement, pour chaque mode :

| Mode | Comment |
|------|---------|
| aucune classe posée | thread créé par `std::thread`, rien d'autre |
| interactive (0) | `gdt-cpus` `Highest` |
| interactive (−4) | `gdt-cpus` `AboveNormal` |
| initiée par l'utilisateur | `Normal` |
| défaut | `BelowNormal` |
| utilitaire | `Lowest` |
| arrière-plan | `Background` |
| tourniquet POSIX 47 | `TimeCritical` |
| mélange « moteur » | 8 threads interactifs (frame) + 4 utilitaires (service) en même temps, et la même chose avec 8 interactifs + 4 arrière-plan |

**Ce qui se mesure.** Par mode et par N : part des tranches sur cœur performance (par
thread et en tout), itérations par seconde (médiane et p10 par thread), nombre de
migrations apparentes (changement de type entre deux tranches), et pour le mélange
« moteur » : la vitesse des 8 threads de frame avec et sans les 4 threads de service.
Pour chaque thread, la classe relue par `objc2-foundation` au début et à la fin.

**Règle de décision.**
- Classe des workers de frame : la classe interactive (0), sauf si le tourniquet 47 donne
  **à la fois** une part sur cœur performance au moins égale à N = 8 **et** une vitesse
  p10 par thread meilleure d'au moins 10 % hors du bruit ; même alors, la classe du système
  reste le défaut (réponse du mainteneur à la question 2, DEC-108) : le tourniquet reste un
  réglage de `tasks.frame_class`, et son chiffre est publié.
- Classe des workers de service : `utilitaire` si, dans le mélange « moteur », la vitesse
  des 8 threads de frame ne baisse pas de plus de 3 % avec les 4 threads de service à
  côté ; sinon `arrière-plan`, à condition que les threads arrière-plan avancent (au moins
  une tranche par seconde : l'exposé d'Apple prévient qu'ils peuvent ne pas tourner du
  tout pendant longtemps).
- Ce que la classe dit au système : si, en mode `utilitaire` à N = 4, au moins 90 % des
  tranches sont sur cœur efficacité, la classe oriente bien le service sur cette machine ;
  sinon le design l'écrit comme un risque. Le **nombre** de workers de service n'est pas
  décidé ici : c'est une règle sur la topologie (DEC-105, §3.3 du design), que ce banc ne
  change pas.
- Processus bridé (cas A5 ci-dessous) : si les threads relisent toujours « interactive »
  alors que leur vitesse tombe à celle des cœurs efficacité, le design ajoute la détection
  du bridage aux faits qu'il lit ; sinon la relecture de classe suffit à le voir.
- **Repli si dans le bruit ou méthode inopérante** : interactive (0) pour la frame,
  utilitaire pour le service (documentation d'Apple : classe interactive pour le travail
  que l'utilisateur attend, utilitaire pour l'équilibre vitesse et énergie) ; pour le
  processus bridé, la relecture de classe seule.

**A5 — processus bridé (ajout après la relecture de conformité).** La spec 6.9 dit que le
système peut borner un processus entier (plafond de classe d'un processus en arrière-plan),
et qu'une classe ne dépasse pas les limites posées au processus. On relance le mélange
« moteur » (8 interactifs + 4 utilitaires) avec le processus du banc lancé sous un plafond
posé par la commande du système `taskpolicy` (options d'arrière-plan et de classe
utilitaire, une série chacune). On mesure, pour chaque thread : la classe relue au début et
à la fin, la part des tranches sur cœur performance, la vitesse p10. La commande est
publiée dans la fiche.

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
  `tasks.spin_before_sleep_max_fraction`). Ce banc
  dit si l'étalonnage est juste : voir B4 ci-dessous. Pour les workers de service sur une
  machine à cœurs lents : 0 (aucune rotation) sauf si leur latence de réveil dépasse 1 ms
  au p50.
- Politique de réveil (`tasks.wake_policy`) : « en chaîne » si le temps pour que 7
  workers tournent n'est pas plus de 20 % au-dessus de « d'un coup » ; sinon « d'un coup »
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
peut pas éviter). **Règle** : l'étalonnage est gardé si, sur machine calme, il tombe à
± 30 % de la médiane de B1 frame → frame après 50 µs dans 90 % des démarrages et dure moins
de 20 ms ; sinon le design passe à 400 allers et retours ; si cela ne suffit pas, le design
le dit par amendement, avec l'écart mesuré à 50 µs et à 1 ms. Le banc publie aussi
la part des démarrages où le 10ᵉ centile a remplacé la médiane, et l'écart entre ce centile
et la médiane de B1. **Repli si dans le bruit** : étalonnage gardé.

## Partie C — Files de référence (priorité 2)

**Question tranchée.** (1) Confirmer qu'une file de vol qui grandit et rétrécit alloue
en régime établi (lu dans `crossbeam-deque` 0.8.8 : le tampon de la file d'un worker
double quand il est plein et est réduit de moitié quand il tombe au quart, et la file
globale `Injector` alloue un bloc tous les 63 éléments) ; (2) donner les temps de
référence que la file fixe du moteur devra égaler ; (3) mesurer la file globale bornée
retenue sous contention.

**Charges.**
- C1 : `crossbeam_deque::Worker` + `Stealer` : un propriétaire pousse puis dépile
  n ∈ {32, 64, 200, 1 000} éléments `u64` par « frame », 7 voleurs volent pendant ce
  temps ; 10 000 frames après 100 d'échauffement. Allocations par frame (compteur de
  `stats_alloc`), ns par poussée, par retrait, par vol réussi et par vol à vide.
- C2 : `crossbeam_deque::Injector<u64>` : 1, 4 et 12 producteurs, 8 consommateurs ;
  allocations par 1 000 éléments ; ns par opération.
- C3 : `crossbeam_queue::ArrayQueue<u64>` de capacité 1 024 : mêmes charges que C2 ;
  ns par opération, p99 ; nombre d'appels à `yield_now` observés n'est pas lisible
  sans `unsafe` : on mesure à la place la latence p99.9 sous contention à 12 producteurs
  (l'attente de cette file, sous forte contention, finit par céder le processeur d'après
  son source : l'exposé d'Apple déconseille de céder le cœur).

**Règle de décision.**
- Si C1 montre des allocations en régime établi (au moins une sur les 10 000 frames
  gardées) pour n = 200 **ou** n = 1 000, et C2 pour tout nombre de producteurs, le design
  garde sa file fixe à nous et sa file globale bornée (confirmation de §10) ; sinon
  `crossbeam-deque` redevient candidate pour la file locale, départagée par le banc
  annoncé. n = 32 et n = 64 sont publiés sans entrer dans la règle (amendé le 2026-11-17) :
  à l'essai du banc, n = 64 tient dans le tampon initial de la file et alloue tantôt,
  tantôt non (indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`)) ; la question est de savoir si la file alloue **quand elle doit grandir**, ce
  que seules les tailles au-delà de son tampon initial montrent.
- Seuil pour la file fixe du moteur (banc annoncé `bench/ordonnanceur`) : poussée +
  retrait local au plus 10 % au-dessus de C1 ; vol au plus 10 % au-dessus de C1.
- Si C3 a un p99.9 au-dessus de 20 µs à 12 producteurs, le design ajoute une file globale
  par famille de workers (déjà prévue) et réduit le nombre de producteurs qui partagent
  la même file ; **repli** : C3 gardée.

## Partie D — Bibliothèques de tâches : vitesse et allocations (priorité 1)

**Question tranchée.** Critère « rapide » de DEC-102 pour le choix « une bibliothèque de
tâches, ou notre propre boucle de workers ». Le design écarte déjà `rayon-core` et
`chili` sur ce qu'elles savent faire (verrous au réveil, allocations, fil caché ; §10 du
design). Ce banc fournit leurs chiffres comme **barre de vitesse** que l'ordonnanceur du
moteur doit franchir dans le banc annoncé, mesuré dans le même harnais.

**Charges** (identiques pour chaque candidate ; les données sont de simples tableaux de
`f32` découpés en morceaux de 256 éléments, sans ECS) :
- D1 « boucle large » : 1 024 morceaux, un calcul de 16 multiplications-additions par
  élément, découpé en lots ; 1, 2, 4, 8 et 12 threads.
- D2 « graphe de frame » : trois étapes dépendantes (D1, puis deux passes indépendantes
  qui lisent son résultat), répété 1 000 fois comme 1 000 frames.
- D3 « petites tâches » : 200 tâches vides par frame en 8 chaînes de 25.
- D4 « repos entre frames » : D2 avec une pause de 8 ms entre frames (les workers
  s'endorment) : coût du redémarrage de chaque frame.

| Candidate | Forme |
|-----------|-------|
| `rayon-core` 1.13.0 | `ThreadPoolBuilder` avec `spawn_handler` (threads créés par le banc), `join` et `scope` ; nombre de threads réglé |
| `chili` 0.2.1 | `ThreadPool` et `Scope::join` |
| témoin séquentiel | un seul thread, mêmes calculs |

**Ce qui se mesure.** Temps de frame (µs : p50, p99) ; efficacité = accélération ÷
nombre de threads, à 8 threads ; allocations par frame en régime établi ; pour D4, le
temps entre le début de la frame et le moment où 8 threads travaillent.

**Règle de décision.** Les chiffres de D sont publiés et deviennent le seuil du banc
annoncé : l'ordonnanceur du moteur doit faire **au moins aussi bien que la meilleure
candidate** sur D1 à D4 (p50 et p99), avec zéro allocation par frame. S'il ne l'atteint
pas après implémentation, un amendement du design rouvre le choix, chiffres à l'appui.
**Repli si dans le bruit** : aucun changement de choix (le critère « capable » de DEC-102
a déjà tranché).

## Partie E — Topologie, état d'énergie : comment le moteur apprend un changement (priorité 2)

**Ce qui n'est plus en question (DEC-105).** Le moteur **suit** le matériel disponible
quand il change, par défaut, sans redémarrer. Cette partie ne décide que **comment il
l'apprend et à quelle cadence**. Aucune interface sûre ne permet de s'abonner aux
notifications de mode d'énergie et d'état thermique de macOS (recherche du design, §10) :
le design relit par une tâche de service que le conducteur pose à un cycle qui a lieu de
toute façon, au plus une fois par `tasks.topology.reread_interval_ms`, sans aucun réveil de
plus (la relecture ne se fait jamais chez le conducteur).

**Question tranchée.** Le coût et la stabilité de ce que lit `t3dd_topology` ; point 4 de
la spec (mode basse consommation).

**Ce qui se mesure.** Durée de `gdt_cpus::CpuInfo::detect()`, de
`std::thread::available_parallelism()`, de la lecture des clés `hw.perflevel*` par `sysctl`
(dont `hw.perflevelN.logicalcpu` seul : c'est ce que la relecture de la tâche de service lit), de la relecture de classe par `objc2-foundation`, de la
lecture de l'état thermique et du mode basse consommation (µs, p50, p99), et leurs
allocations (elles ne sont jamais sur le chemin d'une frame : le chiffre sert à fixer
l'intervalle de relecture). Puis, **le mainteneur bascule lui-même** le mode basse
consommation dans les réglages du système (il l'a accepté, DEC-108 ; aucun agent ni le banc
ne le fait), entre deux commandes du banc : la mesure principale, mode inactif, puis une
seconde commande (E2), mode actif, chacune refusant de partir si le mode n'est pas dans
l'état attendu (un banc se lance sans interaction, `bench/README.md`). E2 relève : les valeurs de `hw.perflevel0.logicalcpu` et `hw.perflevel0.logicalcpu_max`,
de `activeProcessorCount` et de la partie A à N = 8, mode basse consommation actif.

**Règle de décision.** L'intervalle par défaut de relecture
(`tasks.topology.reread_interval_ms`) est 2 000 ms si la relecture
complète (cœurs disponibles par niveau, état d'énergie) coûte au plus 50 µs au p99 ; sinon
seule la clé `hw.perflevel0.logicalcpu` est relue à cette cadence, et le reste à la
commande ; si même cette clé coûte plus de 50 µs, la relecture passe à 10 000 ms. Le suivi
lui-même n'est jamais coupé : la valeur 0 n'est qu'un choix de l'auteur. Si le mode basse
consommation ne change pas le nombre de cœurs disponibles, le design le dit, et la
relecture garde l'état thermique pour le journal. **Repli** : 2 000 ms.

## Partie F — Poids des dépendances du design (priorité 3)

**Question tranchée.** Ce que coûtent `gdt-cpus` et `objc2-foundation` (options
ci-dessus) en temps de build et en taille d'exécutable, face à `sysctl` seul.

**Ce qui se mesure.** Build à froid et incrémental (profil `dev`, `cargo build --timings`)
d'une crate témoin qui dépend de : (a) `sysctl` seul ; (b) `sysctl` + `gdt-cpus` ;
(c) (b) + `objc2-foundation`. Taille de l'exécutable `release` de chaque témoin.

**Règle de décision.** Publiée seulement ; si (c) ajoute plus de 3 s au build à froid du
moteur, le design le signale au rapport de P1 (P2 tirera `objc2` de toute façon pour
Metal et la fenêtre).

---

## Ce qui se mesure après l'implémentation (banc annoncé `bench/ordonnanceur`), et pourquoi pas ici

Ces mesures demandent le code du moteur ; elles ne sont pas dans ce banc :
la taille des files à 64 et 256 participants (plages coupées à la demande, §3.7 du design :
exactitude par tests, vitesse au banc annoncé) ; le surcoût d'une barrière ; le chargement
découpé en pas sur les workers de frame (« fond », §3.13) ; l'aide des cœurs lents à la
frame ; l'inversion bornée par le budget de lot ; les fils matériels ; et, depuis le tour d'accord
final, le **pas vide** (graphe du pas de `frame.md`, cinq nœuds exclusifs enchaînés sur un
même worker quand les nœuds parallèles qui les séparent ont un plan nul : CPU de tous les
threads par pas contre le seuil de 25 µs, réveils par lot, avec puis sans
`tasks.chain_exclusive`) ; la partie « emprunts » (part du temps d'un système passée sur la
ligne du compteur d'emprunt et de version d'un magasin, à 1, 8 et 64 lots par nœud) ; la
partie « équilibrage » (`tasks.wake_worth_ratio`, `tasks.steal_retries`,
`tasks.max_searching_ratio`, `tasks.batches_per_participant`) ; et, sur une machine Linux
ou Windows à deux niveaux quand le projet en aura une, la partie « affinité »
(`tasks.pin_workers`).

## Conçu, non mesuré (DEC-105, point 4)

Ne se mesure pas sur la machine de référence, et ne se mesurera qu'avec une autre machine :
la lecture des quotas (cgroup) et des masques d'affinité sous Linux ; la capacité des
niveaux sous Linux ; les groupes de processeurs et les objets de travail sous Windows
au-delà de 64 processeurs ; les machines à trois niveaux ; les fils matériels (« cœurs ou
fils ») ; 64 et 128 cœurs. Le design les joue par des topologies injectées (test de sa
règle) ; aucune partie de ce banc ne les remplace.

## Ce qui n'est pas demandé, et pourquoi

| Point de la spec (6.9, « À mesurer ») | Pourquoi pas ici |
|----------------------------------------|------------------|
| 2. effet de l'étiquette d'affinité | aucune bibliothèque à interface sûre ne la pose (recherche du design, §10) ; le design ne s'en sert pas en P1 |
| 3. recommandation du nombre de threads d'un groupe de travail | aucune interface sûre ; utile à l'audio (P6b), qui la demandera |
| 7. stabilité de la numérotation des cœurs du firmware ; 8. numéro de cœur courant | le design ne s'appuie sur aucun numéro de cœur ; aucune interface sûre ne le donne |

## Ce que l'architecte attend en retour

Pour chaque partie : le JSON, la fiche, la règle appliquée et sa conclusion (« tranche
pour X », « dans le bruit : repli Y », « méthode inopérante »). Les questions du design
qui attendent ces réponses : Q-S1 (classe des workers de frame), Q-S2 (classe des workers de
service, et si elle oriente le service sur cette machine), Q-S3 (rotation avant sommeil),
Q-S4 (politique de réveil), Q-S5 (files), Q-S6 (barre de vitesse), Q-S7 (cadence de la
relecture de la topologie), Q-S8 (poids), Q-S9 (étalonnage de la rotation, B4), Q-S10
(processus bridé, A5).

---

## Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2 de l'étude)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/plan/P1-lots.md` §1.8), sur `docs/design/ordonnanceur.md` §3.23, §10 (table « notre boucle de
workers, ou une bibliothèque de tâches ») et §12 (« Tests et mesures de la seconde passe », ligne
« barre de D et files élargies », T-NON-11), et sur l'étude `etude-p1-ordonnanceur-frame.md` §2.3 et
§6 (B2, B3). **Les parties A à F ci-dessus ne changent pas** ; les ajouts sont marqués C4, C5 et
« D, candidates de la seconde passe ». Aucun chiffre ci-dessous n'est une mesure.

**Contraintes.** Celles de la seconde passe de `docs/plan/P1-bancs-preparatoires/core.md`
(« Contraintes communes de la seconde passe »), en plus des « Contraintes communes » ci-dessus.
Toolchain : **1.100.0** (DEC-118) pour les ajouts, et pour toute la mesure si les parties A à F ne
sont pas encore mesurées à leur lancement (aucun résultat de ce banc dans `bench/resultats/P1/` le
2026-11-18). Les ajouts tournent **dans le même lancement** que les parties A à F (une seule
fenêtre calme, une seule construction) ; si les parties A à F étaient mesurées avant, les ajouts
écrivent un fichier à part (`bench/resultats/P1/prep-ordonnanceur-tour2.json`, nom proposé). DEC-148 :
les nombres de threads des ajouts se disent en rapport de ce qui est lu (1, 2, 4, le nombre de cœurs
du niveau le plus rapide, tous les processeurs logiques), pas en nombres de la machine de mesure.

### D, candidates de la seconde passe (B2) : `forte` et `bevy_tasks`

**Question tranchée.** La barre de vitesse que l'ordonnanceur du moteur devra franchir dans
`bench/ordonnanceur` est-elle plus haute quand on y met les deux autres bibliothèques de tâches que le
design a lues (§10) ?

| Candidate | Version | Forme |
|-----------|---------|-------|
| `forte` | **à relever** : le design a lu `1.0.0-beta.2`, l'étude a vu `1.0.0-alpha.4` sur docs.rs ; l'auteur du banc prend la dernière publiée sur crates.io et l'écrit | son réservoir de threads, réglé au même nombre de threads ; `join` et ses portées pour D1 à D3 |
| `bevy_tasks` | 0.20.1 (lue par le design), avec l'option qui donne plusieurs threads | un réservoir construit au même nombre de threads ; ses portées pour D1 à D3 |

Licences (MIT OR Apache-2.0 d'après l'étude) et chaîne refaites par `cargo deny` avec le `deny.toml`
du dépôt. Une candidate qui ne se construit pas en Rust 1.100.0 ou ne passe pas `cargo deny` est
retirée, et la fiche du banc le dit.

**Charges et mesures.** D1 à D4, inchangées, mêmes mesures (temps de frame p50 et p99, efficacité,
allocations par frame en régime établi, et pour D4 le temps jusqu'à ce que les threads travaillent).
Les allocations de `bevy_tasks` (une tâche allouée par lancement, lu par le design) sont publiées.

**Règle de décision, écrite avant la mesure** : celle de la partie D, sur **quatre** candidates au
lieu de deux — la barre est, pour chaque charge et chaque centile, le meilleur temps des quatre ;
l'ordonnanceur du moteur doit faire au moins aussi bien, avec zéro allocation par frame. Repli dans
le bruit : aucun changement de choix (le critère « capable » de DEC-102 a déjà tranché, §10).

### C4 et C5, partie C élargie (B3) : file à blocs, Chase et Lev, `crossbeam-deque`

**Question tranchée.** Une file de vol découpée en blocs (la famille de BWoS, OSDI 2023 : voleurs et
propriétaire travaillent rarement sur le même bloc) fait-elle mieux que la file de Chase et Lev, sur
la charge réelle du moteur — **peu de tâches**, une plage coupée en deux — et sur **des millions de
petites tâches** ? C'est la confirmation, ou non, de T-NON-11 (« ne pas changer Chase–Lev »).

**Candidates.** Ce banc ne contient aucune file écrite par nous (contrainte de cette demande, en tête
de page) :

| Forme | Ce qui la porte dans ce banc |
|-------|------------------------------|
| Chase et Lev | `crossbeam-deque` 0.8.8 (`Worker`, `Stealer`), déjà candidate de C1 : même algorithme, tampon qui grandit |
| file à blocs | **une bibliothèque publiée en Rust, à trouver par l'auteur du banc** (recherche sur crates.io, licence, `cargo deny`, ancienneté) ; l'étude n'a vérifié ni le code ni la licence de BWoS |
| file de vol à capacité fixe | pour information, une bibliothèque publiée de cette forme si elle existe (piste non vérifiée : `st3`), plus proche de la file fixe du moteur |

Si aucune file à blocs publiée n'est admissible, C4 et C5 ne mesurent que les autres formes, le
résultat le dit, et la question revient à l'architecte (question ouverte n° 1 ci-dessous).

**Charges** (valeurs proposées par la fiche, réglages du banc) :

- **C4 « peu de tâches »** (la charge réelle) : à chaque frame, chaque participant reçoit une plage
  de B blocs et la coupe en deux à chaque prise (moitié haute poussée, moitié basse gardée), jusqu'au
  bloc ; un bloc coûte le calcul de D1 sur 256 éléments ; les voleurs prennent des moitiés. Une file
  ne porte donc jamais plus de ⌈log₂ B⌉ entrées. B ∈ {64, 1 024} ; participants aux nombres
  ci-dessus ; 1 000 frames après 100 d'échauffement. (Le moteur coupe à la demande, §3.7 du design :
  ce découpage-là se mesure dans `bench/ordonnanceur`, qui demande son code.)
- **C5 « millions de petites tâches »** : un propriétaire pousse 2²⁰ tâches presque vides par frame,
  tous les autres volent ; puis chaque participant pousse et reprend les siennes pendant que les
  autres volent ; 100 frames après 10.

**Mesures.** Temps de frame (p50, p99) ; ns par poussée, par reprise, par vol réussi et par vol à
vide ; part des vols à vide ; allocations par frame en régime établi (`stats_alloc`, comme C1).

**Règle de décision, écrite avant la mesure** (`ordonnanceur.md` §12, DEC-130) :

1. **Admissibilité** : une forme qui alloue en régime établi (au moins une allocation sur les frames
   gardées) ne peut pas être la file locale du moteur (zéro allocation sur le chemin d'une frame,
   `07-conventions-rust.md`) ; sa vitesse est publiée, elle n'entre pas dans la règle.
2. **Sur C4** (charge réelle) : dans le bruit, **Chase et Lev reste** (T-NON-11). Si une file à blocs
   admissible est plus rapide **au-delà du bruit**, T-NON-11 est rouvert : l'architecte amende
   `ordonnanceur.md`, chiffres à l'appui (DEC-130 : tout gain lisible compte).
3. **C5** est publié : un gain sur C5 seul ne change pas la file du moteur (ce n'est pas sa charge),
   il se note pour un usage qui en aurait (aucun en P1).
4. Les temps de C4 et C5 s'ajoutent à la barre de C : la file fixe du moteur, mesurée dans
   `bench/ordonnanceur`, doit les égaler, comme ceux de C1.

**Conçu, non mesurable ici.** Plus de 12 processeurs logiques ; plusieurs domaines de cache ou
nœuds mémoire (B5 de l'étude, `bench/ordonnanceur`, conçu) ; une mémoire au modèle fort (x86-64),
où le gain des files à blocs sur les barrières du propriétaire n'est pas le même qu'ici, sur ARM.

**Sorties et nettoyage.** Dans le résultat de la mesure principale (ou le fichier à part
ci-dessus) ; rien d'autre ne reste.

### Questions ouvertes de la seconde passe (`ordonnanceur.md`)

1. **C4 et C5 sans file à blocs publiée** : la comparaison attend-elle `bench/ordonnanceur`, ou une
   maquette d'une file à blocs (plus qu'une « boucle de référence », donc contraire à la règle de
   cette demande) est-elle admise dans ce banc ? Recommandé : attendre, et publier les autres formes.
2. **`forte`** : quelle version (bêta lue par le design, alpha vue par l'étude) ? L'auteur du banc
   prend la dernière publiée et l'écrit ; si elle est plus ancienne que celle que le design a lue, il
   le signale.
