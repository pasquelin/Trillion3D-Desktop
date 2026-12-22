# Banc — prep-ordonnanceur

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` le 2026-11-17
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, parties A à F : la demande fait foi).
Il ne mesure que des bibliothèques tierces et des appels de la plateforme passés par elles :
aucune logique du moteur (ni graphe de frame, ni file de travail, ni boucle de workers à
nous), aucun `unsafe` écrit dans le banc. Il n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-S1 à Q-S10 de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`[à mesurer : prep-ordonnanceur …]`) |
| **Chantier d'introduction** | P1 |
| **Commandes** | depuis la racine du dépôt, dans un Terminal au premier plan (voir « Commandes de la mesure ») : la mesure principale (parties A, A5, B, B4, C, D, E, F), puis, **le mode basse consommation basculé par le mainteneur**, la seconde moitié de la partie E (E2) ; depuis le 2026-11-18, la seconde passe de la demande (C4, C5, D2nd) et les remesures d'avant la porte (au calme, lancements bridés, E2 sur secteur), chacune sa commande (« Seconde passe » et « Remesures ») |
| **Sorties** | `bench/resultats/P1/prep-ordonnanceur.json` (mesure principale) et `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` (E2), mesurés le 2026-11-18 sur `51bdf39` ; `prep-ordonnanceur-tour2.json` (seconde passe), `prep-ordonnanceur-calme.json`, `prep-ordonnanceur-bride-au-lancement-utility.json`, `prep-ordonnanceur-bride-au-lancement-background.json`, `prep-ordonnanceur-basse-consommation-secteur.json` (remesures), pas encore mesurés ; sorties brutes (un JSON par lancement du programme mesuré, journaux de build, rapports `--timings`) dans `bench/resultats/brut/prep-ordonnanceur/<date>/`, ignoré par git |
| **Durée** | estimée, pas mesurée : mesure principale 30 à 45 min (build, pause d'une minute, attente réglée, environ 29 min de mesure) ; E2 environ 4 min ; seconde passe et remesures : voir « Durée » |

**Résultats.** La mesure principale et E2 sont mesurés (commit `51bdf39`, versés en `6312072`) ;
leur dépouillement est dans la demande. La seconde passe et les remesures ne sont pas encore
mesurées : aucun de leurs chiffres n'est publié avant la mesure réelle, lancée après la
relecture complète du code (DEC-078) et la conformité. Les essais à blanc faits à l'écriture ne
sont pas des mesures et ne sont pas versés.

## Ce que le banc mesure

Pour l'ordonnanceur du moteur, avant son code : où le système place un thread selon sa
classe (A, A5), ce que coûte un réveil et si l'étalonnage prévu au démarrage est juste (B,
B4), les files de référence (C), la vitesse de deux bibliothèques de tâches comme barre à
franchir (D), le coût et la stabilité de la lecture de la topologie et de l'état d'énergie,
mode basse consommation compris (E, E2), et le poids des dépendances du design (F). Pour
chaque partie, la règle de la demande est appliquée par la commande et écrite dans le
résultat (`result.verdicts`), avec les chiffres qu'elle lit.

Il ne mesure pas : le code de l'ordonnanceur (sa file fixe, son graphe, son sommeil : banc
annoncé `bench/ordonnanceur`, demande « Ce qui se mesure après l'implémentation ») ; une
autre machine que la machine de mesure (demande, « Conçu, non mesuré ») ; l'étiquette
d'affinité, la recommandation de taille d'un groupe de travail, la numérotation des cœurs
(demande, « Ce qui n'est pas demandé »).

### Structure

| Dossier | Rôle |
|---------|------|
| `bench/prep-ordonnanceur/` (`src/main.rs`, `params.rs`, `rules.rs`, `weight.rs`) | la commande : réglages, build du programme mesuré, lancements partie par partie, partie F, règles de la demande ; la partie « machine » vient de `bench/shared` (`bench-runner`), non recopiée |
| `probe/` | le programme mesuré (`prep-ordonnanceur-probe`), bâti en release au niveau `apple-m2`, lancé une ou plusieurs fois par partie ; chaque lancement écrit un JSON dans le dossier brut |
| `weight/` | le témoin de la partie F (trois jeux de features) ; jamais bâti en place : la commande le copie sous `target/` |

Trois projets Cargo hors du workspace, chacun avec son `[workspace]` et son `Cargo.lock`.

### Versions

Celles de la demande, épinglées (`=`) dans `probe/Cargo.toml` et `weight/Cargo.toml`, figées
par les `Cargo.lock`, toutes compilées avec la toolchain 1.100.0 (DEC-118 ; la demande dit
encore 1.99.1, voir « Écarts à la demande ») :

| Paquet | Version | Options | Licence |
|--------|---------|---------|---------|
| `gdt-cpus` | 0.2606.1 | `default-features = false` | MIT OR Apache-2.0 |
| `objc2-foundation` | 0.3.2 | `default-features = false`, `std`, `NSThread`, `NSObjCRuntime`, `NSProcessInfo` | MIT |
| `objc2` | 0.6.5 | `default-features = false`, `std` | MIT |
| `sysctl` | 0.7.1 | défaut | MIT |
| `rayon-core` | 1.13.0 | défaut | MIT OR Apache-2.0 |
| `chili` | 0.2.1 | défaut | MIT OR Apache-2.0 |
| `crossbeam-deque` | 0.8.8 | défaut | MIT OR Apache-2.0 |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 |
| `crossbeam-utils` | 0.8.23 | défaut | MIT OR Apache-2.0 |
| `stats_alloc` | 0.1.10 | défaut | MIT |
| `serde_json` | 1.0.154 | défaut | MIT OR Apache-2.0 (écriture des résultats) |
| `forte` | 1.0.0-beta.2 | défaut | MIT OR Apache-2.0 (seconde passe, D2nd ; la dernière publiée sur crates.io le 2026-11-18, la même que le design a lue) |
| `bevy_tasks` | 0.20.1 | `default-features = false`, `multi_threaded` | MIT OR Apache-2.0 (seconde passe, D2nd ; l'option qui lui donne ses threads) |
| `st3` | 0.4.1 | défaut | MIT OR Apache-2.0 (seconde passe, C4 et C5 : la file de vol à capacité fixe) |

Seconde passe : ce que les trois paquets tirent sous macOS (`cargo metadata`, plateforme
`aarch64-apple-darwin`, relevé le 2026-11-18) : `async-channel`, `async-executor`, `async-task`,
`atomic-waker`, `concurrent-queue`, `event-listener`, `event-listener-strategy`, `fastrand`,
`futures-core`, `futures-io`, `futures-lite`, `parking`, `pin-project-lite`, `equivalent`
(Apache-2.0 OR MIT) ; `bevy_platform`, `critical-section`, `hashbrown`, `lazy_static`,
`portable-atomic`, `proc-macro2`, `quote`, `syn`, `rustc_version`, `semver`, `serde`,
`serde_core` (MIT OR Apache-2.0) ; `derive_more`, `derive_more-impl`, `slab`, `spin` (MIT) ;
`foldhash` (Zlib) ; `atomic-wait` (BSD-2-Clause) ; `unicode-ident` ((MIT OR Apache-2.0) AND
Unicode-3.0) : toutes dans la liste blanche. `cargo deny check bans licenses sources`
(cargo-deny 0.21.0, `deny.toml` du dépôt) sur un projet d'essai qui tire les trois, toutes
plateformes et toutes options : **bans ok, licenses ok, sources ok** ; puis sur le programme mesuré
par `tools/check.sh bench` (résultat dans le message du lot). `forte` et `st3` ont du code
`unsafe` chez eux ; aucun dans le banc (`unsafe_code = "forbid"`).

`cargo deny check bans licenses sources` (cargo-deny 0.21.0) avec le `deny.toml` du dépôt,
refait par `tools/check.sh bench` sur les trois projets le 2026-11-17, avec Cargo 1.100.0 :
**bans ok, licenses ok, sources ok** pour chacun. Un avertissement, pas une erreur, pour le
programme mesuré et le témoin : deux versions de `syn`. La 2.0.119 est tirée par
`enum-as-inner`, que `sysctl` tire sur toutes les plateformes, et aussi par `windows-implement`
(dépendance de `gdt-cpus` sous Windows seulement) ; la 3.0.10, par `thiserror-impl`, que
`sysctl` tire aussi. Le `Cargo.lock` du programme mesuré nomme en plus `serde_derive` (qui
prendrait `syn` 3) : `serde_core` ne le demande que sous une condition de plateforme qui n'est
jamais vraie, et il n'est pas bâti ; le témoin n'a pas de `serde`. Le graphe du programme
mesuré sous macOS compte 30 paquets, le programme compris (`cargo tree --locked -e normal
--target aarch64-apple-darwin --prefix none`, chaque paquet une fois) ; celui du témoin, 14 en
(a), 15 en (b) et 18 en (c) (même commande, avec `--features` de la variante) ; recomptés avec
Cargo 1.100.0, inchangés.

Le résultat écrit les versions résolues et leurs licences (`result.resolved_versions`).

### Aucun `unsafe` chez nous

Tout passe par des interfaces sûres : la classe d'un thread par
`gdt_cpus::set_thread_priority`, sa relecture par
`NSThread::currentThread().qualityOfService()`, l'état d'énergie par `NSProcessInfo`, les clés
de topologie par `sysctl`, le comptage des allocations par `stats_alloc` (l'allocateur global
se déclare `static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;`, une référence
partagée, sans `unsafe`). Le numéro du cœur courant n'a pas d'interface sûre : la partie A
reconnaît le type de cœur à la vitesse (méthode de la demande). Le bridage de A5 passe par la
commande du système `taskpolicy`, qui lance le programme mesuré : elle ne touche qu'à ce
processus, jamais aux réglages du système.

Pièges connus du contrôle de conformité : il refuse le suffixe `_unchecked` et prend
`&'static mut` pour un `static mut`. Le banc n'emploie ni l'un ni l'autre ; aucune forme
mesurée n'en a été désavantagée (aucune fonction `_unchecked` des bibliothèques mesurées
n'est appelée).

## Partie A — où le système place un thread selon sa classe

**Question.** Classe des workers de frame, de service et des travaux de fond ; le
tourniquet POSIX 47 face à la classe interactive ; le processus bridé (A5).

**Méthode.** Chaque thread exécute un noyau de multiplications-additions qui ne touche pas la
mémoire, par tranches de `A_SLICE_US` de temps réel (200 µs par défaut, 2 000 µs pour `calm`),
et note les itérations de chaque tranche. Une tranche est classée « performance » ou
« efficacité » par la plus proche (écart absolu) de deux vitesses de référence. Une tranche qui
dure plus de deux fois le temps demandé (`A_INTERRUPT_FACTOR`) est « interrompue » (le thread a
quitté son cœur) : non classée, sa vitesse compte quand même dans les vitesses du thread.

**Étalonnage.** Les trois méthodes de la demande (amendée le 2026-11-17), essayées dans cet
ordre :

1. un thread seul en classe interactive (référence « performance ») et un thread seul en
   classe arrière-plan (référence « efficacité »), noyau `chain` (la chaîne dépendante) ;
2. mêmes références, noyau `throughput` (le noyau de débit) : 64 multiplications-additions
   indépendantes par itération (seize vecteurs de quatre, tenus en registres), dont la
   vitesse suit le nombre d'unités de calcul du cœur et non la seule latence ;
3. étalonnage « saturé » avec le même noyau : autant de threads interactifs que de
   processeurs logiques (`A_SATURATION_THREADS`, `auto`), tous les cœurs occupés ; les
   vitesses des tranches sont coupées en deux groupes par la coupure qui laisse le moins de
   dispersion dans chacun (sur le logarithme de la vitesse) ; la médiane du groupe rapide est
   la référence « performance », celle du groupe lent la référence « efficacité ». La part
   des tranches du groupe lent est publiée.

La première qui sépare d'au moins 1,5 (`A_LEAST_SEPARATION`, seuil de la demande) est
gardée ; toutes celles qui ont été essayées sont publiées (`calibrations`), avec le noyau
retenu (`kernel_used`). Si aucune ne sépare, la partie A s'arrête et le dit (« méthode
inopérante »), et le repli s'applique. `T3DD_PREP_ORDONNANCEUR_A_KERNEL=chain` et
`T3DD_PREP_ORDONNANCEUR_A_SATURATION_THREADS=0` rendent la première méthode seule. Les
chiffres d'essai à blanc qui ont fait choisir cet ordre (rapport de 1,00 entre les deux
threads seuls, de 3,8 à 4,0 tous cœurs occupés, pris en 1.99.1 sur le commit `79544ad`, que
cite la demande ; à l'essai sur `dd6f5e5` en 1.100.0 : 1,00 et 1,01 seuls, 4,02 tous cœurs
occupés) sont **indicatifs** : des essais sur machine chargée, pas des mesures.

**Charges.** N threads identiques, N ∈ {1, 4, 8, 12, 16}, 10 s de mesure après 2 s
d'échauffement, une pause d'une seconde entre deux séries, pour chaque mode ; les séries
(mode × N) tournent dans un ordre tiré de la graine `ORDER_SEED`, écrite dans le résultat
(`order_seed`), pour qu'aucun mode ne passe toujours le premier :

| Mode | Comment (niveau de `gdt-cpus` 0.2606.1) |
|------|-----------------------------------------|
| `none` | thread créé par `std::thread`, rien d'autre |
| `interactive` | `Highest` (interactive, décalage 0) |
| `interactive-4` | `AboveNormal` (interactive, décalage −4) |
| `user-initiated` | `Normal` |
| `default` | `BelowNormal` |
| `utility` | `Lowest` |
| `background` | `Background` |
| `round-robin-47` | `TimeCritical` (tourniquet POSIX 47) |

Puis le mélange « moteur » : 8 interactifs + 4 utilitaires, puis 8 interactifs + 4
arrière-plan, chacun à côté d'une série de ses 8 threads interactifs seuls (`frame-alone`),
contre laquelle il se lit. De quel côté passe cette série, avant ou après son mélange, est
tiré une fois par mélange d'une suite à part, dérivée de la graine `ORDER_SEED` (et non de
celle qui mélange les modes) : aucun mélange ne passe toujours juste après sa série
« seuls ». La série « seuls » dit à côté de quel mélange elle a tourné
(`beside`) et de quel côté (`side`) ; l'ordre des mélanges et de leurs séries est publié
(`mix_order`).

**Ce qui se mesure.** Par mode et par N : part des tranches sur cœur performance (par thread
et en tout), itérations par seconde (médiane, p10 et dispersion par thread, et sur toutes les
tranches mises ensemble), migrations apparentes (changement de type entre deux tranches
classées), tranches interrompues, tranches par seconde ; la classe relue par
`objc2-foundation` au début et à la fin de chaque thread, ce que `gdt-cpus` dit avoir
appliqué, et les poses en échec de chaque série et de chaque rôle (`pose_failures` : voir
« Protocole », une règle qui lit une série en échec rend « non mesuré »). Le test
`platform::tests::a_posed_class_reads_back` vérifie le fait que la demande demande de confirmer
(classe posée par `gdt-cpus`, relue par `NSThread`).

**Règle de décision** (recopiée de la demande telle que DEC-130 l'a réécrite le 2026-11-18 :
entre deux options mesurées, aucun seuil relatif, celle qui gagne au-delà du bruit de DEC-103
l'emporte, quelle que soit la taille du gain ; dans le bruit, le repli ; les budgets absolus ne
changent pas) :
- Classe des workers de frame : la classe interactive (0), sauf si le tourniquet 47 donne
  **à la fois** une part sur cœur performance au moins égale à N = 8 **et** une vitesse
  p10 par thread meilleure au-delà du bruit, quel que soit le gain (DEC-130) ; même alors, la classe du système
  reste le défaut (réponse du mainteneur à la question 2, DEC-108) : le tourniquet reste un
  réglage de `tasks.frame_class`, et son chiffre est publié.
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

**Le verdict est la lecture par DEC-130** (`verdict`, le même que `dec_130`), comme la demande
le dit (« c'est elle qui décide ») : le tourniquet remplit la condition si sa part sur cœur
performance est au moins l'interactive et sa vitesse p10 par thread meilleure au-delà du bruit,
quel que soit le gain (`dec_130.round_robin_meets_the_condition`) ; sinon, et dans le bruit,
l'interactive reste. La classe de service : utilitaire si les threads de frame ne ralentissent
pas au-delà du bruit, quel que soit l'écart ; plus lents au-delà du bruit, arrière-plan si ses
threads avancent. `decided_by` dit ce qu'écrit la demande. Les budgets absolus restent : une
tranche par seconde pour l'arrière-plan, 90 % pour l'orientation du service.

Lecture faite par la commande : la vitesse p10 se lit sur **les p10 des threads** : le
10ᵉ centile des tranches de chaque thread, et les deux séries comparées sont ces 8 p10, un par
thread, en `interactive` et en `round-robin-47` à N = 8 ; le gain est l'écart de leurs
médianes, et le bruit (DEC-103), deux fois le plus grand de leurs écarts interquartiles. Pas
l'écart interquartile des tranches mises ensemble, qui dit la dispersion d'une tranche de
`A_SLICE_US`, et peut couvrir l'écart que lisent les médianes (indicatif, à l'essai sur `dd6f5e5`,
machine chargée à 900 % : deux fois cet écart valait 106 % de la vitesse p10 interactive à
N = 8, contre 0,94 M it/s, 0,75 %, pour les p10 des threads). Les p10 des threads sont publiés
(`thread_p10s`), avec l'écart et le seuil du bruit (`noise`) ; les tranches mises ensemble, à
côté, sans être lues (`pooled_slices_not_read`). La baisse du mélange se lit sur **les médianes
des threads de frame** : la vitesse de chaque thread est la médiane de ses tranches, et les
deux séries comparées sont ces 8 médianes, une par thread, dans le mélange et dans sa série
« seuls » (`beside`) ; la baisse est l'écart de leurs médianes, et le bruit (DEC-103), deux
fois le plus grand de leurs écarts interquartiles. Pas l'écart interquartile des tranches mises
ensemble : la médiane comparée est celle de quelque 400 000 tranches, alors que leur écart
interquartile dit la dispersion d'une tranche de `A_SLICE_US`, assez large pour couvrir une vraie
baisse et la faire passer « dans le bruit », dont le repli vaut le verdict passant (relecture
du 2026-11-17). La dispersion des médianes est publiée (`frame_thread_medians` : nombre,
minimum, quartiles, médiane, maximum, écart interquartile, pour chaque série), avec l'écart et
le seuil du bruit (`noise`) ; les tranches mises ensemble sont publiées à côté, sans être lues
(`pooled_slices_not_read`). La baisse du mélange arrière-plan, publiée, se lit de la même
façon. Si aucune des deux conditions de la règle de service ne tient, la règle ne répond pas :
le résultat le dit et applique le repli. Une mesure refuse des réglages qui ôtent une série
que la règle lit (N = 8 et N = 4, les modes `interactive`, `round-robin-47` et `utility`, le
mélange de 8 threads de frame et 4 de service : `A_MIX_FRAME_THREADS` = 8 et
`A_MIX_SERVICE_THREADS` = 4, que lisent aussi A5 et la règle du processus bridé).

**A5 — processus bridé.** Le mélange 8 interactifs + 4 utilitaires, relancé deux fois avec
le programme mesuré sous un plafond posé par `taskpolicy` : `taskpolicy -b` (arrière-plan)
et `taskpolicy -c utility` (plafond de classe utilitaire), dans un ordre tiré de la même
graine. Les tranches sont classées avec les références et le noyau de la partie A du même
lancement (A5 exige A). Mesuré pour chaque thread : la classe relue au début et à la fin,
la part sur cœur performance, la vitesse p10. **Règle** : si les threads relisent toujours
« interactive » (au début **et** à la fin de chaque thread de frame) alors que leur vitesse
tombe à celle des cœurs efficacité (la médiane de leurs tranches est plus proche de la
référence « efficacité »), le design ajoute la détection du bridage aux faits qu'il lit ;
sinon la relecture de classe suffit. Si la partie A est inopérante (aucune référence), le
repli de la demande s'applique : la relecture de classe seule.

## Partie B — coût d'un réveil

**Candidates.** B1 `std::thread::park` / `Thread::unpark` ; B2
`crossbeam_utils::sync::Parker` (témoin négatif : verrou et variable de condition) ; B3
attente active sur une valeur atomique avec `std::hint::spin_loop` (le plancher, à cœur
plein).

**Protocole.** Le dormeur annonce qu'il va dormir, puis dort ; le réveilleur le voit, attend
le temps demandé (le dormeur dort depuis ce temps), lit l'horloge, le réveille, relit
l'horloge (coût de l'appel) ; le dormeur lit l'horloge dès qu'il tourne (latence, sur
l'horloge monotone unique du processus). Le réveilleur passe la dernière milliseconde
(`B_WAKER_SPIN_US`) de son attente à tourner, pour être éveillé, et non en train de se
réveiller lui-même, au moment du réveil. Paires de classes (réveilleur → dormeur) : frame →
frame (interactive → interactive), frame → service (interactive → utilitaire), service →
frame. Les cas (paire × durée × primitive), puis les rafales, tournent dans un ordre tiré de
la graine `ORDER_SEED`, écrite dans le résultat. Allocations par réveil : celles de tout le
processus pendant les réveils gardés, divisées par leur nombre.

**Nombre de réveils.** Des réglages, aux défauts de la demande : 100 000 réveils à 50 µs,
20 000 à 1 ms, 1 250 à 16 ms et 100 à 200 ms (`B_WAKES`, un nombre par durée de
`B_SLEEPS_US`, dans le même ordre), après 100, 100, 10 et 5 réveils d'échauffement non gardés
(`B_WARMUP_WAKES`) : une vingtaine de secondes par cas. Un centile que le nombre de
réveils ne permet pas de lire (moins de 10 réveils au-delà : le p99 de 100 réveils, le p99,9
de moins de 10 000) est publié comme **indicatif**, et aucune règle ne le lit.

**Rafales** (B1 seulement, tout interactif) : un réveilleur réveille k ∈ {1, 2, 4, 7}
dormeurs endormis depuis 1 ms, (a) tous d'un coup (`burst`), (b) en chaîne (`chain` :
chaque réveillé réveille le suivant) ; 5 000 rondes après 100 d'échauffement ; mesuré : le
temps entre le premier appel du réveilleur et le moment où le dernier dormeur tourne.

**Ce qui se mesure.** Durée de l'appel côté réveilleur (ns : p50, p99, max et le reste),
latence jusqu'au réveillé (ns), allocations par réveil, temps jusqu'à ce que les k tournent.
Le coût de deux lectures de l'horloge à la suite (10 000 paires) est publié à côté
(`clock_overhead_ns`), jamais soustrait.

