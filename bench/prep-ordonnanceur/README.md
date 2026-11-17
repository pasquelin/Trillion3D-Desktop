# Banc — prep-ordonnanceur

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/design/ordonnanceur.md` le 2026-11-17
(`docs/plan/P1-bancs-preparatoires/ordonnanceur.md`, parties A à F : la demande fait foi).
Il ne mesure que des bibliothèques tierces et des appels de la plateforme passés par elles :
aucune logique du moteur (ni graphe de frame, ni file de travail, ni boucle de workers à
nous), aucun `unsafe` écrit dans le banc. Il n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-S1 à Q-S10 de `ordonnanceur.md` (`[à mesurer : prep-ordonnanceur …]`) |
| **Chantier d'introduction** | P1 |
| **Commandes** | deux, depuis la racine du dépôt, dans un Terminal au premier plan (voir « Commandes de la mesure ») : la mesure principale (parties A, A5, B, B4, C, D, E, F), puis, **le mode basse consommation basculé par le mainteneur**, la seconde moitié de la partie E (E2) |
| **Sorties** | `bench/resultats/P1/prep-ordonnanceur.json` (mesure principale) et `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` (E2) ; sorties brutes (un JSON par lancement du programme mesuré, journaux de build, rapports `--timings`) dans `bench/resultats/brut/prep-ordonnanceur/<date>/`, ignoré par git |
| **Durée** | estimée, pas mesurée : mesure principale 30 à 45 min (build, pause d'une minute, attente réglée, environ 29 min de mesure) ; E2 environ 4 min (voir « Durée ») |

**Résultats : pas encore mesurés.** Aucun chiffre de ce banc n'est publié avant la mesure
réelle, lancée après la relecture complète du code (DEC-078) et la conformité. Les essais à
blanc faits à l'écriture ne sont pas des mesures et ne sont pas versés.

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
autre machine que la machine de référence (demande, « Conçu, non mesuré ») ; l'étiquette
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
par les `Cargo.lock`, toutes compilées avec la toolchain 1.99.1 :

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

`cargo deny check bans licenses sources` avec le `deny.toml` du dépôt, refait par
`tools/check.sh bench` sur les trois projets le 2026-11-17 : **bans ok, licenses ok,
sources ok** pour chacun. Un avertissement, pas une erreur, pour le programme mesuré et le
témoin : deux versions de `syn` (2.0.119, tirée par `windows-implement`, dépendance de
`gdt-cpus` sous Windows seulement ; 3.0.10, tirée par `thiserror-impl`, que `sysctl` tire,
et par `serde_derive`). Le graphe du programme mesuré sous macOS compte 34
paquets (`cargo tree -e normal --target aarch64-apple-darwin`).

Le résultat écrit les versions résolues et leurs licences (`result.resolved_versions`).

### Aucun `unsafe` chez nous

Tout passe par des interfaces sûres : la classe d'un thread par `gdt_cpus::set_thread_priority`,
sa relecture par `NSThread::currentThread().qualityOfService()`, l'état d'énergie par
`NSProcessInfo`, les clés de topologie par `sysctl`, le comptage des allocations par
`stats_alloc` (l'allocateur global se déclare `static GLOBAL: &StatsAlloc<System> =
&INSTRUMENTED_SYSTEM;`, une référence partagée, sans `unsafe`). Le numéro du cœur courant
n'a pas d'interface sûre : la partie A reconnaît le type de cœur à la vitesse (méthode de la
demande). Le bridage de A5 passe par la commande du système `taskpolicy`, qui lance le
programme mesuré : elle ne touche qu'à ce processus, jamais aux réglages du système.

Pièges connus du contrôle de conformité : il refuse le suffixe `_unchecked` et prend
`&'static mut` pour un `static mut`. Le banc n'emploie ni l'un ni l'autre ; aucune forme
mesurée n'en a été désavantagée (aucune fonction `_unchecked` des bibliothèques mesurées
n'est appelée).

## Partie A — où le système place un thread selon sa classe

**Question.** Classe des workers de frame, de service et des travaux de fond ; le
tourniquet POSIX 47 face à la classe interactive ; le processus bridé (A5).

**Méthode.** Chaque thread exécute un noyau de multiplications-additions qui ne touche pas
la mémoire, par tranches de 200 µs de temps réel (`A_SLICE_US`), et note les itérations de
chaque tranche. Une tranche est classée « performance » ou « efficacité » par la plus proche
(écart absolu) de deux vitesses de référence. Une tranche qui dure plus de deux fois le
temps demandé (`A_INTERRUPT_FACTOR`) est « interrompue » (le thread a quitté son cœur) : non
classée, sa vitesse compte quand même dans les vitesses du thread.

