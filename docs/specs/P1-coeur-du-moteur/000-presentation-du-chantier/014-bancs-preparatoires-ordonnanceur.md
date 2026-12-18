# Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (P1)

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


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-01-partie-a-ou-le-systeme-place-un-thread.md](015-bancs-preparatoires-partie-a-ou-le-systeme-place-un-thread.md) | 97 | Partie A — Où le système place un thread selon sa classe (priorité 1) |
| [03-01-partie-b-cout-d-un-reveil-priorite-1.md](016-bancs-preparatoires-partie-b-cout-d-un-reveil-priorite-1.md) | 87 | Partie B — Coût d'un réveil (priorité 1) |
| [12-01-seconde-passe-2026-11-18-parties-c-et.md](017-bancs-preparatoires-seconde-passe-2026-11-18-parties-c-et.md) | 108 | Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2 de l'étude) … Questions ouvertes de la seconde passe (`ordonnanceur.md`) |
| [13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md) | 246 | Troisième passe (2026-11-18) : `bench/prep-panne-systeme/` … Questions de la troisième passe (`ordonnanceur.md`) — tranchées par `ordonnanceur.md` §3.24, point 1 |
| [14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md) | 413 | Dépouillement de la mesure (2026-11-18) … À remesurer |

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
[02-01-partie-a-ou-le-systeme-place-un-thread.md](015-bancs-preparatoires-partie-a-ou-le-systeme-place-un-thread.md)
## Partie B — Coût d'un réveil (priorité 1)
[03-01-partie-b-cout-d-un-reveil-priorite-1.md](016-bancs-preparatoires-partie-b-cout-d-un-reveil-priorite-1.md)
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
[12-01-seconde-passe-2026-11-18-parties-c-et.md](017-bancs-preparatoires-seconde-passe-2026-11-18-parties-c-et.md)
### D, candidates de la seconde passe (B2) : `forte` et `bevy_tasks`
[12-01-seconde-passe-2026-11-18-parties-c-et.md](017-bancs-preparatoires-seconde-passe-2026-11-18-parties-c-et.md)
### C4 et C5, partie C élargie (B3) : file à blocs, Chase et Lev, `crossbeam-deque`
[12-01-seconde-passe-2026-11-18-parties-c-et.md](017-bancs-preparatoires-seconde-passe-2026-11-18-parties-c-et.md)
### Questions ouvertes de la seconde passe (`ordonnanceur.md`)
[12-01-seconde-passe-2026-11-18-parties-c-et.md](017-bancs-preparatoires-seconde-passe-2026-11-18-parties-c-et.md)
## Troisième passe (2026-11-18) : `bench/prep-panne-systeme/`
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### La maquette
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Les quatre variantes, et ce que chaque comparaison isole
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Partie T — taille de l'exécutable
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Partie F — la frontière seule
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Partie G — un graphe de systèmes qui ne panique pas
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Partie R — la récupération quand un système panique
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Partie X — contrôle en `abort`
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Protocole
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Règle de décision, écrite avant la mesure (DEC-204, lu avec DEC-130)
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Le lot qu'il précède
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Le chemin web (`abort`)
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Machine et plateformes (DEC-148)
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
### Questions de la troisième passe (`ordonnanceur.md`) — tranchées par `ordonnanceur.md` §3.24, point 1
[13-01-troisieme-passe-2026-11-18-bench-prep.md](018-bancs-preparatoires-troisieme-passe-2026-11-18-bench-prep.md)
## Dépouillement de la mesure (2026-11-18)
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Ce qui a tourné
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Verdicts
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Partie A — placement des threads par classe
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Partie B — réveil, rotation, étalonnage
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Partie C — files
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Partie D — bibliothèques de tâches (barre de vitesse)
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Partie E — relecture de la topologie, E2
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Partie F — poids des dépendances (dev, 5 constructions à froid par variante)
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Seconde passe de la demande : non mesurée
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### Amendements que ces mesures imposent à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### À revoir par le mainteneur
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
### À remesurer
[14-01-depouillement-de-la-mesure-2026-11-18.md](019-bancs-preparatoires-depouillement-de-la-mesure-2026-11-18.md)