**Règle de décision** (recopiée de la demande amendée) :
- Primitive de sommeil : B1 si elle tient ≤ 5 µs au p99 côté réveilleur, sans
  allocation ; ce p99 est le pire des trois paires aux durées de 50 µs, 1 ms et 16 ms (le
  p99 de 100 réveils à 200 ms est indicatif, publié à part). B2 est écartée quel que soit
  son temps (verrou sur le chemin d'une frame, `docs/regles/07-conventions-rust.md`). Si B1 dépasse, le
  design le dit et la question devient un dossier de crate-frontière (DEC-083), sans rien
  décider ici.
- Durée de rotation avant sommeil : le design ne la fixe plus par un nombre (DEC-105) ; il
  l'étalonne au démarrage sur la machine où il tourne (§3.9 du design), et la plafonne par
  une fraction de la période d'image visée (1/256 par défaut). Ce banc dit si ce plafond
  est au-dessus du p99 d'un réveil, à la période de 120 images par seconde (DEC-116 : 1/256
  donne 33 µs) ; s'il est dessous, le défaut passe à 1/128. Ce banc dit si l'étalonnage est
  juste : voir B4 ci-dessous. Pour les workers de service sur une machine à cœurs lents : 0
  (aucune rotation) sauf si leur latence de réveil dépasse 1 ms au p50.
- Politique de réveil (`tasks.wake_policy`) : « en chaîne » si le temps pour que 7 workers
  tournent n'est pas plus long que « d'un coup » au-delà du bruit (DEC-130) ; sinon « d'un
  coup » jusqu'au nombre de tâches poussées.
- **Repli si dans le bruit** : B1, étalonnage gardé pour la frame et 0 pour le service,
  réveil en chaîne.

**Le verdict de la politique de réveil est la lecture par DEC-130** (`verdict`, le même que
`dec_130`) : des deux, celle dont les 7 workers tournent tous plus tôt au-delà du bruit est
prise, quel que soit l'écart ; dans le bruit, le repli, la chaîne ; avec `dec_130_rule` et
`decided_by`.

Lectures faites par la commande : la primitive lit le pire p99 de l'appel de B1 sur les
trois paires à 50 µs, 1 ms et 16 ms, chacun lisible à son nombre de réveils ; s'il en manque
un, ou s'il n'est qu'indicatif, la règle ne tranche pas et dit lequel ; les cas à 200 ms
sont publiés à part (`indicative`). « Sans allocation » (`allocates`) se lit, lui, sur tous
les cas de B1 : toutes les paires à toutes les durées mesurées, **200 ms compris** (une
allocation se compte quel que soit le nombre de réveils : la demande dit « sans
allocation » sans durée) ; un cas dont le nombre d'allocations manque compte comme un cas
qui alloue. Le plafond se lit contre la latence p99 frame → frame après **1 ms** de
sommeil : la demande ne le change pas quand B4 passe à 50 µs, et la
commande le lit à part (une constante pour chacun). Le texte du verdict reprend la cadence
et la fraction réglées (`FRAME_RATE`, `SPIN_FRACTION_DENOMINATOR`). La rotation du service
se lit sur le pire p50 frame → service des durées mesurées dont le p50 est lisible à son
nombre de réveils (au moins 10 réveils au-delà, donc 20) ; les autres sont publiées comme
indicatives (`indicative`) ; si aucune n'est lisible : « non mesuré ». La politique compare
les médianes à 7 dormeurs, bruit compris. Une mesure refuse des réglages qui ôtent une série
que ces lectures prennent (B1, les trois paires, les durées de 50 µs, 1 ms et 16 ms, 7
dormeurs).

**B4 — l'étalonnage au démarrage.** Deux threads fraîchement créés, de classe interactive, se
réveillent l'un l'autre par `park`/`unpark`, 200 et 400 allers et retours à chaque démarrage
(`B4_ROUND_TRIPS` ; une mesure refuse une liste sans 200 et 400). **Un lancement du programme
mesuré par nombre d'allers et retours** : chaque étalonnage d'un démarrage tourne dans un
processus neuf (le programme mesuré refuse plus d'un nombre par lancement), et non le second
juste après le premier dans le même processus, où il tournerait à chaud (bibliothèque déjà
chargée, mécanique de sommeil déjà servie, cœurs déjà réveillés) : le design étalonne une fois,
au démarrage de son processus, c'est ce que la règle lit. Un ordre alterné dans un même
processus ne ferait que partager ce biais entre les deux nombres, sans l'ôter. Avec la seconde
méthode (« Remesures », B4), un démarrage lance chaque paire d'un nombre et d'une méthode,
quatre lancements ; la liste des paires tourne d'un cran d'un démarrage au suivant ((200, dos à
dos), (200, court sommeil), (400, dos à dos), (400, court sommeil), puis la même commençant à la
deuxième…), pour qu'aucune paire ne passe toujours juste après le lancement d'une autre ; chaque
démarrage publie cet ordre (`launch_order`, chaque paire `round_trips` et `asleep_us`) et le numéro de processus de chaque lancement
(`processes`). Chaque réveil est mesuré de l'envoi au réveillé sur l'horloge commune. Valeur
étalonnée : la médiane, ou le 10ᵉ centile si le p90 dépasse 4 fois la médiane ; plafonnée par
1/256 de la période d'image à 120 par seconde (la valeur plafonnée est publiée, la comparaison
se fait **avant** le plafond). Durée : de la création des deux threads à leur fin. 30
démarrages sur la machine telle qu'elle est, puis 30 sous une charge que le banc ajoute
lui-même : autant de threads qui calculent sans classe posée que de processeurs logiques
(`B4_LOAD_THREADS`), lancés une seconde avant (`B4_LOAD_SETTLE_MS`) et arrêtés après. La charge
est surveillée : finie avant le premier démarrage chargé ou après l'un d'eux, la mesure
échoue ; une limite (`B4_LOAD_LIMIT_S`) plus courte que le délai de départ est refusée.
**Règle** (recopiée de la demande amendée) : l'étalonnage est gardé si, sur machine calme,
il tombe à ± 30 % de la médiane de B1 frame → frame après 50 µs dans 90 % des démarrages et
dure moins de 20 ms ; sinon le design passe à 400 allers et retours ; si cela ne suffit pas,
le design le dit par amendement, avec l'écart mesuré à 50 µs et à 1 ms. Le banc publie
aussi la part des démarrages où le 10ᵉ centile a remplacé la médiane, et l'écart entre ce
centile et la médiane de B1. **Repli si dans le bruit** : étalonnage gardé.

Lecture faite par la commande : la règle de bruit d'abord (la médiane des valeurs étalonnées
à 200 allers et retours, sur machine calme, contre la médiane de B1 frame → frame après
50 µs, et deux fois le plus grand de leurs écarts interquartiles). La règle de bruit ne
couvre que l'écart, pas la durée : dans le bruit, l'étalonnage n'est gardé que s'il dure
moins de 20 ms dans au moins 90 % des démarrages calmes (`share_under_the_duration`) ; sinon,
et hors du bruit, les autres cas, dans l'ordre de la règle. Ce que donnerait la lecture
« ± 30 % dans 90 % des démarrages et moins de 20 ms » sans la règle de bruit est publié à
côté, sans verdict (`without_the_noise_rule`). Les étalonnages de
chaque démarrage sont retrouvés par leur nombre d'allers et retours, pas par leur place.
L'écart à la médiane de B1 après 1 ms est publié à côté. B4 exige B dans le même lancement
pour sa comparaison (sinon : « non mesuré »). Les démarrages « calmes » ne comptent comme tels
que sur une machine au repos autour d'eux, jugée comme `bench-runner` juge un lancement, par
sa règle même (`Context::not_at_rest_around`, `calm_machine`) : pas un essai à blanc ; avant la
partie et juste après ces démarrages, la charge des autres programmes sous
`T3DD_BENCH_LOAD_LIMIT_PERCENT`, la pression thermique au plus
`T3DD_BENCH_THERMAL_PRESSURE_LIMIT`, ni compilateur, ni Cargo, ni autre banc ; une charge non
lue, ou une pression thermique dont la lecture a échoué, n'est jamais au repos ; une pression
que le système ne donne pas (Windows, Linux sans zone refroidie) ne compte pas, comme pour le
lancement entier (depuis le 2026-12-03 : la copie de la règle qu'avait ce banc la comptait
« pas au repos » ; rien ne change sur la machine de mesure, qui la donne). Sinon, la règle ne
tranche pas : « non mesuré », avec les raisons, et ce que donnerait la lecture sur cette
machine est publié à côté, sans verdict (`calm_machine.reading_on_this_machine`).

## Partie C — files de référence

Tous les threads interactifs. Les opérations des files durent de moins d'un pas de l'horloge à
quelques pas : seule, une opération lit zéro, un ou quelques pas, jamais entre deux. Le pas est
**mesuré** au début de la partie et publié (`clock_step`, lu par `bench_runner::clock_step_ns`,
la lecture commune à tous les bancs : l'horloge relue à la suite jusqu'à 10 000 changements, le
pas étant la moyenne des changements d'un pas, au plus `ONE_STEP_FACTOR` (1,5, celui de
`bench_runner`, publié) fois le plus petit vu ; 41,67 ns attendus sur la machine de mesure, des
changements de 41 ou 42 ns) ;
chaque temps par opération de C se lit donc **par paquets**, jamais sur une opération seule.
C1 est mesurée par paquets de frames ; C2 et C3 par paquets d'opérations (ci-dessous).

- **C1** : `crossbeam_deque::Worker<u64>` (LIFO) et 7 `Stealer`s ; par « frame », le
  propriétaire pousse puis dépile n ∈ {32, 64, 200, 1 000} éléments pendant que les voleurs
  volent ; 10 000 frames après 100 d'échauffement. Les frames gardées sont prises par
  paquets **pleins** d'au moins 1 000 éléments (`C_PACKET_ITEMS` : 32 frames à n = 32, une
  seule à n = 1 000 ; `frames_per_packet` dans le résultat) : le temps par poussée et par
  retrait est la somme des temps du paquet divisée par le nombre d'éléments (une frame dont
  les voleurs ont tout pris n'a aucun retrait à compter) ; le temps par vol (réussi, à vide, à
  refaire) est, pour chaque voleur, la somme des temps de ses vols du paquet divisée par leur
  nombre. Les frames d'après le dernier paquet plein tournent sans être gardées, leurs
  allocations comprises (`frames_kept`, `frames_not_kept_after_the_last_full_packet` : 16 à
  n = 32 sur 10 000 frames) ; quand C est demandée, la commande refuse un `C_FRAMES` plus petit
  qu'un paquet à la plus petite taille. Les statistiques portent sur ces valeurs par paquet
  (`timing`), jamais sur un vol seul ; le nombre de vols gardés est publié
  (`steal_attempts_kept`). Chaque vol est chronométré seul, par sa propre paire de lectures de
  l'horloge ; dans une frame, les poussées partagent une paire (de `start` à `pushed`), les
  retraits une autre (de `pushed` à `done`). Le coût d'une paire (10 000 paires) est mesuré
  dans chaque voleur et dans le propriétaire, à leur classe et par une même fonction
  (`end.duration_since(start)`, ce qu'est aussi `start.elapsed()`), avant la barrière de départ
  (`steal_clock_overhead_ns`, `owner_clock_overhead_ns` ; la classe relue,
  `stealer_classes_read`, `owner_class_read`) : de 16,5 à 18,5 ns à l'essai sur `dd6f5e5`,
  indicatif, environ 5 % d'un vol. Un écart de
  plus de 250 ns (`cut_ns`) n'est pas le coût des lectures mais une interruption entre elles
  (machine chargée) : il est écarté de la moyenne retranchée (`kept_mean`), compté et publié à
  part (`left_out` : nombre et plus grand écart). La commande en retranche cette moyenne du p50
  des vols réussis, la moyenne ÷ n du p50 de la poussée par élément, et la moyenne ÷ le nombre
  d'éléments retirés par frame qui en a retiré (`popped_kept` ÷ `pop_frames_kept`) du p50 du
  retrait ; elle publie chaque valeur avec et sans l'horloge
  (`push_plus_pop_p50_less_the_clock_ns`, `steal_success_p50_less_the_clock_ns`, et `dec_130`).
  Allocations par frame (tout le
  processus) ; contrôle que chaque élément est pris une fois.
- **C2** : `crossbeam_deque::Injector<u64>`, 1, 4 et 12 producteurs, 8 consommateurs,
  1 200 000 éléments en tout ; allocations par 1 000 éléments, ns par opération.
- **C3** : `crossbeam_queue::ArrayQueue<u64>` de capacité 1 024, mêmes charges ; chaque
  poussée est chronométrée seule (`push_ns`) ; un essai refusé parce que la file est pleine
  est compté et chronométré à part (`push_refused_full`, `push_refused_full_ns`) ; l'attente
  d'une place, du premier essai d'un élément refusé à sa poussée acceptée, est publiée à part
  (`wait_for_room_ns`) et n'entre dans aucune règle ; elle compte aussi ce que le banc fait
  entre deux essais (ranger chaque refus dans son histogramme et son paquet, et un repli
  éventuel de la place des paquets de refus), de la même façon en C2 et en C3 (C2 ne refuse
  jamais une poussée : sa série est vide) ; p99 et p99,9.
- **C2 et C3, de la même façon l'une et l'autre** : chaque opération (poussée acceptée,
  refusée, retrait d'un élément, retrait à vide, à refaire) garde sa propre paire de lectures,
  rangée dans un histogramme fait avant la boucle (aucune allocation du banc dans une fenêtre
  comptée ; résolution 1/32, maximum exact) : ces histogrammes donnent la queue (`push_ns`,
  `pop_item_ns`… : des multiples du pas, la règle du p99,9 de C3 les lit) ; les mêmes temps
  sont sommés, sur chaque thread et pour chaque issue, par paquets **pleins** de 1 000
  opérations au départ (`C_PACKET_OPS`, comme C1 somme ses vols ; plus longs après un repli,
  voir plus bas), et le temps par opération est la
  moyenne de chaque paquet (`per_operation.<issue>.per_packet_ns` : les statistiques portent
  sur ces moyennes). Pourquoi pas une paire de lectures autour de 1 000 opérations à la suite,
  comme les poussées de C1 : une poussée de C3 peut être refusée et un retrait trouver la file
  vide, une suite d'opérations mêle donc les issues, et la queue de C3 se lit sur des
  opérations seules. Chaque moyenne porte une paire de lectures : son coût est mesuré dans
  chaque producteur et chaque consommateur, à leur classe, avant la barrière
  (`producer_clock_overhead_ns`, `consumer_clock_overhead_ns`), et la médiane est publiée aussi
  sans sa moyenne (`p50_less_the_clock_ns`). Les opérations d'après le dernier paquet plein
  d'un thread ne sont pas gardées. La place des moyennes est faite avant la fenêtre comptée et
  ne grandit jamais (paire, au moins deux : une place tirée d'une borne est arrondie au pair,
  celle du réglage doit l'être). Pour une issue dont le nombre est borné,
  autant de paquets que sa borne en fait : les poussées d'un producteur, sa part des éléments ;
  les retraits d'élément d'un consommateur, tous les éléments. Pour une issue sans borne (une
  poussée refusée, un retrait à vide ou à refaire), une place fixe de 1 024 moyennes
  (`C_PACKET_ROOM`), qui ne dépend pas de `C_PACKET_OPS` (à un paquet d'une opération, une
  place tirée des éléments réserverait des centaines de mégaoctets). Pleine (des refus, des
  retraits à vide ou à refaire bien plus nombreux que les éléments : à l'essai sur `2e4ec1f`,
  13 909 paquets de retraits à vide de C3 à 12 producteurs au-delà de la place d'alors, tirée
  des éléments, 121 moyennes par consommateur, sommés sur les 8 consommateurs, machine chargée
  à 937 % ; à l'essai sur `33a496c`, les retraits à refaire de C2 à 1 producteur ont rempli la
  place fixe d'essai (64) et se sont repliés, mis en commun en paquets de 200 opérations ; au
  dernier essai, sur `dd6f5e5`, aucune issue ne l'a remplie), elle se **replie** : les moyennes
  sont fondues deux à deux sur place, et les paquets suivants sont deux fois plus longs ; les
  moyennes couvrent ainsi la série du début à la fin, chaque opération avec le même poids, et
  non ses premiers paquets seulement. Ce qui en est perdu : le paquet de la fin, pas plein,
  moins d'une part 1/(place/2 + 1) d'une série qui a rempli sa place (après un repli, il reste
  au moins place/2 moyennes, chacune d'un paquet aussi long que lui) : moins de 0,2 % à 1 024,
  moins de 3,1 % à 64 (l'essai), moins d'un neuvième au minimum de 16, que la lecture des
  réglages impose (à 2, près de la moitié). La taille des paquets à la fin, la plus petite et
  la plus grande sur les threads qui ont gardé au moins une moyenne de l'issue (`null` si
  aucun), est publiée par issue (`packet_operations_at_the_end`) : un thread replié plus
  souvent qu'un autre a des paquets plus longs. Avant de mettre en commun les moyennes des
  threads, chacun est donc replié jusqu'à la plus grande taille atteinte
  (`pooled_packet_operations`), pour que chaque moyenne mise en commun pèse le même nombre
  d'opérations ; c'est exact, toutes les tailles valant la taille de départ fois une puissance
  de deux ; un repli d'un nombre impair de moyennes écarte la dernière
  (`orphan_means_left_out`, au plus une par repli d'un thread, de tailles différentes ; leurs
  opérations, `orphan_operations_left_out` : par thread, moins d'un paquet de la taille
  commune).

Les séries (C1 à chaque taille, C2 et C3 à chaque nombre de producteurs) tournent dans un
ordre tiré de la graine `ORDER_SEED` : ni C2 toujours avant C3, ni les tailles de C1 toujours
croissantes. L'ordre est publié (`order_seed`, `order`).

**Règle de décision** (recopiée de la demande amendée) :
- Si C1 montre des allocations en régime établi (au moins une sur les 10 000 frames
  gardées) pour n = 200 **ou** n = 1 000, et C2 pour tout nombre de producteurs, le design
  garde sa file fixe à nous et sa file globale bornée (confirmation de §10) ; sinon
  `crossbeam-deque` redevient candidate pour la file locale, départagée par le banc
  annoncé. n = 32 et n = 64 sont publiés sans entrer dans la règle : la question est de
  savoir si la file alloue **quand elle doit grandir**, ce que seules les tailles au-delà de
  son tampon initial montrent.
- Seuil pour la file fixe du moteur (banc annoncé `bench/ordonnanceur`) : poussée + retrait
  local pas plus lent que C1 au-delà du bruit, par élément ; vol pas plus lent que C1 au-delà du
  bruit, par vol (DEC-130).
- Si C3 a un p99.9 au-dessus de 20 µs à 12 producteurs, le design ajoute une file globale
  par famille de workers (déjà prévue) et réduit le nombre de producteurs qui partagent la
  même file ; **repli** : C3 gardée.

**Sans marge (DEC-130)** : ce que publie la commande pour la file du moteur, taille par taille
(`thresholds_for_bench_ordonnanceur`, `dec_130` : la file du moteur est gardée si elle n'est pas
plus lente que C1 au-delà du bruit, par élément et par vol), avec `dec_130_rule` et
`decided_by`. Ce qui est
publié n'est pas une barre où le bruit est déjà compté, mais ce que le banc annoncé lira :
les médianes de C1 sans l'horloge et leurs écarts interquartiles (`c1_iqr_ns`), le centre et
le bruit tirés de la même série : pour la poussée plus le retrait, la médiane des sommes par
paquet (`push_plus_pop_ns_per_item`) moins les deux coûts d'horloge
(`c1_push_plus_pop_per_packet_p50_less_the_clock_ns`) et l'écart interquartile de ces
sommes ; pour le vol, `c1_steal_success_p50_less_the_clock_ns`. La somme des deux médianes
(`push_plus_pop_p50_less_the_clock_ns`) est publiée à côté. L'écart interquartile de la file du moteur viendra du
banc annoncé.

Lecture : la règle de C1 lit `c1_steady_allocations` à n = 200 et n = 1 000 seulement
(« alloue » dès une allocation sur les frames gardées) ; n = 32 et 64 y sont publiés sans
verdict (`read_by_the_rule`). Indicatif, essais à blanc : n = 64 tient dans le tampon initial
de la file et alloue tantôt, tantôt non (sur le commit `79544ad`, que cite la demande ; sur
`dd6f5e5`, aucune des 192 frames gardées n'a alloué). Les seuils sont publiés par n, lus sur
les valeurs par paquet plein, sans le coût de l'horloge (publiés aussi avec). Le p99,9 de C3
est le pire de la poussée acceptée et du retrait, à 12 producteurs exactement, lisible au
nombre d'éléments (sinon indicatif). Le temps par opération de C2 et C3 (médiane des paquets,
avec et sans l'horloge, et la médiane d'une opération seule à côté) est publié dans le verdict
de Q-S5 (`c2_c3_per_operation`), avec le pas de l'horloge (`clock_step_ns`) ; aucune règle ne
le lit. Une mesure refuse des réglages sans n = 200 et 1 000 ou sans 12 producteurs.

## Partie D — bibliothèques de tâches

**Charges** (identiques pour chaque candidate ; tableaux de `f32` en 1 024 morceaux de 256
éléments, découpés en arbre binaire de `join` jusqu'à une feuille d'un morceau) :
D1 « boucle large » (16 multiplications-additions par élément) ; D2 « graphe de frame » (D1,
puis deux passes indépendantes qui lisent son résultat) ; D3 « petites tâches » (200 tâches
vides par frame en 8 chaînes de 25) ; D4 « repos entre frames » (D2 avec 8 ms de pause entre
frames). 1 000 frames après 100 d'échauffement ; 1, 2, 4, 8 et 12 threads. Avant les frames,
hors mesure, s'ajoutent : pour `chili`, jusqu'à `D_POSE_PASSES` frames de D1, les passes qui
posent la classe sur ses threads (voir « Équité ») ; pour `rayon-core`, l'attente
`D_SETTLE_MS` ; pour chaque pool, une frame de D1 de relecture de la classe. Après les frames
mesurées, hors de l'échauffement, chaque pool fait encore une frame de D1 de relecture. Les
candidates
et leurs nombres de threads tournent dans un ordre tiré de la graine `ORDER_SEED` ; les
charges d'une candidate, dans l'ordre demandé.

| Candidate | Forme |
|-----------|-------|
| `rayon-core` 1.13.0 | `ThreadPoolBuilder` avec `spawn_handler` (threads créés par le banc), nombre de threads réglé ; la boucle des frames tourne dans un seul `install`, sur un worker du pool ; D3 en chaînes de `join` |
| `rayon-core-scope` | D3 seulement : chaînes de `spawn` dans un `scope` (chaque tâche lance la suivante) |
| `chili` 0.2.1 | `ThreadPool::with_config` (le fil appelant compte dans le nombre de threads ; `chili` ajoute un fil à lui pour son battement, intervalle publié) et `Scope::join` ; D3 en chaînes de `join` |
| témoin séquentiel | un seul thread, mêmes calculs |

**Équité.** Même nombre de threads qui calculent pour chaque candidate, et **la classe que
prendront les workers de frame du moteur** (interactive (0), le repli de la partie A) pour
chacun : D est la barre que l'ordonnanceur du moteur devra franchir « dans le même harnais »
(décision de l'agent qui conduit P1, à confirmer par l'architecte de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
Chaque candidate part d'un thread pilote neuf, posé interactif. Les threads que créent les
pools n'héritent pas de sa classe (à l'essai sur `dd6f5e5`, avant cette pose : ceux de
`rayon-core` et de `chili` relisaient la classe par défaut) ; chacun la pose donc :

- `rayon-core` : chaque thread du pool pose la classe dans le `spawn_handler`, que la demande
  confie déjà au banc, avant de tourner ; puis, hors mesure, le pilote laisse le pool sans
  travail `D_SETTLE_MS` (100 ms), le temps que chaque thread s'endorme une fois (voir
  « Pièges connus », allocations de `rayon-core` dans les frames gardées) ;
- `chili` 0.2.1 n'offre aucune prise sur ses propres threads (lu dans
  `~/.cargo/registry/src/…/chili-0.2.1/src/lib.rs` : `Config` ne tient que `thread_count` et
  `heartbeat_interval`, `ThreadPool::with_config` crée ses workers par `thread::spawn`, sans
  rappel au démarrage) ; et poser la classe sur le thread qui crée le pool ne passe pas à ses
  workers (le pilote est posé avant le pool, ses workers relisaient la classe par défaut).
  Avant les frames mesurées, des frames de D1 tournent donc hors mesure, chaque feuille posant
  la classe une fois sur son thread, jusqu'à ce que chaque thread du pool l'ait posée, ou au
  plus `D_POSE_PASSES` frames (`posing_passes`) : `chili` ne partage du travail qu'à ses
  battements, un worker peut n'en recevoir aucun, et une passe ne l'atteint pas à coup sûr.
  Le thread de battement de `chili` ne fait tourner aucune feuille et `chili` 0.2.1 n'y donne
  aucune prise : il n'est ni posé ni relu, et reste dans la classe par défaut où
  `thread::spawn` le crée ; le résultat de Q-S6 le dit (`heartbeat_thread_class` : « default,
  not posed »). `chili` reste comparable sur ses workers ; le point est remis à l'architecte.

La classe de chaque thread est relue par une passe non mesurée avant les frames mesurées et
après (`pool_classes_read`, `pool_classes_read_at_end` ; une passe ne voit que les threads qui
y ont travaillé ; `pool_threads_seen`, les threads distincts que les relectures et les passes
de pose ont vus, sur toutes les passes), les poses en échec comptées (`pool_pose_failures`).
Un thread relu dans une
autre classe que celle du pilote, ou un thread de `chili` qu'aucune passe n'a atteint
(`pool_threads_not_posed`), est compté, une fois quelles que soient les passes qui l'ont vu,
au plus le nombre de threads (`pool_threads_in_another_class`) : la série (la
candidate à ce nombre de threads) n'est pas comparable. Q-S6 lit ses barres et l'efficacité
sur les seules séries comparables (`rayon-core` quand chaque thread que les relectures ont vu
relit la classe interactive, `chili` quand tous ses threads l'ont posée et que chaque thread
relu la relit, le témoin séquentiel
pour l'efficacité) ; les autres sont publiées à côté (`not_comparable`, marquées « default
class, not comparable », avec la raison). Q-S6 rend « non mesuré » s'il ne reste aucune série
comparable d'une bibliothèque de tâches (`rayon-core` ou `chili`, à quelque nombre de threads
que ce soit), même avec le témoin séquentiel, qui n'est pas une barre à lui seul (ou si la
pose d'un pilote a échoué). Indicatif, aux deux essais de la partie D à 1, 2, 4, 8 et
12 threads : sur `fcd948e`, 100 passes n'ont atteint que 2 des 4 threads de `chili` à 4 threads
et 11 des 12 à 12 ; sur `d34bc66`, toutes les ont atteints (1, 1, 3, 8 et 23 passes) ; tous les
threads de `rayon-core` relus ont relu la classe interactive. Le temps d'une frame est pris
autour de la frame, par le pilote.

**Ce qui se mesure.** Temps de frame (ns : p50, p99 et le reste), allocations par frame en
régime établi (tout le processus), efficacité à 8 threads (accélération sur le témoin
séquentiel ÷ 8) ; pour D4, le temps entre le début de la frame et le moment où
min(8, threads) threads ont commencé une feuille (une marque par feuille, la même pour
toutes les candidates ; les 8 de la demande viennent de la commande, `ramp_threads`). Le
témoin séquentiel n'a qu'un thread : il ne publie pas de montée. Les résultats des trois
passes (`first`, `second`, `third`) sont consommés (`black_box`) pour chaque candidate.

**Règle de décision** (recopiée) : les chiffres de D deviennent le seuil du banc annoncé :
l'ordonnanceur du moteur doit faire au moins aussi bien que la meilleure candidate sur D1 à
D4 (p50 et p99), avec zéro allocation par frame. Repli si dans le bruit : aucun changement
de choix. Le résultat publie la meilleure candidate par charge, par nombre de threads, en
p50 et en p99.

## Partie E — topologie et état d'énergie

**E (mesure principale).** Durée (µs : p50, p99 et le reste) et allocations par appel de :
`gdt_cpus::CpuInfo::detect()`, `std::thread::available_parallelism()`, la lecture de toutes
les clés `hw.perflevel*` et `hw.cachelinesize` par `sysctl`, de `hw.perflevel0.logicalcpu`
seule, de la relecture de classe, de l'état thermique, du mode basse consommation, de
`activeProcessorCount`, et de la relecture complète du design (cœurs disponibles de chaque
niveau, état thermique, mode basse consommation) ; 1 000 lectures après 10 non gardées.

Sont chronométrées **seules** (une paire de lectures de l'horloge autour d'un appel) les
lectures dont une règle lit la queue (la relecture complète et
`hw.perflevel0.logicalcpu`, dont la règle lit le p99) et celles que le design ne fait qu'une
fois, au démarrage (`detect()`, `available_parallelism()`, toutes les clés). Les autres (la
relecture de classe, l'état thermique, le mode basse consommation, `activeProcessorCount`)
durent moins d'un pas de l'horloge ou à peine plus (un pas : 42 ns ; à l'essai sur `dd6f5e5`,
en 1.100.0, par paquets, p50 de 34 à 35 ns par lecture pour les trois premières, indicatif) :
elles sont chronométrées **par paquets** de `E_BATCH_READS` appels (100 par défaut : environ
100 pas de l'horloge par échantillon pour une lecture d'un pas, assez pour que le pas pèse
1 % ; publié dans chaque entrée, `reads_per_timing`), le temps du paquet divisé par son nombre
d'appels : **leurs centiles sont ceux de moyennes** sur un paquet, pas d'appels seuls. Les
allocations sont divisées par le nombre d'appels (lectures gardées × appels par paquet). Ces
lectures ne font que lire : rien ne change le mode basse consommation ni un réglage du système.

Les clés de la relecture (relecture complète, `hw.perflevel0.logicalcpu`) sont nommées et
ouvertes (`sysctl::Ctl::new`) avant les lectures chronométrées, comme la tâche de service du
design les garderait ouvertes ; la lecture de démarrage, elle, ouvre ses clés dans le temps
mesuré (noms préparés avant), comme `detect()` compte toute sa recherche. Lire une clé
ouverte n'est pas une lecture nue : `Ctl::value()` de `sysctl` 0.7.1 fait trois appels
système par clé (son type et son format, la taille de sa valeur, la valeur) et environ cinq
allocations ; le temps publié les comprend. Les valeurs lues sont publiées (`values`).

**Règle** (recopiée) : intervalle par défaut 2 000 ms si la relecture complète coûte au plus
50 µs au p99 ; sinon seule `hw.perflevel0.logicalcpu` est relue à cette cadence, et le
reste à la commande ; si même cette clé coûte plus de 50 µs, 10 000 ms. Repli : 2 000 ms.

**E2 (seconde commande, mode basse consommation actif).** Le mainteneur bascule lui-même le
mode (DEC-108) ; aucun agent ni le banc ne touche aux réglages du système. E2 relit les
valeurs (`hw.perflevel0.logicalcpu`, `hw.perflevel0.logicalcpu_max`,
`hw.perflevel1.logicalcpu`, `activeProcessorCount`, état thermique) et rejoue la partie A à
N = 8 (`E2_A_THREADS`) dans tous les modes, avec son propre étalonnage et, quand le résultat
principal est trouvé (`E2_MAIN_RESULT`), avec le noyau et les références de la mesure
principale. Si l'étalonnage du jour ne sépare pas les cœurs (plausible en basse
consommation) alors que ces références sont là, il est publié comme non concluant
(`calibration` : `operative` à `false`, et pourquoi dans `why`) et les séries tournent quand
même, classées par les références de la mesure principale ; sans elles, la partie s'arrête.
Toute partie A publie cette même forme, `"calibration": {"operative": …, "why": …}` :
`true` et `null` quand l'étalonnage sépare, `false` et la raison quand il ne sépare pas,
`null` et `null` quand il n'est pas demandé (A5). **Règle** : si le mode basse
consommation ne change pas le nombre de cœurs disponibles, le design le dit, et la relecture
garde l'état thermique pour le journal.

La commande **lit** l'état du mode, sans jamais le changer, au build, au début de la mesure
(après la pause et l'attente d'une machine calme) et à la fin : la mesure principale refuse
de partir s'il est actif, E2 refuse s'il ne l'est pas, et un changement pendant le
lancement met le résultat de côté (échec). Un essai à blanc continue en le disant.

## Partie F — poids des dépendances

Le témoin `weight/` dépend de (a) `sysctl` seul, (b) `sysctl` + `gdt-cpus`, (c) (b) +
`objc2-foundation` (options de la demande) ; par chaque bibliothèque, il lit ce que le design
lit par elle : les cœurs disponibles par `sysctl` ; la topologie et une classe posée par
`gdt-cpus` ; le mode basse consommation, l'état thermique et la classe relue par
`objc2-foundation`. Chaque build se fait dans une copie neuve du témoin sous
`target/bench/prep-ordonnanceur-weight/` (ignoré par git, hors des dossiers que le contrôle
`bench` parcourt), où la configuration Cargo du dépôt s'applique comme au moteur (niveau
`apple-m1`, plancher de tout build du moteur) ; profils du moteur repris dans son manifeste.
Build à froid (profil `dev`, `--timings`, rapports gardés dans le dossier brut), puis build
incrémental après l'ajout d'une ligne à `src/main.rs` ; 5 répétitions, les variantes
tournant de l'une à l'autre ; puis un build `release` de chaque, pour la taille de
l'exécutable, qui reçoit lui aussi le profil `release` du moteur redonné par `--config`
(comme le programme mesuré, voir « Protocole »). Les sources des dépendances sont rapatriées
pendant le build du banc (`cargo fetch --locked`) : les builds mesurés tournent `--offline`.
Les copies sont effacées après les builds, et aussi quand un build échoue. Les durées sont
publiées avec les mêmes statistiques que les autres parties.

**Règle** (recopiée) : publiée seulement ; si (c) ajoute plus de 3 s au build à froid, le
design le signale au rapport de P1. Lecture : écart des médianes à froid, (c) − (a).

## Seconde passe : parties C4, C5 et D2nd

Demandée le 2026-11-18 (la demande, « Seconde passe (2026-11-18) : parties C et D élargies » ;
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.23, §10, §12, T-NON-11). La mesure principale étant déjà versée, la seconde
passe a sa propre commande et son propre résultat (`prep-ordonnanceur-tour2.json`, le nom que
propose la demande). Les nombres de threads se disent par ce que la machine a (DEC-148) : un
nombre, `fast` (les cœurs physiques du niveau le plus rapide, lus par `gdt-cpus` ; sur une
machine d'un seul niveau, tous ses cœurs physiques ; au plus les processeurs logiques donnés au
processus, qu'un quota ou une affinité peut réduire, le nombre brut publié à côté,
`fastest_level_cores_read`) ou `all` (les processeurs logiques donnés au processus) ; le
programme mesuré les lit et le résultat écrit ce qu'ils valaient (`threads_resolved`,
`participants_resolved`), chaque nombre une fois. Une machine dont `gdt-cpus` ne lit pas les
niveaux refuse `fast`, et le dit ; de même, une machine dont les processeurs logiques ne se lisent
pas refuse `all` (`logical_processors_read` : faux), sans jamais en supposer un nombre ; la
série de C3 qui tient dans les processeurs n'y tient alors pas (`fits` : faux).