**Étalonnage — écart à la demande, à lire.** La demande prend pour références un thread seul
en classe interactive et un thread seul en classe arrière-plan, avec une chaîne dépendante.
Les essais à blanc du 2026-11-17 sur la machine de référence (chargée par d'autres sessions)
ont donné **un rapport de 1,00** entre ces deux références, avec la chaîne comme avec un
noyau de débit : un thread seul en arrière-plan a tourné à la vitesse du thread interactif,
alors qu'avec 12 threads interactifs en même temps les tranches se séparent nettement en
deux vitesses (environ 3,8 fois, avec le noyau de débit). Appliquée à la lettre, la demande
arrêterait la partie A (« méthode inopérante »). Le banc garde donc la méthode de la demande
en premier, et n'en sort que si elle ne sépare pas :

1. références de la demande (deux threads seuls), noyau `chain` (la chaîne dépendante de la
   demande) ;
2. mêmes références, noyau `throughput` : 64 multiplications-additions indépendantes par
   itération (seize vecteurs de quatre, tenus en registres), dont la vitesse suit le nombre
   d'unités de calcul du cœur et non la seule latence ;
3. étalonnage « saturé » avec le même noyau : autant de threads interactifs que de
   processeurs logiques (`A_SATURATION_THREADS`, `auto`), tous les cœurs occupés ; les
   vitesses des tranches sont coupées en deux groupes par la coupure qui laisse le moins de
   dispersion dans chacun (sur le logarithme de la vitesse) ; la médiane du groupe rapide est
   la référence « performance », celle du groupe lent la référence « efficacité ». La part
   des tranches du groupe lent est publiée (attendue près de 4/12 sur cette machine).

Le premier qui sépare d'au moins 1,5 (`A_LEAST_SEPARATION`, seuil de la demande) est
gardé ; tous ceux qui ont été essayés sont publiés (`calibrations`), avec le noyau retenu
(`kernel_used`). Si aucun ne sépare, la partie A s'arrête et le dit, comme le veut la
demande. `T3DD_PREP_ORDONNANCEUR_A_KERNEL=chain` et
`T3DD_PREP_ORDONNANCEUR_A_SATURATION_THREADS=0` rendent la méthode de la demande à la
lettre. Les deux constats ci-dessus viennent d'essais sur machine chargée : ce ne sont pas
des mesures, la mesure réelle les confirmera ou non.

**Charges.** N threads identiques, N ∈ {1, 4, 8, 12, 16}, 10 s de mesure après 2 s
d'échauffement, une pause d'une seconde entre deux séries, pour chaque mode :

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

Puis le mélange « moteur », dans cet ordre : 8 threads interactifs seuls, 8 interactifs + 4
utilitaires, 8 interactifs seuls, 8 interactifs + 4 arrière-plan (chaque mélange se lit
contre la série « seuls » qui le précède).

**Ce qui se mesure.** Par mode et par N : part des tranches sur cœur performance (par thread
et en tout), itérations par seconde (médiane, p10 et dispersion par thread, et sur toutes les
tranches mises ensemble), migrations apparentes (changement de type entre deux tranches
classées), tranches interrompues, tranches par seconde ; la classe relue par
`objc2-foundation` au début et à la fin de chaque thread, et ce que `gdt-cpus` dit avoir
appliqué. Le test `platform::tests::a_posed_class_reads_back` vérifie le fait que la demande
demande de confirmer (classe posée par `gdt-cpus`, relue par `NSThread`).

**Règle de décision** (recopiée de la demande) :
- Classe des workers de frame : la classe interactive (0), sauf si le tourniquet 47 donne
  **à la fois** une part sur cœur performance au moins égale à N = 8 **et** une vitesse p10
  par thread meilleure d'au moins 10 % hors du bruit ; même alors, la classe du système
  reste le défaut (DEC-108) : le tourniquet reste un réglage de `tasks.frame_class`, et son
  chiffre est publié.
- Classe des workers de service : `utilitaire` si, dans le mélange « moteur », la vitesse
  des 8 threads de frame ne baisse pas de plus de 3 % avec les 4 threads de service à côté ;
  sinon `arrière-plan`, à condition que les threads arrière-plan avancent (au moins une
  tranche par seconde).
- Ce que la classe dit au système : si, en mode `utilitaire` à N = 4, au moins 90 % des
  tranches sont sur cœur efficacité, la classe oriente bien le service sur cette machine ;
  sinon le design l'écrit comme un risque. Le nombre de workers de service n'est pas décidé
  ici.
- Repli si dans le bruit ou méthode inopérante : interactive (0) pour la frame, utilitaire
  pour le service ; pour le processus bridé, la relecture de classe seule.

Lecture faite par la commande : la vitesse p10 comparée est le 10ᵉ centile de toutes les
tranches des 8 threads mises ensemble, et le bruit, deux fois le plus grand de leurs écarts
interquartiles ; la baisse du mélange compare les médianes des tranches des threads de
frame. Si aucune des deux conditions de la règle de service ne tient, la règle ne répond
pas : le résultat le dit et applique le repli.

**A5 — processus bridé.** Le mélange 8 interactifs + 4 utilitaires, relancé deux fois avec
le programme mesuré sous un plafond posé par `taskpolicy` : `taskpolicy -b` (arrière-plan)
puis `taskpolicy -c utility` (plafond de classe utilitaire). Les tranches sont classées avec
les références et le noyau de la partie A du même lancement (A5 exige A). Mesuré pour chaque
thread : la classe relue au début et à la fin, la part sur cœur performance, la vitesse p10.
**Règle** : si les threads relisent toujours « interactive » alors que leur vitesse tombe à
celle des cœurs efficacité (la médiane de leurs tranches est plus proche de la référence
« efficacité »), le design ajoute la détection du bridage aux faits qu'il lit ; sinon la
relecture de classe suffit.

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
frame. Les primitives alternent à l'intérieur de chaque cas (même paire, même durée de
sommeil). Allocations par réveil : celles de tout le processus pendant les réveils gardés,
divisées par leur nombre.

