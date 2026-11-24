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
**Lecture selon DEC-130 (2026-11-18).** Entre deux options mesurées, aucun seuil relatif : celle qui gagne
au-delà du bruit de DEC-103 l'emporte, quelle que soit la taille du gain ; dans le bruit, le repli
s'applique. Les règles relatives de cette page (Q-S1, Q-S2, Q-S4, Q-S5) sont réécrites ainsi ; le banc
publie cette lecture à côté de chaque règle écrite (champ `dec_130` de son résultat), et **c'est elle qui
décide**. Les budgets absolus ne changent pas (5 µs, 50 µs, 20 µs, 90 %, 1 ms, et la borne de 20 ms
de B4). La condition de ± 30 % de B4 n'est plus une règle : manquée (0 % des démarrages), elle est
remplacée par la règle de `ordonnanceur.md` §3.25 point 5 (la méthode la plus proche de B1 au-delà du
bruit l'emporte ; amendement du 2026-11-19).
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
- Profil `release`, au niveau de CPU de la machine de mesure, lu sur elle (DEC-148 ; `-C
  target-cpu=apple-m2` sur le M2 Max actuel) (bancs d'exécution) ; profil `dev` pour la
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
- Toolchain 1.100.0 (DEC-118 ; la demande écrivait 1.99.1, corrigé le 2026-11-19), édition 2024,
  `unsafe_code = "forbid"` dans le banc.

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
  p10 par thread meilleure au-delà du bruit, quel que soit le gain (DEC-130) ; même alors, la classe du système
  reste le défaut (réponse du mainteneur à la question 2, DEC-108) : le tourniquet reste un
  réglage de `task.frame_class`, et son chiffre est publié.
- Classe des workers de service : `utilitaire` si, dans le mélange « moteur », la vitesse
  des 8 threads de frame ne baisse pas au-delà du bruit avec les 4 threads de service à
  côté (DEC-130) ; sinon `arrière-plan`, à condition que les threads arrière-plan avancent (au moins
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
  retrait local pas plus lent que C1 au-delà du bruit, par élément ; vol pas plus lent que C1 au-delà du
  bruit, par vol (DEC-130).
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
toute façon, au plus une fois par `task.topology.reread_interval_ms`, sans aucun réveil de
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
(`task.topology.reread_interval_ms`) est 2 000 ms si la relecture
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
final, le **pas vide** (graphe du pas de `frame.md`, au moins six nœuds exclusifs — 1, 4, 6, 8a, 8b
et 10, compte corrigé le 2026-11-19 — enchaînés sur un
même worker quand les nœuds parallèles qui les séparent ont un plan nul : CPU de tous les
threads par pas contre le seuil de 25 µs, réveils par lot, avec puis sans
`task.chain_exclusive`) ; la partie « emprunts » (part du temps d'un système passée sur la
ligne du compteur d'emprunt et de version d'un magasin, à 1, 8 et 64 lots par nœud) ; la
partie « équilibrage » (`task.wake_worth_ratio`, `task.steal_retries`,
`task.max_searching_ratio`, `task.batches_per_participant`) ; et, sur une machine Linux
ou Windows à deux niveaux quand le projet en aura une, la partie « affinité »
(`task.pin_workers`).

## Conçu, non mesuré (DEC-105, point 4)

Ne se mesure pas sur la machine de mesure, et ne se mesurera qu'avec une autre machine :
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

---

## Troisième passe (2026-11-18) : `bench/prep-panne-systeme/`

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/plan/P1-lots.md` §1.8), sur `docs/design/ordonnanceur.md` au commit `920ae5c` : §3.24 point 1
(panique attrapée par système), §8 (ligne T-JEU-8), §9 (`task.panic.on_system`), §12 (ligne « panique
d'un système ») et §13 (lignes DEC-204 et T-BUILD-1 amendé) ; sur `docs/design/workspace.md` §8 (ligne
T-BUILD-1 amendé) et §15.18 (profils `game-release`, `panic = "unwind"`, et `web-release`,
`panic = "abort"`) ; sur T-JEU-8, T-BUILD-1 et T-WEB-2 (`docs/regles/03-techniques-de-pointe.md`),
DEC-204, DEC-130 et DEC-215. **Les parties A à F et la seconde passe ne changent pas.** Aucun chiffre
ci-dessous n'est une mesure.

| | |
|---|---|
| **Demandé par** | `ordonnanceur.md` §3.24 point 1 (« le banc `prep-panne-systeme` mesure la taille, la vitesse d'un graphe de systèmes et la durée de la récupération ; si le surcoût sort du bruit, le choix revient au mainteneur avec la mesure ») ; DEC-204 ; T-JEU-8 ; T-BUILD-1 amendé |
| **Informe** | le choix du profil du jeu livré (`game-release`, `panic = "unwind"`) et la frontière par lot de système ; voir « Le lot qu'il précède » |
| **Commande proposée** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-panne-systeme/Cargo.toml --target-dir target/bench/prep-panne-systeme --` ; la commande construit elle-même les quatre variantes ci-dessous, puis les lance ; parties choisies par `T3DD_PREP_PANNE_PARTS` (défaut : toutes) |
| **Sortie** | `bench/resultats/P1/prep-panne-systeme.json` |

**Question tranchée.** Que coûte au jeu livré la récupération d'une panique — le binaire compilé
avec `panic = "unwind"` et un `std::panic::catch_unwind` à la frontière de chaque lot de système —
face à un binaire compilé avec `panic = "abort"` : en taille de l'exécutable, en vitesse d'un graphe de
systèmes qui ne panique jamais, et, quand un système panique, en durée de la récupération jusqu'à sa
suspension au pas suivant et à l'événement `task.system_suspended` ?

**Ce qu'il ne mesure pas.** Le code de l'ordonnanceur (sa file, son graphe, ses workers) : c'est
`bench/ordonnanceur` (`ordonnanceur-L6`) et les tests de `ordonnanceur-L3` qui le jugeront ; le temps de
compilation ; la réponse `stop` de `task.panic.on_system` (un arrêt, pas une reprise) ; WebAssembly
(voir « Le chemin web ») ; Windows et Linux.

### La maquette

Bibliothèque standard seulement, plus `bench/shared` pour la partie « machine » ; aucune logique du
moteur, aucun `unsafe` (`#![forbid(unsafe_code)]`) ; la maquette la plus courte d'après les phrases de
§3.24 :

- **des systèmes** : 32 fonctions rangées dans une table et appelées par un appel indirect, comme un
  système qu'un module déclare ; chacune travaille sur ses deux colonnes `f32` de 65 536 lignes
  (`p += v × dt`, accès indexés, donc vérifiés : ce sont ces vérifications qui peuvent paniquer) ;
- **des emprunts** : chaque lot prend, pour chaque colonne qu'il touche, un **garde** — un compteur
  atomique augmenté à la prise et rendu par `Drop` —, comme les emprunts du nœud que le déroulement
  rend (§3.24) ; c'est ce qui donne au compilateur du travail de nettoyage à prévoir en `unwind` ;
- **un graphe de pas** : quatre étages de huit systèmes ; les systèmes d'un étage tournent en parallèle,
  l'étage suivant attend la fin du précédent ; chaque système est coupé en **lots** de lignes ;
- **des workers persistants** (threads créés une fois) ; les lots se distribuent par un compteur
  atomique partagé, la fin d'un étage s'attend en tournant sur un compteur atomique ; aucun verrou ;
  cette partie est identique dans toutes les variantes : **seule la frontière change** ;
- **la suspension** : un drapeau par système, lu au plan de chaque pas (plan nul s'il est levé) ;
  l'**événement** : un enregistrement (système, pas, message de la panique) poussé vers un thread
  lecteur ; la **relance** (`task.system.resume`) : le drapeau baissé.

### Les quatre variantes, et ce que chaque comparaison isole

Une variante est un exécutable à part. La frontière s'allume par une option de compilation du banc
(`boundary`), jamais par un commutateur à l'exécution, qui laisserait les deux chemins dans les quatre
binaires et fausserait la taille et l'optimisation.

| Variante | Profil | Frontière par lot | Rôle |
|----------|--------|:---:|------|
| A | `release` recopié du workspace (`panic = "abort"`) | non | **témoin** : les outils et les bancs aujourd'hui |
| B | le même | oui | le code de la frontière compilé là où rien ne déroule (outils, bancs ; le profil `web-release` aussi, en natif) |
| C | `game-release` recopié de `workspace.md` §15.18 (`inherits = "release"`, `panic = "unwind"`) | non | le déroulement seul |
| D | le même | oui | **la forme de DEC-204** : le jeu livré |

| Comparaison | Ce qu'elle isole |
|-------------|------------------|
| D contre A | **le surcoût de DEC-204**, celui que la règle lit |
| C contre A | ce que coûte la stratégie `unwind` seule |
| D contre C | ce que coûte la frontière quand le binaire déroule |
| B contre A | ce que coûte la frontière quand rien ne déroule |

À savoir : la bibliothèque standard livrée par Rust est compilée pour dérouler, quel que soit le
profil ; la reconstruire en `abort` demande un compilateur de nuit, exclu (DEC-212). Les chiffres
disent donc ce que la stratégie change à **notre** code et à celui des dépendances, comme pour le jeu
livré.

### Partie T — taille de l'exécutable

Les quatre exécutables, `strip = "symbols"` comme le profil du workspace. Mesures : taille du fichier ;
taille des sections de code et des tables de déroulement, lues par l'outil `size` du système (`-m`).
Comme la maquette est petite, une **masse de code** s'y ajoute : un programme plus gros, fait seulement
de bibliothèques tierces, construit en A et en C (**question ouverte n° 2** ; recommandé : les charges
chronométrées de `prep-ecs`, qui lient `bevy_ecs` et `hecs`). Masse de code : les charges de `prep-ecs` (question 2 tranchée par `ordonnanceur.md` §3.24 ; après les
lots, l'étape `game-release` de LT6 publie l'écart réel sur `p1-simulation`, qui va au mainteneur). Chaque exécutable est construit **deux
fois**, dossier de build vidé entre les deux : s'ils sont identiques à l'octet, un seul chiffre est
publié ; sinon les deux, et l'écart est signalé. Une taille est un compte : elle n'a pas de dispersion.

### Partie F — la frontière seule

Un thread. 10⁷ appels d'un lot vide, par l'appel indirect, après 10⁵ appels d'échauffement, dans les
quatre variantes. Mesure : ns par lot. C'est le pire cas en proportion : aucun travail ne cache le coût
de la frontière.

### Partie G — un graphe de systèmes qui ne panique pas

Le graphe de la maquette ; chaque système coupé en **1, 8 et 64 lots par nœud** (le coût de la
frontière se paie par lot) ; sur **1 worker** et sur **le nombre de cœurs du niveau le plus rapide**,
lu sur la machine (DEC-148) ; 1 000 pas par échantillon, après 100 pas d'échauffement ; les quatre
variantes. Mesures : temps d'un pas (p50 et p99 de chaque échantillon) ; ns par lot (temps du pas
divisé par le nombre de lots). Contrôle hors chronométrage : les colonnes finales sont identiques au bit
près dans les quatre variantes.

### Partie R — la récupération quand un système panique

Variante D seulement (en C, rien n'attrape la panique : le worker qui la porte mourrait). Le système n° 7 panique, au milieu de son lot, une
fois tous les 50 pas ; il est relancé 10 pas après sa suspension ; **200 paniques par échantillon**.
La panique part à deux profondeurs : dans la fonction du lot, et 32 appels plus bas, chaque appel
tenant un garde (le déroulement a alors 32 cadres et 32 gardes à défaire). Le crochet de panique est
celui du jeu livré (`ordonnanceur.md` §3.24, question 5 tranchée) : il copie le message dans l'événement
(ce que le journal recevrait) **et capture la pile d'appels sans la résoudre**
(`Backtrace::force_capture`) ; **cette mesure « avec capture » est la principale**, la même sans capture
est publiée pour information. `RUST_BACKTRACE` est
forcé à `0` et le résultat l'écrit.

| Mesure | Définition |
|--------|------------|
| déroulement | de l'instant juste avant l'appel qui panique au retour de `catch_unwind` (µs : p50, p99, max) |
| événement | du retour de `catch_unwind` à la réception de l'événement par le thread lecteur (µs : p50, p99, max) |
| pas de la panique | durée du pas où la panique a lieu, moins la médiane des pas sans panique |
| pas suivant | durée du pas d'après, système suspendu (plan nul), comparée à la médiane des pas sans panique |

**Contrôles** (hors chronométrage ; ce sont ceux des tests `panicking_system_is_suspended_others_run` et
`suspended_system_listed_and_resumed`, rejoués sur la maquette) : un événement et un seul par panique ;
tous les gardes rendus à la fin du pas (compteurs revenus à zéro) ; les 31 autres systèmes ont tourné à
chaque pas ; le système suspendu ne tourne plus jusqu'à sa relance, puis tourne de nouveau.

### Partie X — contrôle en `abort`

La variante B, lancée dans un processus enfant avec un système qui panique : le processus doit s'arrêter
par le signal d'abandon, sans aucun pas de plus. Ni chronométré ni décidant : il prouve que la
récupération n'existe que si le binaire déroule (§3.24).

### Protocole

- Contraintes de la seconde passe de `core.md` et des « Contraintes communes » de cette page : Rust
  1.100.0, `apple-m2`, sans instrumentation, projet Cargo autonome hors du workspace.
- **Machine au repos demandée** ; sinon la levée du refus est décidée par l'agent qui conduit le chantier
  (DEC-103), et le résultat le dit, charge avant et après.
- **15 échantillons** par cas en F et en G ; **10 échantillons** de 200 paniques en R (2 000
  récupérations). Les variantes se lancent **en tourniquet** (A, B, C, D, puis B, C, D, A…), pour qu'une
  dérive de la machine ne tombe pas sur une seule variante.
- **Statistique** : médiane, écart interquartile publié ; un écart ne se lit que s'il dépasse **deux fois
  le plus grand écart interquartile** des deux séries comparées (DEC-103) ; le résultat publie, pour
  chaque comparaison, le rapport des médianes, les deux écarts interquartiles et le verdict « au-delà du
  bruit » ou « dans le bruit ». Le p99 d'un échantillon de 1 000 pas est lisible ; au-delà, un centile
  est publié comme indicatif.
- **Durée, estimée, pas mesurée** : quatre constructions de la maquette et deux de la masse de code,
  chacune deux fois (quelques minutes), puis de l'ordre de 5 minutes de mesure ; l'auteur du banc la
  remplace par la durée relevée.

### Règle de décision, écrite avant la mesure (DEC-204, lu avec DEC-130)

Lignes de vitesse : F, et G aux trois nombres de lots par nœud et aux deux nombres de workers, p50 et
p99.

1. **D contre A dans le bruit sur toutes les lignes de vitesse** : le choix de DEC-204 est confirmé pour
   la vitesse (`game-release` en `unwind`, frontière par lot).
2. **D plus lent que A au-delà du bruit sur au moins une ligne**, quelle que soit la taille de l'écart :
   le choix **revient au mainteneur avec la mesure** (DEC-204). Avant de le lui présenter, l'architecte
   lit la décomposition et cherche la combinaison (DEC-130) : si seule la frontière coûte (D contre C
   au-delà du bruit, C contre A dans le bruit), une frontière par nœud au lieu de par lot, par
   amendement de §3.24, remesurée (question 4 tranchée : elle tient les promesses de §3.24 si les lots
   réservés et abandonnés comptent comme finis et si l'événement n'est émis qu'une fois par nœud et par
   pas) ; si c'est la stratégie elle-même (C contre
   A au-delà du bruit), la frontière n'y peut rien, et le mainteneur reçoit la mesure telle quelle.
3. **D plus rapide que A au-delà du bruit** : publié ; le choix de DEC-204 reste (l'option la plus
   rapide, DEC-130).
4. **B contre A** : si la frontière coûte au-delà du bruit là où rien ne déroule, l'architecte amende
   §3.24 pour qu'elle ne soit compilée que dans un binaire qui déroule (`cfg(panic = "unwind")`, stable
   depuis Rust 1.60) : les outils, les bancs et le chemin web ne la paient plus. Dans le bruit : rien ne
   change.
5. **Taille (partie T)** : un compte, sans bruit ; la règle de DEC-103 ne s'y applique pas. Lecture
   stricte de DEC-204 : tout octet de plus de D sur A (maquette) et de C sur A (masse de code) est un
   surcoût hors du bruit, publié en octets et en part de l'exécutable, et présenté au mainteneur avec
   la mesure, **sans seuil ni catégorie** (`ordonnanceur.md` §3.24, question 1 tranchée ; DEC-130), et
   toujours de la même façon : l'écart en Kio et en %, sur la masse de code ; le détail, sections de code
   et tables de déroulement ; les chiffres de vitesse et de récupération ; le repli par nœud de la règle 2,
   comme option.
6. **Récupération (partie R)** : publiée, **sans seuil** : le design n'en donne pas, et le chemin de la
   panique n'est pas le chemin chaud (§3.24). Les contrôles doivent passer : un contrôle qui échoue (un
   garde non rendu, deux événements, un autre système arrêté) est un défaut de la maquette ou de la
   prémisse du design, revu avant la porte (question 3 tranchée : publiée sans seuil).

### Le lot qu'il précède

Aucun lot ne le nomme dans sa colonne « Dépend de » (`ordonnanceur.md` §14, `P1-lots.md` §1.8) : il
précède **la porte de `ordonnanceur.md`**, donc tous ses lots. Le code dont il confirme le choix vit
dans trois lots, qui changeraient par amendement avant leur lancement si le mainteneur choisissait
autrement après une mesure hors du bruit : `ordonnanceur-L3` (le `catch_unwind` par lot de système, la
suspension, `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order`),
`ordonnanceur-L5` (`task.system_suspended`, `task.system.resume`, `task.panic.on_system`,
`suspended_system_listed_and_resumed`) et `core-L0` (la table du profil `game-release`, `workspace.md`
§15.18), avec l'étape `game-release` de LT6.

### Le chemin web (`abort`)

**Ce qui se mesure ici** : seulement le natif. Les variantes A et B disent, sur arm64, ce que coûte le
code de la frontière quand rien ne déroule (règle 4) ; c'est le cas du profil `web-release`, mais
compilé pour la machine, pas pour WebAssembly.

**Conçu, non mesuré** : le module WebAssembly compilé avec `web-release`. La cible WebAssembly et un
moteur d'exécution ne sont installés qu'en CI, jamais sur la machine du mainteneur (`workspace.md`
§15.18) ; la taille du `.wasm` est la question de `prep-web-wasm-compile` (étude de l'export web, §8),
pas de ce banc. Le déroulement sous WebAssembly n'est pas mesuré : ce n'est pas une option du chemin
web (DEC-215, T-WEB-2 : `panic = "abort"`, une panique arrête la page ou le module de jeu, et rien du
moteur ne dépend de la reprise).

### Machine et plateformes (DEC-148)

Le banc tourne sur **arm64** sous macOS, sur la machine de mesure du moment : ses chiffres ne valent que
pour elle. **Conçu, non mesurable ici** : x86-64 sous Linux (tables de déroulement d'un autre format),
Windows (un autre mécanisme de déroulement, donc une autre taille et un autre coût), Android, iOS et les
consoles. Un chiffre de cette machine ne se transpose pas à une autre ; DEC-204 se relit sur chaque
plateforme quand une machine la mesure.

**Sorties et nettoyage (DEC-131).** Le résultat JSON seul ; les exécutables et les dossiers de build
des variantes et de la masse de code s'effacent après la mesure versée ; la sortie d'erreur du crochet
par défaut, s'il est lancé, va dans un dossier temporaire effacé à la fin de la commande.

### Questions de la troisième passe (`ordonnanceur.md`) — tranchées par `ordonnanceur.md` §3.24, point 1

Réponses, dans l'ordre : (1) lecture stricte gardée : tout écart de taille va au mainteneur, sans seuil ni
catégorie, toujours présenté de la même façon ; (2) les charges de `prep-ecs` conviennent avant la porte, `p1-simulation`
à LT6 ensuite ; (3) récupération publiée sans seuil ; (4) frontière par nœud valable à deux conditions
(lots réservés comptés finis, un seul événement par nœud et par pas) ; (5) oui, la pile est capturée
sans être résolue, la mesure avec capture est la principale. **Aucun lot n'attend ce banc** : il
précède la porte de `ordonnanceur.md`. Les questions telles qu'elles étaient posées :


1. **La taille et DEC-204.** Une taille n'a pas de bruit : lue strictement, DEC-204 renvoie au mainteneur
   tout octet de plus, donc presque sûrement. Recommandé : cette lecture stricte (la taille est
   présentée au mainteneur avec la vitesse) ; l'architecte dit s'il lit DEC-204 autrement (par exemple :
   seule la vitesse décide, la taille est publiée).
2. **La masse de code de la partie T** : les charges de `prep-ecs` (bibliothèques tierces seulement)
   conviennent-elles ? L'exemple `p1-simulation`, plus représentatif, n'existe qu'après les lots, donc
   après la porte.
3. **Un budget pour la récupération ?** Le design n'en donne pas. Recommandé : publiée seulement ;
   sinon, l'architecte fixe un budget absolu (par exemple, la récupération tient dans le pas où elle a
   lieu).
4. **La frontière par nœud comme combinaison** : une frontière par nœud au lieu de par lot changerait-elle
   ce que §3.24 promet (les lots qui n'ont pas commencé ne sont pas pris ; ceux qui tournent finissent) ?
   À dire avant la mesure, pour que la règle 2 ait sa combinaison prête.
5. **Le crochet de panique du jeu livré** capture-t-il la pile d'appels ? Si oui, la mesure « avec
   capture » de la partie R devient la mesure principale.

---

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

### Amendements que ces mesures imposent à `docs/design/ordonnanceur.md`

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