**La file à blocs.** Recherche du 2026-11-18 sur crates.io (sa recherche et son interface de
programmes) : « bwos », « bwosqueue », « bwos queue », « block-based », « block steal »,
« blocked work-stealing », « work stealing queue », « work-stealing ». **Aucune file de vol à
blocs publiée en Rust** : `bbq-rs` 0.1.1 est une file bornée à blocs (BBQ, échange de données),
pas une file de vol ; les files de vol trouvées (`st3` et ses copies, `work-steal-queue`,
`parkring`, `takeaway`) ne sont pas à blocs. Comme le design le retient (§12, ligne T-NON-11 :
« sans file à blocs publiée et admissible, C4 et C5 attendent `bench/ordonnanceur` et le
complément publie les autres formes »), C4 et C5 mesurent `crossbeam-deque` (Chase et Lev) et
`st3` (capacité fixe, pour information) ; le résultat écrit la recherche
(`search_for_a_block_queue`). La question ouverte n° 1 de la seconde passe revient à
l'architecte.

**C4, peu de tâches** (la charge réelle). À chaque frame, chaque participant reçoit une plage de
B blocs et la coupe en deux à chaque prise (il pousse la moitié haute, garde la basse) jusqu'au
bloc ; un bloc coûte le calcul d'un morceau de D1 (les deux premiers nombres de `D_SHAPE` : 256
éléments, 16 multiplications-additions) ; un participant sans travail vole une entrée (une
moitié haute) aux autres, chacun essayé une fois à partir du suivant. B ∈ {64, 1 024}
(`C4_BLOCKS`) ; 1 000 frames après 100 ; participants `C45_PARTICIPANTS` (1, 2, 4, `fast`,
`all`). Une file ne porte jamais plus de ⌈log₂ B⌉ entrées.

**C5, des millions de petites tâches** (2²⁰ par frame, `C5_TASKS`), de deux façons : `one-owner`,
le participant 0 pousse toutes les tâches puis reprend ce qui reste pendant que tous les autres
volent ; `every-owner`, chacun pousse sa part et la reprend pendant que les autres volent, puis
vole à son tour. 100 frames après 10.

**Formes.** `crossbeam-deque` 0.8.8 (`Worker` LIFO, `Stealer::steal`, un élément par vol ; le
tampon grandit et rétrécit) ; `st3` 0.4.1 (`lifo::Worker`, fait avant les frames à la capacité
utile : B en C4, les tâches de chacun en C5 ; `steal_and_pop` d'un seul élément, comme
`crossbeam-deque` ; `Busy` compté comme un vol « à refaire »). Avant la première frame, chaque
participant fait un vol à vide sur sa propre file `crossbeam-deque` : son thread s'inscrit là
auprès du ramasse-miettes de `crossbeam-epoch`, une allocation qu'une frame gardée porterait
sinon quand les frames d'échauffement sont réglées à 0. `C5_TASKS` va de 1 à 2^31, la capacité
la plus grande d'une file de `st3`. Un voleur finit sur le tour qui a trouvé toutes les files
vides, qu'il compte.

**Ce qui se mesure.** Les frames gardées alternent : l'une chronométrée entière par le
participant 0 (temps de frame : p50, p99, écart interquartile), la suivante chronométrant ses
opérations (C4 : chaque poussée, reprise et vol seuls ; C5 : la suite des poussées et celle des
reprises d'un participant par une paire de lectures chacune, chaque vol seul), pour que les
lectures de l'horloge ne pèsent pas sur les temps de frame. Temps par opération : pour chaque
participant et chaque frame qui l'a chronométrée, la somme ÷ le nombre, et la même moins le coût
moyen des paires de lectures, mesuré dans ce thread avant le départ (sans les interruptions).
Nombres d'opérations et part des vols à vide (`count_in_the_frames_timing_their_operations`,
`empty_steal_share`) : comptés dans les seules frames qui chronomètrent leurs opérations, les
frames chronométrées entières ne comptant rien ; allocations de tout le processus par frame
gardée ; contrôle que chaque
bloc et chaque tâche est pris une fois. Chaque participant est un thread neuf posé interactif.

**Règle (Q-S5, seconde passe ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/011-ordonnanceur-plan-de-tests-et-de-mesures.md` §12), écrite avant la mesure.** 1. Une forme qui
alloue en régime établi (une allocation sur les frames gardées) ne peut pas être la file locale
du moteur ; le résultat le dit par partie et par file (`admissibility`). 2. Sur C4, dans le
bruit, Chase et Lev reste (T-NON-11) ; une file à blocs admissible plus rapide au-delà du bruit
rouvrirait T-NON-11 : faute de file à blocs, la règle n'a rien à lire et le dit. 3. C5 est
publiée seule. 4. Les temps de C4 et C5 rejoignent la barre de C (`series`). Une série où une
classe n'a pas été posée, ou un élément pas pris une fois, est mise à part (`set_apart`,
`series_set_apart`) : publiée, elle n'entre ni dans `admissibility` ni dans `c4_compared`. **Lecture
DEC-130** (`c4_compared`, `dec_130_rule`) : entre `crossbeam-deque` et `st3`, à chaque B et chaque
nombre de participants, la forme dont le temps de frame p50 est sous l'autre au-delà du bruit est
plus rapide, quel que soit l'écart ; sinon « dans le bruit ». Pour information : aucune des deux
n'est la file du moteur.

**D2nd, la barre de D avec `forte` et `bevy_tasks`.** Les charges, les réglages et le harnais de
D (`D_LOADS`, `D_CHUNKS`, `D_SHAPE`, `D_FRAMES`…), les candidates de `D2ND_CANDIDATES` :
`sequential`, `rayon-core`, `rayon-core-scope`, `chili`, et :

| Candidate | Forme | Équité |
|-----------|-------|--------|
| `forte` 1.0.0-beta.2 | un réservoir statique (`ThreadPool::new` est `const`), `resize_to(n − 1)`, le pilote entre comme membre (`with_worker`) : n threads qui calculent ; `Worker::join` pour D1 à D3 | aucune prise sur ses threads, mais une diffusion (`broadcast`) s'exécute une fois sur chaque membre, pilote compris, et attend tous : chacun y pose la classe interactive, hors mesure ; au plus 32 membres (sa documentation) : au-delà, la série n'est pas faite et le résultat le dit (`not_run`) |
| `forte-scope` | D3 seulement, chaînes de `spawn` dans une portée (`Worker::scope`) | comme `forte` |
| `bevy-tasks` 0.20.1 | `TaskPoolBuilder::num_threads(n − 1)` ; le pilote fait tourner les tâches du réservoir pendant qu'il attend sa portée : n threads ; ses portées pour D1 à D3 (une tâche par feuille ; D3 en chaînes où chaque tâche lance la suivante) | le crochet `on_thread_spawn` pose la classe sur chaque thread du réservoir ; le banc attend, hors mesure, que tous l'aient posée (`build` ne les attend pas) |

`rayon-core`, `forte` et `bevy-tasks` attendent `D_SETTLE_MS` après le démarrage de leur réservoir,
hors mesure (`settled_candidates`). Nombres de threads `D2ND_THREADS` (1, 2, 4, `fast`, `all`) ;
efficacité et montée de D4 lues aux cœurs du niveau le plus rapide (`fast` : 8 sur la machine de
mesure ; la première passe lisait 8 en dur). Les allocations par frame de chaque candidate sont
publiées (celles de `bevy_tasks` : une tâche allouée par lancement, ce que le design a lu).

**Règle (Q-S6, seconde passe), écrite avant la mesure** : celle de la partie D sur les quatre
bibliothèques : la barre est, par charge, par nombre de threads et par centile, le meilleur temps
des candidates comparables ; l'ordonnanceur du moteur doit faire au moins aussi bien, sans
allocation, au banc annoncé ; dans le bruit, aucun changement de choix. **Lecture DEC-130**
(`second_pass`, `dec_130_rule`) : par charge et par nombre de threads, la meilleure p50 de `forte`
et `bevy_tasks` « relève la barre » si elle est sous la meilleure de `rayon-core` et `chili`
au-delà du bruit, quel que soit l'écart ; le p99 n'a pas de dispersion : publié, lu par aucune
règle. Cette lecture n'est faite que si les barres de D2nd sont publiées (toutes les poses
tenues) ; sinon « not read ».

**Q-S2 lue par DEC-130.** Le dépouillement de la mesure principale l'avait appliquée à la main ; le
banc en fait maintenant son verdict (`verdict`, `dec_130`, `dec_130_rule`), comme pour Q-S1, Q-S4 et
Q-S5 : utilitaire si les threads de frame ne ralentissent pas au-delà du bruit à côté du
service (dans le bruit, ou plus vite : utilitaire) ; plus lents au-delà du bruit : arrière-plan,
si ses threads avancent ; sinon le repli, utilitaire. **Deux lectures des mêmes médianes, une
seule convention pour Q-S2, dans A comme dans Aservice** : les champs sans suffixe sont ceux de
**la lecture à la lettre** de DEC-103 (`dec_130`, `noise`, `in_the_noise`, et dans Aservice
`winner_on_the_frame_speed`), celle que suit le verdict ; ceux de **la règle commune du bruit avec
le cas de l'horloge de `bench_runner` (moins de 1,5 pas)** portent le suffixe
`_with_the_clock_case` (`dec_130_with_the_clock_case`, `noise_with_the_clock_case`,
`winner_on_the_frame_speed_with_the_clock_case`), publiés à côté. Pour cette seconde lecture, les
vitesses des threads de frame sont des médianes de tranches de `A_SLICE_US` (publié, `slice_us`,
à côté de `clock_step`, comme pour Q-S1 et Aservice) chronométrées au pas de l'horloge : un pas de
la durée d'une tranche déplace une vitesse de vitesse × pas ÷ tranche (environ 104 000 itérations
par seconde à 500 millions, 41,67 ns et 200 µs) ; deux médianes à moins de 1,5 pas l'une de
l'autre, les deux écarts interquartiles nuls, sont « sous la résolution de l'horloge » et le repli
`economy` (utilitaire) vaut ; à la lettre, sans ce cas, deux fois l'écart interquartile, ici nul.
Les deux blocs de bruit publient le pas en vitesse (`clock_tick`) et l'écart en pas
(`gap_in_clock_ticks`) : celui avec le cas de l'horloge les lit ; celui à la lettre (`noise`) les
porte **à titre d'information**, sans que sa règle les lise (`clock_tick_read_by_the_rule` : faux),
pour qu'on y voie l'écart dont parle la question 7. Le `decided_by` de Q-S2 dit ce qu'écrit la demande : la lecture par DEC-130, à la
lettre de DEC-103, décide (le verdict, `dec_130`) ; celle avec le cas de l'horloge est publiée à
côté et dépend de la question 7 ; le `reading` dit à quel bloc s'applique le cas de l'horloge. **La proposition (a) de la question 7**
(`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, « dans le bruit » un écart de quatre pas, les écarts interquartiles nuls) **n'est
pas ce que lit la règle commune**, qui ne range sous la résolution de l'horloge qu'un écart de
moins de 1,5 pas : le banc ne l'implémente pas, et ne lui attribue aucune de ses lectures. C'est
l'architecte qui accordera le design avec la règle commune, après la remesure au calme. Pour le
résultat principal versé, sans pas publié, les deux lectures coïncident.