**Nombre de réveils — écart à la demande.** La demande en veut 100 000 par cas. À 200 ms de
sommeil, cela ferait 5 h 30 par cas et 36 cas : impossible. Le banc garde 100 000 réveils à
50 µs et règle les autres pour qu'un cas dure environ 20 s : 20 000 à 1 ms, 1 250 à 16 ms,
100 à 200 ms (`B_WAKES`), après 100, 100, 10 et 5 réveils d'échauffement non gardés
(`B_WARMUP_WAKES`). À 200 ms, le p99 de 100 réveils n'est qu'une indication : la fiche de
résultat le dira.

**Rafales** (B1 seulement, tout interactif) : un réveilleur réveille k ∈ {1, 2, 4, 7}
dormeurs endormis depuis 1 ms, (a) tous d'un coup (`burst`), (b) en chaîne (`chain` :
chaque réveillé réveille le suivant) ; 5 000 rondes après 100 d'échauffement ; mesuré : le
temps entre le premier appel du réveilleur et le moment où le dernier dormeur tourne.

**Ce qui se mesure.** Durée de l'appel côté réveilleur (ns : p50, p99, max et le reste),
latence jusqu'au réveillé (ns), allocations par réveil, temps jusqu'à ce que les k tournent.
Le coût de deux lectures de l'horloge à la suite est publié à côté (`clock_overhead_ns`),
jamais soustrait.

**Règle de décision** (recopiée de la demande) :
- Primitive de sommeil : B1 si elle tient ≤ 5 µs au p99 côté réveilleur, sans allocation.
  B2 est écartée quel que soit son temps. Si B1 dépasse, le design le dit et la question
  devient un dossier de crate-frontière (DEC-083), sans rien décider ici.
- Durée de rotation avant sommeil : le banc dit si le plafond (1/256 de la période d'image
  à 120 images par seconde, DEC-116 : 33 µs) est au-dessus du p99 d'un réveil ; s'il est
  dessous, le défaut passe à 1/128. Pour les workers de service sur une machine à cœurs
  lents : 0 sauf si leur latence de réveil dépasse 1 ms au p50.
- Politique de réveil : « en chaîne » si le temps pour que 7 workers tournent n'est pas
  plus de 20 % au-dessus de « d'un coup » ; sinon « d'un coup » jusqu'au nombre de tâches
  poussées.
- Repli si dans le bruit : B1, étalonnage gardé pour la frame et 0 pour le service, réveil
  en chaîne.

Lectures faites par la commande : le p99 de l'appel de B1 est le pire des trois paires et
des quatre durées ; le plafond se lit contre la latence p99 frame → frame après 1 ms de
sommeil (la durée de B4 ; les autres durées sont dans le résultat) ; la rotation du service
se lit sur le pire p50 frame → service des quatre durées ; la politique compare les
médianes à 7 dormeurs, bruit compris.

