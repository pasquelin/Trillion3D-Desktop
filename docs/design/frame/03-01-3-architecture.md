# frame — 3. Architecture … 3.7 Le graphe d'un pas
Index : [frame.md](../frame.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
                   ┌───────────── conducteur (un thread, presque toujours endormi, ≤ 2 µs par réveil proposés) ────┐
 horloge ─────────►│ lit l'heure │ reprend les lots finis │ décide │ lance des lots │ dort jusqu'à la prochaine échéance │◄── réveils
                   └──────┬──────────────────────┬────────────────────┬───────────────────────────────────────────┘
                          │ lot de pas (n pas)   │ lot de service      │ lot d'image
                          ▼                      ▼                     ▼
  piste A : [frontière ▪ systèmes ▪ application ▪ réactions ▪ publication ▪ bilan] ×n ─► emplacement ─► sortie : [applique ▪ interpole]
  piste B : […] ×m                                                                                       (P3 : envoi des changements au GPU)
            ── tout s'exécute sur les workers ; ▪ = nœud exclusif ; chaque lot possède ce qu'il touche ──
```

Cinq idées portent tout le design :

1. **Un conducteur qui ne fait que décider.** Il lance des lots et s'endort ; un lot fini rend
   ce qu'il possédait par une file sans verrou et ne le réveille que s'il l'a demandé (§3.5).
   Tout travail dont la durée dépend du monde ou d'un module part dans un lot (§3.8).
2. **La propriété passe d'un étage à l'autre.** Un lot de pas possède son monde et son
   emplacement ; la sortie possède les emplacements qu'elle lit (§3.6).
3. **Un pas est un seul graphe.** Ses sections à un thread sont des nœuds exclusifs du graphe,
   exécutés sur un worker ; un lot de n pas réarme le graphe sans repasser par le conducteur
   (§3.7).
4. **La simulation a sa propre horloge, en entiers, et calcule en avance d'un intervalle.**
   Le pas k part au début de son intervalle et calcule l'état de la fin de celui-ci ; l'image
   montre l'état d'il y a le temps de publication mesuré, pas un pas entier (§3.3, §3.9).
5. **Un pas prouvé vide n'est pas joué** (§3.10).

### 3.2 Module au choix ou socle (DEC-101)

**Socle**, toujours présent (`core.md` §3.2) : sans boucle de frame, aucun hôte n'avance.

- un module **non choisi** n'a ni systèmes, ni canaux de publication, ni réglages, ni
  commandes ;
- un module **éteint** n'a aucun nœud dans le graphe d'aucune piste et aucun canal ; la boucle
  ne le visite jamais (test « module éteint », §12) ;
- **allumer ou éteindre** se fait par `module.enable` / `module.disable`, sans redémarrer : la
  commande est acceptée au nœud de frontière d'un pas, et `module.enable` rend `pending`. Un changement du jeu de modules d'une piste se fait en deux temps : d'abord les graphes qui lui correspondent sont compilés, hors de la frame ; puis, à un même point de service, S3 arrête ou installe le module, S6 lie et installe le graphe de pas et lie le graphe de service, et le conducteur installe le graphe de service au retour du lot. Le pas suivant ne joue jamais un nœud d'un module arrêté. Un nœud dont la cible a disparu ne joue rien (plan nul pour un nœud parallèle ; fin sur place pour tout nœud d'un module absent) et ne prend aucun accès. L'hôte des modules crée, à l'étape `declare` de chaque module, un `ModulePresence` à « absent », qu'il passe à chaque nœud du module par `NodeSpec::presence` ; le nœud S3 le pose à « présent » quand `install` a réussi et à « absent » au début de `stop`. Tout nœud d'un module absent, de pas ou de service, parallèle ou exclusif, finit sur place sans plan ni tâche (`ordonnanceur.md` §3.7, étape 2) et ne prend aucun accès : le pas suivant ne joue jamais un nœud d'un module arrêté, même si le nouveau graphe n'a pas pu s'installer. Le changement a donc lieu
  entre le dernier pas joué avant ce point de service et le premier pas joué après, et c'est ce
  qui est écrit au relevé (§3.8). La préparation lourde
  d'un module (lecture de fichiers, compilation) n'a jamais lieu là : elle se fait avant, en
  travail de fond (§3.8).

**Deux options de la crate, pour le multijoueur (DEC-136, §3.15)**, que le module réseau active
(P9) et qu'un jeu solo ne prend pas : `paired-tracks` (pistes appariées dans un processus : le
test, et l'hébergement par un joueur) et `rollback` (graphe de resimulation, journal des
actions, clés et registre des effets émis, rembobinage). Sans elles, leur code n'est pas
compilé ; la marque de construction de `core.md` §3.6 dit si elles sont là. Tout ce code vit
dans le lot `frame-L9`. Ce qui reste toujours là, et ne coûte rien : le rôle des pistes, la
phase `send` vide, l'étape (a′) du nœud 1, les points d'accroche génériques de §3.15.

### 3.3 Le temps : réel, simulé, pas

**Trois temps, trois types.** Aucun temps n'est un flottant accumulé (`core.md` §3.3).

| Temps | Type | Qui l'écrit | Qui le lit |
|-------|------|-------------|------------|
| réel | `Nanos` (horloge monotone, `core.md`) | le conducteur, une lecture par cycle pour décider | le conducteur ; l'étage de sortie (instant de l'image) ; les relevés |
| simulé d'une piste | `SimInstant(u64)`, ns depuis la naissance de la piste | le nœud de frontière, une fois par pas | les systèmes, par `SimClock` |
| index | `TickIndex` (pas d'une piste), `FrameIndex` (images produites), de `t3dd_base` | idem | tous |

**L'instant d'un pas, exact.** Une piste garde une ancre de cadence `(k₀, instant₀, cadence)` ;
depuis la seconde passe (DEC-181), la cadence est une **cadence rationnelle** `num/den` (`Rate` de
`core.md` §3.13 : `120`, ou `24000/1001` pour le film), et le pas k mène de
`t_k = instant₀ + ⌊(k − k₀)·10⁹·den / num⌋` à `t_{k+1}`, en entiers de 128 bits : même exactitude,
même coût (quand `den = 1`, c'est la formule entière d'avant), aucune dérive face à une vidéo à
29,97 images par seconde (§3.16). À 120 Hz, la cadence par défaut (DEC-116), deux durées seulement (8 333 333 et
8 333 334 ns) et le pas 120 tombe sur 1 s exactement ; à 60 Hz, 16 666 666 et 16 666 667 ns, et
le pas 60 sur 1 s (essai compilé du 2026-11-17 à 60 Hz ; refait à 120 Hz le même jour par un
calcul de la même formule, sans compiler).

**Le pas qui contient un instant, l'inverse exact.** Chaque fois que ce design date quelque chose
« au pas où tombe » un instant (une commande datée sur un code temporel, §3.16 point 3 ; l'intention
de visée, §3.17 point 6 ; les deux états qui encadrent un instant demandé, §3.16 point 4), il prend
l'inverse de `core.md` §3.13, `Rate::index_at_ns(ns: u64) -> u64` =
`⌊((ns + 1) × num − 1) / (10⁹ × den)⌋` : **la dernière image (ici, le dernier pas) qui commence au
plus à `ns`**. Rapporté à l'ancre de la piste : pour un instant `t ≥ instant₀`, le pas est
`k₀ + index_at_ns(t − instant₀)` (`tick_at`, §4). Cet inverse rend `k` pour `t_k` et pour
`t_{k+1} − 1` : aucun pas perdu ni doublé, même quand la durée du pas n'est pas un nombre entier de
nanosecondes (à 120 Hz, l'instant 8 333 333 ns est bien dans le pas 1). La forme naïve
`⌊ns × num / (10⁹ × den)⌋` rangeait ce même instant dans le pas 0 ; ce design ne l'emploie nulle
part. Une cadence dont la période tombe sous la nanoseconde est refusée par `core.md`
(`base.rate_period_under_ns`) ; les bornes des cadences du §9 n'y mènent jamais (au plus 4 000 Hz
pour une sortie, fois 1 024 pas par image en `lockstep`, soit une période d'environ 244 ns), et une
`Rate` construite par du code qui la refuse remonte l'erreur telle quelle. L'inverse lui-même est
prouvé par `core.md` (`rate_instants_exact_over_a_day`, lot `core-L1`) ; ce design vérifie
seulement son report sur l'ancre, dans `rational_rate_never_drifts` (§12) :
`tick_at(tick_start(k)) = k` et `tick_at(tick_start(k + 1) − 1 ns) = k`, ancre déplacée comprise.

**Le pas où une nouvelle cadence prend effet** (accordé avec `reglages.md` §13 : `frame.sim.rate_hz`
se déclare `reload(resource("track_clock"))`). Changer la cadence change la durée du pas, l'ancre,
l'historique des pas et les défauts `auto` qui en dérivent (`max_ticks_per_job`, puis
`max_backlog_ticks` et `max_pending_ticks`, qui dimensionnent l'anneau des emplacements, §3.6) :
c'est un rechargement, pas une écriture de champ. La nouvelle valeur est résolue tout de suite et
se lit « en attente » dans `frame.status` ; aucun pas ne la voit tant que son horloge ne
l'applique pas. Le conducteur, qui voit ce rechargement en attente, lance le **lot de service** de
la piste au retour de son lot de pas ; son nœud S6 pose la nouvelle ancre `(k, t_k, nouvelle
cadence)` et le nouveau `SimStep`, où k est le premier pas qui n'a pas été joué, recharge l'anneau
des emplacements avec les défauts dérivés recalculés, et refait l'historique des pas. **Le pas k
est le premier à la nouvelle cadence.** Ce pas dépend de l'endroit où le lot de pas s'est arrêté,
donc du temps réel, comme le pas d'une commande des surfaces : il est **relevé** (« cadence c à
partir du pas k ») et le rejeu l'applique au même pas, en arrêtant son lot juste avant k pour y
placer le même service. Le résultat reste donc exact au rejeu. `frame.sim.step_mode` garde sa
prise d'effet `next_boundary` : appliqué à l'étape 1c du pas k, il vaut à partir du pas k+1, et le
nœud de bilan du pas k pose l'ancre.

**Ce que reçoivent les systèmes** (ressources du monde) :

- `SimClock { tick, start, end }` : change à chaque pas, pas en pause. Le lire, c'est dépendre
  du passage du temps (§3.10) ;
- `SimStep { duration_ns, seconds: f32, seconds_f64: f64 }` : la durée **nominale**, calculée au
  changement de cadence, constante entre deux changements ; c'est elle que les intégrations
  utilisent ;
- le temps réel **n'est pas** offert aux systèmes de simulation (rejeu).

**Quand un pas part : au début de son intervalle.** En mode `realtime`, une ancre réelle
`(k_r, réel_r, échelle)` rend le pas k **dû** à `W(t_k) = réel_r + (t_k − t_{k_r}) / échelle`.
Le pas k part donc quand le temps réel atteint le **début** de l'intervalle qu'il calcule, et
l'état de fin, `S(t_{k+1})`, est publié **avant** que le temps réel l'atteigne, de la durée du
calcul près. C'est ce qui permet de n'afficher qu'avec le retard de publication mesuré, et non
un pas entier (§3.9, §3.12). Seule l'échelle (`frame.time_scale`) est un flottant : elle ne règle
que l'heure de départ des pas.

| Événement | Effet sur l'ancre réelle |
|-----------|--------------------------|
| démarrage, reprise, sortie de sommeil sans échéance, changement d'échelle, de cadence ou de mode | nouvelle ancre : le prochain pas est dû maintenant ; aucune rafale après une pause (CL-7) |
| temps abandonné | nouvelle ancre au pas courant ; perte comptée et émise (`frame.time_dropped`) |
| verrouillage sur l'écran (§3.9) | l'ancre suit les instants d'image fournis par P2 ; la simulation dérive du temps réel d'au plus la tolérance de verrouillage, sans effet sur ce qu'elle calcule |

**Quatre modes d'horloge** (`frame.clock_mode`) : `realtime` (défaut d'un hôte) ;
`as_fast_as_possible` (rejeu, CI, bancs : chaque pas part dès que le précédent a fini, et une
piste endormie saute à sa prochaine échéance) ; depuis la seconde passe (DEC-181, §3.16),
`lockstep` (**image par image** : N pas par image, l'image suivante après la fin de la précédente,
rien de sauté ni de deviné, une sortie qui est une fonction pure du numéro d'image) et `external`
(**dirigée de l'extérieur** : les pas et les images sont dus quand une source le dit, carte de
synchronisation, code temporel, horloge de réseau, runtime d'un casque, horloge du son). La pause
est un état de piste.

**Deux modes de pas** (`frame.sim.step_mode`) :

| Mode | Ce qu'il fait | Rejeu | Interpolation |
|------|---------------|-------|---------------|
| `fixed` (défaut) | pas de durée nominale constante | exact, en ne relevant que les commandes et les entrées | oui |
| `variable` | un pas par image ; durée = temps réel écoulé × échelle, bornée entre `min_step_fraction` et `max_step_ticks` pas nominaux | exact aussi : la durée de chaque pas est relevée | non |

### 3.4 Les pistes de simulation

Une **piste** (`SimTrack`) : un monde de l'ECS, son horloge, son état (éveillée, endormie, en
pause), sa file de commandes datées, ses emplacements, son graphe de pas, ses compteurs, et,
depuis DEC-136, son **rôle** : `authority` (le monde qui fait foi : le seul monde d'un jeu solo,
celui d'un serveur, la piste d'autorité d'un hôte), `mirror` (une copie en marche liée avec son
autorité, §3.15), `predicting` (un monde qui prédit et se corrige, P9) ou `view` (aperçu,
éditeur : pas d'actions de jeu). Les
graphes des pistes tournent en parallèle sur les workers. Aucun monde « courant » (FRM-F9).
Usages : la piste du jeu ; un monde d'aperçu (Q-7) ; en P3b, le monde de l'éditeur (en pause,
il n'avance que par commandes) et ceux des aperçus ; une piste de test.

**Combien de pistes (A3).** La table des pistes n'a pas de taille fixée au démarrage : elle part
d'une capacité `frame.tracks.initial` et **double** quand une piste s'ajoute au-delà. Ajouter une
piste vient toujours d'une commande (création d'un monde, ouverture d'un aperçu), jamais d'un
pas : la croissance se fait chez le conducteur, entre deux cycles, en une allocation de
quelques centaines d'octets, comptée par C-2 comme un événement hors régime (comme la création
d'un archétype dans `ecs.md`). Chaque piste demande à l'ordonnanceur **deux graphes**, son pas et
son service. Tout graphe est compilé hors de la frame par un travail de fond, sans le monde ; lié dans le lot de service, hors d'un pas ; installé ensuite. Le graphe de pas est lié et installé par S6 ; le graphe de service est lié par S6 et installé par le conducteur au cycle où le lot de service rentre, avant le lot suivant de la piste. Un graphe qui n'est pas lié n'est jamais installé. (§3.8) ; `ordonnanceur.md`
(§3.7, `13a337d`) fait grandir sa table de graphes de la même façon : `task.graphs.initial`
emplacements au départ, puis des segments de taille double, alloués à la compilation, hors
exécution, avec la garde `task.graphs.limit` (accepté). La seule borne, `frame.tracks.limit`, est une garde contre une boucle qui créerait des
mondes sans fin ; elle se change à chaud.

Une piste naît avec son monde et meurt avec lui (tranché, §3.8) : `scene.open` avec
`into: new_track` crée le monde (`World::with_reserved_id` de `ecs.md`) et la piste dans le lot de service
(nœud S2), en pause ; la fermeture de la scène retire l'une et l'autre au même nœud.

### 3.5 Le conducteur

**Où il tourne.** Sur le thread qui appelle `Engine::run`, attaché à l'ordonnanceur en rôle
`Conductor` (`ordonnanceur.md` §3.11), classe `Critical`, et déclaré
**`CoreOccupancy::Sleeping`** (`ordonnanceur.md` §3.19) : il dort presque tout le temps, la règle
des workers ne lui retire donc aucun cœur. Il n'exécute aucune tâche. P2 l'a décidé
(`presentation.md` §3.6, amendement 13 point 114) : sur un thread dédié dès que le module `window`
est présent, déclaré `Sleeping` lui aussi ; sur le thread qui appelle `Engine::run` sans lui.

**La pompe d'un fil attaché** (`ordonnanceur.md` amendement 34 point 24 ; amendement 26 point 1).
`AttachedThread::pump` rend `Result<PumpReport, TaskError>` et refuse `task.wait_inside_task` quand
il est appelé depuis une tâche (`ordonnanceur.md` amendement 34 point 24). Le conducteur n'appelle
pas `pump` (ni ce design ni `crates/t3dd_frame/src`, lus le 2026-11-30) ; s'il l'appelle un jour,
c'est hors de toute tâche, et une erreur rendue remonte, jamais avalée. L'aide d'essai de
`crates/t3dd_frame/src/step/tests.rs` garde `let _ =` et ne change pas.

**La période d'image visée, donnée à l'ordonnanceur.** `ordonnanceur.md` (§3.13, §3.20) règle le
budget d'un lot et celui d'un pas de travail de fond en fractions de « la période d'image visée
par `frame.md` » (`task.batch_budget_fraction`, `task.background_step_budget_fraction`, un
seizième par défaut). Ce design la définit et la lui transmet (`set_target_frame_period`) :

| Hôte | Période visée | D'où elle vient |
|------|---------------|-----------------|
| P1, avec l'étage de sortie d'essai | `1 / frame.output.rate_hz` | le réglage du projet |
| P1, sans étage de sortie (serveur, sans fenêtre) | le pas nominal de la piste principale, `1 / frame.sim.rate_hz` (8,3 ms à la cadence par défaut) | le seul rythme qui existe |
| P2, avec un écran | l'intervalle entre deux images que la présentation a choisi : la cadence nominale de l'écran, ou celle du limiteur si elle est plus basse ; pour un écran à cadence variable, la borne haute de la plage | `presentation.md` (§3.9) |
| aucune piste éveillée et aucune image (repos, écran de chargement) | inchangée : les workers prennent du fond entre deux lots (`ordonnanceur.md` §3.13) | — |

Le conducteur la recalcule au cycle où la cadence change (réglage, événement
`frame.cadence_changed` de P2) et ne l'envoie que si elle a changé ; aucune hypothèse sur l'écran
n'est faite (DEC-105).

**Bandes et réveil d'avance** (accord avec `ordonnanceur.md` §13, points 8 et 9). Le lot d'image
est en `Urgent` ; un lot de pas est en `Frame`, **sauf** quand la phase est verrouillée sur les
images (§3.9) : le pas que la prochaine image attend est alors sur le chemin de l'entrée à
l'image, et part en `Urgent`. `prewake` est appelé avant l'échéance d'un lot de pas, avec le délai
que propose `ordonnanceur.md` (la rotation étalonnée), seulement quand la piste est éveillée.

**Son cycle**, réveil par réveil :

1. lire l'horloge monotone une fois (une seconde lecture en fin de cycle ne sert qu'aux
   relevés) ;
2. reprendre les lots finis (`CompletionPort`, sans verrou) : mondes, emplacements, bilans ;
3. pour chaque piste dont le monde est rentré : si un service l'attend, lancer son **lot de
   service** ; sinon décider (pas dus ? endormie ? en pause avec une commande ?) et lancer au
   plus un **lot de pas** ;
4. pour l'étage de sortie : lancer une **image** si elle est due **et** qu'il y a quelque chose
   de nouveau à montrer ;
5. calculer la prochaine échéance et s'endormir jusqu'à elle, ou sans fin.

**Ce qu'il fait lui-même, et sa borne.** Le conducteur ne touche jamais un monde, un module, un
emplacement ni un graphe autrement qu'en les **déplaçant** ; il ne fait aucune allocation en
régime ; son travail est O(pistes + étages) comparaisons et échanges de pointeurs. Borne
proposée : **≤ 2 µs de CPU par cycle** sur la machine de mesure `[à mesurer : bench/frame-pipeline]` ;
installer un graphe de service déjà compilé et lié (`Scheduler::install_graph(slot, BoundGraph)`),
entre deux lots de la piste, est une prise de cellule et un échange de pointeur
(`ordonnanceur.md` §3.7). Tout le reste
— commandes, systèmes, application, publication, service, image — est dans un lot.

**Il ne bloque jamais sur un étage.** Lancer, c'est remettre à l'ordonnanceur et continuer. Un
étage qui n'est pas prêt n'est pas lancé, et le conducteur se rendort.

**Une file pleine.** `run_graph_owned` peut refuser un lot quand la file qui reçoit son départ
est pleine : il rend alors l'entrée dans un `RunRefused { error: task.queue_full, input }`
(`ordonnanceur.md` `0430d6e`, §3.6). Le conducteur reprend l'entrée (monde, emplacement, file
datée) dans la piste, **retente au cycle suivant**, et compte le refus (`frame.run_refused`, par
piste et par genre de lot) ; le lot est en retard, compté comme tout retard (rattrapage, puis
abandon de temps). Rien n'est perdu ni exécuté chez le conducteur. Le port de fin est inscrit
une fois au démarrage du conducteur ; une table de ports pleine (`task.port_table_full`) est une
erreur de démarrage, rendue par `FrameConductor::new`, jamais une frame.

**Comment il dort, comment on le réveille.** L'attente passe par `ConductorWaiter`, pour que P2
puisse la remplacer :

- en P1, `ParkWaiter` : `std::thread::park_timeout(échéance − maintenant)` ou `park()`. Lu dans
  le source de la bibliothèque standard (1.99.1, `58cf8f9c35`) : sous macOS, un sémaphore de
  libdispatch avec délai relatif ; ni verrou, ni allocation, ni cession du cœur ;
- **le réveil** est `Thread::unpark` : un échange atomique, et un signal du sémaphore **si et
  seulement si** le conducteur dort. C'est `WakeHandle`, la poignée que demande `commandes.md` ;
- un réveil en avance ou sans motif ne coûte qu'un cycle vide.
- **mesuré (Q-W3), sur la machine de mesure seulement** (moyenne des 99 % les plus bas, horloge
  déduite ; commit mesuré `51bdf39`, versé en `838186d`) : le réveil B1 coûte au réveilleur 1,19 à
  1,58 µs quand le conducteur dort (seuil 1 µs) et **68 à 119 ns quand il est éveillé** (67,9 ns si le
  réveilleur calcule, 119,5 ns s'il est au repos ; seuil 50 ns) ; sa latence p99 est de 43 à 53 µs.
  **Raccord avec `ordonnanceur.md` §5** (≤ 5 µs au p99 pour le réveil d'un worker) : même appel,
  `unpark`, deux budgets qui ne lisent pas la même chose — ici le coût ordinaire, payé à chaque
  commande qui réveille le conducteur ; là la queue, qui retarde le départ d'un lot. Les deux se
  tiennent ensemble. Les seuils de coût sont manqués ; **B1 reste le meilleur** (le canal et le
  verrou avec condition ne sont pas plus rapides, Q-W4), et la règle « **réveil seulement sur demande** »
  ci-dessous reste ce qui le paie le moins souvent.
- **la sonde de vitesse** (`ordonnanceur.md` §3.25, point 3) **ne tourne jamais chez le conducteur** : un
  worker de frame la fait juste avant de dormir, hors de tout lot ; le cycle du conducteur reste borné à
  2 µs (§3.8). Test `conductor_never_runs_the_probe` (`frame-L2`).

Pourquoi pas un canal de la bibliothèque standard ni un verrou et une condition (§11) : l'envoi
vers un récepteur qui attend prend un verrou (`SyncWaker`, lu dans le même source).

**La précision de l'attente** ne change pas ce que calcule un pas ; elle règle l'heure de départ
des pas. Apple conseille d'attendre un signal plutôt que de tourner ou de céder le cœur (une
cession « peut durer jusqu'à 10 ms », présentation technique 110147, §8). Défaut : l'attente sur
sémaphore seule ; une marge de boucle active ne s'ajoute que si la mesure la justifie
(mesurée : ci-dessous, elle ne la justifie pas). Règle de Q-W1 (`docs/plan/P1-bancs-preparatoires/frame.md`) :
l'attente sur sémaphore seule reste le défaut si son retard p99 est ≤ 250 µs (p99,9 ≤ 1 ms) sans
dérive ; sinon on ajoute la plus petite marge active qui ramène le p99 sous 50 µs, à condition
qu'elle coûte ≤ 2 % d'un cœur à 120 Hz.

**Ce que la mesure a dit, sur la machine de mesure seulement** (MacBook Pro M2 Max, macOS 27 ; DEC-148 :
ce n'est pas une référence ; fiche `docs/plan/P1-bancs-preparatoires/frame.md`, « Dépouillement de
`prep-frame-attente` ») :
- **Q-W1 est manquée.** `park_timeout` se réveille en retard d'**environ un quart de l'attente**, jusqu'à
  environ 5 ms : à la grille de 120 Hz, 1,68 ms au p50 et 4,0 ms au p99 ; aux échéances relatives de
  8,33 ms, 2,1 ms au p50 ; aucune dérive. Le seuil de 250 µs n'est pas tenu ici. **W1 (`park`) reste le
  défaut en attendant**, mais ce retard n'est **pas une limite acceptée** : EX-6 n'est pas tenu sous
  macOS, c'est un **défaut ouvert** (amendement 22), mesuré sans la classe du fil posée, et que les lots
  `frame-attente-mesure` puis `frame-attente-precise` ferment. Le retard décale le départ d'un pas,
  jamais ce qu'il calcule ; `ConductorWaiter::precision` le publie (§3.16, point 7).
- **Aucune marge active ne suffit** : de 25 à 500 µs, le p99 reste de 9 à 24 ms sous charge ; une marge
  de 500 µs ne ramène le retard à presque rien qu'à l'échéance de 1 ms, au prix de 36 % d'un cœur.
  `frame.wait.spin_margin_us` **reste à 0**.
- **Q-W2** : le conducteur demande **la classe la plus haute de chaque plateforme**, chacune par son
  chemin, celui de la classe `critical` d'`ordonnanceur.md` §3.4 (« interactive pour l'utilisateur »
  sous macOS, iOS et iPadOS ; `Highest` sous Windows ; gentillesse −10 sous Linux si le système la
  permet ; la priorité d'affichage d'Android ; celle du kit sur les consoles), posée puis relue. Le
  banc ne l'avait pas posée : **la partie A se rejoue dans ce mode** (série de nuit déjà prête ; depuis
  DEC-223, après la validation, et non plus avant la porte), et les seuils de l'attente (250 µs au p99,
  1 ms au p99,9, sans dérive) se jugent sur cette remesure.
- **À trancher par la mesure (TM-F1, §13).** *Défaut pris en attendant* : `frame.wait.method = park`
  hors de Windows et de Xbox (règle dérivée de §9), `frame.wait.spin_margin_us = 0`, et le retard
  mesuré (environ un quart de l'attente, jusqu'à environ 5 ms, sous macOS sans classe posée) publié par
  `ConductorWaiter::precision`, comme un défaut ouvert. *Banc* : `prep-frame-attente`, partie A
  rejouée avec la classe du conducteur posée, et les voies de l'amendement 22. *Règle* : celle de Q-W1,
  des budgets absolus (p99 ≤ 250 µs et p99,9 ≤ 1 ms sans dérive), **pour toute échéance de 1 à 33 ms**
  (de 1 000 à 30 Hz ; le retard grandit avec l'attente, le pire cas est à 30 et 60 Hz). La spec ne donne
  pas de chiffre (EX-6 : « précis et n'ajoutent pas de latence mesurable ») : ces budgets sont **la
  lecture qu'en fait ce design** (amendement 22 point 6) ; la méthode qui les tient au moindre
  coût devient le défaut de la plateforme ; **si aucune voie ne les tient, ce n'est pas accepté
  d'office** : la question va au mainteneur, chiffres à l'appui (amendement 22) ; entre deux méthodes
  qui tiennent les budgets, la plus rapide au-delà du bruit (DEC-130).
  Changer de méthode est un changement de valeur de `frame.wait.method` : chaque méthode est déjà un
  `ConductorWaiter` écrit (§3.16, point 7).
- **Les autres plateformes** (Windows, Linux, Android, consoles) restent **conçues, à mesurer** : le
  quart de l'attente est un chiffre de macOS, aucun chiffre d'un autre système n'en découle.

**Réveillé seulement quand il le faut.** Chaque lot en vol porte un drapeau « prévenir à la
fin », posé par le conducteur quand la fin de ce lot change ce qu'il ferait avant sa prochaine
échéance (une image attend cette publication, un service attend ce monde, la piste rattrape).
Sinon, la fin est reprise au réveil suivant.

**Essai compilé** (2026-11-17, `unsafe_code = "forbid"`) : un conducteur qui ne fait que
`park_timeout` ; un monde et un emplacement **déplacés** dans un lot qui tourne sur un autre
thread et rendus par une `ArrayQueue` ; réveil conditionné à un drapeau atomique ; `WakeHandle`
et le port sont `Send + Sync`. Garder le monde au conducteur pendant que le lot l'utilise est
refusé (valeur déplacée). `std::thread::sleep_until` est instable sur 1.99.1 (E0658).

### 3.6 Lots, emplacements de frame, et pourquoi aucun étage n'attend

**Un lot** est une exécution de graphe avec une **entrée possédée**
(`run_graph_owned(slot, band, version_base, input, port)` de `ordonnanceur.md`) : l'entrée est
déplacée sans allocation, le graphe s'étend sur les workers, et l'entrée revient par le port de fin
(`port` : le `PortId` rendu une fois par `Scheduler::register_port(Arc<dyn CompletionPort>)`) avec
le bilan (`RunReport`, dont `version_base_end`, la base de versions atteinte, que la piste garde
pour son lot suivant).

| Lot | Entrée possédée | Graphe | Bande |
|-----|-----------------|--------|-------|
| **pas** (une piste, n pas) | le monde, un emplacement libre, la file datée, la base de versions | le graphe du pas (§3.7), réarmé n fois | `Frame` ; `Urgent` quand la phase est verrouillée sur les images (§3.5) |
| **service** (les pistes rentrées qui l'attendent) | leurs mondes, les modules à servir, la demande | le graphe de service (§3.8) | `Frame` |
| **image** (sortie) | les emplacements publiés pris, l'instant affiché | le graphe de l'image : un nœud exclusif qui prend les emplacements et les applique (à l'interpolateur du processeur pour l'ensemble inscrit, à la carte graphique en P3), puis des nœuds parallèles qui tiennent l'état de l'interpolateur depuis leur construction (P1 : étage d'essai ; P3 : préparation du rendu) | `Urgent` |
| GPU (P2) | ce que `gpu.md` définit | — | — |

**Un emplacement de frame** (`FrameSlot`) contient ce qui passe de la simulation à la sortie :
les **voies** de publication (§3.9), l'index des segments par pas, les canaux des modules, le
bilan. Chaque tampon est un `FrameBuffer` (`core.md`). L'emplacement voyage **dans l'entrée
possédée** du lot, que seuls les nœuds exclusifs atteignent (`TaskContext::input()` en partagé est
retiré de `ordonnanceur.md`). Les tâches parallèles d'extraction n'y écrivent donc pas
directement : elles écrivent dans la **sortie rangée par bloc** (`BlockOutput`, `ordonnanceur.md`
§3.18) que le nœud de publication tient depuis sa construction, une case par bloc changé ; le nœud
exclusif de bilan, qui tient l'emplacement en `&mut`, **échange** chaque case contre une voie de
l'emplacement (`std::mem::swap` de deux `FrameBuffer` : trois mots copiés, aucune donnée), dans
l'ordre des blocs. Coût : deux opérations atomiques par case (prise et rendu de l'emprunt de la
case), un échange par case ; aucune copie des enregistrements ; l'ordre est celui des blocs, le
même à chaque partie. L'anneau compte `frame.pipeline.slots` emplacements par piste.

```text
libre ──(lot de pas)──► en écriture ──(lot rendu)──► publié ──(pris par une image)──► en lecture ──(rendu vidé)──► libre
```

**Aucun étage n'attend l'autre, en régime :**

- la **sortie n'attend jamais la simulation** : une image prend tous les emplacements publiés
  depuis la précédente et interpole avec ce qu'elle a (§3.9 dit ce qui se passe si une
  publication manque) ;
- la **simulation n'attend pas la sortie** : sans emplacement libre, le lot suivant reprend le
  dernier emplacement publié et pas encore pris, et y ajoute ses pas ;
- la **seule contre-pression** : un lot de n pas n'est lancé que si les pas publiés non pris plus
  n restent sous `max_pending_ticks` (n est réduit pour tenir) ; un emplacement ne porte donc
  jamais plus de `max_pending_ticks` pas, et l'index des segments de chaque emplacement est
  réservé pour ce nombre, à la création de l'anneau. **La limite effective est plafonnée à la
  capacité réservée** : `max_pending_ticks`, et les réglages dont son défaut `auto` dérive
  (`max_backlog_ticks`, `max_ticks_per_job`, et par lui `frame.sim.catchup_span_ms` et la cadence
  `frame.sim.rate_hz`), prennent effet par le même rechargement de
  l'anneau (`reload(resource("frame_slots"))`, au point de service de la piste) ; jusque-là, la
  limite reste celle de l'anneau en place, et `frame.status` montre la valeur demandée et la
  valeur effective (test `segment_index_never_grows`). Aucune constante, aucune croissance en
  marche) ; au-delà de `max_backlog_ticks` de retard, le temps est abandonné ;
  compté, journalisé, émis (`frame.time_dropped`, cause « sortie en retard ») ;
- le lot de **service** d'une piste suspend les pas de **cette** piste seulement, pour au plus
  `frame.service.budget_fraction` du pas nominal (§3.8).

**Le rattrapage, en durée (DEC-116).** Une piste en retard lance un lot de plusieurs pas, au plus
`frame.sim.max_ticks_per_job`. Son défaut `auto` ne se donne plus en pas mais en durée : le
nombre de pas qui couvre `frame.sim.catchup_span_ms` (67 ms) à la cadence de la piste, arrondi
vers le bas, au moins 1 — 4 pas à 60 Hz, **8 pas à 120 Hz**, 16 à 240 Hz. Le retard toléré avant
l'abandon de temps (`max_backlog_ticks`, deux lots) vaut donc environ 133 ms quelle que soit la
cadence, et la contre-pression (`max_pending_ticks`) suit. Ce que la cadence change : à 120 pas
par seconde, rattraper la même durée demande deux fois plus de pas, donc deux fois plus de calcul
qu'à 60 ; c'est le prix de la cadence, compté comme tout retard (`frame.status`, historique).
Rattraper ne change jamais ce que la simulation calcule : les pas sont les mêmes, seule l'heure
où ils partent change.

**D'où viennent les 67 ms : une règle écrite** (préparation de la validation, 2026-11-19 ; la valeur
venait de Trillion3D, d'origine non établie, DEC-073, et n'avait pas de raison à elle). Le retard
toléré avant l'abandon de temps, deux lots, se place à la **borne basse** de ce que font les moteurs
publiés : Godot simule au plus 8 pas de physique par image rendue (133 ms à ses 60 pas par seconde,
documentation de la classe `Engine`, `max_physics_steps_per_frame`) ; Bevy borne l'avance de son temps
virtuel à 250 ms (`bevy_time`, `DEFAULT_MAX_DELTA`) ; Unity à un tiers de seconde, et conseille de
1/10 à 1/3 s (`Time.maximumDeltaTime`). La borne basse, parce que tout temps rattrapé après un accroc
est du retard montré au joueur (il voit le monde d'avant pendant qu'il rattrape) et que le moteur vise
la latence la plus basse (C-7, DEC-069) ; au-delà, mieux vaut abandonner le temps, le dire
(`frame.time_dropped`) et repartir à l'heure. D'où 133 ms ÷ 2 lots ≈ 67 ms par lot. **La borne porte
sur les défauts publiés** (133, 250 et 333 ms), pas sur la plage que Unity conseille (dès 100 ms) : un
défaut est ce qu'un moteur livre à toutes les machines, alors que le bas de cette plage est un choix
de projet, que le nôtre peut faire aussi (`catchup_span_ms` = 50 donne 100 ms au total). **À trancher
par la mesure (TM-F4, §13)** : *défaut* 67 ms ; *banc* : `bench/frame-pipeline` (rattrapage à 60, 120 et
240 Hz) ; *règle, qui ne peut que monter* : 67 ms reste s'il n'abandonne aucun temps sur les retards
ordinaires de départ d'un lot mesurés (p99,9, sans accroc provoqué) ; sinon, la plus petite durée
au-dessus qui les couvre, le **retard total** (deux lots) restant sous la borne haute publiée de
333 ms, soit au plus 166 ms par lot. Elle ne descend pas sous 67 ms : la mesure ne vaut que pour la
machine de mesure (DEC-148), et une durée plus courte ferait abandonner du temps sur les accrocs
ordinaires d'une machine plus lente ; un projet peut la baisser lui-même. Un changement de cadence change le défaut dérivé : il suit le
rechargement `reload(resource("track_clock"))` de la cadence, qui recharge l'anneau au nœud S6 du
lot de service de la piste ; la nouvelle limite vaut à partir du même pas que la nouvelle cadence
(§3.3).

**« N+1 ‖ N ‖ N-1 ».** N compte les images. Pendant que le GPU traite l'image N-1 (P2) et que la
sortie prépare l'image N, la piste calcule les pas que montrera l'image N+1. Les pas ne sont pas
liés aux images, sauf quand les cadences s'accordent et que la phase est verrouillée (§3.9).

### 3.7 Le graphe d'un pas

Accord donné par l'agent qui conduit le chantier aux trois designs (R1), **retenu par
`ordonnanceur.md` (`7a8bf74`, §3.8) après un essai compilé** (1 400 pas, aucune faute, 0
allocation, l'entrée rendue même en cas de faute) :

1. le monde part et revient comme **entrée possédée** du lot ;
2. les nœuds de systèmes tiennent la **possession partagée du stockage** : une `StorageShare`
   (opaque, sans `Clone`), prise par `StorageBinding::share` quand le graphe est **lié**, au nœud
   S6 du lot de service (S2 pour une piste qui naît), donc hors d'un pas (forme B de `ecs.md`,
   `ordonnanceur.md` §3.7) ; ils ne passent pas
   par l'entrée ; les parts sont rendues quand le graphe est retiré, et `world.status` les compte ;
3. l'ordonnanceur offre un **nœud exclusif** : une barrière dans le graphe, dont la tâche reçoit
   l'entrée en exclusif (`&mut`) pendant qu'aucun autre nœud du graphe ne tourne ;
4. un pas est **un seul graphe** ; un lot de n pas le réarme sans repasser par le conducteur.

**Le graphe d'un pas** (`▪` = nœud exclusif, sur un worker ; le reste en parallèle selon les
accès) :

| # | Nœud | Genre | Ce qu'il fait | Fourni par |
|---|------|-------|---------------|------------|
| 1 | **frontière et horloge ▪** | exclusif | (a) les commandes envoyées par les systèmes au pas k-1, dans l'ordre de leur clé, toutes, par `World::drain_sent_commands` (`ecs.md`) ; (a′) depuis DEC-136, les actions de jeu datées de ce pas, dans l'ordre de leurs estampilles, hors budget (§3.15, `commandes.md` §3.16) ; (b) puis, par `t3dd_command::apply_surface_writes` (`commandes.md` `1a9ad54`, §4, §5) : les enveloppes restées dans la table d'attente de la piste, puis les commandes des surfaces qui écrivent, par ordre d'arrivée, sous le budget `command.boundary_budget_permille` (millièmes du pas nominal, défaut 30), celles d'un script à leur pas daté ; avant l'appel, le nœud remplit `BoundaryInput::budget` avec les deux réglages de portée `track` de `commandes.md` (§9.4) — `command.boundary_budget_permille`, budget de la frontière, et `command.busy_retry_permille`, délai conseillé d'un `busy` — lus dans la version de réglages appliquée au monde de la piste (celle qu'une étape (c) a posée ; une version appliquée en (c) au pas k vaut pour la frontière du pas k+1), changés en durées par le pas nominal de la piste ; elle range les lectures du pas dans la table de lectures (une ressource du monde) ; (c) la version de réglages déposée pour ce pas, déjà résolue (`reglages.md` §3.9 : écritures de champs, aucune résolution) ; (d) en P2, les entrées datées de ce pas : la table d'association du jeu les a déjà changées, avant la frontière, en actions de jeu estampillées, appliquées à l'étape (a′) (§3.15 : aucun second chemin) ; (d) ne pose que l'état brut des appareils, lu par l'affichage et jamais par la simulation ; (e) les éditions de scène des commandes `scene.*` de la piste d'édition de leur document, par le `&mut World` que porte `EditCtx`, et les paquets de projection venus d'une autre piste, arrivés dans la file datée comme suites internes (`commandes.md` §3.7.1) et relevés, sous le budget des commandes ; le reste attend le nœud S4 (`scene.md` `35b7bf8`, §3.15). Une édition longue est découpée par la scène en suites internes, chacune sous le budget de la frontière (`scene.md` `379ff38`). Un `CreationBatch` sous `ecs.apply.batch_budget_fraction` du pas reste offert par `ecs.md` à la frontière ; la scène, elle, l'emploie au nœud S4 ; (f) écrit `SimClock` et la base de versions du pas, ce qui **ouvre le pas** du monde (`ecs.md` §3.9). **La pause se décide avant (f)** (amendement du 2026-11-19) : après (a) à (e), si une pause est appliquée, le nœud rend `ExclusiveOutcome::EndRun` **sans exécuter (f)** : le pas k n'est pas ouvert, l'horloge reste au pas k − 1, l'exécution finit tout de suite, et l'entrée revient avec `RunOutcome::Ended { node, steps_completed }`, le monde hors d'un pas | ce design |
| 2 | lectures de la frontière | parallèle, lecture de tout le monde par sa `StorageShare` | les commandes de lecture en `frame_boundary` ; elles voient l'état **après** les écritures du nœud 1, celui que verront les systèmes ; plan = `t3dd_command::boundary_read_count` (nul le plus souvent : fini sur place) ; exécution = `play_boundary_reads` sur chaque lot de lectures, avec l'**échéance** du budget du pas : les lectures comptent dans ce budget, après la part prise par le nœud 1 ; une lecture non commencée à l'échéance reste dans la table et passe en tête au pas suivant | ce design construit le nœud et sa tâche ; `commandes.md` fournit les fonctions et les gestionnaires |
| 3 | systèmes de simulation | parallèle | phase `simulate` | `ecs.md` (nœuds, accès), compilés par `ordonnanceur.md` |
| 4 | **plan d'application ▪** | exclusif | plan des changements différés (`World::apply_deferred`, phase 1) | `ecs.md` |
| 5 | un nœud par magasin | parallèle | données des changements (phase 2) | `ecs.md` |
| 6 | **entités et journal ▪** | exclusif | phase 3 | `ecs.md` |
| 7 | réactions et propagation | parallèle | phase `react` : systèmes qui lisent le journal de structure ; propagation du placement, qui écrit `GlobalPlacement` en ne marquant que les lignes dont la valeur change (§3.9, B5) | `ecs.md` |
| 8 | **application des réactions** : 8a **plan ▪**, magasins, 8b **entités et journal ▪** | exclusif, parallèle, puis exclusif (la même suite que 4 à 6, `apply_nodes(…, AfterReact)` de `ecs.md`) | changements différés des réactions ; sans enregistrement, le nœud 8a rend `Continue` dès sa première lecture (un nœud exclusif n'a pas de plan, `ordonnanceur.md` §4), les nœuds des magasins ont un plan nul et finissent sur place, et 8b rend `Continue` de même | `ecs.md` |
| 9 | publication | parallèle | phase `publish` : une tâche par plage de blocs changés ; chacune écrit les cases de ses blocs dans la sortie rangée par bloc du nœud | ce design |
| 10 | **bilan ▪** | exclusif | lit l'horloge du pas et vérifie la place de l'index des segments, puis échange les cases contre les voies de l'emplacement, dans l'ordre des blocs, et relève l'index des segments du pas (amendement 21 point 34) ; « le pas a-t-il écrit ? » ; systèmes « à chaque pas » actifs ; plus proche `WakeAt` ; puis **réarme** le graphe pour le pas suivant du lot, ou rend l'entrée au port | ce design |

C'est la proposition de `ordonnanceur.md` §3.8, **confirmée et complétée** de trois façons : la
frontière est suivie du nœud de lecture partagé que `commandes.md` a retenu (nœud 2) ; la
phase `react` et son point d'application (nœuds 7 et 8) s'ajoutent, parce que la propagation du
placement doit voir les changements de structure du pas et précéder l'extraction (`ecs.md`
§3.12) ; le bilan échange les sorties rangées contre les voies.

**Le coût des barrières.** Un pas a **au moins six** nœuds exclusifs (1, 4, 6, 8a, 8b, 10), plus un
par système déclaré `exclusive` (`ecs.md` §3.9) ; l'ancien compte de cinq oubliait que le point
d'application de `react` en porte deux (amendement du 2026-11-19). Le budget que
`ordonnanceur.md` propose pour une barrière (≤ 5 µs au p50, ≤ 30 µs au p99) vaut quand du travail
parallèle la précède. Quand tous les nœuds parallèles entre deux nœuds exclusifs ont un plan nul —
un pas où rien ne change, ou une phase `react` vide —, les nœuds exclusifs s'enchaînent **sur le
même worker, sans s'endormir** (accepté par `ordonnanceur.md` §3.7, `13a337d`) : le worker qui
libère un nœud évalue lui-même le plan du suivant ; un nœud à plan nul finit sur place ; le
premier nœud prêt qui a du travail part dans l'emplacement de suite de ce worker ; le réarmement
relance la racine sur le même worker. Un lot de n pas vides coûte **un seul réveil**, et le pas
vide la somme des sections exclusives et des plans, pas six barrières (à 5 µs la barrière, six
barrières feraient 30 µs, au-delà du seuil). Le seuil est un budget absolu tiré de C-5 (§3.10 : 3 ms
par seconde à 120 pas par seconde), il ne dépend pas du nombre de nœuds exclusifs ; il reste mesuré :
**≤ 25 µs de processeur par pas où rien ne change**, tous threads (§3.10) `[à mesurer :
bench/ordonnanceur, « pas vide », avec et sans task.chain_exclusive ; bench/scene-immobile-cpu]`.

**Qui assemble le graphe** (tranché, point 1 du tour d'accord) :

- ce design fournit le **gabarit** du pas : les phases nommées (`boundary`, `simulate`, `react`,
  `publish`), ses nœuds 1, 2, 9 et 10, et les points d'application (après `simulate`, après
  `react`) — c'est la réponse à `ecs.md`, attente 1 ;
- `ecs.md` fournit les nœuds de systèmes de chaque phase avec leurs accès, et la fabrique des
  nœuds d'application (4 à 6, 8) ;
- `ordonnanceur.md` compile le gabarit et les nœuds en un graphe (arêtes tirées des accès dans une
  phase, phases enchaînées par les nœuds exclusifs) et l'exécute. Il offre, essai à l'appui,
  l'entrée en `&mut` à un nœud exclusif et le **réarmement** du même graphe par le nœud de bilan ;
  il offre aussi la **fin anticipée** (accepté, §3.7 et §11 de `ordonnanceur.md`) : tout nœud
  exclusif peut rendre `ExclusiveOutcome::EndRun` ; le nœud de frontière s'en sert pour une pause
  appliquée au pas k (k − 1 pas joués, horloge avancée de k − 1, aucun nœud suivant joué, entrée
  rendue avec `RunOutcome::Ended { node, steps_completed }`), au prix d'un dépôt dans le port.
  La pause se décide **avant** l'étape (f) du nœud 1 : le pas k n'est jamais ouvert, il n'y a rien à
  refermer.

**Qui referme un pas interrompu** (amendement du 2026-11-19). Le monde sait qu'il est « dans un
pas » entre l'étape (f) du nœud 1 et le bilan (`ecs.md` §3.9) ; tant qu'il l'est, il refuse
`World::storage_binding()` (`ShareInStep`), donc S6 et S2 ne pourraient plus lier. Règle : **le monde
revient toujours au conducteur hors d'un pas.** Trois issues :
- `Done` : le bilan (nœud 10) a fermé le pas par `written_in` ;
- `Ended` (pause) : le pas n'a pas été ouvert (ci-dessus) ;
- `Failed { node, code }` (faute nommée d'un nœud, panique d'un nœud du gabarit, `ordonnanceur.md`
  §3.24) : `FrameCompletionPort::finish`, appelé **sur le worker qui finit l'exécution, jamais chez
  le conducteur**, appelle, avant de déposer l'entrée, le **crochet de fin d'exécution** du genre de
  lot (`RunEndHook`, un emplacement par genre, vide par défaut, qui ne coûte rien vide). Le crochet
  du lot de pas appelle `World::abandon_step()` (`ecs.md` §4) si le monde est dans un pas. Le port
  et l'emplacement du crochet sont à `frame-L2` (qui ne dépend pas d'`ecs-L4`) ; le crochet du lot
  de pas est écrit et inscrit par `frame-L3`, avec le gabarit du pas. Le pas abandonné n'a pas de bilan : ses enregistrements différés et ses
  commandes envoyées sont jetés (les voies gardent leur capacité), l'horloge reste celle qu'il a
  écrite et sera réécrite par le nœud 1 suivant, et la piste passe en pause (`frame.stage_failed`,
  §13, point 5). Coût : hors régime (une faute), proportionnel aux voies remplies, sur un worker.
  Un système dont le lot panique (DEC-204) ne fait pas finir l'exécution : il est suspendu, le pas
  continue et son bilan le ferme.
  Tests : `run_end_hook_called_on_worker_before_deposit` et `conductor_end_hook_costs_nothing`
  (`frame-L2`, avec un crochet d'essai) ; `paused_run_never_opens_step` et
  `failed_step_closed_before_world_returns` (`frame-L3`, qui écrit le nœud 1 et le crochet du lot de
  pas ; `World::abandon_step` vient d'`ecs-L4`, que `frame-L3` reçoit par `ecs-L6`).

**Compiler, lier, installer.** Tout graphe est compilé hors de la frame par un travail de fond, sans le monde ; lié dans le lot de service, hors d'un pas ; installé ensuite. Le graphe de pas est lié et installé par S6 ; le graphe de service est lié par S6 et installé par le conducteur au cycle où le lot de service rentre, avant le lot suivant de la piste. Un graphe qui n'est pas lié n'est jamais installé. La compilation
(`Scheduler::compile_graph(GraphSpec) -> CompiledGraph`) a lieu quand un module s'allume ou
s'éteint ou qu'un système s'ajoute ; la liaison (`CompiledGraph::bind(self, binding: &mut dyn Any)
-> Result<BoundGraph, BindRefused>`) reçoit la `StorageBinding` que S6 (ou S2) obtient par
`World::storage_binding()`, hors d'un pas seulement, et rend ensuite ; l'installation prend un
`BoundGraph` (§3.8).

**Plans des racines (B2) : aucun chez le conducteur.** La racine du graphe est le nœud 1, un nœud
exclusif qui a toujours du travail (il écrit `SimClock`) : il n'y a pas de plan à évaluer, et ceux
des systèmes viennent après une barrière, sur les workers. `ordonnanceur.md` propose d'évaluer les
plans des racines chez le soumetteur pour qu'un pas vide ne réveille aucun worker ; ce design le
**refuse pour les lots de pas**, avec cette raison : un pas vide ne coûte un réveil que si la piste
est éveillée, et une piste dont les pas ne changent rien **s'endort** (§3.10) — elle ne lance
alors aucun lot du tout. Le conducteur garde ainsi sa borne proposée (≤ 2 µs par cycle, `[à
mesurer : bench/frame-pipeline]`), indépendante du nombre de systèmes. Pour le lot d'image, la racine est aussi un nœud exclusif (§3.9).

**L'indice d'une commande appliquée est le numéro du pas** qu'elle précède, pas l'indice d'une
image : l'ordre total est `(piste, pas, rang)` (§3.11) ; `commandes.md` l'a repris
(`applied_at_tick` et `track` dans l'enveloppe).

**Qui construit les deux nœuds de la frontière.** `t3dd_frame` : `t3dd_command` ne nomme ni les
types de tâche de l'ordonnanceur ni la part du stockage (`commandes.md` `1a9ad54`, §4 : pas de
boucle entre crates). Le nœud 1 est une tâche exclusive de ce design qui appelle, dans l'ordre,
`World::drain_sent_commands` puis `apply_surface_writes` ; le nœud 2 est une tâche parallèle de ce
design qui tient sa `StorageShare` et appelle `boundary_read_count` puis `play_boundary_reads`.
**Chaque piste a sa table d'attente des enveloppes** (sortie pleine, `commandes.md` §5), de
capacité `command.inbound_capacity`, tenue par `t3dd_command`, rendue au retrait de la piste. Ce
que le design applique : elle est réservée à la **première frontière** de la piste, hors régime et
comptée par C-2, faute d'une fonction de `t3dd_command` qui permette de la réserver au nœud S2
(point ouvert, §13). L'événement d'une commande appliquée
est `command.applied {invocation, name, status, track, tick}`.

**Le budget ne vaut que pour les commandes des surfaces.** Une commande envoyée par un système au
pas k-1 est toujours appliquée au nœud 1 du pas k : la différer selon le temps réel ferait
dépendre la simulation de l'heure. Les commandes des surfaces peuvent attendre la frontière
suivante : leur pas réel est relevé et le rejeu le respecte.

**Où vivent les arguments d'une commande qu'un système envoie** (le point ouvert entre `core.md` et
`commandes.md`, tranché par le point 5 du tour d'accord). **Dans le paramètre `DeferredWriter` du
système (`ecs.md` §3.8, `5734fe3`)**, exactement comme ses changements de structure :
`DeferredWriter::send::<C>(args)` range `args` dans une file typée par commande
(`FrameBuffer<C::Args>`) de la **voie de son participant**, et note sa place dans la **case de son
bloc** (`BlockOutput`). Voies et cases sont rangées **dans le monde** (et non dans l'état du
système : la barrière de frontière doit les atteindre, et un nœud n'atteint pas l'état d'un
autre) ; une voie est un rangement, jamais une source d'ordre. **Même clé d'ordre** que les changements différés : `(rang du système dans le
graphe, rang du bloc dans le plan du système, ligne dans le bloc, rang de l'enregistrement pour
cette ligne)` — rang de bloc, jamais rang de lot ni worker. Le point d'application qui suit le
système **ne touche pas** aux files de commandes. Au nœud 1 du pas suivant,
`World::drain_sent_commands(sink)` les lit **système par système, puis bloc par bloc**, sans tri
ni fusion, et appelle pour chacune la fonction de vidage monomorphisée de sa commande, sur
`&mut World`. Le résultat ne dépend ni du worker, ni du regroupement des blocs en lots,
ni de la taille des blocs (`ecs.md` §3.8, invariance). Les files gardent leur capacité (`recycle`
au vidage).

| Forme | Durée de vie | Ordre | Verdict |
|-------|--------------|-------|---------|
| arène de tâche (`commandes.md`, première forme) | la tâche : une donnée d'arène ne survit pas à la tâche en Rust sûr (essai de `core.md`) | — | impossible sans `unsafe` |
| `WorkerLocal` réduit par participant | jusqu'à la frontière | l'ordre des cellules dépend du worker qui a exécuté la tâche : avec le vol de travail, il change d'une partie à l'autre | **rejeté** : rejeu faux |
| **`DeferredWriter` de `ecs.md`** : voies par participant et cases par bloc, dans le monde | jusqu'à la frontière | clé par rang de bloc, la même à chaque partie et sur toute machine | **retenu** : zéro allocation en régime, aucun tri, un seul mécanisme pour les changements et les commandes |

Le tampon est typé par la commande envoyée : ni effacement de type, ni sérialisation ; une fonction
de vidage monomorphisée par commande est inscrite à la déclaration. Un système ne peut pas envoyer
une commande `setting.*` qui écrit : `DeferredWriter::send` la refuse **à la compilation**, par la
constante « envoyable par un système » de la déclaration de la commande (`ecs.md` §3.8 ; point 5
du tour d'accord ; question 6 de `reglages.md` au mainteneur).

