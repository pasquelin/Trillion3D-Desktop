# Demande de bancs — design `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1)

Date : 2026-11-17. Demandeur : l'architecte de `frame.md`. Destinataire : l'agent qui conduit
le chantier, qui confie l'écriture à un agent de mesures (`opus` pour écrire le banc).

Règles communes (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la porte » ;
`bench/README.md`) : projet Cargo autonome hors du workspace, toolchain 1.100.0 (DEC-118),
édition 2024, `unsafe_code = "forbid"`, aucune logique du moteur, aucun nom de l'app de référence, un seul banc
à la fois sur la machine, profil release **au niveau de CPU de la machine de mesure**, lu sur elle
et non supposé (DEC-148 ; `docs/regles/05-criteres-chiffres.md`, règle 3 ;
`docs/regles/08-machine-de-reference.md` : `apple-m2` sur le M2 Max de la mesure actuelle), build
**sans** instrumentation, secteur branché, mode d'énergie le plus performant, applications fermées,
état thermique relevé avant et après, médiane et dispersion publiées, jamais le meilleur
essai. Chaque série écrit un JSON avec la machine, la commande exacte et le commit. Le banc
partage la partie « machine » commune de `bench/shared` (provenance, conditions, règle de bruit).
*Corrigé le 2026-11-19 : cette demande écrivait toolchain 1.99.1, niveau de CPU `apple-m1` (celui
du dépôt) et la partie machine de `bench/prep-maths/`. La mesure versée en `838186d` a tourné en
`apple-m1` ; le banc sera corrigé pour lire le niveau de la machine.*

Ce qui exige du code du moteur n'est **pas** ici : c'est un banc annoncé par le design
(`bench/scene-immobile-cpu`, `bench/frame-pipeline`, §12 du design), mesuré après
l'implémentation.

---

## Banc préparatoire `bench/prep-frame-attente/`

But : choisir, par la mesure, comment le conducteur de frame attend une échéance sur macOS
sans attente active ni verrou, et ce que coûte son réveil par un autre thread. Seuls des
appels de la bibliothèque standard et de deux bibliothèques tierces sont mesurés.

### Candidates

| Id | Attente jusqu'à une échéance | Réveillable par un autre thread ? | Remarque lue dans le source (2026-11-17) |
|----|------------------------------|:---:|-------------------------------------------|
| W1 | `std::thread::park_timeout(échéance − maintenant)` | oui (`Thread::unpark`) | 1.99.1, commit `58cf8f9c35` : sémaphore de libdispatch, attente avec délai relatif ; `unpark` = un échange atomique, et un signal du sémaphore seulement si le thread dort |
| W2 | `std::thread::sleep(échéance − maintenant)` | non | `nanosleep` sur les systèmes d'Apple (même commit) ; témoin |
| W3 | W1 jusqu'à `échéance − marge`, puis boucle `std::hint::spin_loop()` qui relit `Instant::now()` et une valeur atomique « réveil demandé » | oui | marges : 25, 50, 100, 200, 500 µs |
| W4 | `spin_sleep` 1.3.3 (`SpinSleeper::default()`, puis `SpinStrategy::SpinLoopHint`) | non | défaut lu dans le source : précision supposée 125 µs, et sous macOS la boucle finale **cède le cœur** (`yield_now`), ce qu'Apple déconseille (une cession peut durer jusqu'à 10 ms) : mesurer les deux stratégies |

Hors banc, et pourquoi : `std::thread::sleep_until` (qui passe par l'attente absolue du
noyau d'Apple) est instable sur 1.99.1 (`thread_sleep_until`, issue 113752 ; erreur E0658
constatée) ; l'attente absolue du noyau appelée directement et la politique de thread « à
contrainte de temps » demandent un appel C (`unsafe`), interdit dans un banc. Si W1 et W3
manquent tous deux la règle Q-W1, la question remonte au design (crate-frontière, DEC-083),
pas au banc.

Licences à contrôler sur toute la chaîne par l'agent de mesures, options comprises :
`spin_sleep` 1.3.3 (Apache-2.0 ; sous Windows seulement : `windows-sys`) ; pour lire le temps
CPU d'un thread ou du processus, `cpu-time` 1.0.0 (MIT/Apache-2.0) ou la lecture par `ps`
depuis le script du banc, au choix de l'agent de mesures.

### Partie A — précision et coût d'une attente

Charges :

- A-repos : machine au repos, un seul thread qui attend ;
- A-charge : 8 threads de calcul pur (boucle arithmétique, aucune allocation) qui occupent la
  machine, plus le thread qui attend ;