**B4 — l'étalonnage au démarrage.** Un lancement du programme mesuré par démarrage : deux
threads fraîchement créés, de classe interactive, se réveillent l'un l'autre par
`park`/`unpark`, 200 puis 400 allers et retours (`B4_ROUND_TRIPS` : la demande prévoit 400
si 200 ne suffit pas, les deux sont mesurés à chaque démarrage). Chaque réveil est mesuré de
l'envoi au réveillé sur l'horloge commune. Valeur étalonnée : la médiane, ou le 10ᵉ centile
si le p90 dépasse 4 fois la médiane ; plafonnée par 1/256 de la période d'image à 120 par
seconde (la valeur plafonnée est publiée, la comparaison se fait **avant** le plafond, qui
cacherait l'écart). Durée : de la création des deux threads à leur fin. 30 démarrages sur la
machine telle qu'elle est, puis 30 sous une charge que le banc ajoute lui-même : autant de
threads qui calculent sans classe posée que de processeurs logiques (`B4_LOAD_THREADS`),
lancés une seconde avant (`B4_LOAD_SETTLE_MS`) et arrêtés après.
**Règle** (recopiée) : l'étalonnage est gardé si, sur machine calme, il tombe à ± 30 % de la
médiane de B1 (frame → frame, endormi depuis 1 ms) dans 90 % des démarrages et dure moins de
20 ms ; sinon le design passe à 400 allers et retours, puis, si cela ne suffit pas, le dit
par amendement. Publiés aussi : la part des démarrages où le 10ᵉ centile a remplacé la
médiane, et l'écart entre ce centile et la médiane de B1. Repli si dans le bruit :
étalonnage gardé. B4 exige B dans le même lancement pour sa comparaison (sinon : « non
mesuré »).

## Partie C — files de référence

Tous les threads interactifs. Chaque vol de C1 et chaque opération de C2 et C3 est mesuré
par deux lectures de l'horloge, rangées dans un histogramme fait avant la boucle (aucune
allocation du banc dans une fenêtre comptée ; résolution 1/32, maximum exact).

- **C1** : `crossbeam_deque::Worker<u64>` (LIFO) et 7 `Stealer`s ; par « frame », le
  propriétaire pousse puis dépile n ∈ {32, 64, 200, 1 000} éléments pendant que les voleurs
  volent ; 10 000 frames après 100 d'échauffement. Allocations par frame (tout le
  processus), ns par poussée et par retrait (par frame), par vol réussi, à vide, à refaire ;
  contrôle que chaque élément est pris une fois.
- **C2** : `crossbeam_deque::Injector<u64>`, 1, 4 et 12 producteurs, 8 consommateurs,
  1 200 000 éléments en tout ; allocations par 1 000 éléments, ns par opération.
- **C3** : `crossbeam_queue::ArrayQueue<u64>` de capacité 1 024, mêmes charges ; la
  latence d'une poussée compte ses essais refusés quand la file est pleine (leur nombre est
  publié) ; p99 et p99,9.

**Règle de décision** (recopiée) :
- Si C1 montre des allocations en régime établi pour n ≥ 64 et C2 pour tout n, le design
  garde sa file fixe et sa file globale bornée ; sinon `crossbeam-deque` redevient
  candidate pour la file locale, départagée par le banc annoncé.
- Seuil pour la file fixe du moteur (banc annoncé) : poussée + retrait local au plus 10 %
  au-dessus de C1 ; vol au plus 10 % au-dessus de C1 (publiés par n).
- Si C3 a un p99,9 au-dessus de 20 µs à 12 producteurs, le design ajoute une file globale
  par famille de workers et réduit le nombre de producteurs qui partagent la même file ;
  repli : C3 gardée.

Lecture : le p99,9 de C3 est le pire de la poussée et du retrait. Constaté à l'essai : à
n = 64, la file de `crossbeam-deque` tient dans son tampon initial et n'alloue pas ; la
règle lue à la lettre (n ≥ 64) dépend donc de ce cas, publié à part
(`c1_steady_allocations`).

## Partie D — bibliothèques de tâches

**Charges** (identiques pour chaque candidate ; tableaux de `f32` en 1 024 morceaux de 256
éléments, découpés en arbre binaire de `join` jusqu'à une feuille d'un morceau) :
D1 « boucle large » (16 multiplications-additions par élément) ; D2 « graphe de frame » (D1,
puis deux passes indépendantes qui lisent son résultat) ; D3 « petites tâches » (200 tâches
vides par frame en 8 chaînes de 25) ; D4 « repos entre frames » (D2 avec 8 ms de pause entre
frames). 1 000 frames après 100 d'échauffement ; 1, 2, 4, 8 et 12 threads.

| Candidate | Forme |
|-----------|-------|
| `rayon-core` 1.13.0 | `ThreadPoolBuilder` avec `spawn_handler` (threads créés par le banc), nombre de threads réglé ; la boucle des frames tourne dans un seul `install`, sur un worker du pool ; D3 en chaînes de `join` |
| `rayon-core-scope` | D3 seulement : chaînes de `spawn` dans un `scope` (chaque tâche lance la suivante) |
| `chili` 0.2.1 | `ThreadPool::with_config` (le fil appelant compte dans le nombre de threads ; `chili` ajoute un fil à lui pour son battement, intervalle publié) et `Scope::join` ; D3 en chaînes de `join` |
| témoin séquentiel | un seul thread, mêmes calculs |

