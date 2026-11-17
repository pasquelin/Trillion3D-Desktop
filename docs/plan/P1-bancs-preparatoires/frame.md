# Demande de bancs — design `docs/design/frame.md` (P1)

Date : 2026-11-17. Demandeur : l'architecte de `frame.md`. Destinataire : l'agent qui conduit
le chantier, qui confie l'écriture à un agent de mesures (`opus` pour écrire le banc).

Règles communes (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la porte » ;
`bench/README.md`) : projet Cargo autonome hors du workspace, toolchain 1.99.1, édition 2024,
`unsafe_code = "forbid"`, aucune logique du moteur, aucun nom d'Unreal, un seul banc à la fois
sur la machine, profil release au niveau de CPU du dépôt (`apple-m1`), build **sans**
instrumentation, secteur branché, mode d'énergie le plus performant, applications fermées,
état thermique relevé avant et après, médiane et dispersion publiées, jamais le meilleur
essai. Chaque série écrit un JSON avec la machine, la commande exacte et le commit. Le banc
partage la partie « machine » commune de `bench/prep-maths/` (provenance, conditions).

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
| Q-W5 | le coût d'un réveil d'un processus endormi | sert à valider le seuil C-5 du design (`frame.md` §3.10 : ≤ 1 réveil par seconde pour tout le processus, 0,1 attendu du socle, le journal étant réveillé par celui qui écrit ; ≤ 1 ms de CPU par seconde sur la machine de référence) : si le réveil mesuré rend le seuil en temps intenable au nombre de réveils permis, ce seuil en temps est revu au rapport de P1 ; les seuils en comptes ne bougent pas |
| Q-W7 | débit mémoire du processeur (partie D) | voir la règle de la partie D |
| Q-W6 | `spin_sleep` : stratégie « céder le cœur » face à « indication de boucle » | publié comme état de l'art : confirme ou infirme, sur la machine, le conseil d'Apple de ne pas céder le cœur dans une attente |

### Ce que le banc ne mesure pas

- l'effet d'une classe de qualité de service sur ces chiffres : la poser demande un appel C
  (aucune bibliothèque sûre lue ne l'offre : `thread-priority` 3.1.1 n'a rien pour les
  classes de macOS, lu dans son source) ; c'est `ordonnanceur.md` qui en décide ;
- la cadence d'affichage (synchronisation verticale, lien d'affichage du système) : P2.