- A-charge-12 : 12 threads de calcul, plus le thread qui attend (tous les cœurs pris).

Échéances : relatives de 0,5 ; 1 ; 4 ; 8,333 ; 16,667 ; 33,333 ; 100 ms ; et **sur une
grille absolue** à 60, 120, 144 et 240 Hz pendant 60 s (aucune cadence d'écran n'est supposée, DEC-105) (l'échéance n+1 est `t0 + (n+1)·pas`, en
entiers de nanosecondes : la dérive se voit).

Relevés par candidate, échéance et charge : retard au réveil (`Instant::now()` au retour −
échéance) en p50, p90, p99, p99,9 et maximum ; réveils en avance (avant l'échéance) et leur
nombre ; temps CPU consommé par le thread qui attend, par seconde ; pour W3, la part du temps
passée à tourner.

### Partie B — réveil par un autre thread

Un thread « conducteur » attend sans échéance ; un thread « worker » le réveille.

| Id | Réveil |
|----|--------|
| B1 | `Thread::unpark` (attente par `park`) |
| B2 | `std::sync::mpsc::sync_channel(n)` : `try_send` puis `recv_timeout` chez le conducteur (témoin : lu dans le source, l'envoi vers un récepteur en attente prend un verrou) |
| B3 | `Mutex` + `Condvar` (témoin classique) |

Relevés : latence du réveil (de l'appel de réveil à la reprise du conducteur) p50, p99,
p99,9, maximum ; coût **côté réveilleur** en ns par appel, conducteur endormi et conducteur
éveillé ; avec le réveilleur sur un thread chargé et non chargé ; 10⁵ réveils par série.

### Partie C — le coût d'un processus qui dort

Un processus dont un seul thread attend, par W1, des échéances périodiques de : aucune
(attente sans fin), 10 s, 1 s, 100 ms, 16,667 ms, 8,333 ms. Relevés sur 60 s : temps CPU du
processus par seconde ; réveils du processus par seconde vus du système (`top -l` colonne des
réveils au repos, ou l'équivalent que l'agent de mesures retient et décrit). Cette partie
donne le coût d'un réveil sur la machine, qui sert à vérifier le seuil proposé pour C-5.

### Partie D — débit mémoire du processeur (seconde passe : B4)

But : chiffrer en temps ce que le design chiffre en octets (§3.9 : la voie « processeur à
chaque image » parcourt 152 octets par entité en mouvement, la publication écrit 64 octets par
entité changée). Code de pure bibliothèque standard, aucune logique du moteur.

- D1 : relire deux tableaux SoA (précédent, dernier : 52 octets par entité, positions `f64`,
  rotations et échelles `f32`) et écrire un troisième (40 octets), pour 10³, 10⁴, 10⁵, 10⁶
  entités, sur 1 thread, puis sur 4 et 8 threads (plages disjointes, `std::thread::scope`).
- D2 : écrire des enregistrements de 64 octets alignés sur 16 dans des tampons préalloués, à
  partir d'une lecture de 56 octets par entité, mêmes tailles et mêmes nombres de threads.
- Relevés : temps par passe (médiane, dispersion), octets par seconde, et le nombre de threads au
  delà duquel le débit ne monte plus.

Règle (Q-W7) : le temps de la voie « processeur à chaque image » à 10⁶ entités, multiplié par
120 images par seconde, est publié dans le design et dans le rapport de P1 ; la décision « le
rendu interpole sur la carte graphique » est déjà prise par le volume, la mesure dit seulement
à partir de combien d'entités une petite population coûte moins sur le processeur (point de
départ du seuil que P3 mesurera avec la carte graphique). La publication à 10⁶ entités doit tenir
sous 1,5 ms sur tous les workers de frame : sinon, le design le dit avant la porte et propose
l'amendement « colonnes à double tampon » de son §11 avec ce chiffre.

### Questions et règles de décision

| Question | Ce que la mesure tranche | Règle de décision |
|----------|--------------------------|-------------------|
| Q-W1 | méthode d'attente par défaut du conducteur (`frame.wait.method`, `frame.wait.spin_margin_us`) | **W1** si, sur A-repos et A-charge, le retard p99 est ≤ 250 µs et le p99,9 ≤ 1 ms pour toutes les échéances de 1 à 33 ms, et la dérive sur la grille nulle (aucune accumulation). Sinon **W3** avec la plus petite marge qui donne un retard p99 ≤ 50 µs, **à condition** que son coût CPU à 120 Hz reste ≤ 2 % d'un cœur ; sinon W1 quand même, et la précision mesurée est écrite comme limite (la cadence d'affichage de P2 passe de toute façon par le système d'affichage). W4 n'est retenue que si elle bat W3 à coût CPU égal **et** qu'elle peut être interrompue : elle ne le peut pas, elle reste un témoin de l'état de l'art |
| Q-W2 | la précision de W1 sous charge pleine (A-charge-12) | publiée ; si le p99 dépasse 1 ms, le design note que le thread du conducteur demande la classe de qualité de service la plus haute (`ordonnanceur.md`) et la mesure est refaite avec elle dès que le moyen existe |
| Q-W3 | le réveil du conducteur par la fin d'un lot et par une commande | B1 retenu si sa latence p99 ≤ 50 µs et son coût côté réveilleur ≤ 1 µs conducteur endormi, ≤ 50 ns éveillé ; au-delà, le design réduit les réveils (réveil seulement sur demande, déjà prévu) et publie le chiffre |
| Q-W4 | B2 et B3 face à B1 | témoins : B1 doit être au moins aussi rapide côté réveilleur ; si B2 était plus rapide **et** sans verrou dans le cas mesuré, le design le reconsidère (il ne l'est pas d'après le source) |
| Q-W5 | le coût d'un réveil d'un processus endormi | sert à valider le seuil C-5 du design (`frame.md` §3.10 : ≤ 1 réveil par seconde pour tout le processus, 0,1 attendu du socle, le journal étant réveillé par celui qui écrit ; ≤ 1 ms de CPU par seconde sur la machine de mesure) : si le réveil mesuré rend le seuil en temps intenable au nombre de réveils permis, ce seuil en temps est revu au rapport de P1 ; les seuils en comptes ne bougent pas |
| Q-W7 | débit mémoire du processeur (partie D) | voir la règle de la partie D |
| Q-W6 | `spin_sleep` : stratégie « céder le cœur » face à « indication de boucle » | publié comme état de l'art : confirme ou infirme, sur la machine, le conseil d'Apple de ne pas céder le cœur dans une attente |

### Ce que le banc ne mesure pas

- l'effet d'une classe de qualité de service sur ces chiffres : la poser demande un appel C
  (aucune bibliothèque sûre lue ne l'offre : `thread-priority` 3.1.1 n'a rien pour les
  classes de macOS, lu dans son source) ; c'est `ordonnanceur.md` qui en décide ;
- la cadence d'affichage (synchronisation verticale, lien d'affichage du système) : P2.

---

## Seconde passe (2026-11-18) : un banc neuf, un banc partagé, un complément

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 (points 1, 2, 4 et 7), §9, §10 et
§12, et sur les études `etude-usages-hors-jeu.md` §12 (B2) et `etude-p1-ordonnanceur-frame.md` §6
(B1). **Ce qui précède ne change pas** : `prep-frame-attente` parties A à D garde ses questions et
ses règles. Aucun chiffre ci-dessous n'est une mesure. Contraintes : celles de la seconde passe de
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md` (« Contraintes communes de la seconde passe ») — Rust
1.100.0 (DEC-118, qui remplace la 1.99.1 écrite plus haut), machine au repos demandée, un seul banc
à la fois, aucun commit pendant la mesure (DEC-124), DEC-130, DEC-148, DEC-131.

### Banc lu par ce design — `bench/prep-temps-rationnel/`

La fiche est dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md` (« Banc neuf —
`bench/prep-temps-rationnel/` ») : la cadence rationnelle est un type de `t3dd_base`. Ce design en
lit le coût par pas et la dérive sur 24 h pour `frame.sim.rate_hz` et `frame.output.rate_hz` en
`Rate` (§3.16, point 1) ; sa règle est celle de `core.md` §12, que `frame.md` §12 reprend.

### Banc neuf — `bench/prep-image-par-image/`

| | |
|---|---|
| **Demandé par** | `frame.md` §3.16, points 2 et 4, et §12 (DEC-181) ; étude `etude-usages-hors-jeu.md` §12, B2 |
| **Informe** | `frame-L2` (le cycle `lockstep` : « réponses de `prep-image-par-image` ») |
| **Sortie** | `bench/resultats/P1/prep-image-par-image.json` |

**Question tranchée.** Un cycle « image par image » — N pas par image, puis l'image, puis l'attente
de la fin de l'étage de sortie avant les pas suivants ; rien de sauté, rien de rattrapé, aucun temps
abandonné — rend-il la **même sortie au bit près** à chaque lancement, quels que soient le nombre de
workers et la durée de chaque image, sans image sautée sur 10⁵ images ? Et les instants d'un
obturateur, pris aux fins des pas que couvre une image, trouvent-ils chacun leurs deux états voisins ?

**Ce que le banc peut prouver, et ce qu'il ne prouve pas.** Il ne contient pas le conducteur du
moteur : il écrit, en bibliothèque standard seule, la **maquette la plus courte** du cycle tel que
§3.16 le décrit (une boucle, une simulation qui ne lit aucune horloge, un étage de sortie d'essai sur
un thread, une attente par `park` et `unpark`). Il prouve que la méthode tient — une sortie qui ne
dépend que du numéro d'image, une somme dont le résultat ne dépend pas du nombre de workers — et il
chiffre ce qu'elle coûte. Le conducteur réel est prouvé par le test
`lockstep_output_is_a_function_of_image_number` (`frame-L7`).

**Charges et paramètres** (réglages du banc ; les défauts proposés sont marqués *) :

| Paramètre | Valeurs |
|-----------|---------|
| simulation | E entités en colonnes (positions `f64`, vitesses `f32`, comme la partie D), intégrées à chaque pas ; la part parallèle découpée en plages fixes, sommée par paires alignées sur le rang de ligne (la forme (b) de la partie F de `prep-ecs`, dont le résultat ne dépend ni des blocs ni des workers) ; E ∈ {10³, 10⁵}* |
| pas par image | N ∈ {1, 5}* (5 : l'exemple du design, une sortie à `24000/1001` pour un projet à 120 pas par seconde) ; et N = 1 024, la borne de `frame.lockstep.substeps`, sur 10³ images, pour information |
| images | 10⁵ (valeur du design) |
| workers | 1 puis 8 (valeurs du test du design) ; sur une autre machine : 1 puis le nombre de cœurs du niveau le plus rapide, lu |
| durée d'une image | l'étage de sortie dort une durée tirée au hasard entre 0 et deux périodes de l'image ; la graine des durées **change** d'un lancement à l'autre, celle de la simulation ne change jamais |
| obturateur | M instants par image, aux fins des pas qu'elle couvre, M ∈ {1, 4, N}* |
| lancements | deux processus neufs par configuration, plus un à l'autre nombre de workers |
| sortie d'essai | une empreinte de 64 bits par image, sur les bits des positions aux instants demandés, par une fonction de hachage écrite dans le banc (sa définition dans la fiche), jamais par un hachage dont les clés changent d'un processus à l'autre |

**Mesures.** Empreintes égales d'un lancement à l'autre et d'un nombre de workers à l'autre (nombre
d'images qui diffèrent) ; images sautées ; pas joués comparés à N × images (temps abandonné) ;
instants demandés sans leurs deux états voisins ; délai entre la fin de l'étage de sortie et le
premier pas suivant (p50, p99, maximum) et temps CPU du thread qui attend, par seconde ; mémoire des
publications gardées par image (N × E × octets par entité).

**Règle de décision, écrite avant la mesure** (`frame.md` §12) : empreintes **identiques au bit près**
dans toutes les configurations, **0** image sautée, **0** temps abandonné, **0** instant d'obturateur
sans ses deux états. Un seul écart : défaut de la forme du cycle, revu par l'architecte avant la
porte (`frame-L2` attend). Le délai d'attente et la mémoire gardée sont publiés **sans seuil** (le
mode sert au rendu hors temps réel ; question ouverte n° 1 ci-dessous).

**Conçu, non mesurable ici.** L'identité de la sortie d'une architecture à l'autre (x86-64,
WebAssembly : c'est le test de CI de `prep-ecs-xarch`) ; l'attente de la fin du travail de la carte
graphique (P2) ; une horloge extérieure (`external`).

**Sorties et nettoyage.** Le JSON (empreintes résumées : la première et la dernière, et le nombre
d'images qui diffèrent ; jamais les 10⁵ empreintes) ; aucun fichier d'image n'est écrit.

### Complément de `prep-frame-attente` — partie « Windows et Linux » (B1 de l'étude)

| | |
|---|---|
| **Demandé par** | `frame.md` §3.16, point 7 (T-CPU-17, DEC-154), §9 (`frame.wait.method`, `frame.wait.timer_slack_ns`), §10 ; étude `etude-p1-ordonnanceur-frame.md` §6, B1 |
| **Informe** | aucun lot : **conçue, non mesurée** tant qu'aucune machine Windows ou Linux n'existe ; le jour où elle tourne, les défauts de `frame.wait.method` et `frame.wait.timer_slack_ns` sur ces systèmes |
| **Sortie, le jour où elle tourne** | `bench/resultats/P<n>/prep-frame-attente-windows.json` et `…-linux.json`, avec la machine ; jamais un chiffre de macOS présenté pour ces systèmes |

**Question tranchée.** Sous Windows et sous Linux, l'attente seule (`park_timeout`) tient-elle une
échéance à 120 et 480 Hz ? Sous Windows, que vaut le repli sûr `HelperSleepWaiter` (deux threads
d'aide qui dorment par `std::thread::sleep`, minuteur à haute résolution depuis Windows 10 1803, puis
réveillent par `unpark` le conducteur endormi par `park()`), et que coûte son réveil de plus ? Sous
Linux, que change la marge de minuterie du thread qui attend ?

**Candidates** (bibliothèque standard et interfaces sûres ; aucun `unsafe` dans le banc) :

(* : valeur proposée par la fiche, réglage du banc.)

| Système | Id | Attente |
|---------|----|---------|
| les deux | W1 | `park_timeout(échéance − maintenant)` (futex sous Linux ; sous Windows, `WaitOnAddress` avec un délai en millisecondes entières, d'après le source lu par le design) |
| les deux | W2 | `std::thread::sleep` (témoin ; sous Windows, il prend le minuteur à haute résolution) |
| les deux | W3 | W1 puis rotation courte, marges de la partie A |
| Windows | W5 | maquette du repli `HelperSleepWaiter`, écrite d'après §3.16 (deux threads d'aide, une aide libre pour chaque échéance) |
| Linux | W1 à W3 | chacun avec la marge de minuterie héritée (lue et écrite dans le résultat), puis posée sur le thread qui attend par l'interface sûre de `rustix` 1.1.6 que nomme `ordonnanceur.md` §10 ; valeurs : héritée, 1 ns, 50 µs* |

**Hors banc, et pourquoi.** Le minuteur à haute résolution **réveillable** (un minuteur et un
événement attendus ensemble) demande des appels `unsafe` : il est mesuré en P2, avec la crate-frontière
de la plateforme dont le design prépare le dossier (§10).

**Charges et mesures.** Celles de la partie A : repos ; charge (autant de threads de calcul que de
cœurs du niveau le plus rapide, lus) ; charge pleine (tous les processeurs logiques) ; échéances
relatives de la partie A et **grille absolue à 120 et 480 Hz** pendant 60 s (480 Hz : une image de
2,08 ms) ; retard au réveil p50, p90, p99, p99,9, maximum ; réveils en avance ; dérive sur la grille ;
CPU du thread qui attend par seconde ; pour W5, réveils de plus par échéance et CPU des aides. Le
résultat écrit la version du système, du noyau sous Linux, et la marge effective.

**Règle de décision, écrite avant la mesure** (`frame.md` §3.16, point 7 ; étude §6) : par système, si
W1 garde un retard p99 **≤ 250 µs sans dérive** sur la grille à 120 et à 480 Hz, l'attente seule
suffit (`frame.wait.method = park`) ; sinon l'attente propre à la plateforme est obligatoire. Sous
Windows, W5 est jugé par la même règle : tenue, il reste le défaut tant que la crate-frontière de P2
n'existe pas ; manquée, son chiffre est écrit comme limite du repli. Sous Linux, une marge posée qui
réduit le retard p99 au-delà du bruit devient la donnée du défaut de `frame.wait.timer_slack_ns`,
changé par amendement (lecture DEC-130 proposée, question ouverte n° 2).

**Conçu, non mesurable ici.** Toute la partie : aucune machine Windows ni Linux. Elle s'écrit
maintenant dans le banc ; sur la machine de mesure, elle ne produit aucun chiffre.

### Questions ouvertes de la seconde passe (`frame.md`)

1. **`prep-image-par-image`** : le délai entre la fin de l'étage de sortie et le pas suivant a-t-il
   un budget, ou se publie-t-il seulement (lecture de la fiche : publié, le mode sert au rendu hors
   temps réel) ?
2. **Partie « Windows et Linux »** : la marge de minuterie se lit-elle avec DEC-130 (la valeur plus
   rapide au-delà du bruit devient le défaut) ? Et, sous Linux, quelle est « l'attente propre à la
   plateforme » si W1 manque la règle (le design ne la nomme que pour Windows) ?
3. **Partie « Windows et Linux »** : qui vérifie, avant qu'une machine existe, que ces parties se
   compilent (une vérification croisée sur la machine de mesure demande les cibles de Windows et de
   Linux du compilateur, donc de la place sur le disque, DEC-131) ? Recommandé : une vérification
   croisée sans édition de liens, cibles retirées ensuite.

---

## Dépouillement de `prep-frame-attente`, parties A à D (2026-11-18)

Dépouillé par l'agent de mesures, sans relancer le banc. **Les chiffres valent pour cette machine
seulement** : MacBook Pro `Mac14,6`, Apple M2 Max (8 cœurs performance, 4 d'efficacité), 96 Go,
macOS 27.0 build 26A428, secteur branché, mode d'énergie 2, pression thermique 0. Elle n'est pas une
machine de référence (DEC-148). Windows, Linux, Android et les consoles ne sont pas mesurés : la partie
« Windows et Linux » reste **conçue, non mesurée** ; sous macOS seul, `park_timeout` est mesuré.

| | |
|---|---|
| Résultat versé | `bench/resultats/P1/prep-frame-attente.json` |
| Commit | `51bdf39` (arbre détaché `mesures-p1`, propre au début et à la fin, aucun commit pendant la mesure, DEC-124) |
| Chaîne | Rust 1.100.0 (`0ef1bc386`), LLVM 23.1.5 ; programme mesuré en `release`, `opt-level=3`, LTO complète, `codegen-units=1`, `panic=abort`, `target-cpu=apple-m1` (niveau du dépôt) |
| Commande | `T3DD_BENCH_ALLOW_COMPILERS=1 cargo run --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente --` |
| Date, durée | 2026-11-18 ; 10 525 s de mesure (175 min) |
| Exécutions | A : 1 000 attentes par échéance relative (20 tours de 50), grilles à 60, 120, 144 et 240 Hz pendant 60 s ; B : 100 000 réveils par série ; C : 60 s par période ; D : 3 lancements de 21 échantillons ; médiane et dispersion publiées |
| Repos de la machine | **oui pour le banc** (`machine_at_rest: true`) : charge 344 % au début après 70 s d'attente, 369 % à la fin (limite 400 %). **Mais** les relevés de chaque partie montrent d'autres programmes (jusqu'à six processus `node`, une machine virtuelle) : charge de 1 118 % après la partie A au repos, 409 % et 179 % après les deux autres charges, de 100 à 607 % pendant la partie C, 368 % après D. À lire comme « machine qui travaille à côté » (DEC-103), pas comme une machine calme. |
| Contrôles du banc | aucun problème d'intégrité ; aucun compilateur en route ; 0 retour en avance sur toutes les séries |

**Verdict de publication.** Publiable tel quel, avec la mention ci-dessus. Les parties A, B et C ne
changent pas de verdict avec un peu moins de bruit : les retards de la partie A sont **réguliers**
(médiane et p99 presque égaux sur les échéances de 8 à 33 ms), donc un effet du système, pas du
bruit. La **partie D** (débit mémoire) est la plus sensible à des cœurs pris par d'autres programmes
(écarts interquartile de 0,25 à 13 ms aux grands nombres de threads) : elle se remesure au calme
avant d'amender le design.

### Partie A — précision d'une attente (Q-W1, Q-W2, Q-W6)

Retard au réveil de `park_timeout` (W1), échéances relatives, machine au repos (A-repos), en µs :

| échéance | 0,5 ms | 1 ms | 4 ms | 8,33 ms | 16,67 ms | 33,3 ms | 100 ms |
|---|---|---|---|---|---|---|---|
| p50 | 132 | 257 | 1 009 | 2 092 | 4 173 | 5 005 | 4 156 |
| p99 | 148 | 311 | 2 058 | 2 298 | 4 190 | 5 032 | 5 782 |

**Le retard vaut environ un quart de la durée attendue, jusqu'à environ 5 ms** (26 % à 0,5 et 1 ms,
25 % à 4, 8,33 et 16,67 ms), à chaque attente, hors du bruit. W2 (`sleep`) et W4 (`spin_sleep`, les
deux stratégies) font pareil ; aucun retour en avance. Cela ressemble à la marge de regroupement des
minuteries du système pour un thread sans classe de qualité de service : **c'est une lecture, pas
une mesure** (le banc n'a posé aucune classe sur le thread qui attend). Sur la grille absolue de
120 Hz (A-repos), W1 donne un retard de 1,68 ms au p50, 4,0 ms au p99 et 4,2 ms au p99,9 ; à 60 Hz
4,17 ms au p99 ; à 144 Hz 1,75 ms ; à 240 Hz 0,84 ms au p50 et 1,05 ms au p99. **Aucune dérive** sur
aucune des 12 grilles de W1 (« no accumulation », pente de 20 µs par seconde à 120 Hz, 0 grille à
retards croissants) : l'échéance n+1 se calcule bien en nombres entiers depuis `t0`.

**Q-W1 — manquée.** Règle : W1 si, sur A-repos et A-charge, p99 ≤ 250 µs et p99,9 ≤ 1 ms de 1 à 33 ms et
sans dérive. W1 : pire p99 de 11,3 ms (grille à 60 Hz sous A-charge), pire p99,9 de 17,6 ms. Repli
W3 (marge active, plus petite marge à p99 ≤ 50 µs avec ≤ 2 % d'un cœur à 120 Hz) : **aucune marge de
25 à 500 µs ne tient** (pire p99 de 9,1 ms à 24,3 ms selon la marge). Le coût de W3 reste bas (de
0,10 % d'un cœur pour 25 µs à 0,65 % pour 500 µs à 120 Hz), mais ce n'est pas lui qui limite : une
marge de 500 µs ne ramène le retard à presque rien (p50 0 µs, p99 55 µs) qu'à l'échéance de
1 ms, et au prix de 36 % d'un cœur ; à 4 ms, W3-500 est encore en retard de 384 µs au p50 et de 4,5
ms au p99. Une marge qui suffit demande d'être au moins égale au retard (jusqu'à 5 ms) : trop cher.
La règle donne donc : **W1 quand même, sa précision écrite comme limite** — ici une limite
de l'ordre de 25 % de l'attente jusqu'à environ 5 ms de retard, pas de 250 µs. W4 ne bat W3 nulle
part et ne peut pas être interrompue : elle reste un témoin.

**Q-W2 — publiée.** Sous charge pleine (A-charge-12, tous les cœurs) le p99 de W1 est de 2,6 à 13,2
ms ; toutes les séries dépassent 1 ms, y compris au repos. La règle dit alors : le design note que
le conducteur demande la classe de qualité de service la plus haute, et la mesure est refaite avec
elle. Le banc ne l'a pas posée ; `bench/prep-commandes-reveil` pose pourtant des classes par une
bibliothèque sûre (réveilleur en `critical`), donc le moyen existe déjà dans le dépôt : **c'est la
première remesure à faire**.

**Q-W6 — ni confirmée ni infirmée nettement.** Stratégie « céder le cœur » contre « indication de
boucle » de `spin_sleep` : p99 plus bas pour l'indication dans 5 séries sur 11 au repos, 9 sur 11
sous A-charge, 10 sur 11 sous A-charge-12 ; les coûts CPU sont presque égaux. Sous charge l'indication
est un peu meilleure, ce qui va dans le sens du conseil d'Apple, mais les retards sont de l'ordre de
la milliseconde dans les deux cas, donc la différence est petite devant la cause principale.

### Partie B — réveil par un autre thread (Q-W3, Q-W4)

100 000 réveils par série ; coût côté réveilleur en ns (moyenne des 99 % plus rapides, moins
l'horloge, 41 ns le pas), latence du réveil en µs :

| | conducteur endormi, réveilleur au repos | endormi, réveilleur qui calcule | éveillé, au repos | éveillé, calcule |
|---|---|---|---|---|
| B1 `unpark` : coût | 1 187 | 1 582 | 119 | 68 |
| B1 : latence p50 / p99 / p99,9 | 5,8 / **43,4** / 726 | 7,3 / **53,4** / 765 | — | — |
| B2 canal : coût | 1 574 | 1 976 | 191 | 77 |
| B3 verrou et condition : coût | 1 396 | 1 880 | 188 | 157 |
| B3 : latence p99 | 94,1 | 48,5 | — | — |

**Q-W3 — manquée sur les deux coûts.** La règle (latence p99 ≤ 50 µs, coût ≤ 1 µs endormi, ≤ 50 ns
éveillé) : latence 43,4 µs réveilleur au repos mais 53,4 µs réveilleur occupé ; coût 1,19 à 1,58 µs
endormi (seuil 1 µs), 119 et 68 ns éveillé (seuil 50 ns). La règle prévoit : le design réduit les
réveils et publie le chiffre (le réveil « seulement sur demande » y est déjà). **Q-W4 — B1 reste.**
B2 et B3 ne sont pas plus rapides que B1 : les huit comparaisons sont dans le bruit, avec B1 le
plus bas en valeur dans chacune ; B2 prend un verrou d'après le source, B3 a une queue plus longue
(p99 de 94 µs endormi, au repos). B2 n'est donc pas à reconsidérer.

### Partie C — le coût d'un processus qui dort (Q-W5)

| période d'attente | CPU du processus par seconde | changements de contexte par s | CPU par réveil |
|---|---|---|---|
| aucune (sans fin) | 0,27 µs | 0 | — |
| 10 s | 1,25 µs | 0,09 | non lu (6 réveils sur 60 s) |
| 1 s | 12,1 µs | 1,05 | 11,3 µs |
| 100 ms | 108,6 µs | 10,1 | 10,8 µs |
| 16,67 ms | 419,5 µs | 62,5 | 6,7 µs |
| 8,33 ms | 714,6 µs | 122,3 | 5,8 µs |

**Q-W5 — le seuil de C-5 est tenable** : à un réveil par seconde, le processus consomme 12,1 µs de
CPU par seconde, 1,2 % du seuil de 1 ms par seconde ; un réveil coûte de 5,8 à 11,3 µs de CPU. Les
seuils en comptes ne bougent pas, le seuil en temps non plus. Pour mémoire : un conducteur qui se
réveille à chaque pas de 120 Hz consomme 0,71 ms de CPU par seconde (0,07 % d'un cœur) rien qu'en
attendant.

### Partie D — débit mémoire du processeur (Q-W7), 10⁶ entités

| threads | D1 relire deux états, écrire le troisième : temps par passe | D2 publier 64 octets par entité : temps |
|---|---|---|
| 1 | 2,69 ms (54 Go/s) | 3,15 ms (38 Go/s) |
| 3 | 1,70 ms | 1,44 ms |
| 5 | 1,23 ms | **1,22 ms** (le plus rapide, 99 Go/s) |
| 6 | **1,21 ms** (le plus rapide, 119 Go/s) | 1,33 ms |
| 8 (workers de frame, cœurs performance) | 1,98 ms (écart interquartile 0,67 ms) | **1,68 ms** (écart 0,25 ms) |
| 12 | 10,1 ms | 11,8 ms |

**Q-W7 — manquée, avec réserve.** Voie « processeur à chaque image » à 10⁶ entités : 2,69 ms sur un
thread, 1,98 ms sur les 8 workers de frame ; à 120 images par seconde, cela fait 237 ms par
seconde de temps réel (23,7 % de chaque seconde, sur 8 threads), 145 ms par seconde au mieux
(6 threads). La publication à 10⁶ entités : **1,68 ms sur les 8 workers, au-dessus du seuil de
1,5 ms** (+12 %), soit 20 % d'un pas à 120 par seconde (le design écrit 18 %). Le débit ne monte
plus au-delà de 5 à 7 threads et **s'effondre à 11 et 12** (D1 : 20 puis 14 Go/s) : tous les cœurs
pris, les threads se gênent. Avec 3 threads, D2 tient déjà (1,44 ms), avec 5 aussi (1,22 ms). La
réserve : d'autres programmes prenaient des cœurs pendant D (charge de 368 % après), ce qui
pénalise le plus les nombres de threads proches du nombre de cœurs ; le chiffre à 8 threads se
remesure au calme.

### Ce que ces mesures n'ont pas dit

- l'effet d'une classe de qualité de service sur la partie A (non posée, la règle de Q-W2 la demande) ;
- Windows, Linux, Android et les consoles : la partie « Windows et Linux » reste conçue, non
  mesurée ; le retard d'un quart de l'attente est celui de macOS, aucun chiffre d'un autre système ;
- la cadence d'affichage (P2) ;
- Q-W7 sur une autre machine : le point de saturation à 5–7 threads est celui d'un M2 Max.

### Ce que ces mesures obligent à changer dans les designs

Voir le message de remise : amendements proposés pour `frame.md` (§3.5, §3.9, §9) et pour
`commandes.md` (le seuil de réveil, qui lit le même appel). `ordonnanceur.md` : la partie D de sa
demande (bibliothèques de tâches) n'a aucun rapport avec ces chiffres ; seul le choix d'une classe
pour le conducteur (partie A du banc `prep-ordonnanceur`, non versé) peut les expliquer.

### Ce qui reste à mesurer

1. **Partie A avec le conducteur en classe de qualité de service la plus haute** (le moyen sûr existe
   dans `bench/shared`) : dit si le retard d'un quart de l'attente disparaît. À faire en premier : tous
   les autres choix du conducteur en dépendent.
2. **Partie D au calme** (quelques minutes), pour fixer le nombre de threads de la publication.
3. **Parties « Windows et Linux »** : une machine qui les exécute.