**Équité.** Même nombre de threads qui calculent pour chaque candidate ; chaque candidate
part d'un thread pilote neuf, posé interactif, dont ses threads sont créés (ou qu'il est) :
ils héritent de sa classe de la même façon ; la classe de chacun est relue par une passe non
mesurée et publiée (`pool_classes_read`). Le temps d'une frame est pris autour de la frame,
par le pilote.

**Ce qui se mesure.** Temps de frame (ns : p50, p99 et le reste), allocations par frame en
régime établi (tout le processus), efficacité à 8 threads (accélération sur le témoin
séquentiel ÷ 8) ; pour D4, le temps entre le début de la frame et le moment où
min(8, threads) threads ont commencé une feuille (une marque par feuille, la même pour
toutes les candidates).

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
niveau, état thermique, mode basse consommation) ; 1 000 lectures après 10 non gardées. Les
valeurs lues sont publiées (`values`).

**Règle** (recopiée) : intervalle par défaut 2 000 ms si la relecture complète coûte au plus
50 µs au p99 ; sinon seule `hw.perflevel0.logicalcpu` est relue à cette cadence, et le
reste à la commande ; si même cette clé coûte plus de 50 µs, 10 000 ms. Repli : 2 000 ms.

**E2 (seconde commande, mode basse consommation actif).** Le mainteneur bascule lui-même le
mode (DEC-108) ; aucun agent ni le banc ne touche aux réglages du système. E2 relit les
valeurs (`hw.perflevel0.logicalcpu`, `hw.perflevel0.logicalcpu_max`,
`hw.perflevel1.logicalcpu`, `activeProcessorCount`, état thermique) et rejoue la partie A à
N = 8 (`E2_A_THREADS`) dans tous les modes, avec son propre étalonnage et, quand le résultat
principal est trouvé (`E2_MAIN_RESULT`), avec le noyau et les références de la mesure
principale. **Règle** : si le mode basse consommation ne change pas le nombre de cœurs
disponibles, le design le dit, et la relecture garde l'état thermique pour le journal.

La commande vérifie l'état du mode avant de bâtir la mesure et à la fin : la mesure
principale refuse de partir s'il est actif, E2 refuse s'il ne l'est pas, et un changement
pendant le lancement met le résultat de côté (échec).

## Partie F — poids des dépendances

Le témoin `weight/` dépend de (a) `sysctl` seul, (b) `sysctl` + `gdt-cpus`, (c) (b) +
`objc2-foundation` (options de la demande). Chaque build se fait dans une copie neuve du
témoin sous `target/bench/prep-ordonnanceur-weight/` (ignoré par git, hors des dossiers que
le contrôle `bench` parcourt), où la configuration Cargo du dépôt s'applique comme au moteur
(niveau `apple-m1`, plancher de tout build du moteur) ; profils du moteur repris dans son
manifeste. Build à froid (profil `dev`, `--timings`, rapports gardés dans le dossier brut),
puis build incrémental après l'ajout d'une ligne à `src/main.rs` ; 5 répétitions, les
variantes tournant de l'une à l'autre ; puis un build `release` de chaque, pour la taille de
l'exécutable. Les sources des dépendances sont rapatriées pendant le build du banc (`cargo
fetch --locked`) : les builds mesurés tournent `--offline`.

**Règle** (recopiée) : publiée seulement ; si (c) ajoute plus de 3 s au build à froid, le
design le signale au rapport de P1. Lecture : écart des médianes à froid, (c) − (a).

## Protocole

- Build du programme mesuré : profil `release` du moteur redonné par `--config`
  (`opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`, sans assertions de
  débogage), `-C target-cpu=apple-m2` ; la commande refuse un environnement qui changerait
  ce build (`RUSTFLAGS`, variables de profil…, mêmes listes que `prep-maths`, tenues contre
  `xtask` par un test) et vérifie ce que le programme dit avoir été compilé pour
  (`--describe`). La ligne qui rejoue ce build est dans le résultat (`probe_build`).
- Machine : `bench-runner` (verrou « un seul banc à la fois », refus, pause d'une minute
  après le build, attente d'une machine calme, conditions avant et après, masquage des
  chemins). Les conditions sont relevées aussi avant chaque partie
  (`parts.<X>.conditions_before`) ; l'état d'énergie (`NSProcessInfo` : mode basse
  consommation, état thermique, processeurs actifs) au build, au début et à la fin.
- Une pause de 10 s entre deux parties (`PAUSE_BETWEEN_PARTS_S`) ; F en dernier (ses
  builds chauffent la machine).
- Échauffements : écrits partie par partie ci-dessus, exclus des mesures.
- Statistiques : médiane et dispersion (p10, q1, p50, q3, p90, p99, p99,9, max, écart
  interquartile), jamais le meilleur essai. Règle de bruit (DEC-103), écrite dans le
  résultat : un écart qui ne dépasse pas deux fois le plus grand écart interquartile des deux
  séries comparées est « dans le bruit », et la règle de repli s'applique.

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
   cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Sur une machine qui travaille à côté (DEC-103) :

   ```sh
   T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
     cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Résultat : `bench/resultats/P1/prep-ordonnanceur.json`.