**L'étalonnage de B4 après un court sommeil** (amendement 9 du dépouillement) n'est pas fait par la
seconde passe : il est dans les remesures ci-dessous (B4, deux méthodes).

## Remesures avant la porte

Demandées par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 et §12 (« Avant la porte »). Chacune a sa commande et son
résultat ; aucune n'écrase un résultat publié (le côté machine refuse un résultat qui existe). Le
réglage `RUN` les nomme : `calm`, `bridled-utility`, `bridled-background`, `low-power-on-mains`
(et `main`, `low-power`, `second-pass` ; `auto`, le défaut, déduit la course des parties comme
avant : E2 seule, la basse consommation ; les seules parties de la seconde passe, la seconde
passe ; sinon la mesure principale, dont le résultat prend le nom de ses parties s'il en manque
une : `prep-ordonnanceur-C-D.json`). Une course nommée prend ses parties quand `PARTS` n'est pas
posé ; une mesure (pas un essai) refuse d'autres parties que les siennes, `main` comprise quand
elle est nommée (`auto` garde les parties demandées). `RUN` prend un seul nom.

| Course (`RUN`) | Parties | Résultat |
|----------------|---------|----------|
| `calm` | A, Aservice, Aprobe, A5, B, B4, C, D | `bench/resultats/P1/prep-ordonnanceur-calme.json` |
| `bridled-utility` | A5start | `bench/resultats/P1/prep-ordonnanceur-bride-au-lancement-utility.json` |
| `bridled-background` | A5start | `bench/resultats/P1/prep-ordonnanceur-bride-au-lancement-background.json` |
| `low-power-on-mains` | E2 | `bench/resultats/P1/prep-ordonnanceur-basse-consommation-secteur.json` |

**`calm` à une résolution qui rende le bruit lisible** (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md` §3.25 point 1,
question 7 (a) ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`). La mesure principale lisait des tranches de 200 µs :
un pas d'horloge (41,67 ns) y pèse 0,02 %, et les médianes des vitesses des threads tombaient
sur les mêmes valeurs arrondies au pas, d'où des écarts interquartiles nuls. La course `calm` a
donc son propre défaut de `A_SLICE_US`, **2 000 µs**, dix fois plus : un pas n'y pèse plus
qu'environ 0,002 % d'une tranche (48 000 pas par tranche à 41,67 ns), assez pour que les
médianes des threads ne soient plus arrondies au pas et que leur dispersion se lise. Ce pas de
41,67 ns est celui lu sur la machine de mesure du moment : le défaut vaut pour ce banc sur elle,
et, sur toute autre machine, `slice_in_clock_steps` dit si la tranche suffit. Posé, le réglage
l'emporte (REG-5, `docs/regles/10-tout-reglable.md`). Cette tranche est celle de la partie A
seule. **Aservice a la sienne**, `A_SERVICE_SLICE_US`, lue par ses threads de frame et de
service : 200 µs par défaut, ce qui garde la course principale à l'identique, et **1 000 µs**
pour `calm` : quatre tranches dans la part de calcul d'une image (4 167 µs à 120 images par
seconde et une part de 0,5), et une résolution cinq fois celle d'une tranche de 200 µs (24 000
pas par tranche à 41,67 ns). Une tranche de 2 000 µs n'en plaçait que deux par image (au plus
0,48 de la période), une seule dès 166 µs de retard au réveil. La commande exige une tranche
d'Aservice d'au plus **la moitié** de la part de calcul (refusée sinon) : plus longue, un peu de
retard et aucune ne commencerait. Un thread de service qui change de classe ne lit le drapeau
qu'entre deux tranches : **le retard d'un changement de classe est borné par une tranche
d'Aservice**. Dans Aservice, un thread de frame ne commence une tranche que si elle finit avant
la fin de la part de calcul de l'image : le conducteur publie cet instant (un atomique écrit
avant de lever le drapeau, rien d'alloué), et une tranche qui finirait après n'est pas
commencée ; le thread dort alors jusqu'au début de l'image suivante, déduit de la fin publiée
(la fin plus la part sans calcul de la période). Si ce début est passé (le drapeau d'une image
encore levé dans la période suivante, le conducteur en retard), il fait comme quand le drapeau
est baissé, selon l'endroit de la période où tombe l'instant : il tourne sur place dans la part
de calcul, pour commencer dès que le drapeau est juste, et dort jusqu'à la période suivante dans
la part sans calcul, sans prendre de cœur aux threads de service ni au conducteur en retard ;
une seule règle pour les deux cas. Les tranches ne débordent donc plus de l'image (avec 2 000
µs, elles y calculaient environ 72 % de la période au lieu de 50 %). Aservice publie, par série,
la part de la mesure réellement calculée par chaque thread de frame, à côté de la part demandée
(`frame_share_of_the_period_computed` : `asked`, `measured_by_frame_thread`, la somme des durées
des tranches d'un thread ÷ la durée de la mesure) ; aucune règle ne la lit. A, sans images,
n'est pas touchée : ses threads commencent leurs tranches sans lire le drapeau. A et Aservice
publient chacune sa tranche en pas d'horloge (`slice_in_clock_steps`, à côté de `slice_us` et
`clock_step`, dans leur bloc et dans leurs verdicts). **La durée de la commande 6 ne change
pas** : chaque série dure toujours `A_WARMUP_MS` + `A_MEASURE_MS` ; une tranche plus longue en
fait moins, ce qui ne change pas la durée.

**Aservice, la classe du service (§3.25 point 1) : trois séries.** Le mélange « moteur »
(`A_MIX_FRAME_THREADS` = 8 threads de frame, `A_MIX_SERVICE_THREADS` = 4 de service), au rythme
des images : un thread conducteur lève un drapeau atomique « une image calcule » au début de
chaque période (`FRAME_RATE`, 120 images par seconde : 8 333 µs) et le baisse après la part
`A_IMAGING_SHARE` (0,5) ; les threads de frame calculent tant qu'il est levé, sans commencer de
tranche qui finirait après la part de calcul, et dorment jusqu'à l'image suivante sinon ; les
threads de service tournent tout le temps, chaque tranche une tâche prise. Séries
(`A_SERVICE_SERIES`), dans un ordre tiré de la graine : `economy` (utilitaire), `idle`
(arrière-plan) et `idle-while-imaging` : à chaque prise, le thread de service pose `idle` si une
image calcule, `economy` sinon, et seulement si sa classe doit changer. Mesures : vitesse des
threads de frame (la médiane de chacun, pendant les images), avancée du service (itérations par
seconde de chacun sur toute la mesure), et, pour la combinaison, **le coût d'un changement de
classe** (`class_switch_cost_ns` : l'appel au système seul est chronométré, rien n'est construit
autour pendant qu'il tourne) et **le nombre de changements par seconde**
(`class_switches_per_second` : deux par période, 240 attendus à 120 Hz par thread de service,
sommés sur les threads) ; tranches classées par les références de A, comme A5. Le conducteur,
posé interactif, compte son échec de pose dans celles de la série (`conductor_pose_failures`).
En retard (retiré de son cœur), il se ramène au dernier début d'image passé, les images des
périodes d'avant sautées ; si son retard sur ce début atteint la part de calcul, il saute aussi
cette image (aucune n'est levée pour une durée nulle), sinon il la lève, raccourcie. Les images
sautées sont comptées et publiées (`conductor_images_skipped`), lues par aucune règle : à une
cadence haute et une part de calcul petite (des réglages permis), elles disent la part des
images que la série n'a pas eues. Le pas de l'horloge est publié dans A et dans Aservice
(`clock_step`, et dans Q-S2). **Règle DEC-130** (`Q-S2_service_series`) : sur chaque critère,
une série gagne si elle dépasse chacune des deux autres au-delà du bruit, quel que soit
l'écart ; la gagnante des deux critères est prise ; la gagnante d'un seul est prise si, sur
l'autre, il n'y a pas de gagnante **et qu'aucune série ne la bat au-delà du bruit** (sinon :
publié, sans trancher) ; dans le bruit sur les deux, `economy` (le repli), sauf si une autre
série la bat au-delà du bruit sur un critère (alors : publié, sans trancher) ; **chacune
gagnante sur un critère différent : publié, sans trancher** (le design attend de cette remesure
la règle dérivée de `tasks.service_class`, valeur `idle_while_imaging` comprise). Comme pour
Q-S2 dans A, **deux lectures, même convention** : `dec_130` et `winner_on_the_frame_speed`
lisent les vitesses des threads de frame à la lettre ; `dec_130_with_the_clock_case` et
`winner_on_the_frame_speed_with_the_clock_case`, par la règle commune du bruit avec le cas de
l'horloge de `bench_runner` (moins de 1,5 pas ; médianes de tranches, le pas d'Aservice et
`slice_us`, à côté de `clock_step`) ; l'avancée du service, une vitesse moyenne sur toute la
mesure, se lit comme une moyenne, sans cas de l'horloge, dans les deux. **Le verdict suit la
lecture à la lettre** tant que la question 7 est ouverte : si les deux lectures diffèrent, il
dit que l'autre est publiée à côté et dépend de cette question ; sinon, « the two readings
agree ». L'accord se lit sur **l'issue**, non sur les mots : les deux lectures s'accordent quand
elles retiennent la même série (`economy` gagnante ou `economy` de repli comptent pour la même),
ou quand aucune des deux ne tranche ; ainsi une série gagnante sur les deux critères à la lettre
et sur un seul avec le cas de l'horloge, retenue des deux côtés, s'accorde. Son `decided_by`
nomme les deux lectures. Le cas « dans le bruit sur les deux » ne parle de la résolution de
l'horloge que dans la lecture qui a le pas.

**La sonde de bridage (§3.25 point 3), jouée par le banc.** Une boucle entière sans mémoire (une
suite congruentielle), sa longueur étalonnée au départ comme le dit le design
(`task.throttle.probe_iterations`, `auto`, borné de 256 à 1 048 576) : de la borne basse
(`PROBE_ITERATIONS`, 256), doublée tant que sa médiane sur `PROBE_CALIBRATION_RUNS` passages ne
vaut pas `PROBE_RESOLUTION_MULTIPLE` (100) fois la résolution de l'horloge (le pas d'`Instant`,
mesuré), jusqu'au plafond déclaré (`PROBE_MOST_ITERATIONS`, 1 048 576), le dernier essai au
plafond lui-même quand le doublement le dépasserait ; le plafond essayé sans suffire, la sonde
est **bloquée** et le dit (`blocked`, le cas d'une horloge trop grossière du design) ; sa
référence, la **meilleure durée vue** depuis son départ, qui ne remonte jamais ; son seuil,
**strictement au-dessus du rapport des niveaux de cœurs** fois 1 + `PROBE_LEVELS_MARGIN`
(0,25), au plus 100 (`MOST_SLOWDOWN_FACTOR`, la borne haute de `task.throttle.slowdown_factor`,
REG-6 : un seuil dérivé au-dessus y est ramené, et le résultat le dit,
`threshold.brought_back_to_the_most`).

**Le rapport des niveaux de cœurs, jamais supposé** (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md` §3.25 point 3, amendement
du 2026-11-19 : aucun repli chiffré ; le rapport supposé de 4 et les vitesses de référence de la
partie A ne fixent plus le seuil, ces dernières venant d'un autre noyau que la boucle de la
sonde). Il vient, dans cet ordre, la branche prise publiée (`threshold.branch`) avec sa source
(`threshold.levels_ratio_source`) :

1. **donné** avec la référence non bridée, depuis le même jeu (la partie Aprobe de la course
   `calm`, qui l'a lu non bridé : mesuré avec la boucle, ou 1 sur un seul niveau) : le cas d'un
   rapport posé par le projet dans le design ; c'est ce que reçoivent A5, A5start contre la
   référence non bridée, et E2 ; sa source dit d'où il vient et comment Aprobe l'a lu
   (`unbridled_reference.levels_ratio_read_as`, transmis dans `threshold.levels_ratio_source`) ;
2. sinon, sur **un seul niveau** (`gdt-cpus` lit une machine qui n'est pas hybride, quels que
   soient les noms de ses cœurs), 1, soit un seuil de 1,25 ;
3. sinon (plusieurs niveaux, dont le banc ne lit pas la capacité : il ne se construit que sous
   macOS, où le système n'en donne pas ; ou des niveaux non lus), **mesuré** dans le jeu, par la
   **méthode saturée avec la boucle de la sonde elle-même** (`threshold.level_ratio_measure`) :
   une fois la boucle étalonnée, un thread interactif par processeur logique donné au processus
   (`available_parallelism`), partis ensemble, chacun rejouant la boucle entière, sans coupe,
   jusqu'à une **échéance commune**, `PROBE_LEVEL_CALIBRATION_MS` (20 ms, le défaut de
   `task.throttle.level_calibration_ms`) après que tous sont prêts (la mesure reste saturée
   jusqu'au bout) ; les **boucles interrompues retirées d'abord**, par la règle de la partie A
   (`A_INTERRUPT_FACTOR`, 2 : une durée au-delà de ce facteur fois la durée attendue, ici la plus
   grande des médianes des participants qui ont gardé au moins `PROBE_LEVEL_LEAST_DURATIONS`
   durées, 64 par défaut, celle du niveau le plus lent sur lequel l'un d'eux a surtout tourné ; un
   niveau lent garde ainsi ses durées, si lent soit-il, même visité par un fil que le système
   déplace d'un cœur rapide vers un cœur lent, alors qu'une interruption, des millisecondes
   contre quelques microsecondes de boucle, reste bien au-delà ; un participant qui a perdu son
   cœur juste après le départ et ne rend qu'une ou deux longues durées ne fixe pas la limite de
   tous ; aucun participant au minimum, pas de rapport, et `why` le dit), leur nombre publié
   (`probes_interrupted`) ; sans ce retrait, une traîne de boucles interrompues de plusieurs
   millisecondes (une machine chargée, ou 12 participants sur 4 cœurs efficacité sous `-b`)
   capterait la coupure ; les durées restantes coupées en deux
   groupes (la coupure qui laisse le moins de dispersion dans chacun, sur le logarithme, celle de
   l'étalonnage saturé de la partie A) ; le rapport, celui de
   la médiane du groupe lent à celle du groupe rapide (`ratio_of_the_medians`). Il **ne compte que
   si les deux groupes se séparent au-delà du bruit**, par la règle commune de `bench_runner`
   (DEC-103 : deux fois le plus grand des deux écarts interquartiles, et le cas de l'horloge) sur
   les deux médianes et leurs écarts interquartiles, si chaque participant a gardé au moins
   une durée, et si au moins un participant a gardé `PROBE_LEVEL_LEAST_DURATIONS` durées
   (au-delà de la place réservée par participant, ce minimum est refusé avant la mesure, qui
   n'est pas jouée). Sont publiés : chaque groupe (`faster_group_ns`, `slower_group_ns` : médiane, écart
   interquartile, quantiles), la part du groupe lent, la dispersion du rapport
   (`ratio_between_the_quartiles` : du premier quartile du groupe lent sur le troisième du groupe
   rapide, au troisième sur le premier), la lecture de la règle (`gap`), les participants, leurs
   durées gardées et celles qui ne le sont plus (`probes_not_kept`, voir plus bas) et leurs poses
   en échec, comptées avec celle de la sonde (`pose_failures`). La mesure ne côtoie jamais
   l'étalonnage de la rotation (B4, dans d'autres processus). Un participant que la machine ne
   fait tourner qu'après l'échéance ne garde aucune durée : les participants ne couvrent plus
   tous les processeurs, et le rapport n'est pas mesuré.

   **Ouverts, à l'architecte** (rien ici ne les règle) : une machine à **trois niveaux** ou plus
   (la coupure ne fait que deux groupes) ; la **fréquence quand tous les cœurs tournent**, plus
   basse qu'avec un seul (le rapport saturé n'est pas celui d'un thread seul sur chaque niveau) ;
   le **partage d'un cœur par deux processeurs logiques** (hyperthreading), où deux participants
   sur un même cœur se ralentissent l'un l'autre et pourraient former un groupe qui n'est pas un
   niveau.

**Sans rapport lisible, la sonde est bloquée** : `blocked`, avec la raison du design,
`blocked_reason` = `level_ratio_unmeasured`, comme quand l'horloge est trop grossière, et le
pourquoi dans `threshold.level_ratio_measure.why`, une liste où chaque raison est gardée (non
séparés, aucun participant au minimum, non couverts, minimum au-delà de la place réservée,
places au-delà de `PROBE_LEVEL_MOST_ROOM_BYTES`) ; elle ne joue aucune sonde et ne donne aucun
verdict de bridage (`Q-S10_speed_probe` la compte à part, `cases_not_played_or_blocked`).
Chaque participant de la mesure réserve, avant de partir, la place de ses durées
(`LEVEL_ROOM_FACTOR` = 4 fois autant que la durée attendue de la boucle en laisse jouer sur la
mesure, plus une : la médiane de l'étalonnage, ou la meilleure durée donnée, au moins
`PROBE_RESOLUTION_MULTIPLE` fois la résolution) : rien n'est alloué pendant que tous les cœurs
tournent ; un participant qui la remplit continue de jouer la boucle, son cœur reste occupé, et
compte ce qu'il ne garde plus. Les places de tous les participants ensemble sont bornées
(`PROBE_LEVEL_MOST_ROOM_BYTES`, 64 Mio) : au-delà, la mesure est refusée avant qu'aucun thread
ne parte ; la place est publiée (`room_by_participant`, `room_bytes`). Les comptes calculés en
réels ne se convertissent qu'arrondis au-dessus et bornés (`whole_count`), jamais tronqués en
silence. La boucle mesurée (`one_probe`) est celle des sondes, inchangée.

**La comparaison à une mesure longue, dans Aprobe de `calm` seulement** (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md`
§3.25 point 3, « Ce que le banc doit changer » (3), et le `to_measure` de
`task.throttle.level_calibration_ms`). Une fois la boucle étalonnée, **avant les phases**, Aprobe
joue jusqu'à `PROBE_LEVEL_STARTS` (5) mesures saturées à `PROBE_LEVEL_CALIBRATION_MS` (20 ms),
séparées par `PROBE_LEVEL_START_PAUSE_MS` (1 000 ms, la machine rendue au repos) ; elle s'arrête
au premier refus avant toute mesure (place, minimum de durées : le même refus reviendrait). Ce
ne sont pas des démarrages du processus : l'état de la machine (chaleur, fréquence, files du
système) passe d'une mesure à l'autre, et la pause n'en efface qu'une part. **Après les
phases**, pour ne pas peser sur elles (ni sur leurs fausses alertes, ni sur
`best_ns_at_the_end`), après une pause de `PROBE_LEVEL_START_PAUSE_MS` (la machine rendue au
repos après la phase chargée), et seulement si au moins deux mesures courtes ont mesuré un
rapport (le moins qui ait un écart interquartile), Aprobe joue une mesure saturée de `PROBE_LEVEL_LONG_CALIBRATION_MS` (10 s, comme l'étalonnage
saturé de la partie A), qui ne garde qu'une boucle sur (10 s ÷ 20 ms = 500) pour que sa place
soit celle d'une mesure courte (`keep_one_in`) ; moins de deux, « not compared: n start(s)
measured », sans la jouer. Sont publiés : dans `threshold.level_ratio_measure`, chaque mesure
courte (`start_measures`), leurs rapports et leur dispersion (`start_ratios`,
`start_ratios_spread` : médiane, quartiles, écart interquartile), combien sont jouées et
mesurées ; dans `threshold.comparison`, la mesure longue (`long_measure`) et le verdict
(`verdict`) : une **variante de la règle commune**, sur les rapports seuls, avec une marge
pour l'horloge (l'écart à la règle commune est dit dans « Écarts ») ; l'écart (`gap`) entre le
rapport long et la médiane des rapports des mesures courtes n'est « apart » qu'au-delà de la
plus grande de deux bornes, publiées : celle de la règle (`rule_bound`, deux fois l'écart
interquartile des rapports courts) et celle de l'horloge (`clock_bound`, ce que déplacent le
rapport long un pas et demi de l'horloge sur chacune de ses deux médianes : rapport × 1,5 ×
pas × (1 ÷ médiane rapide + 1 ÷ médiane lente)) ; le plus petit écart lisible est publié
relativement au rapport (`smallest_readable_gap`, `clock_bound` ÷ rapport long : environ
2,7 % à l'essai). Depuis le lot de nettoyage du 2026-11-19, ces deux facteurs sont lus dans
`bench_runner` (`noise_iqrs()`, `ONE_STEP_FACTOR`) et `rule_bound` est `noise_threshold`, la
mesure longue ayant un écart nul : le même nombre. Le texte publié (`threshold.comparison.rule`)
dit « apart only past the larger of 2 times the starts' interquartile range of their ratios
(rule_bound, the common noise_threshold) and what 1.5 steps of the clock on each median … » ; avant : « apart only past the larger of twice the starts'
interquartile range of their ratios (rule_bound) and what one and a half steps of the clock on
each median … ». La suite est inchangée, et le verdict aussi. **Seul « apart » tranche, et
contre le défaut** de
`PROBE_LEVEL_CALIBRATION_MS`. En dessous, rien n'est tranché : « below the clock's
resolution: nothing is said; the default stays by the fallback rule; to measure again » quand
la borne de l'horloge est la plus grande (et seulement avec un pas de l'horloge lu), « in the
noise: fallback rule (DEC-103): the default stays » sinon (règle 9 de
`docs/regles/05-criteres-chiffres.md`, DEC-103) ; un pas d'horloge sur une médiane ne fait
jamais « apart ». Chaque médiane (le groupe rapide, le groupe lent) est publiée à côté, avec
son écart en pas de l'horloge (`faster_medians`, `slower_medians`, `steps_apart`), sans
verdict. La mesure longue est une seule valeur : sa dispersion n'est pas mesurée (l'écart au
design dit dans « Écarts »). **Le rapport du seuil reste celui d'une mesure à
`PROBE_LEVEL_CALIBRATION_MS`**, comme le moteur le prendra : la médiane des mesures courtes qui
ont mesuré un rapport, **pourvu qu'elles soient la majorité** de celles demandées ; sinon, pas
de rapport, la sonde bloquée, la source disant « not measured: only n of N starts measured a
ratio », `why` donnant chaque raison distincte des mesures courtes, sans
doublon, puis la phrase générale (ou, quand elles se sont arrêtées à la première, refusée avant
qu'aucun thread ne parte, « the starts stopped at the first »). La mesure longue ne fait que comparer. La source transmise à
A5, A5start et E2 (`levels_ratio_source`, `levels_ratio_read_as`) le dit, écrite après la
mesure : « the median of the 3 of the 5 starts that measured a ratio at
PROBE_LEVEL_CALIBRATION_MS » (combien ont mesuré, sur combien). Sur une machine d'un seul niveau, la
comparaison n'est pas jouée, et `threshold.comparison` le dit (« comparison not played: one
level of cores, ratio 1 »). Cette comparaison n'est jouée ni hors de `calm` ni dans les courses
bridées, et ne dépend pas de A5, qui reçoit le rapport comme avant. Elle ajoute à Aprobe environ
15,1 s (5 × 20 ms, 4 pauses de 1 s entre les mesures courtes, une avant la mesure longue, et
10 s) ; les phases de la sonde n'en sont pas changées, la
mesure longue venant après elles. `unbridled` n'est posé qu'en `calm` et en `main`, les seules
courses lancées sans bridage ; dans une autre, Aprobe ne donne aucune référence non bridée. Un
ralentissement signalé après `PROBE_CONFIRMATIONS` (3) sondes de suite au-dessus du seuil fois
la référence ; une sonde s'arrête dès qu'elle dépasse le seuil fois la référence (elle est
au-dessus : inutile d'aller au bout). `PROBE_COUNT` sondes (1 000) par phase, sur un thread neuf
posé interactif, chacune après une tranche de travail de `PROBE_WARM_US` (1 000 µs : un cœur
chaud, comme le travailleur qui vient de travailler du design), `PROBE_INTERVAL_MS` (2 ms) après
la précédente. Le coût d'une lecture de l'horloge sur ce thread est publié (`clock_read_ns`) à
côté des seize morceaux d'une sonde, qui la relisent. Avec charge, la première sonde attend que
chaque thread de la charge ait démarré. **L'écart joué n'est pas celui du design** (une sonde
par relecture de la topologie, 2 000 ms) : le banc publie donc deux taux par phase, le **taux
par sonde** (`rate_per_probe`, part des sondes au-dessus du seuil, qui vaut pour tout écart) et
le **taux en suite** (`flag_rate`, part des sondes qui peuvent finir une suite de 3 et qui la
finissent), qui ne vaut que pour l'écart joué (`interval_ms`, publié). Ces taux se lisent en
**fausses alertes** là où rien ne bride et en **détections** là où un bridage vient après la
référence. **Une seule référence par jeu** : la partie Aprobe de `calm` joue la sonde d'une
traite, sur la machine telle qu'elle est puis à côté d'une charge sur tous les processeurs
logiques (`PROBE_LOAD_THREADS`), la meilleure durée gardée d'une phase à l'autre (fausses
alertes sans charge, puis avec) ; ce qu'elle a trouvé sans charge (longueur de la boucle,
meilleure durée, rapport des niveaux de son seuil et comment il a été lu :
`unbridled_reference`, que seule Aprobe écrit, la commande lui disant qu'elle est jouée non
bridée, `unbridled`) est **la référence non bridée** que la commande donne aux cas bridés :
sous `-c utility` et sous `-b` (A5, la sonde jouée après le mélange dans le processus bridé,
contre cette référence : un bridage posé après le départ de la sonde, détection), en basse
consommation (E2, contre la même : un ralentissement qui n'est pas un bridage, fausse alerte), et
dans un lancement déjà bridé (A5start). Hors de `calm`, la commande lit cette référence dans
`PROBE_REFERENCE_RESULT` (le résultat de `calm`), **et le rapport des niveaux dans le même jeu** :
référence et rapport viennent toujours de la même partie Aprobe, mesurés non bridés (le moteur
mesure son rapport au démarrage : un bridage posé après n'y entre pas). Un jeu d'Aprobe bloqué, ou
un résultat d'avant ce rapport (sans `unbridled_reference.levels_ratio`), n'en donne aucun. Une
mesure des commandes 7 et 8 sans eux **refuse de partir**, en disant exactement pourquoi : le
résultat de `calm` absent, sans partie Aprobe, son Aprobe bloquée (avec sa raison, son texte
et la liste `why` de sa mesure, jointe par « ; », ou son texte seul dans un résultat plus
ancien), ou un résultat d'avant ce lot (sans `unbridled_reference.levels_ratio` ou
`levels_ratio_read_as`) ; « replay command 6 first » ; un essai continue, la sonde n'est pas
jouée contre une référence non bridée et le résultat le dit, avec la même raison
(`speed_probe_not_played`) : une référence prise bridée ne détecterait rien. L'Aprobe de la
course elle-même, bloquée, est dite de la même façon à A5. A5start joue aussi la sonde **contre
sa propre référence**, prise bridée, **avec son propre rapport**, mesuré dans le lancement bridé
comme le moteur le mesurerait à un démarrage déjà bridé (non séparé, la sonde y est bloquée,
`level_ratio_unmeasured`), sans jamais écrire de référence non bridée : c'est **une limite du
design**, publiée comme telle (`rate_reads_as`, les comptes suffixés `_not_a_rate`), jamais comme
un taux de détection. Chaque cas publie la classe que relit le thread principal du
programme mesuré (l'autre indice du design) et si le bridage est vérifié (`bridle_verified` :
sous `-c utility`, le thread principal relit « utility » ; sous `-b`, rien ne le montre,
« bridle typed, not verified »). `Q-S10_speed_probe` publie les cas que le résultat porte, sans
seuil : un budget n'est pas au banc de le fixer, l'architecte lit les taux ; elle compte à part
les cas joués et ceux qui ne le sont pas ou sont bloqués (`cases_played`,
`cases_not_played_or_blocked`) : aucun joué, « not measured ».

**A5start, un lancement déjà bridé.** Le mainteneur tape `taskpolicy` devant `cargo` (le banc ne
bride jamais rien : il lit). Le processus démarre sous le plafond ; la partie joue le mélange de A5
(8 + 4) puis la sonde, les tranches classées par les références du résultat principal
(`E2_MAIN_RESULT`, lu aussi ici ; un étalonnage pris bridé ne séparerait pas les cœurs) ; sans lui,
par un étalonnage pris bridé, et le résultat le dit, avec le commit du résultat principal
(`main_result_commit`). Puis la sonde, deux fois, sans charge : contre la référence non bridée de
`calm` et son rapport des niveaux, et contre sa propre référence, avec le rapport qu'elle mesure
dans ce lancement (la limite du design). Sous `-c utility`, la commande vérifie
au build que le thread principal du programme mesuré relit « utility » et refuse sinon (oubli de
`taskpolicy`) ; à l'inverse, toute autre course refuse un thread principal qui relit « utility »
(un `taskpolicy -c utility` tapé par erreur) ; sous `-b`, rien ne le montre : « bridle typed, not
verified », le résultat publie ce que le thread principal relit.

**B4, deux méthodes (§3.25 point 5).** Chaque démarrage lance aussi l'étalonnage « après un court
sommeil » : le premier thread attend `B4_ASLEEP_US` (50 µs, la référence de B4 ; il tourne les
`B_WAKER_SPIN_US` derniers, comme en B) avant chacun de ses envois, l'autre endormi pendant ce
temps, et seuls les réveils de l'autre comptent ; un processus neuf par paire d'un nombre
d'allers et retours et d'une méthode, quatre par démarrage, la liste des paires tournée d'un cran
d'un démarrage au suivant (`launch_order`). Chaque étalonnage porte les échecs de pose de son
lancement (`launch_pose_failures`) : chaque lecture compte ceux de sa méthode. La règle écrite de
Q-S9 lit la méthode d'aujourd'hui (« back-to-back ») ; **lecture DEC-130** (`methods`) : sur les
démarrages calmes, à 200 allers et retours, la méthode la plus proche de la médiane de B1 (frame →
frame, à `B4_ASLEEP_US` : une mesure exige 50 µs, le sommeil de B1 que la règle lit) gagne si les
deux sont séparées au-delà du bruit, quel que soit l'écart ; dans le bruit, « back-to-back » reste
; **la limite de 20 ms reste absolue** : une méthode qui ne tient pas sous 20 ms dans 90 % des
démarrages calmes est écartée. Cette lecture a **les mêmes gardes** que le verdict principal (B1
lu et posé, étalonnages lus posés, machine au repos) : sinon « not measured », la lecture publiée
sous `reading_on_this_machine`. La méthode après un court sommeil à 400 allers et retours et sous
charge est mesurée et publiée (`short_sleep_beside`), lue par aucune règle. **Comment lire la limite
de 20 ms pour cette méthode** : sa durée contient ses attentes, au moins `B4_ASLEEP_US` par aller et
retour (10 ms à 200, 20 ms à 400) ; à 400 allers et retours elle dépasse donc toujours 20 ms, par
construction et non par lenteur des réveils ; la règle ne la lit qu'à 200, où il reste environ
10 ms pour le reste. À l'essai, elle dure environ 11 ms à 200 allers et retours (indicatif).

**C3, une série qui tient dans les processeurs (§3.25 point 6).** La série d'aujourd'hui (12
producteurs, 8 consommateurs) reste ; s'y ajoute, à chaque lancement de C, une série dont
producteurs et consommateurs ensemble ne dépassent pas les processeurs donnés au processus, lus sur
la machine, dans la proportion des plus nombreux producteurs et des consommateurs demandés,
arrondie au plus proche (12 processeurs : 7 producteurs, 5 consommateurs ; au moins un de chaque ;
sur un seul processeur, un de chaque ne tient pas : `fits` vaut faux et la série n'est pas
lisible). **Le verdict de Q-S5 (`bounded_queue`) découle de cette série**, budget absolu de
20 µs : si elle manque le budget et que la série d'aujourd'hui le manque aussi, la règle s'applique
(une file globale par famille, moins de producteurs par file) ; si elle le manque seule, publié,
la règle non appliquée ; si elle le tient, le manque venait de plus de threads que de processeurs :
la règle reste candidate, la file bornée est gardée. Le verdict de la série d'aujourd'hui est
publié à côté (`verdict_at_the_producers`) ; un résultat sans cette série (la mesure principale)
garde le sien.

## Protocole

- Build du programme mesuré : profil `release` du moteur redonné par `--config`
  (`opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`, sans assertions de
  débogage), `-C target-cpu=apple-m2` pour l'hôte lu (l'hôte lu sur la machine par le compilateur, `aarch64-apple-darwin` sur celle de la mesure, jamais écrit dans le banc ; un niveau que le compilateur ne connaît pas est refusé, `CpuLevel::named`) ; la commande refuse un environnement qui changerait
  ce build (`RUSTFLAGS`, variables de profil…, les listes de `bench-runner`, les seules,
  que `xtask` prend aussi) et vérifie ce que le programme dit avoir été compilé pour
  (`--describe`) : le contrôle commun par niveau de processeur
  (`CpuLevel::check_release_described` de `bench/shared/`), contre les extensions que le
  compilateur donne au niveau `apple-m2` sur cette machine, lues et jamais supposées
  (DEC-148), refusé si ce niveau demande une extension que la machine n'a pas ; puis pas
  d'assertions de débogage. La ligne qui rejoue ce build est dans le résultat (`probe_build`).