2. **Le moment où le mainteneur bascule le mode** : quand la commande 1 a fini (elle écrit
   `prep-ordonnanceur: wrote …`), le mainteneur ouvre Réglages du système › Batterie et met
   le mode basse consommation (« Mode économie d'énergie ») sur **Toujours** (ou « Sur
   l'adaptateur secteur »), puis attend quelques secondes.

3. **Seconde moitié de la partie E** (mode basse consommation actif) :

   ```sh
   T3DD_PREP_ORDONNANCEUR_PARTS=E2 cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --
   ```

   Même préfixe que ci-dessus sur une machine chargée. Résultat :
   `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json`. Elle lit le résultat de
   la commande 1 (`E2_MAIN_RESULT`) pour comparer les valeurs et reprendre ses références.

4. **Le mainteneur remet le mode basse consommation sur « Jamais »**, dès la fin de la
   commande 3.

Chaque commande refuse de partir si le mode n'est pas dans l'état attendu, et le dit. Rien
n'est jamais écrasé : rejouée, une commande refuse tant que son résultat existe (donner un
autre `--output`).

## Réglages

Chacun est une variable `T3DD_PREP_ORDONNANCEUR_<NOM>` ; non posée, elle prend son défaut
(un défaut plus court pour un essai à blanc) ; posée et incomprise, la commande s'arrête
avant tout build (sortie 2). Le résultat écrit tous les réglages effectifs et ceux qui ont
été posés (`bench_settings`). Ceux de `bench-runner` (`T3DD_BENCH_*`) sont dans
`bench/shared/README.md`.

| Réglage | Mesure | Essai | Rôle |
|---------|--------|-------|------|
| `PARTS` | `A,A5,B,B4,C,D,E,F` | idem | parties lancées, dans l'ordre ; `E2` seule (commande 3) ; A5 exige A |
| `PAUSE_BETWEEN_PARTS_S` | 10 | 0 | pause entre deux parties, en s |
| `A_MODES` | les huit modes | idem | modes de la partie A (et de E2) |
| `A_THREADS` | `1,4,8,12,16` | `1,4` | valeurs de N |
| `A_MIX_FRAME_THREADS` | 8 | 2 | threads de frame des mélanges |
| `A_MIX_SERVICE_THREADS` | 4 | 1 | threads de service des mélanges |
| `A_WARMUP_MS` | 2000 | 20 | échauffement de chaque série |
| `A_MEASURE_MS` | 10000 | 100 | mesure de chaque série |
| `A_SLICE_US` | 200 | 200 | durée d'une tranche |
| `A_CHUNK` | 256 | 256 | itérations entre deux lectures de l'horloge |
| `A_INTERRUPT_FACTOR` | 2 | 2 | au-delà de ce multiple de la tranche, une tranche est interrompue |
| `A_PAUSE_MS` | 1000 | 10 | pause entre deux séries |
| `A_CALIBRATION_MS` | 5000 | 100 | mesure de chaque référence |
| `A_LEAST_SEPARATION` | 1.5 | 1.5 | écart minimal des deux références (demande) |
| `A_KERNEL` | `auto` | `auto` | `chain` (demande), `throughput`, ou `auto` (voir « Étalonnage ») |
| `A_SATURATION_THREADS` | `auto` | `auto` | threads de l'étalonnage saturé ; `auto` = processeurs logiques ; 0 = jamais |
| `A5_BRIDLES` | `background,utility` | idem | plafonds de A5 (`taskpolicy -b`, `taskpolicy -c utility`) |
| `E2_A_THREADS` | 8 | 2 | N de la partie A rejouée en E2 |
| `B_PRIMITIVES` | `std-park,parker,spin` | idem | B1, B2, B3 |
| `B_PAIRS` | `frame-frame,frame-service,service-frame` | idem | paires de classes |
| `B_SLEEPS_US` | `50,1000,16000,200000` | `50,1000` | durées de sommeil avant le réveil |
| `B_WAKES` | `100000,20000,1250,100` | `200,50` | réveils gardés, par durée |
| `B_WARMUP_WAKES` | `100,100,10,5` | `5,5` | réveils d'échauffement, par durée |
| `B_WAKER_SPIN_US` | 1000 | 1000 | fin de l'attente du réveilleur passée à tourner |
| `B_BURST_SIZES` | `1,2,4,7` | `1,7` | dormeurs des rafales |
| `B_BURST_ROUNDS` | 5000 | 50 | rondes gardées par rafale |
| `B_BURST_WARMUP_ROUNDS` | 100 | 5 | rondes d'échauffement |
| `B_BURST_SLEEP_US` | 1000 | 1000 | sommeil avant chaque ronde |
| `B4_STARTS` | 30 | 2 | démarrages par état de la machine |
| `B4_ROUND_TRIPS` | `200,400` | idem | allers et retours étalonnés à chaque démarrage |
| `B4_SPREAD_FACTOR` | 4 | 4 | p90 au-delà duquel le centile de repli remplace la médiane |
| `B4_FALLBACK_PERCENTILE` | 10 | 10 | centile de repli |
| `B4_LOAD_THREADS` | `auto` | `auto` | threads de la charge ajoutée ; `auto` = processeurs logiques |
| `B4_LOAD_SETTLE_MS` | 1000 | 100 | délai entre le départ de la charge et les démarrages |
| `B4_LOAD_LIMIT_S` | 600 | 60 | durée maximale de la charge, si la commande ne l'arrête pas |
| `FRAME_RATE` | 120 | 120 | cadence visée (DEC-116) |
| `SPIN_FRACTION_DENOMINATOR` | 256 | 256 | plafond de la rotation : 1/256 de la période |
| `C_SIZES` | `32,64,200,1000` | idem | éléments par frame de C1 |
| `C_FRAMES` | 10000 | 200 | frames gardées de C1 |
| `C_WARMUP_FRAMES` | 100 | 10 | frames d'échauffement de C1 |
| `C_STEALERS` | 7 | 7 | voleurs de C1 |
| `C_PRODUCERS` | `1,4,12` | idem | producteurs de C2 et C3 |
| `C_CONSUMERS` | 8 | 8 | consommateurs de C2 et C3 |
| `C_ITEMS` | 1200000 | 12000 | éléments de chaque série de C2 et C3 |
| `C_CAPACITY` | 1024 | 1024 | capacité de la file bornée |
| `D_THREADS` | `1,2,4,8,12` | `1,2` | threads des candidates |
| `D_CANDIDATES` | `sequential,rayon-core,rayon-core-scope,chili` | idem | candidates |
| `D_LOADS` | `D1,D2,D3,D4` | idem | charges |
| `D_CHUNKS` | 1024 | 64 | morceaux |
| `D_SHAPE` | `256,16,1,8,25` | idem | éléments par morceau, multiplications-additions par élément, morceaux par feuille, chaînes, tâches par chaîne |
| `D_FRAMES` | 1000 | 20 | frames gardées |
| `D_WARMUP_FRAMES` | 100 | 3 | frames d'échauffement |
| `D_PAUSE_MS` | 8 | 8 | pause entre deux frames de D4 |
| `E_READS` | `1000,10` | `20,2` | lectures gardées, lectures d'échauffement |
| `F_REPEATS` | 5 | 1 | répétitions des builds à froid et incrémentaux |
| `E2_MAIN_RESULT` | `bench/resultats/P1/prep-ordonnanceur.json` | idem | résultat principal que lit E2 |

Ce qui n'est pas un réglage, et pourquoi : les seuils des règles (10 %, 3 %, 90 %, 5 µs,
1 ms, 20 %, ± 30 %, 20 ms, 20 µs, 50 µs, 3 s) sont ceux de la demande, pas un comportement
du banc ; les changer changerait la question (`src/rules.rs`). Les 64 voies du noyau de
débit font partie de sa définition (seize vecteurs en registres), publiées dans le résultat.

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| part sur cœur performance | fraction | tranches classées « performance » ÷ tranches classées |
| itérations par seconde | it/s | itérations d'une tranche ÷ sa durée réelle |
| migrations apparentes | nombre | changements de type entre deux tranches classées successives d'un thread |
| appel de réveil | ns | de la lecture de l'horloge avant l'écriture du drapeau à celle après l'appel |
| latence de réveil | ns | de la lecture avant l'appel à la première lecture du réveillé |
| tous éveillés | ns | du premier appel au réveil du dernier dormeur |
| allocations | nombre | allocations et réallocations de tout le processus (`stats_alloc`) |
| temps de frame | ns | autour de la frame, par le pilote |
| montée | ns | du début d'une frame de D4 au moment où min(8, threads) threads ont commencé une feuille |
| durée de lecture | µs | autour d'un appel |
| build à froid, incrémental | s | du lancement de Cargo à sa fin |
| taille | octets | exécutable `release` |