- Machine : `bench-runner` (verrou « un seul banc à la fois », refus, pause d'une minute
  après le build, attente d'une machine calme, conditions avant et après, masquage des
  chemins). Les conditions sont relevées aussi avant chaque partie
  (`parts.<X>.conditions_before`) ; l'état d'énergie (`NSProcessInfo` : mode basse
  consommation, état thermique, processeurs actifs) au build, au début et à la fin.
- Une pause de 10 s entre deux parties (`PAUSE_BETWEEN_PARTS_S`) ; F en dernier (ses
  builds chauffent la machine).
- Échauffements : écrits partie par partie ci-dessus, exclus des mesures.
- Ordre : les séries de A (mode × N), de A5 (plafonds), de B (paire × durée × primitive,
  puis les rafales), de C (C1 par taille, C2 et C3 par nombre de producteurs) et de D
  (candidate × threads) tournent dans un ordre tiré de la graine `ORDER_SEED` (`auto` : tirée
  de l'horloge), écrite dans les réglages effectifs et dans chaque partie (`order_seed`) ;
  redonnée, elle rejoue le même ordre. Chaque mélange de A tourne à côté de sa série
  « seuls », contre laquelle il se lit, avant ou après lui selon la même graine.
- Pose de la classe : chaque thread qui demande une classe la pose par `gdt-cpus` et garde
  ce que la bibliothèque répond (`posed`). Une pose **échoue** si `gdt-cpus` rend une erreur,
  ou accorde moins que la classe demandée (`degraded`) ; un thread sans classe demandée
  (`none`) ne pose rien et n'échoue jamais. Un thread qui panique ne laisse pas de série
  incomplète : le programme mesuré est bâti en `panic = "abort"`, une panique arrête tout le
  processus, et la commande arrête la partie (« the probe failed on … ») sans en publier de
  chiffre. Hors de ce build (les tests, bâtis avec déroulement), une pose qui ne revient pas
  (`null`) compte comme un échec là où la pose d'un thread est relue à sa jonction (B, B4, C) ;
  la partie A, elle, ne compte que les threads revenus. Chaque série compte ses échecs
  (`pose_failures`) : chaque série de A et ses rôles, chaque étalonnage de A (ses threads de
  référence), chaque mélange de A5, chaque cas et chaque rafale de B, chaque démarrage de B4
  (ses deux lancements ensemble), chaque série de C1, C2 et C3, chaque candidate de D (son
  pilote). Une série où une pose a
  échoué n'est pas la série qu'elle dit (un « tourniquet 47 » non posé tourne comme un thread
  ordinaire) : **toute règle qui lit une telle série rend « non mesuré »** et la nomme (Q-S1 :
  les séries `interactive` et `round-robin-47` à N = 8 ; Q-S2 : le mélange utilitaire et sa
  série « seuls », le mélange arrière-plan quand la règle y arrive, la série utilitaire à
  N = 4 pour l'orientation ; Q-S10 : chaque mélange bridé ; Q-S1, Q-S2 et Q-S10 aussi quand
  l'étalonnage dont les références classent les tranches a un échec ; Q-S3 : les cas de B1
  que lisent la primitive, le plafond et la rotation du service ; Q-S4 : les rafales à 7
  dormeurs ; Q-S9 : le cas de B1 frame → frame à 50 µs et chaque démarrage calme, le nombre
  de démarrages calmes et chargés en échec publié, `starts_with_a_failed_pose` ; Q-S5 : C1 à
  n = 200 et 1 000, C2, C3 à 12 producteurs ; Q-S6 : chaque candidate, les barres publiées à
  côté sans en fixer aucune). Une série dont le compte manque compte comme une série en échec.
- Statistiques : médiane et dispersion (p10, q1, p50, q3, p90, p99, p99,9, max, écart
  interquartile), jamais le meilleur essai. Règle de bruit (DEC-103), **celle de
  `bench_runner`, une seule définition sous deux noms**, écrite dans le résultat (`noise_rule`) :
  un écart qui ne dépasse pas deux fois le plus grand écart interquartile des deux séries
  comparées est « dans le bruit », et la règle de repli s'applique ; entre deux **médianes** lues
  en pas entiers de l'horloge (`noise_gap`), les deux écarts interquartiles nuls et un écart de
  moins de `ONE_STEP_FACTOR` (1,5) pas se lisent « sous la résolution de l'horloge » (« below the
  clock's resolution ») ; entre deux **moyennes** (`noise_gap_of_means`), qui tombent entre les
  pas, pas de cas de l'horloge ; `Gap::words` écrit le verdict (`read` de chaque bloc de bruit).
  Depuis le lot de nettoyage du 2026-11-19, `noise_rule` commence par le texte commun de
  `bench/shared` (`noise_rule_text_with_the_clock` : « DEC-103, the noise rule of bench_runner
  between two medians (noise_gap), the step of the clock given: a gap is read only past 2 times
  the larger interquartile range of the two; otherwise: in the noise; both ranges zero and the
  gap under 1.5 steps of the clock: below the clock's resolution »), suivi de ce qui est propre
  au banc (le pas d'une vitesse, les parties sans pas, les moyennes, les deux lectures de
  Q-S2) ; avant, il commençait par « DEC-103, the rule of bench_runner under two names: a gap
  that does not exceed 2 times … ». Le seuil publié dans chaque bloc de bruit est calculé par
  `bench_runner::noise_threshold`, le même nombre, et porte son nom : le champ
  `twice_the_larger_iqr` s'appelle maintenant `noise_threshold`, pour que son nom ne porte plus
  le facteur. `bench/resultats/P1/prep-ordonnanceur.json` garde l'ancien nom jusqu'à sa
  prochaine mesure. Aucun verdict ne change.
  Ce que lit chaque règle : **médianes** de vitesses par tranche, avec le pas de A (Q-S1 : les
  p10 par thread, au-delà du bruit par la règle commune, cas de l'horloge compris, une seule
  lecture — la question 7 ne porte que sur la lecture de Q-S2 (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/012-ordonnanceur-ecarts-risques-questions-ouvertes.md`, §13, point 7) —,
  son verdict en mots dans `read` — « below the clock's resolution » distinct de « in the noise »
  — et `slice_us` à côté de `clock_step` ; Q-S2 : les médianes des threads de frame,
  dans A et dans Aservice, et leur lecture à la lettre sans le pas) ; **médianes** de durées, sans
  pas publié par leur partie, le
  cas de l'horloge laissé de côté (Q-S4 : le réveil des 7 dormeurs ; Q-S9 : l'étalonnage contre
  B1 et les deux méthodes ; Q-S6 de la seconde passe : les p50 de frame ; Q-S5 de la seconde
  passe : les p50 de frame de C4) ; **moyennes** (Q-S2 : l'avancée du service, sur toute la
  mesure). Les moyennes par opération de C2 et C3 ne passent par aucune règle du bruit : leurs
  règles lisent des budgets absolus.

### D'où lancer

Depuis une fenêtre de **Terminal au premier plan**, sur secteur, mode haute performance
(mode basse consommation **inactif** pour la mesure principale). Un processus lancé hors du
premier plan, avec la classe par défaut, peut voir ses minuteries regroupées par le
système : les sommeils des parties B et D (réveils après un temps donné, pause de D4) en
seraient faussés. Ne pas la lancer depuis l'outil d'un agent qui tourne en arrière-plan. La
mesure principale occupe tous les cœurs pendant de longues minutes (partie A jusqu'à 16
threads, dont 16 au tourniquet 47 pendant 12 s : la machine peut sembler figée pendant ce
temps) : ne rien utiliser d'autre pendant ce temps.

## Commandes de la mesure

Toutes depuis la racine du dépôt, dans le Terminal au premier plan, après la relecture
complète et la conformité.

1. **Mesure principale** (mode basse consommation inactif) :

   ```sh
   cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Sur une machine qui travaille à côté (DEC-103) :

   ```sh
   T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
     cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Résultat : `bench/resultats/P1/prep-ordonnanceur.json`.

2. **Le moment où le mainteneur bascule le mode** : quand la commande 1 a fini (elle écrit
   `prep-ordonnanceur: wrote …`), le mainteneur ouvre Réglages du système › Batterie et met
   le mode basse consommation (« Mode économie d'énergie ») sur **Toujours** (ou « Sur
   l'adaptateur secteur »), puis attend quelques secondes.

3. **Seconde moitié de la partie E** (mode basse consommation actif) :

   ```sh
   T3DD_PREP_ORDONNANCEUR_PARTS=E2 cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Même préfixe que ci-dessus sur une machine chargée. Résultat :
   `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json`. Elle lit le résultat de
   la commande 1 (`E2_MAIN_RESULT`) pour comparer les valeurs et reprendre ses références.

4. **Le mainteneur remet le mode basse consommation sur « Jamais »**, dès la fin de la
   commande 3.

Chaque commande refuse de partir si le mode n'est pas dans l'état attendu, et le dit. Rien
n'est jamais écrasé : rejouée, une commande refuse tant que son résultat existe (donner un
autre `--output`).

Puis, après la relecture complète et la conformité de leur lot, une commande à la fois, chacune
sur une machine calme (DEC-103 : sinon le préfixe ci-dessus, et le résultat le dit) :

5. **Seconde passe** (mode basse consommation inactif) ; résultat
   `bench/resultats/P1/prep-ordonnanceur-tour2.json` :

   ```sh
   T3DD_PREP_ORDONNANCEUR_PARTS=C4,C5,D2nd cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

6. **Remesure au calme** (mode basse consommation inactif, secteur) ; résultat
   `bench/resultats/P1/prep-ordonnanceur-calme.json` :

   ```sh
   T3DD_PREP_ORDONNANCEUR_RUN=calm cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

7. **Lancements déjà bridés**, après la commande 6, le mainteneur tapant lui-même `taskpolicy` (le banc ne bride rien) ;
   résultats `…-bride-au-lancement-utility.json` puis `…-bride-au-lancement-background.json` :

   ```sh
   T3DD_PREP_ORDONNANCEUR_RUN=bridled-utility taskpolicy -c utility cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   T3DD_PREP_ORDONNANCEUR_RUN=bridled-background taskpolicy -b cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Sous le plafond, `cargo` et le build du programme mesuré tournent bridés eux aussi : le build
   est plus long (voir « Durée »). Le build peut se faire avant, sans plafond, par la commande 6 ;
   la commande le refait (une construction déjà à jour ne recompile rien). **Lancer d'abord la
   commande 6** : la sonde y lit la référence non bridée et le rapport des niveaux de son seuil
   dans le résultat de `calm` (`PROBE_REFERENCE_RESULT`, sa partie Aprobe) ; sans eux, la commande
   refuse de partir, avant le build. Il en va de même de la commande 8. Un résultat de `calm`
   mesuré avant ce lot (sans `unbridled_reference.levels_ratio`) ne suffit pas : la commande 6 se
   rejoue d'abord.

8. **E2 sur secteur**, après la commande 6 (sans le résultat de `calm`, la commande refuse de
   partir) : secteur branché, le mainteneur bascule le mode basse consommation sur
   « Toujours » (comme pour la commande 3) ; résultat
   `bench/resultats/P1/prep-ordonnanceur-basse-consommation-secteur.json` ; puis il le remet sur
   « Jamais » :

   ```sh
   T3DD_PREP_ORDONNANCEUR_RUN=low-power-on-mains cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Le banc relève la source d'alimentation (`pmset`, côté machine) sans la vérifier : brancher le
   secteur est au mainteneur.

## Réglages

Chacun est une variable `T3DD_PREP_ORDONNANCEUR_<NOM>` ; non posée, elle prend son défaut
(un défaut plus court pour un essai à blanc) ; posée et incomprise, la commande s'arrête
avant tout build (sortie 2). Une mesure (pas un essai) refuse aussi des réglages qui ôtent
une série que lisent les règles des parties lancées (N = 8 et 4, les modes `interactive`,
`round-robin-47`, `utility` et le mélange de 8 threads de frame et 4 de service en A ; B1,
les trois paires, 50 µs, 1 ms et 16 ms et 7 dormeurs en B ; 200 et 400 allers et retours en
B4 ; n = 200 et 1 000 et 12 producteurs en C ; 8 threads, le témoin séquentiel et les quatre
charges en D). Le résultat écrit tous les réglages
effectifs et ceux qui ont été posés (`bench_settings`). Ceux de `bench-runner`
(`T3DD_BENCH_*`) sont dans `bench/shared/README.md`.

| Réglage | Mesure | Essai | Rôle |
|---------|--------|-------|------|
| `RUN` | `auto` | idem | la course (« Remesures ») : `auto` (déduite des parties), `main`, `low-power`, `second-pass`, `calm`, `bridled-utility`, `bridled-background`, `low-power-on-mains` ; nommée, elle prend ses parties quand `PARTS` n'est pas posé, et une mesure refuse d'autres parties que les siennes (`main` comprise quand elle est nommée) ; un seul nom ; elle choisit le résultat et la commande écrite |
| `PARTS` | `A,A5,B,B4,C,D,E,F` | idem | parties lancées, chacune une fois, dans l'ordre `A,Aservice,Aprobe,A5,A5start,B,B4,C,C4,C5,D,D2nd,E,F,E2` (une autre est refusée) ; `E2` seule (commande 3) ; A5 et Aservice exigent A ; A5start seule, dans une course bridée ; les seules `C4,C5,D2nd` : la seconde passe (une mesure les lance toutes trois) |
| `PAUSE_BETWEEN_PARTS_S` | 10 | 0 | pause entre deux parties, en s |
| `ORDER_SEED` | `auto` | `auto` | graine de l'ordre des séries de A, A5, B, C et D, et (par une suite à part qui en dérive) du côté de la série « seuls » de chaque mélange de A ; `auto` = tirée de l'horloge ; le nombre est écrit dans le résultat, et redonné, il rejoue le même ordre |
| `A_MODES` | les huit modes | idem | modes de la partie A (et de E2) |
| `A_THREADS` | `1,4,8,12,16` | `1,4,8` | valeurs de N |
| `A_MIX_FRAME_THREADS` | 8 | 2 | threads de frame des mélanges (une mesure exige 8) |
| `A_MIX_SERVICE_THREADS` | 4 | 1 | threads de service des mélanges (une mesure exige 4) |
| `A_WARMUP_MS` | 2000 | 20 | échauffement de chaque série |
| `A_MEASURE_MS` | 10000 | 100 | mesure de chaque série |
| `A_SLICE_US` | 200 (2000 pour `calm`) | idem | durée d'une tranche ; la course `calm` a son propre défaut, 2 000 µs (« Remesures »), posé, le réglage l'emporte ; de la partie A seule (Aservice a `A_SERVICE_SLICE_US`) ; publiée avec le pas d'horloge (`slice_us`, `slice_in_clock_steps`) ; au moins 1 |
| `A_CHUNK` | 256 | 256 | itérations entre deux lectures de l'horloge |
| `A_INTERRUPT_FACTOR` | 2 | 2 | au-delà de ce multiple de la tranche, une tranche est interrompue ; la même règle retire, avant la coupure, les boucles interrompues de la mesure saturée du rapport des niveaux de la sonde (au-delà de ce multiple de la plus grande des médianes des participants qui ont gardé au moins `PROBE_LEVEL_LEAST_DURATIONS` durées) ; plus de 1 |
| `A_PAUSE_MS` | 1000 | 10 | pause entre deux séries |
| `A_CALIBRATION_MS` | 5000 | 100 | mesure de chaque référence |
| `A_LEAST_SEPARATION` | 1.5 | 1.5 | écart minimal des deux références (demande) |
| `A_KERNEL` | `auto` | `auto` | `chain` (demande), `throughput`, ou `auto` (voir « Étalonnage ») |
| `A_SATURATION_THREADS` | `auto` | `auto` | threads de l'étalonnage saturé ; `auto` = processeurs logiques ; 0 = jamais |
| `A5_BRIDLES` | `background,utility` | idem | plafonds de A5 (`taskpolicy -b`, `taskpolicy -c utility`) |
| `E2_A_THREADS` | 8 | 2 | N de la partie A rejouée en E2 |
| `A_SERVICE_SERIES` | `economy,idle,idle-while-imaging` | idem | séries de service d'Aservice (une mesure exige les trois) |
| `A_IMAGING_SHARE` | 0.5 | 0.5 | part de chaque période d'image (`FRAME_RATE`) pendant laquelle une image calcule, en Aservice ; de 0,01 à 0,99 |
| `A_SERVICE_SLICE_US` | 200 (1000 pour `calm`) | idem | durée d'une tranche d'Aservice, pour ses threads de frame et de service ; la course `calm` a son propre défaut, 1 000 µs (« Remesures »), posé, le réglage l'emporte ; au moins 1, au plus la moitié de la part de calcul d'une image (`FRAME_RATE`, `A_IMAGING_SHARE` : 2 083 µs par défaut ; refusé sinon) ; borne le retard d'un changement de classe d'un thread de service ; publiée avec le pas d'horloge dans Aservice (`slice_us`, `slice_in_clock_steps`) |
| `PROBE_ITERATIONS` | 256 | 256 | départ de l'étalonnage de la boucle de la sonde, la borne basse de `task.throttle.probe_iterations` ; de 256 à 1 048 576 |
| `PROBE_MOST_ITERATIONS` | 1048576 | 1048576 | plafond déclaré de la boucle (la borne haute de `task.throttle.probe_iterations`) ; essayé sans suffire, la sonde est bloquée et le dit ; au moins `PROBE_ITERATIONS`, de 256 à 1 048 576 |
| `PROBE_RESOLUTION_MULTIPLE` | 100 | 100 | la médiane de la boucle étalonnée vaut au moins ce multiple de la résolution de l'horloge (`task.throttle.min_resolution_multiple`) ; de 10 à 10 000 |
| `PROBE_CALIBRATION_RUNS` | 16 | 5 | passages de la boucle par longueur essayée à l'étalonnage |
| `PROBE_COUNT` | 1000 | 30 | sondes par phase (Aprobe en a deux : sans charge, puis avec) |
| `PROBE_INTERVAL_MS` | 2 | 1 | écart entre deux sondes ; le taux en suite (`flag_rate`) ne vaut que pour cet écart, le taux par sonde (`rate_per_probe`) pour tout écart |
| `PROBE_WARM_US` | 1000 | 1000 | tranche de travail avant chaque sonde : la sonde tourne sur un cœur chaud ; 0 : aucune |
| `PROBE_CONFIRMATIONS` | 3 | 3 | sondes de suite au-dessus du seuil pour signaler (le défaut de `task.throttle.confirmations`) |
| `PROBE_LEVELS_MARGIN` | 0.25 | 0.25 | seuil = rapport des niveaux de cœurs × (1 + cette marge) : strictement au-dessus du rapport (`task.throttle.factor_margin`) ; de 0,1 à 4 |
| `PROBE_LEVEL_CALIBRATION_MS` | 20 | 20 | durée de la mesure saturée du rapport des niveaux de cœurs, avec la boucle de la sonde, un thread par processeur logique (`task.throttle.level_calibration_ms`) ; jouée quand aucun rapport n'est donné, sur plusieurs niveaux ; de 5 à 1 000 |
| `PROBE_LEVEL_LEAST_DURATIONS` | 64 | 64 | durées qu'un participant de cette mesure doit garder pour que sa médiane entre dans la durée attendue, celle contre laquelle une boucle se dit interrompue (DEC-105 : un défaut absolu, un nombre minimal d'échantillons pour une médiane ne dépend pas de la machine). Provenance de 64 (REG-3), un choix raisonné, non mesuré : l'erreur type d'une médiane de n échantillons vaut environ 1,25 σ ÷ √n (σ, la dispersion des durées d'un participant), soit 0,16 σ à 64, 0,22 σ à 32, 0,11 σ à 128 ; la limite étant au double de cette médiane, 0,16 σ ne la déplace pas de façon qui compte, et doubler le minimum gagnerait peu ; 64 boucles d'environ 8 µs font 0,5 ms, un quarantième de la fenêtre de 20 ms : un participant qui n'en a joué qu'une si petite part est écarté. Un participant en garde la fenêtre divisée par la durée de la boucle (au moins `PROBE_RESOLUTION_MULTIPLE` fois la résolution) : environ 2 500 aux défauts sur un cœur performance ; sous `-b`, **calculé, non observé** : 12 participants sur 4 cœurs efficacité, chacun environ un tiers du temps, à 1,4 fois la durée, soit environ 20 ms ÷ (8 µs × 1,4 × 3) ≈ 600, des centaines ; aucun participant au minimum : pas de rapport, et `why` le dit ; au-delà de la place réservée par participant, refusé avant la mesure ; au moins 1 |
| `PROBE_LEVEL_MOST_ROOM_BYTES` | 67108864 | 67108864 | octets que les places de tous les participants de la mesure saturée prennent ensemble, au plus (64 Mio ; de 1 à 1 Tio, `MOST_LEVEL_ROOM_BYTES`) ; au-delà, la mesure est refusée avant qu'aucun thread ne parte, et `why` donne la taille demandée ; la place réservée est publiée (`room_by_participant`, `room_bytes`). Provenance : une borne de la mémoire que le banc prend à la machine, de l'ordre d'une petite part de celle d'un poste ; aux défauts, la mesure réserve environ 1 Mo (12 participants × 10 001 durées × 8 octets) ; sur 12 processeurs logiques, 64 Mio laissent `PROBE_LEVEL_CALIBRATION_MS` monter jusqu'à environ 1,4 s pour une boucle d'environ 8 µs (au-delà de sa borne de 1 000 ms) ; une boucle de 4 µs y tient jusqu'à environ 700 ms (699 ms tient, 700 ms est refusé : un test le vérifie) ; ils refusent ce qui prendrait environ 1 Go (1 000 ms sur une boucle courte, ou une machine à beaucoup de cœurs) ; au moins 1 |
| `PROBE_LEVEL_STARTS` | 5 | 5 | Aprobe de la course `calm` seulement : mesures saturées à `PROBE_LEVEL_CALIBRATION_MS` comparées à une mesure longue ; le rapport du seuil est la médiane de celles qui mesurent un rapport, quand elles sont la majorité ; de 2 à 1 000. Provenance de 5 : le plus petit nombre impair dont les quartiles (au sens de `quantile`, interpolé entre les deux rangs voisins) tombent sur des valeurs observées, et non entre deux ; il ajoute environ 4,1 s à une mesure (4 pauses de 1 s et 5 × 20 ms) |
| `PROBE_LEVEL_LONG_CALIBRATION_MS` | 10000 | 2000 | durée de la mesure saturée longue de cette comparaison (10 s, comme l'étalonnage saturé de la partie A, et comme le demandent le design et la demande ; à l'essai 2 000 ms, au-dessus de la borne de 1 000 ms de `PROBE_LEVEL_CALIBRATION_MS`), jouée après les phases de la sonde ; elle garde une boucle sur (durée longue ÷ `PROBE_LEVEL_CALIBRATION_MS`), arrondi au-dessus, pour que sa place soit celle d'une mesure courte ; contrôlé seulement là où la comparaison est jouée (la course `calm` avec Aprobe) : là, une durée qui ne dépasse pas `PROBE_LEVEL_CALIBRATION_MS` est refusée ; de 1 à 600 000 (au plus dix minutes de tous les cœurs occupés, au-delà de quoi la comparaison pèserait sur la course) |
| `PROBE_LEVEL_START_PAUSE_MS` | 1000 | 10 | pause entre deux mesures courtes de cette comparaison, pour rendre la machine au repos, comme `A_PAUSE_MS` entre deux séries de la partie A (même défaut, même raison) ; elle n'efface pas tout l'état de la machine d'une mesure à l'autre ; de 0 à 60 000 |
| `PROBE_LOAD_THREADS` | `auto` | `auto` | threads de la charge du cas « avec charge » d'Aprobe ; `auto` = processeurs logiques |
| `PROBE_REFERENCE_RESULT` | `bench/resultats/P1/prep-ordonnanceur-calme.json` | idem | le résultat où une course sans Aprobe lit la référence non bridée de la sonde et le rapport des niveaux de son seuil (`unbridled_reference` de sa partie Aprobe, avec `levels_ratio`) : A5 hors de `calm`, A5start, E2 ; absent, ou sans eux, une mesure de `bridled-utility`, `bridled-background` ou `low-power-on-mains` refuse de partir, un essai ne joue pas la sonde contre lui et le dit |
| `B_PRIMITIVES` | `std-park,parker,spin` | idem | B1, B2, B3 |
| `B_PAIRS` | `frame-frame,frame-service,service-frame` | idem | paires de classes |
| `B_SLEEPS_US` | `50,1000,16000,200000` | `50,1000,16000` | durées de sommeil avant le réveil |
| `B_WAKES` | `100000,20000,1250,100` | `1000,1000,10` | réveils gardés, par durée (à l'essai, le p99 se lit à 50 µs et 1 ms, il est indicatif à 16 ms) |
| `B_WARMUP_WAKES` | `100,100,10,5` | `5,5,2` | réveils d'échauffement, par durée |
| `B_WAKER_SPIN_US` | 1000 | 1000 | fin de l'attente du réveilleur passée à tourner |
| `B_BURST_SIZES` | `1,2,4,7` | `1,7` | dormeurs des rafales |
| `B_BURST_ROUNDS` | 5000 | 50 | rondes gardées par rafale |
| `B_BURST_WARMUP_ROUNDS` | 100 | 5 | rondes d'échauffement |
| `B_BURST_SLEEP_US` | 1000 | 1000 | sommeil avant chaque ronde |
| `B4_STARTS` | 30 | 2 | démarrages par état de la machine |
| `B4_ROUND_TRIPS` | `200,400` | idem | allers et retours étalonnés à chaque démarrage, un lancement du programme mesuré par nombre ; un nombre donné deux fois compte une fois |
| `B4_SPREAD_FACTOR` | 4 | 4 | p90 au-delà duquel le centile de repli remplace la médiane |
| `B4_FALLBACK_PERCENTILE` | 10 | 10 | centile de repli |
| `B4_ASLEEP_US` | 50 | 50 | sommeil avant chaque réveil compté de l'étalonnage « après un court sommeil » (le premier thread tourne les `B_WAKER_SPIN_US` derniers) ; une mesure exige 50, le sommeil de B1 que la lecture des méthodes lit |
| `B4_LOAD_THREADS` | `auto` | `auto` | threads de la charge ajoutée ; `auto` = processeurs logiques |
| `B4_LOAD_SETTLE_MS` | 1000 | 100 | délai entre le départ de la charge et les démarrages |
| `B4_LOAD_LIMIT_S` | 600 | 60 | durée maximale de la charge, si la commande ne l'arrête pas ; plus longue que `B4_LOAD_SETTLE_MS` |
| `FRAME_RATE` | 120 | 120 | cadence visée (DEC-116) |
| `SPIN_FRACTION_DENOMINATOR` | 256 | 256 | plafond de la rotation : 1/256 de la période |
| `C_SIZES` | `32,64,200,1000` | idem | éléments par frame de C1 |
| `C_FRAMES` | 10000 | 200 | frames de C1 après l'échauffement ; gardées par paquets pleins, les dernières qui ne remplissent pas un paquet tournent sans être gardées ; au moins un paquet à la plus petite taille, contrôlé quand C est demandée |
| `C_WARMUP_FRAMES` | 100 | 10 | frames d'échauffement de C1 |
| `C_STEALERS` | 7 | 7 | voleurs de C1 |
| `C_PRODUCERS` | `1,4,12` | idem | producteurs de C2 et C3 |
| `C_CONSUMERS` | 8 | 8 | consommateurs de C2 et C3 |
| `C_ITEMS` | 1200000 | 12000 | éléments de chaque série de C2 et C3 |
| `C_CAPACITY` | 1024 | 1024 | capacité de la file bornée |
| `C_PACKET_ITEMS` | 1000 | 1000 | éléments, au moins, d'un paquet de frames de C1 (temps par élément et par vol sommés sur le paquet) |
| `C_PACKET_OPS` | 1000 | 100 | opérations d'un paquet de C2 et C3, par thread et par issue (temps par opération : la moyenne du paquet) ; au moins 1, au plus la part d'un producteur (`C_ITEMS` ÷ le plus grand `C_PRODUCERS`, 100 000 aux défauts d'une mesure, 1 000 à l'essai) et celle d'un consommateur (`C_ITEMS` ÷ `C_CONSUMERS`, 150 000 et 1 500), contrôlé quand C est demandée, comme `C_FRAMES` contre `C_PACKET_ITEMS` ; 1 000 : un pas de l'horloge y pèse 0,04 ns ; avant chaque série, chaque consommateur réserve la place des moyennes de tous les éléments (éléments ÷ `C_PACKET_OPS` + 1, 8 octets chacune), et chaque producteur celle de sa part : aux défauts (1 200 000 éléments, 8 consommateurs), environ 9,6 Ko par consommateur et 9,6 Ko pour tous les producteurs ensemble, négligeable ; à 1, environ 9,6 Mo par consommateur, 76,8 Mo pour les 8, et 9,6 Mo pour tous les producteurs ensemble (leurs parts font les éléments), soit environ 86 Mo en tout (millions d'octets) ; les places fixes des issues sans borne (`C_PACKET_ROOM`) n'y ajoutent que quelques kilo-octets |
| `C_PACKET_ROOM` | 1024 | 64 | place, en moyennes de paquets, d'une issue sans borne de C2 et C3 sur un thread (poussée refusée, retrait à vide ou à refaire) ; pleine, elle se replie (moyennes fondues deux à deux, paquets suivants deux fois plus longs) ; pair, au moins 16, au plus 2^20 (une autre valeur est refusée à la lecture des réglages : la place écrite dans le résultat, `c2_c3_unbounded_packet_room`, est celle qui sert) |
| `C45_QUEUES` | `crossbeam-deque,st3` | idem | formes de C4 et C5 (une mesure exige `crossbeam-deque`) |
| `C45_PARTICIPANTS` | `1,2,4,fast,all` | idem | participants de C4 et C5, dits par la machine |
| `C4_BLOCKS` | `64,1024` | idem | blocs de la plage de chaque participant (une mesure exige les deux) ; chacun au plus 2³¹, ce qu'une file de `st3` tient |
| `C4_FRAMES` | 1000 | 20 | frames gardées de C4, la moitié chronométrées entières, l'autre chronométrant leurs opérations ; au moins 2 |
| `C4_WARMUP_FRAMES` | 100 | 3 | frames d'échauffement de C4 |
| `C5_TASKS` | 1048576 | 16384 | tâches par frame de C5, de 1 à 2^31 |
| `C5_FRAMES` | 100 | 4 | frames gardées de C5, comme C4 ; au moins 2 |
| `C5_WARMUP_FRAMES` | 10 | 1 | frames d'échauffement de C5 |
| `D_THREADS` | `1,2,4,8,12` | `1,2` | threads des candidates |
| `D_CANDIDATES` | `sequential,rayon-core,rayon-core-scope,chili` | idem | candidates |
| `D_LOADS` | `D1,D2,D3,D4` | idem | charges |
| `D_CHUNKS` | 1024 | 64 | morceaux |
| `D_SHAPE` | `256,16,1,8,25` | idem | éléments par morceau, multiplications-additions par élément, morceaux par feuille, chaînes, tâches par chaîne |
| `D_FRAMES` | 1000 | 20 | frames gardées |
| `D_WARMUP_FRAMES` | 100 | 3 | frames d'échauffement (s'y ajoutent, hors mesure : pour `chili`, jusqu'à `D_POSE_PASSES` frames de D1, ses passes de pose ; pour `rayon-core`, `D_SETTLE_MS` ; la relecture de classe d'avant les frames ; celle d'après vient après les frames mesurées) |
| `D_POSE_PASSES` | 100 | 100 | frames de D1 au plus, hors mesure, pour que chaque thread du pool de `chili` pose la classe interactive (une feuille la pose une fois sur son thread) ; elles s'arrêtent dès que tous l'ont posée |
| `D_SETTLE_MS` | 100 | 100 | ms d'attente, hors mesure, après le démarrage d'un pool de `rayon-core`, `forte` ou `bevy_tasks` et avant ses frames, pool sans travail, pour que chaque thread s'endorme une fois et fasse son verrou et sa condition (voir « Pièges connus ») ; 0 : pas d'attente ; publié dans le résultat de D et de D2nd (`settle_ms`, `settled_candidates`) |
| `D_PAUSE_MS` | 8 | 8 | pause entre deux frames de D4 |
| `D2ND_CANDIDATES` | `sequential,rayon-core,rayon-core-scope,chili,forte,forte-scope,bevy-tasks` | idem | candidates de D2nd (une mesure exige le témoin et les quatre bibliothèques) ; les autres réglages de D valent pour D2nd |
| `D2ND_THREADS` | `1,2,4,fast,all` | `1,2,fast` | nombres de threads de D2nd, dits par la machine (une mesure exige `fast`, où se lisent l'efficacité et la montée) |
| `E_READS` | `1000,10` | `20,2` | lectures gardées, lectures d'échauffement |
| `E_BATCH_READS` | 100 | 100 | appels par lecture chronométrée des lectures courtes de E (relecture de classe, état thermique, mode basse consommation, `activeProcessorCount`) ; 100 : environ 100 pas de l'horloge par échantillon |
| `F_REPEATS` | 5 | 1 | répétitions des builds à froid et incrémentaux |
| `E2_MAIN_RESULT` | `bench/resultats/P1/prep-ordonnanceur.json` | idem | résultat principal que lit E2 |

Ce qui n'est pas un réglage, et pourquoi (des constantes nommées, chacune à un seul
endroit) :

| Valeur | Où | Pourquoi |
|--------|----|----------|
| les budgets absolus des règles, chacun avec sa règle (DEC-130 a retiré les seuils relatifs entre deux options : 10 % de Q-S1, 3 % de Q-S2, 20 % de Q-S4, la marge de 10 % de Q-S5) : 1 tranche par seconde (avance des threads arrière-plan, Q-S2) ; 90 % (part des tranches sur cœur efficacité de l'utilitaire à N = 4, Q-S2) ; 5 µs (p99 de l'appel de B1, primitive, Q-S3) ; 1 ms (p50 du réveil d'un worker de service, rotation du service, Q-S3) ; ± 30 % (écart à la médiane de B1, étalonnage, Q-S9) ; 90 % (part des démarrages calmes dans l'écart et sous la durée, et, dans le bruit, sous la durée, étalonnage, Q-S9) ; 20 ms (durée de l'étalonnage, Q-S9) ; 20 µs (p99,9 de C3, file bornée, Q-S5) ; 50 µs (p99 de la relecture, Q-S7) ; 3 s (build à froid ajouté, Q-S8) ; 1/128 (plafond de repli de la rotation, Q-S3) ; 2 000 et 10 000 ms (intervalles de relecture, Q-S7) | `src/rules.rs` | valeurs de la demande : les changer changerait la question, pas la mesure ; chaque verdict est la lecture par DEC-130 (`dec_130`), comme l'écrit la demande |
| les séries que lisent les règles : N = 8 (`AT_THREADS`, aussi l'efficacité de D et la montée de D4), N = 4 de l'utilitaire, le mélange de 8 threads de frame et 4 de service (`MIX_FRAME_THREADS`, `MIX_SERVICE_THREADS`), B1, 50 µs, 1 ms et 16 ms pour la primitive, 1 ms pour le plafond, 50 µs (et 1 ms à côté) pour B4, 200 et 400 allers et retours, 7 dormeurs, n = 200 et 1 000, 12 producteurs | `src/rules.rs` | valeurs de la demande ; une mesure refuse des réglages qui les ôtent |
| un centile se lit s'il a au moins 10 échantillons au-delà | `src/rules.rs` | tiré des exemples de la demande (p99 de 100 réveils, p99,9 de moins de 10 000 : indicatifs) |
| les 64 voies du noyau de débit (seize vecteurs en registres) | `probe/src/placement.rs` | définissent ce noyau ; publiées dans le résultat |
| la chaîne : facteur 0,999999, ajout 1e-6, départ 0,5 ; 1 024 pas entre deux lectures de l'horloge dans la charge de B4 | `probe/src/placement.rs`, `probe/src/wake.rs` | définissent la charge (noyau `chain` de A, charge de B4) ; publiées dans le résultat |
| les constantes des trois passes de D (0,9999 et 0,0001 ; 1,0001 et −0,0001 ; 0,5 et 0,25) | `probe/src/pools.rs` | définissent la charge, la même pour chaque candidate |
| les données d'entrée de D : l'élément `i` vaut `(i % 1000) × 0,001` (`INPUT_PERIOD`, `INPUT_STEP`), une rampe de 0 à 0,999 répétée | `probe/src/pools.rs` | définissent la charge comme les constantes des passes, les mêmes pour chaque candidate |
| 256 threads au plus dont la classe est relue dans un pool de D (`SLOTS`) | `probe/src/pools.rs` | taille d'une table fixée à la compilation, d'où une constante ; bien au-dessus des 12 cœurs de la machine et des 12 threads au plus de `D_THREADS` par défaut ; au-delà, les threads en trop ne sont pas relus (`threads_seen` s'arrête à 256) |
| les limites d'une machine au repos pour les démarrages calmes de B4 (la limite de charge, la pression thermique) | `src/main.rs` | ce ne sont pas des valeurs du banc : celles du lancement, que `bench-runner` lit une fois (`Context::settings`, ses réglages `bench_runner::SETTINGS`) ; la limite de charge vaut par défaut la règle `auto` (100 % par cœur logique de tous les niveaux de cœurs sauf le plus rapide, lus sur la machine : 400 % sur la machine de mesure du moment), la pression thermique 0 ; `T3DD_BENCH_LOAD_LIMIT_PERCENT` et `T3DD_BENCH_THERMAL_PRESSURE_LIMIT` les changent ; le banc ne garde aucune copie de ces défauts |
| la résolution 1/32 des histogrammes | `probe/src/stats.rs` | définit l'outil de comptage ; publiée avec chaque histogramme |
| 10 000 paires de lectures pour le coût de l'horloge | `probe/src/stats.rs` | assez pour en lire le p99 ; publié ; sa moyenne n'est retranchée que des vols, des poussées et des retraits de C1, et de la médiane des paquets de C2 et C3 (`p50_less_the_clock_ns`), mesurée dans les threads qui les chronomètrent (partie C) |
| 256 et 2^20 (1 048 576), les itérations la plus petite et la plus grande de la boucle de la sonde (`LEAST_PROBE_ITERATIONS`, `MOST_PROBE_ITERATIONS`) | `src/params.rs` | bornes de `task.throttle.probe_iterations` dans le design : ce que les réglages sont, pas des réglages ; `PROBE_ITERATIONS` et `PROBE_MOST_ITERATIONS` hors de ces bornes sont refusés à la lecture des réglages |
| 5 et 1 000 ms, la durée la plus courte et la plus longue de la mesure saturée du rapport des niveaux (`LEAST_LEVEL_CALIBRATION_MS`, `MOST_LEVEL_CALIBRATION_MS`) | `src/params.rs` | bornes de `task.throttle.level_calibration_ms` dans le design ; `PROBE_LEVEL_CALIBRATION_MS` hors de ces bornes est refusé à la lecture des réglages |
| 100, le plus haut seuil de la sonde (`MOST_SLOWDOWN_FACTOR`) | `probe/src/throttle.rs` | borne haute de `task.throttle.slowdown_factor` dans le design (REG-6) : un seuil dérivé au-dessus (un rapport des niveaux très haut, une marge haute) y est ramené, et le résultat le dit (`brought_back_to_the_most`, avec le seuil dérivé) |
| `level_ratio_unmeasured`, la raison d'une sonde bloquée faute de rapport des niveaux (`LEVEL_RATIO_UNMEASURED`) | `probe/src/throttle.rs` | le nom que le design donne à ce blocage (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md` §3.25 point 3) |
| 4, la place que chaque participant de la mesure saturée réserve, en multiple des durées que la durée attendue de la boucle laisse jouer (`LEVEL_ROOM_FACTOR`) | `probe/src/throttle.rs` | ce que la mesure est : rien n'est alloué pendant que tous les cœurs tournent ; au-delà, le participant continue de jouer la boucle et compte ce qu'il ne garde plus (`probes_not_kept`) ; la coupure en deux groupes et la règle du bruit sont celles de l'étalonnage saturé de la partie A et de `bench_runner` |
| 8, les octets d'une durée gardée (`DURATION_BYTES`, la taille d'un `f64`, qu'un test vérifie) | `probe/src/throttle.rs` | ce qu'une durée est, pour compter la place en octets contre `PROBE_LEVEL_MOST_ROOM_BYTES` |
| 1 Tio, la plus haute valeur de `PROBE_LEVEL_MOST_ROOM_BYTES` (`MOST_LEVEL_ROOM_BYTES`) | `src/params.rs` | une garde contre une valeur absurde, au-delà de ce que demandent les maxima des autres réglages, sans rien supposer d'une machine : au plus haut de `PROBE_LEVEL_CALIBRATION_MS` (1 000 ms), une boucle à son plancher avec le `PROBE_RESOLUTION_MULTIPLE` par défaut (100 pas d'une horloge lue en nanosecondes entières, 100 ns) demande 4 × 10 000 000 + 1 durées de 8 octets par participant, environ 320 Mo : 1 Tio en tient 3 435 processeurs logiques (343 au plus petit `PROBE_RESOLUTION_MULTIPLE`, 10) ; au-delà, refusé à la lecture des réglages, un test le vérifie |
| la majorité des mesures courtes de la comparaison qui ont mesuré (plus de la moitié de `PROBE_LEVEL_STARTS`, `majority`) | `probe/src/throttle.rs` | la définition d'un rapport « mesuré » par les mesures courtes : sans elle, une seule mesure sur cinq ferait le seuil |
| 2, le moins de mesures courtes mesurées pour jouer et comparer la mesure longue (`LEAST_STARTS_COMPARED`) | `probe/src/throttle.rs` | le moins de valeurs qui aient un écart interquartile, que la règle commune lit |
| 16 et 2^20, la place la plus petite et la plus grande que `C_PACKET_ROOM` admet (`LEAST_PACKET_ROOM`, `MOST_PACKET_ROOM`) | `src/params.rs` | bornes du réglage : sous 16, le paquet de la fin, perdu, pourrait peser plus d'un neuvième d'une série (près de la moitié à 2) ; au-dessus de 2^20 (8 Mo par thread et par issue, bien au-delà de ce qu'une médiane demande), la place faite avant chaque série serait absurde ; refusées à la lecture des réglages |
| 2, le moins de tranches d'Aservice que tient la part de calcul d'une image (`LEAST_SERVICE_SLICES_PER_IMAGE`) : `A_SERVICE_SLICE_US` au plus la moitié de cette part | `src/params.rs` | une condition pour que le banc se lise, pas un réglage : un thread de frame en retard jusqu'à la moitié de la part commence encore une tranche ; plus longue, un peu de retard et aucune ne commencerait ; refusée à la lecture des réglages, le message écrit depuis la constante |
| 2^31, le plus de tâches par frame de C5 (`MOST_C5_TASKS`, et `MOST_TASKS` dans `probe/src/stealing.rs`) | `src/params.rs`, `probe/src/stealing.rs` | la plus grande capacité d'une file de `st3` (lue dans sa source), qui s'arrête en panique au-delà ; refusé à la lecture des réglages et par la sonde |
| 10 000 changements de l'horloge pour en mesurer le pas (`CLOCK_STEP_CHANGES`) ; 1,5, le facteur du plus petit changement au-delà duquel un changement n'est pas un pas (`ONE_STEP_FACTOR`, celui de `bench_runner`, que la règle du bruit lit aussi) | `probe/src/stats.rs`, `bench/shared/src/clock.rs` | définissent la mesure du pas, lue par `bench_runner::clock_step_ns` : assez de changements pour en lire la moyenne au centième de nanoseconde ; un pas lit 41 ou 42 ns, deux pas 83 : tout facteur entre les deux conviendrait ; publiés avec le pas (`clock_step`) |
| 250 ns, l'écart d'une paire de lectures au-delà duquel c'est une interruption (`CLOCK_GAP_CUT_NS`) | `probe/src/stats.rs` | six pas de l'horloge de la machine (41,67 ns), quand une paire en coûte zéro ou un : ce qui est au-delà n'est pas le coût de l'horloge ; écarté de la moyenne retranchée, compté et publié (`cut_ns`, `left_out`) |
| la constante qui dérive de la graine la suite des côtés des séries « seuls » de A (`SIDES_SEED`) | `probe/src/placement.rs` | sépare cette suite de celle qui mélange les modes ; toute valeur non nulle conviendrait |
| la suite pseudo-aléatoire de l'ordre et des côtés (SplitMix64, le générateur commun aux bancs) | `bench/shared/src/split_mix.rs`, pris par `probe/src/order.rs` et `probe/src/placement.rs` | définit le tirage, ses premières valeurs fixées par un essai ; la graine, elle, est un réglage |
| 32, les membres qu'un réservoir de `forte` tient au plus (`FORTE_MOST_MEMBERS`) | `probe/src/pools.rs` | une limite de la bibliothèque (sa documentation), pas du banc ; publiée (`forte_most_members`) ; une série au-delà n'est pas faite et le résultat le dit |
| les constantes de la boucle entière de la sonde (une suite congruentielle : multiplicateur et incrément) ; 16, les morceaux d'une sonde entre lesquels elle relit l'horloge pour s'arrêter au-delà du seuil (`PROBE_PIECES`) ; 1 024 pas de la boucle entre deux lectures de l'horloge dans la tranche de travail d'avant une sonde (`WARM_STEPS`) ; la charge d'Aprobe, celle de B4 (1 024 pas entre deux lectures de son arrêt, `BURN_STEPS` de `probe/src/wake.rs`) | `probe/src/throttle.rs`, `probe/src/wake.rs` | définissent la boucle, sa coupe et la charge ; la longueur de la boucle, elle, est étalonnée (réglages `PROBE_*`) |
| les seuils et séries des règles de la seconde passe et des remesures : B = 64 et 1 024, `crossbeam-deque` (C4, C5) ; le témoin et les quatre bibliothèques, `fast` (D2nd) ; les trois séries de service ; 200 allers et retours pour comparer les deux méthodes de B4 ; 20 µs de C3 et 20 ms de B4 (budgets absolus) | `src/rules.rs` | valeurs de la demande et du design ; une mesure refuse des réglages qui les ôtent |
| les noms des résultats et les commandes de chaque course | `src/main.rs` | un résultat par course, qu'aucune autre n'écrase |

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| part sur cœur performance | fraction | tranches classées « performance » ÷ tranches classées |
| itérations par seconde | it/s | itérations d'une tranche ÷ sa durée réelle |
| migrations apparentes | nombre | changements de type entre deux tranches classées successives d'un thread |
| appel de réveil | ns | de la lecture de l'horloge avant l'écriture du drapeau à celle après l'appel |
| latence de réveil | ns | de la lecture avant l'appel à la première lecture du réveillé |
| tous éveillés | ns | du premier appel au réveil du dernier dormeur |
| poussée, retrait, vol de C1 | ns | somme des temps d'un paquet plein de frames ÷ leur nombre (par voleur pour les vols) ; pour les seuils, moins la part du coût de deux lectures de l'horloge que porte chacun (vol : la moyenne ; poussée : la moyenne ÷ n ; retrait : la moyenne ÷ les éléments retirés par frame qui en a retiré) |
| opération de C2 et C3 | ns | seule : autour d'une opération (histogramme, pour la queue) ; par opération : la moyenne des temps d'un paquet plein de `C_PACKET_OPS` opérations d'une même issue sur un thread (statistiques sur ces moyennes) ; poussée refusée et attente d'une place à part |
| pas de l'horloge | ns | moyenne des changements d'un pas entre deux lectures distinctes de l'horloge à la suite |
| allocations | nombre | allocations et réallocations de tout le processus (`stats_alloc`) |
| temps de frame | ns | autour de la frame, par le pilote |
| montée | ns | du début d'une frame de D4 au moment où min(8, threads) threads ont commencé une feuille |
| durée de lecture | µs | autour d'un appel ; pour les lectures courtes de E, autour d'un paquet de `E_BATCH_READS` appels, divisée par leur nombre (une moyenne) |
| build à froid, incrémental | s | du lancement de Cargo à sa fin |
| taille | octets | exécutable `release` |

## Comparaison avec l'app de référence

Sans objet : banc préparatoire de bibliothèques tierces.

## Format du résultat

L'enveloppe de `bench-runner` (banc, essai ou non, `machine_at_rest` et ses raisons, date,
commit, commande, machine et OS, réglages, attente, conditions avant et après, durées), puis
`result` : `probe_build`, `toolchain`, `resolved_versions` (programme mesuré et témoin),
`energy` (au build, au début, à la fin), `noise_rule`, `verdicts` (une entrée par question Q-S1
à Q-S10 et une pour E2 : verdict, chiffres lus, règle), `parts` (par partie : conditions avant,
durée, résultat complet du programme mesuré). Le résultat de E2 a la même forme, sa seule partie
étant `E2`. Depuis la seconde passe et les remesures, `verdicts` porte aussi
`Q-S5_second_pass_stealing` (C4, C5), `Q-S6_speed_bar_second_pass` (D2nd), `Q-S2_service_series`
(Aservice), `Q-S10_speed_probe` (la sonde, les cas que le résultat porte) ; `Q-S1_frame_class`
porte `read` (le verdict du bruit en mots), `slice_us` et `slice_in_clock_steps` à côté de
`clock_step` ; `Q-S2_service_class` porte `dec_130` et `noise` (à la lettre, ceux du verdict) et
`dec_130_with_the_clock_case` et `noise_with_the_clock_case` (avec le cas de l'horloge), avec
`slice_us` et `slice_in_clock_steps` ; `Q-S2_service_series` porte `dec_130`,
`winner_on_the_frame_speed`, `dec_130_with_the_clock_case` et
`winner_on_the_frame_speed_with_the_clock_case`, avec `slice_us` et `slice_in_clock_steps` ;
`Q-S9_calibration` porte `methods` ; `Q-S5_queues.c3` porte `fitting_series` et `decided_by` (le
budget absolu, hors DEC-130). Chaque verdict d'une partie qui n'a pas tourné dit « not
measured ».

## Seuils

Ceux de la demande telle que DEC-130 l'a réécrite, recopiés partie par partie ci-dessus et
appliqués par `src/rules.rs` : les budgets absolus seulement, aucun seuil relatif entre deux
options.

## Durée

Estimée à l'écriture, pas mesurée (un essai à blanc ne dure qu'environ une minute et quart) :

| Partie | Estimation |
|--------|-----------|
| build du programme mesuré, pause, attente | 1 à 2 min, 1 min, 0 à 10 min |
| A | environ 10 min (étalonnages jusqu'à 40 s ; 40 séries de 13 s ; 4 mélanges) |
| A5 | 30 s |
| B | environ 11 min (27 cas d'environ 20 s et 9 de quelques secondes, à 50 µs ; rafales 45 s) |
| B4 | quelques secondes (240 lancements du programme mesuré : 30 démarrages × 4 paires d'un nombre d'allers et retours et d'une méthode × 2 états de la machine, et la charge ; les deux méthodes tournent dans toute course) |
| C | environ 15 s (le pas de l'horloge et le coût de ses lectures dans chaque thread : moins d'une milliseconde chacun) |
| D | environ 3 min (D4 : 1 100 frames avec 8 ms de pause par candidate et par nombre de threads ; les passes de pose de `chili`, jusqu'à 100 frames de D1 par nombre de threads, et la relecture de classe d'avant les frames, quelques millisecondes ; l'attente `D_SETTLE_MS` de chaque pool de `rayon-core`, 100 ms, dix pools ; après les frames, la relecture de classe de chaque pool, quelques millisecondes) |
| E | 1 s |
| F | environ 2 à 3 min |
| pauses entre parties | 70 s |
| **mesure principale** | **30 à 45 min** |
| **E2** | **environ 4 min** (dont 1 min de pause après le build) |

Seconde passe et remesures, estimées le 2026-11-18 à partir d'essais à blanc (réglages d'essai,
machine chargée par d'autres sessions ; une partie de C5 à 2²⁰ tâches mais 2 frames), pas
mesurées :

| Commande | Mesure | En tout |
|----------|--------|---------|
| 5, seconde passe | C4 environ 1 min (20 séries, dont 10 à 1 024 blocs d'environ 1,5 ms par frame) ; C5 environ 2 à 4 min (20 séries de 110 frames de 2²⁰ tâches ; de 5 ms à 0,3 s par frame selon la forme et les participants, à l'essai) ; D2nd environ 4 min (D4 domine : 1 100 frames avec 8 ms de pause par bibliothèque et par nombre de threads) | **12 à 20 min** (build, pause d'une minute, attente réglée) |
| 6, remesure au calme | A environ 10 min (tranches de 2 000 µs : la durée de chaque série ne change pas, chacune dure toujours `A_WARMUP_MS` + `A_MEASURE_MS`), Aservice environ 45 s (3 séries de 12 s et leurs pauses), Aprobe environ 22 s (deux phases de 1 000 sondes, chacune après 1 ms de travail et 2 ms d'écart : environ 3 s par phase ; et la comparaison du rapport des niveaux, environ 15,1 s : 5 mesures de 20 ms, 4 pauses de 1 s, puis, après les phases, une pause de 1 s et une mesure de 10 s), A5 environ 40 s (sonde comprise, 3 s par plafond), B environ 11 min, B4 quelques secondes de plus qu'avant (240 lancements : 30 démarrages × 4 paires d'un nombre et d'une méthode × 2 états ; un étalonnage après un court sommeil dure environ 11 ms), C environ 20 s (une série de plus), D environ 3 min, pauses 70 s | **30 à 45 min** |
| 7, lancements bridés | A5start : 12 s de mélange et deux jeux de la sonde d'environ 3 s, chacune | **5 à 15 min chacune** : sous `-b`, le build et la commande tournent eux-mêmes bridés, d'autant plus lents |
| 8, E2 sur secteur | comme E2, plus environ 3 s de sonde | **environ 4 min** |

Compter les poses en échec ne change pas la durée : la réponse de `gdt-cpus` était déjà gardée,
rien de plus ne tourne. Lire Q-S2 sur les médianes des threads non plus : elles étaient déjà
mesurées et publiées.

## Pièges connus

- Allocations de `rayon-core` dans les frames gardées : l'essai de la partie D sur `2d01a7a`
  (machine chargée) a vu 1 ou 2 frames gardées sur 20 allouer (2 à 10 allocations) à 4, 8 et
  12 threads, rien entre les deux lectures d'horloge n'allouant côté banc. Cause probable, la
  source de la bibliothèque standard n'étant pas sur la machine (les symboles de la toolchain
  1.100 nomment `pthread_mutex_lock` et `pthread_cond_wait`) : sans travail, un thread de
  `rayon-core` 1.13 cède la main 33 fois (`sleep/mod.rs`), puis prend son verrou et attend sur
  sa condition ; sur macOS, la bibliothèque standard les bâtit sur pthread et les alloue
  paresseusement, une fois chacun, au premier usage : deux allocations par thread, une seule
  fois. Sur une machine chargée, un thread qui ne s'est jamais endormi pendant l'échauffement
  s'endort pour la première fois dans une frame gardée. C'est un reste d'échauffement, pas un
  coût établi : le banc l'absorbe par une attente non chronométrée de `D_SETTLE_MS` après le
  démarrage du pool. `rayon-core` n'expose pas l'état de sommeil de ses threads : ce qui le
  montre, c'est qu'à l'essai de `e99c67d` ses frames gardées n'allouent plus, à aucun nombre
  de threads (Essai à blanc) ; un seul essai, que la mesure confirmera ou non. Les threads de
  `chili` s'endorment dès leur démarrage : ils ne sont pas concernés.
- Placement sous charge étrangère : la partie A mesure le placement sous la charge du
  moment, pas le comportement à vide (demande) ; elle se relance sur une machine calme au
  rapport de P1 (DEC-103).
- Un processus hors du premier plan peut voir ses minuteries regroupées : lancer depuis le
  Terminal au premier plan.
- Démarrages calmes de B4 sur une machine qui n'est pas au repos : Q-S9 ne tranche pas
  (« non mesuré », la lecture publiée à côté) ; à relire sur machine calme au rapport de P1,
  comme la partie A. Un essai à blanc n'est jamais au repos : Q-S9 y sort toujours « non
  mesuré ».
- Aucun commit dans l'arbre d'où part la mesure tant qu'elle tourne (DEC-124) : le commit relu
  à la fin aurait changé, et le résultat serait mis de côté.
- Le tourniquet 47 à 16 threads occupe toute la machine 12 s.
- Les allocations sont celles de tout le processus : un fil d'une bibliothèque (le battement
  de `chili`, les voleurs de C1) compte avec le reste — c'est voulu, c'est ce que paierait le
  moteur.
- Les durées sont prises par deux lectures de l'horloge, dont le coût est publié
  (`clock_overhead_ns` pour B ; `steal_clock_overhead_ns` et `owner_clock_overhead_ns` pour
  C1, `producer_clock_overhead_ns` et `consumer_clock_overhead_ns` pour C2 et C3) : pour C, du
  même ordre que l'opération mesurée ; il est mesuré dans les threads de C et retranché des
  vols, poussées et retraits de C1 avant d'en tirer les seuils (le retrait : par la moyenne des
  éléments retirés par frame, pas paquet par paquet), et de la médiane des paquets de C2 et C3,
  sans les écarts d'une interruption (au-delà de 250 ns, publiés à part).
- Le pas de l'horloge (41,67 ns, publié par `clock_step`) : une opération de C chronométrée
  seule lit un multiple du pas ; le p50 d'un histogramme d'opérations seules (`push_ns`…) en
  est un, et ne se lit pas comme un temps par opération : celui-ci est la médiane des paquets.
  Les paquets supposent que le début d'une opération tombe n'importe où dans un pas (l'horloge
  ne bat pas avec les opérations) : la moyenne d'un paquet lit alors le temps vrai, plus une
  paire de lectures.
- Indicatif, essais à blanc (`79544ad`, `dd6f5e5`) : à n = 64, `crossbeam-deque` tient dans
  son tampon initial et alloue tantôt, tantôt non ; publié sans verdict (voir partie C).
- Les threads de `chili` 0.2.1 ne se posent dans la classe que s'il leur arrive du travail
  pendant les passes de pose : un worker qu'aucune passe n'atteint met `chili` à part de Q-S6
  pour ce nombre de threads (voir partie D).
- E2 lu sans le résultat principal : valeurs publiées sans comparaison.
- Une classe refusée par le système (le tourniquet 47 demande un droit que le processus peut
  ne pas avoir) : la série est comptée en échec (`pose_failures`) et les règles qui la lisent
  rendent « non mesuré » au lieu de la lire comme une série posée.

## Essai à blanc

```sh
cargo run --locked --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- --trial
```

(et `T3DD_PREP_ORDONNANCEUR_PARTS=E2 … -- --trial` pour E2, qui continue alors même si le mode
n'est pas dans l'état attendu, en le disant). Il prend les défauts courts de la colonne
« Essai », ne fait ni pause ni attente, écrit `trial.json` dans le dossier brut, et n'est
jamais une mesure. Ses défauts font passer les règles par les séries qu'elles lisent (N = 8,
les trois durées de la primitive, 12 producteurs) ; à 10 réveils, le p99 à 16 ms n'est
qu'indicatif, et la règle de la primitive le dit sans trancher. Un essai n'étant jamais au
repos, Q-S9 y sort « non mesuré », sa lecture publiée à côté
(`calm_machine.reading_on_this_machine`). Une fois lu, `trial.json` et les sorties brutes de
l'essai (`bench/resultats/brut/prep-ordonnanceur/<date>/`) s'effacent (DEC-131).

Dernier essai à blanc, indicatif et pas une mesure (git garde les précédents) : le
2026-11-18, sur le commit `dd6f5e5`, toolchain 1.100.0, parties A à E sans F, réglages
d'essai, par :

```sh
T3DD_PREP_ORDONNANCEUR_PARTS=A,A5,B,B4,C,D,E cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- --trial --output <fichier hors de l'arbre>
```

Machine chargée par d'autres sessions : charge des autres programmes de 900 % avant, 545 %
après, des compilateurs en marche ; 22,5 s de parties. Ce qu'il montre :

- A : l'étalonnage saturé sépare (4,02), les deux threads seuls non (1,00 et 1,01) ; Q-S1 lu
  sur les p10 des threads (bruit de 0,94 M it/s ; deux fois l'écart interquartile des tranches
  mises ensemble aurait valu 106 % de la vitesse p10 interactive) ; la règle de la demande et
  sa lecture par DEC-130 donnent toutes deux le tourniquet (gain de 300 %, sur machine
  chargée) ; Q-S2 dans le bruit, repli
  « utilitaire ».
- B et B4 : Q-S4 dans le bruit des deux lectures, repli « en chaîne » ; chaque démarrage de B4
  fait de deux processus, dans l'ordre 200 puis 400, puis 400 puis 200 ; Q-S9 « non mesuré »
  (essai, machine chargée), comme toujours à l'essai.
- C : le pas de l'horloge à 41,67 ns (9 924 changements d'un pas, 76 plus grands) ; la médiane
  d'une opération seule est un multiple du pas (41, 42, 82, 164, 208, 288 ns pour la poussée),
  celle des paquets ne l'est plus (poussée de C3 à 1, 4 et 12 producteurs : 72,3, 521,6 et
  116,3 ns, soit 55,6, 504,9 et 97,7 ns sans la paire de lectures) ; aucune issue n'a rempli
  sa place, aucun repli ; seuils de Q-S5 (lus alors avec la marge de 10 % que DEC-130 a
  retirée depuis, et, à côté, sans) : vol réussi à n = 1 000 au plus 434,1 et 394,6 ns.
- D : avant la pose de la classe dans les pools (commits suivants), Q-S6 « non mesuré » : les
  threads de `rayon-core` et de `chili` relisaient la classe par défaut. Depuis, la partie D
  seule, à 1, 2, 4, 8 et 12 threads, sur `d34bc66` puis sur `e99c67d` : tous les threads relus
  en classe interactive, tous ceux de `chili` posés, aucune série mise à part (voir plus bas).
- E : relecture complète 2,75 µs au p50 ; Q-S7 « 2 000 ms ».
- Aucune pose en échec (`pose_failures` à 0 partout).

La partie D a été relancée seule après l'attente `D_SETTLE_MS` des pools de `rayon-core`, le
2026-11-18, sur le commit `e99c67d` (charge de 389 % avant, 340 % après ; 3,5 s de partie),
par :

```sh
T3DD_PREP_ORDONNANCEUR_PARTS=D T3DD_PREP_ORDONNANCEUR_D_THREADS=1,2,4,8,12 cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- --trial --output <fichier hors de l'arbre>
```

Ce qu'il montre, sur machine chargée et sur 20 frames gardées par charge (un essai, pas une
mesure) :

- `rayon-core` : aucune allocation dans les frames gardées, à 1, 2, 4, 8 et 12 threads et
  pour D1 à D4 ; sur `2d01a7a`, sans l'attente, 1 ou 2 frames sur 20 allouaient à 4, 8 et
  12 threads (voir « Pièges connus »). Un seul essai : la mesure le confirmera ou non.
- `rayon-core-scope` : 200 allocations par frame de D3, à tout nombre de threads (une par
  tâche lancée, le coût de la bibliothèque).
- `chili` : des allocations dans presque toutes les frames de D1, D2 et D4 (p50 de 1 à 7 ;
  au plus 10), aucune en D3 ; le coût de la bibliothèque.
- Le témoin séquentiel : aucune.
- Aucune pose en échec ; tous les threads relus en classe interactive ; `pool_threads_seen`
  égal au nombre de threads sauf `rayon-core` à 8 (7) et `rayon-core-scope` à 12 (11) ; tous
  les threads de `chili` posés (1, 1, 5, 5 et 43 passes) ; aucune série mise à part. Q-S6
  publie ses barres et `heartbeat_thread_class` (« default, not posed »).

Seconde passe et remesures, essais à blanc du 2026-11-18 (réglages d'essai, machine chargée par
d'autres sessions ; indicatifs, pas des mesures, effacés après lecture) :

- `T3DD_PREP_ORDONNANCEUR_PARTS=C4,C5,D2nd … -- --trial` : 24 s en tout. C4 et C5 prennent chaque
  bloc et chaque tâche une fois ; à C4, aucune allocation dans les frames gardées, ni pour
  `crossbeam-deque` (moins de ⌈log₂ B⌉ entrées, sous son tampon de départ) ni pour `st3` ; à C5,
  `crossbeam-deque` alloue dans toutes ses séries, `st3` dans aucune. D2nd : `forte` pose la classe
  sur chacun de ses membres par sa diffusion, `bevy_tasks` par son crochet, aucune série mise à
  part ; `forte` (`join`) n'alloue pas, `bevy_tasks` alloue environ 71 fois par frame de D1 et 210
  par frame de D2 (une tâche par feuille), `forte-scope` environ 220 par frame de D3.
- `T3DD_PREP_ORDONNANCEUR_RUN=calm … -- --trial`, sur `53a731f` (indicatif, machine très
  chargée : 669 % au départ, une moyenne de charge vers 20) : environ 24 s de mesure, 36 s en
  tout. La tranche de A vaut 2 000 µs, soit 48 000 pas de l'horloge (`slice_in_clock_steps`) ;
  l'écart interquartile des médianes des threads de frame n'y est plus nul (163 000 et 227 000
  itérations par seconde, quand un pas en vaut environ 10 500). **Aservice**, repris sur
  `51ce822` (sa propre tranche, rien d'autre ne change ; machine chargée à 480 %, une moyenne de
  charge vers 16) : tranche de 1 000 µs, 24 000 pas ; part demandée 0,5 ; part de la mesure
  calculée par chaque thread de frame, mesurée, de 0,13 à 0,19 (médiane 0,135, 0,16 et 0,19
  selon la série ; à 2 000 µs, sur `53a731f`, 0,08 à 0,16). Les tranches ne débordent plus de
  l'image. Hypothèse, non mesurée : la part est basse parce que, sur cette machine chargée, le
  conducteur et les threads de frame se réveillent en retard ; l'image levée en retard est
  raccourcie, et moins de tranches y tiennent. La part calculée au calme le vérifiera. Avant la
  correction, à 2 000 µs, sur la même machine (`T3DD_PREP_ORDONNANCEUR_RUN=calm
  T3DD_PREP_ORDONNANCEUR_PARTS=A,Aservice T3DD_PREP_ORDONNANCEUR_A_MEASURE_MS=1000 … -- --trial`,
  sur `35380f8`), un thread de frame commençait environ 2,9 tranches par période, soit 0,69 de
  la période. La part publiée dira, sur la machine calme de la mesure, ce que la série a vraiment
  calculé. Les « 15 fois sous la référence efficacité » que le design relève sous `-b` (§3.25
  point 3, mesure de `51bdf39`) sont le p10 des tranches du mélange (8,3 millions d'itérations
  par seconde), pas sa médiane : la médiane des threads y valait 89 millions (0,71 fois la
  référence efficacité). Dans cet essai, le mélange sous `-b` tourne à 91 millions (médiane des
  threads), son p10 de tranches à 59 millions. Les verdicts suivent la lecture par DEC-130. La
  sonde de cet essai lisait encore son seuil dans les références de A (4,11 × 1,25 = 5,14) :
  elle est remplacée par l'essai ci-dessous. (Les essais antérieurs, sur `a8638d8` et
  `f94fdf0`, ne valent plus.)
- **La sonde avec le rapport des niveaux mesuré par sa boucle**, essais à blanc du 2026-11-19
  (indicatifs, pas des mesures ; machine jamais au repos ; git garde les précédents). Chaque
  essai dit sa commande ; `<fichier>` est un fichier hors de l'arbre.
  - **Sur `87aeea1`** (le verdict avec la marge de l'horloge, une pause avant la mesure longue) ;
    la tête du lot n'en diffère, dans le code, que par les textes du verdict (« nothing is said »,
    « fallback rule »), le plus petit écart lisible publié, la source sans majorité, une
    comparaison sans pas d'horloge jamais dite sous la résolution, et une borne haute de
    `PROBE_LEVEL_MOST_ROOM_BYTES` : aucun de ces changements ne touche les chiffres de l'essai ; charge de 200 % au départ, 378 % après, pression thermique à 2 avant et
    après :
    `T3DD_PREP_ORDONNANCEUR_RUN=calm T3DD_PREP_ORDONNANCEUR_PARTS=A,Aprobe,A5 T3DD_PREP_ORDONNANCEUR_PROBE_LEVEL_LONG_CALIBRATION_MS=10000 cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- --trial --output <fichier>`
    (la mesure longue à 10 s, le défaut d'une mesure, au lieu des 2 000 ms d'un essai ; les
    pauses à 10 ms, le défaut d'un essai). Boucle de 4 096 tours. Les 5 mesures de 20 ms
    mesurent chacune **1,3645** (médianes 4 000 et 5 458 ns les cinq fois, écart interquartile
    nul ; de 45 934 à 49 938 durées gardées et de 177 à 278 boucles interrompues retirées par
    mesure). La mesure de 10 s, après les phases et la pause, une boucle gardée sur 500 : 35 956
    durées, 280 retirées, 1 722 912 octets de place en tout ; médianes 4 000 et 5 458 ns,
    **rapport 1,3645**. Verdict : écart nul, borne de la règle nulle (`rule_bound` 0), borne de
    l'horloge 0,0369 (`clock_bound`, un pas et demi sur chaque médiane ; 2,7 % du rapport, le plus
    petit écart lisible) : « below the clock's resolution », aujourd'hui « nothing is said; the
    default stays by the fallback rule; to measure again » : rien n'est tranché. Seuil 1,3645 × 1,25 = 1,71 ; la source dit « the median of the 5 of the 5
    starts that measured a ratio at PROBE_LEVEL_CALIBRATION_MS ». Aprobe dure 10,4 s. Phases
    d'Aprobe : aucune sonde au-dessus du seuil, `best_ns_at_the_end` 3 875 ns. A5 : sous
    `-c utility`, 7 % des sondes au-dessus, aucune suite de 3 ; sous `-b`, 50 % au-dessus et 7 %
    de suites de 3 (1,65 fois la référence au p50).
  - **Sur `e06ab69`** (le verdict lu médiane par médiane, sans marge de l'horloge sur les
    rapports), la même commande ; charge de 456 % au départ, 250 % après : cinq rapports de 1,3058
    à 1,3110 (médiane 1,3058), mesure longue 1,3058, « in the noise » ; seuil 1,63 ; A5 : sous
    `-b`, 43 % des sondes au-dessus et 18 % de suites de 3.
  - **Sur `eebb482`** (la comparaison, alors lue sur le seul rapport, la mesure longue avant les
    phases), la même commande ; machine chargée à 340 % au départ, 628 % après : les cinq mesures
    de 20 ms et celle de 10 s à 1,3058 ; seuil 1,63 ; A5 : 13 % des sondes au-dessus sous
    `-c utility`, 20 % sous `-b`, aucune suite de 3.
  - **Sur `30486b1`** (`PROBE_LEVEL_LEAST_DURATIONS` à 64 ; la tête ne s'en distingue, hors la
    comparaison, que par le refus avant la mesure, sans effet aux défauts) ; machine chargée à
    344 % au départ et 305 % après :
    `T3DD_PREP_ORDONNANCEUR_RUN=calm T3DD_PREP_ORDONNANCEUR_PARTS=A,Aprobe,A5 cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- --trial --output <fichier>`.
    Boucle de 8 192 tours, 23 030 durées gardées (de 987 à 2 410 par participant), 88 boucles
    interrompues retirées ; groupe rapide médiane 8 041 ns, groupe lent 10 500 ns (part 0,27) ;
    rapport 1,3058, dispersion entre quartiles 1,3056 à 1,3178 ; seuil 1,63. A5 : sous
    `-c utility`, aucune sonde au-dessus ; sous `-b`, 23 % au-dessus et 4 % de suites de 3
    (1,37 fois la référence au p50).
  - **Sur `fb893a5`**, la même commande ; machine moins chargée (87 % au départ, 71 % après).
    Rapport 1,3125 (8 000 et 10 500 ns ; dispersion entre quartiles 1,306 à 1,318), 87 boucles
    interrompues retirées, seuil 1,64 ; référence non bridée 7 833 ns. A5 : sous `-c utility`,
    13 % au-dessus, aucune suite de 3 ; sous `-b`, 87 % des sondes au-dessus et 68 % de suites de
    3, à 1,80 fois la référence au p50.
  - **Sur `62fd29a` et `a4e2c58`**, toutes les parties de `calm` :
    `T3DD_PREP_ORDONNANCEUR_RUN=calm cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- --trial --output <fichier>` ;
    machine chargée à 429 et 722 %, boucle de 4 096 tours : rapport 1,3645 les deux fois, seuil
    1,71 ; sous `-b`, 13 % des sondes au-dessus, aucune suite de 3 (1,35 et 1,02 fois la
    référence au p50, prise sur un cœur performance puis sur un cœur efficacité).
  - Le rapport n'est lu qu'au pas de l'horloge près (environ 0,5 % à 8 000 ns, 1 % à 4 000) ;
    ses valeurs d'un essai à l'autre, et les taux sous `-b` (d'aucune suite à 68 % de suites de
    3 selon l'essai et sa charge), ne concluent rien : la conclusion, et le point ouvert de
    `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md` §3.25 point 3, attendent la mesure au calme.
- **La série de nuit du 2026-11-19 a mesuré avec l'ancien seuil** : le rapport des vitesses de
  référence de la partie A (son noyau, 4,03 à 4,11), ou le rapport supposé de 4 sans elles, et
  non le rapport de la boucle de la sonde. Ses lectures de la sonde (Aprobe, A5, A5start, E2 et
  les lancements bridés des commandes 7 et 8) sont donc **à rejouer avec ce lot**, la commande 6
  d'abord : un résultat de `calm` d'avant ce lot n'a pas `unbridled_reference.levels_ratio`, et
  les commandes 7 et 8 refusent de partir sans lui.
- `T3DD_PREP_ORDONNANCEUR_RUN=bridled-utility taskpolicy -c utility … -- --trial` : le thread
  principal du programme mesuré relit « utility » ; les tranches classées par les références du
  résultat principal.

## Écarts à la demande, en un coup d'œil

La demande amendée le 2026-11-17 reprend l'étalonnage de A en trois méthodes, les réveils
de B en réglages, B4 avant le plafond avec 200 et 400 allers et retours, un JSON par commande
et les deux commandes autour du mode basse consommation : ce ne sont plus des écarts. Restent :

| Point | Demande | Banc | Pourquoi |
|-------|---------|------|----------|
| `rayon-core`, frames | non précisé | la boucle des frames dans un seul `install` | le pilote est l'un des threads, comme avec `chili` |
| E, lectures courtes (classe relue, état thermique, mode basse consommation, `activeProcessorCount`) | durée par appel, p50 et p99 | durée par paquet de `E_BATCH_READS` appels ÷ leur nombre : p50 et p99 de moyennes | elles durent un pas de l'horloge ou à peine plus : seules, leur durée ne se lit pas ; aucune règle ne lit leur queue |
| C2 et C3, temps par opération | ns par opération, p99 | statistiques des moyennes de paquets pleins de `C_PACKET_OPS` opérations d'une issue sur un thread ; la queue (p99, p99,9) sur les opérations seules, le pas de l'horloge publié à côté | seule, une opération de 10 à 60 ns lit 0, 42 ou 83 ns : sa médiane ne se lit pas ; la queue de C3 (20 µs) est des centaines de pas au-dessus |
| B4, un démarrage | 200 **et** 400 allers et retours à chaque démarrage (la règle se lit sans relancer le banc) | un démarrage est deux lancements du programme mesuré, un par nombre, dans le même lancement du banc ; l'ordre des deux tourne d'un démarrage au suivant | dans un seul processus, le second étalonnage tourne à chaud après le premier : ce n'est plus un démarrage (relecture du 2026-11-17) |
| E2, étalonnage du jour qui ne sépare pas | « si aucune ne sépare, la partie A s'arrête » | avec les références de la mesure principale, E2 publie son étalonnage comme non concluant et lance quand même ses séries ; sans elles, il s'arrête | le mode basse consommation peut empêcher la séparation alors que les références de la mesure principale, faites mode inactif, sont là pour classer les tranches |
| Toolchain | 1.99.1 (l. 48) | 1.100.0, celle du dépôt | DEC-118 : la toolchain du dépôt est 1.100.0 (`rust-toolchain.toml`) ; manifestes en `rust-version = "1.100"` |
| B4, un démarrage (remesure) | — | quatre lancements : deux nombres d'allers et retours × deux méthodes, l'ordre de chacun tourné d'un démarrage au suivant | la méthode « après un court sommeil » demandée par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md` §3.25 point 5 ; chaque étalonnage dans un processus neuf, comme avant |
| C4, file à blocs | une file à blocs publiée en Rust | aucune : C4 et C5 mesurent `crossbeam-deque` et `st3` | aucune n'est publiée (recherche du 2026-11-18, « Seconde passe ») ; retenu par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/011-ordonnanceur-plan-de-tests-et-de-mesures.md` §12 |
| D2nd, nombres de threads | 1, 2, 4, 8 et 12 en D | 1, 2, 4, `fast`, `all`, lus sur la machine ; efficacité et montée à `fast` | DEC-148 et la seconde passe de la demande : les nombres se disent par ce que la machine a |
| Sonde de bridage, cas « -c utility » et « -b » | — | joués dans les séries de A5 d'aujourd'hui, que la commande lance sous `taskpolicy` (le processus mesuré, jamais un réglage du système) ; le lancement déjà bridé, tapé par le mainteneur | A5 « comme aujourd'hui » |
| Rapport des niveaux de la sonde (« À remesurer », point 4), les démarrages | sa dispersion sur plusieurs démarrages | dans un seul processus : `PROBE_LEVEL_STARTS` (5) mesures à `PROBE_LEVEL_CALIBRATION_MS`, séparées par `PROBE_LEVEL_START_PAUSE_MS` ; **ce ne sont pas des démarrages du processus** | l'état de la machine (chaleur, fréquence, files du système) passe d'une mesure à l'autre, et la pause n'en efface qu'une part ; des démarrages au sens strict, chacun avec son processus et son étalonnage, restent possibles par plusieurs courses `calm` |
| Rapport des niveaux de la sonde (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md` §3.25 point 3, « Ce que le banc doit changer » (3)), la mesure longue | la dispersion des mesures courtes « comparée par la règle commune à celle d'un étalonnage saturé long » | une seule mesure longue : sa dispersion n'est pas mesurée (écart interquartile pris nul) ; le jugement porte sur les rapports seuls ; l'écart de chaque médiane en pas de l'horloge (`steps_apart`) est publié sans verdict | une dispersion de la mesure longue demanderait plusieurs mesures de 10 s ; c'est à l'architecte de dire s'il la veut |
| Comparaison des mesures courtes à la longue : la règle (DEC-103, `bench_runner`) | la règle commune, `noise_gap` | **une variante, à l'architecte** : `compare_long` n'appelle pas `noise_gap` ; « apart » seulement au-delà de la plus grande de deux bornes, deux fois l'écart interquartile des rapports courts et une marge d'horloge (un pas et demi sur chaque médiane de la mesure longue, ramené au rapport), appliquée **même quand l'écart interquartile des mesures courtes n'est pas nul**, quand la règle commune ne tient compte de l'horloge que si les deux écarts sont nuls | le rapport est le quotient de deux médianes lues chacune au pas de l'horloge : un seul pas sur l'une suffisait à donner « apart » par la règle commune ; sous les bornes, rien n'est tranché, le défaut reste (DEC-103) |