## Comparaison avec Unreal

Sans objet : banc préparatoire de bibliothèques tierces.

## Format du résultat

L'enveloppe de `bench-runner` (banc, essai ou non, `machine_at_rest` et ses raisons, date,
commit, commande, machine et OS, réglages, attente, conditions avant et après, durées), puis
`result` : `probe_build`, `toolchain`, `resolved_versions` (programme mesuré et témoin),
`energy` (au build, au début, à la fin), `noise_rule`, `verdicts` (une entrée par question
Q-S1 à Q-S10 et une pour E2 : verdict, chiffres lus, règle), `parts` (par partie : conditions
avant, durée, résultat complet du programme mesuré). Le résultat de E2 a la même forme, sa
seule partie étant `E2`.

## Seuils

Ceux de la demande, recopiés partie par partie ci-dessus et appliqués par `src/rules.rs`.

## Durée

Estimée à l'écriture, pas mesurée (les essais à blanc ne durent qu'environ une minute) :

| Partie | Estimation |
|--------|-----------|
| build du programme mesuré, pause, attente | 1 à 2 min, 1 min, 0 à 10 min |
| A | environ 10 min (étalonnages jusqu'à 40 s ; 40 séries de 13 s ; 4 mélanges) |
| A5 | 30 s |
| B | environ 11 min (36 cas d'environ 20 s ; rafales 45 s) |
| B4 | quelques secondes |
| C | environ 15 s |
| D | environ 3 min (D4 : 1 100 frames avec 8 ms de pause par candidate et par nombre de threads) |
| E | 1 s |
| F | environ 2 à 3 min |
| pauses entre parties | 70 s |
| **mesure principale** | **30 à 45 min** |
| **E2** | **environ 4 min** (dont 1 min de pause après le build) |

## Pièges connus

- Placement sous charge étrangère : la partie A mesure le placement sous la charge du
  moment, pas le comportement à vide (demande) ; elle se relance sur une machine calme au
  rapport de P1 (DEC-103).
- Un processus hors du premier plan peut voir ses minuteries regroupées : lancer depuis le
  Terminal au premier plan.
- Le tourniquet 47 à 16 threads occupe toute la machine 12 s.
- Les allocations sont celles de tout le processus : un fil d'une bibliothèque (le battement
  de `chili`, les voleurs de C1) compte avec le reste — c'est voulu, c'est ce que paierait le
  moteur.
- Les durées sont prises par deux lectures de l'horloge, dont le coût est publié
  (`clock_overhead_ns`) : pour C, du même ordre que l'opération mesurée.
- À n = 64, `crossbeam-deque` tient dans son tampon initial (voir partie C).
- E2 lu sans le résultat principal : valeurs publiées sans comparaison.

## Essai à blanc

`cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur -- --trial`
(et `T3DD_PREP_ORDONNANCEUR_PARTS=E2 … -- --trial` pour E2, qui continue alors même si le
mode n'est pas dans l'état attendu, en le disant). Il prend les défauts courts de la colonne
« Essai », ne fait ni pause ni attente, écrit `trial.json` dans le dossier brut, et n'est
jamais une mesure. Il dure environ une minute, dont une quarantaine de secondes de builds de
la partie F.

## Écarts à la demande, en un coup d'œil

| Point | Demande | Banc | Pourquoi |
|-------|---------|------|----------|
| étalonnage de A | deux threads seuls, chaîne dépendante | celui de la demande d'abord ; puis noyau de débit ; puis étalonnage saturé | à l'essai, la méthode de la demande ne séparait pas (rapport 1,00) ; `A_KERNEL=chain A_SATURATION_THREADS=0` la rend à la lettre |
| réveils par cas (B) | 100 000 | 100 000 à 50 µs ; 20 000, 1 250, 100 aux autres durées | 100 000 réveils de 200 ms dureraient 5 h 30 par cas |
| B4, valeur comparée | valeur étalonnée | valeur avant le plafond | le plafond (33 µs) cacherait l'écart ; la valeur plafonnée est publiée |
| B4, deux comptes | 400 seulement si 200 échoue | 200 et 400 à chaque démarrage | la règle de repli se lit sans relancer |
| `rayon-core`, frames | non précisé | la boucle des frames dans un seul `install` | le pilote est l'un des threads, comme avec `chili` |
| résultats | `bench/resultats/P1/prep-ordonnanceur/` | deux fichiers `bench/resultats/P1/prep-ordonnanceur.json` et `…-basse-consommation.json` | un seul JSON par commande, comme les autres bancs (`bench-runner`) |
| mode basse consommation | basculé par le mainteneur à la demande de l'agent | deux commandes, le mainteneur bascule entre les deux | `bench/README.md` : un banc se lance sans interaction |
