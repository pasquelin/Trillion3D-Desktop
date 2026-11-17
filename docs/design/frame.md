# Design — La boucle de frame : conducteur, pas fixe, emplacements de frame, interpolation, sommeil

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 (première passe ; les choix marqués `[à mesurer : …]` attendent un banc, ceux marqués `[à accorder avec …]` l'accord avec les designs écrits en même temps) |
| **Specs d'entrée** | `docs/specs/core-boucle-de-frame.md` ; à connaître : `docs/specs/presentation-et-latence.md` (ce que P2 reprend), `docs/specs/core-taches-threads.md` (6.9, machine de référence), `docs/specs/pilotage-et-automatisation.md` |
| **Crates concernées** | `t3dd_frame` |
| **Designs dont celui-ci dépend** | `core.md` et `commandes.md` (BROUILLON, seconde passe, committés sur `develop`) ; écrits en même temps : `ordonnanceur.md`, `ecs.md`, `reglages.md` (§13, « Attendu de… ») ; en aval : `scene.md` (P1), `presentation.md`, `gpu.md`, `render-graph.md` (P2) |

Sources de ce design, lues le 2026-11-17 : la spec ci-dessus en entier, sans s'appuyer sur ce
qu'elle marque `[à vérifier]` (le comportement du mode « chaîne d'échange » sur Metal, l'effet
du ralentissement de l'éditeur hors premier plan) ; `docs/plan/P1-coeur.md` ; les décisions
DEC-083, DEC-086, DEC-091 à DEC-102 ; les designs `core.md` et `commandes.md` ; le source de la
bibliothèque standard de Rust au commit de la toolchain 1.99.1 (`58cf8f9c35`) pour l'attente,
le réveil, l'horloge et les canaux ; le source de `spin_sleep` 1.3.3, `mach2` 0.7.0 et
`thread-priority` 3.1.1 ; la documentation d'Apple et les sources publiques citées en §8. Deux
essais compilés hors du dépôt (toolchain 1.99.1, édition 2024, `unsafe_code = "forbid"`,
`crossbeam-queue` 0.3.14), décrits là où ils servent (§3.5, §3.9). Rien ici ne vient du
source d'Unreal : les constats sur Unreal sont ceux de la spec.

## 1. Objectifs et non-objectifs

Ce design fait avancer le temps du moteur. Il établit :

- **le conducteur de frame** : la petite boucle qui lit l'horloge, décide ce qui doit
  partir, lance les étages sur l'ordonnanceur et dort le reste du temps. Il ne fait jamais
  attendre un étage par un autre et n'attend lui-même jamais la fin d'un étage ;
- **les pistes de simulation** : chaque monde avance par pas fixes, en temps entier, à sa
  propre cadence, indépendante de l'affichage ; rattrapage borné, temps perdu compté et dit ;
  pause, ralenti, pas-à-pas ;
- **les emplacements de frame** : ce qui passe de la simulation à l'étage suivant voyage dans
  des emplacements dont la propriété se transmet, sans verrou, sans copie de pointeur partagé ;
- **la publication par pas et l'interpolation des transformations** (T-CPU-6) ;
- **la scène immobile** (C-5, D16) : la simulation s'endort quand ses pas sont prouvés vides,
  l'étage de sortie ne produit aucune image quand rien n'a changé, et la boucle dit pourquoi
  elle dort ou pourquoi elle veille ;
- **la place de la frontière de commandes** (`commandes.md` §5) et du **point de service**
  (`core.md` §3.9) ;
- **le rejeu exact** : le résultat de la simulation ne dépend ni de la cadence d'affichage, ni
  du ralenti, ni du nombre de workers, ni de l'heure.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Fenêtre, boucle d'événements du système, entrées, présentation, synchronisation verticale, cadence d'affichage, latence entrée → image (C-6, C-7) | P2, `presentation.md`. Ce design lui laisse des points d'accroche précis (§3.12) sans les concevoir |
| L'étage GPU, ses frames en vol (T-LAT-2), ses barrières | P2, `gpu.md`, `render-graph.md` |
| Les workers, le vol de travail, le graphe d'exécution d'un pas | `ordonnanceur.md` |
| Les systèmes, leurs accès déclarés, la détection de changement, les tampons différés | `ecs.md` |
| Le chargement d'une scène dans un monde | `scene.md` |
| La physique, l'animation | P5, P6b ; ils tournent comme des systèmes d'un pas |

**En quoi ce système fait mieux qu'Unreal.** Ce design ne produit pas d'image : C-11 est sans
objet direct (l'interpolation sert la régularité du mouvement, mesurée en P2 par C-6). Il
touche au temps de frame (C-10) par une règle : aucun étage n'attend un autre et aucun thread
ne bloque sur le chemin d'une frame ; et à la dépense du processeur quand rien ne change.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une scène immobile ne coûte presque rien : aucun pas de simulation, aucune image, le conducteur endormi jusqu'au prochain événement ; ≤ 1 ms de CPU par seconde pour tout le processus, le chiffre étant proposé ici | `FRM-F4`, CL-1 : les 29 étapes de la frame tournent à chaque cycle, sans test d'invariance ; aucun redessin à la demande en jeu | **C-5** CPU, banc annoncé `bench/scene-immobile-cpu` (§12) |
| Les étages se recouvrent **sans aucune attente bloquante** : le conducteur ne fait que lancer et dormir, la propriété des données passe d'un étage à l'autre ; la seule contre-pression (au-delà de 8 pas en attente) est comptée et dite | `FRM-F3` : recouvrement assuré par des jalons d'attente bloquants en fin de frame, qui se répercutent sur le pas de temps | `bench/frame-pipeline` : temps bloqué du conducteur = 0, recouvrement visible dans l'historique, retard de lancement des étages |
| La simulation garde sa cadence propre, en temps entier : un rejeu donne **le même monde** quelle que soit la cadence d'affichage, le ralenti, le nombre de workers ou la machine (avec les maths déterministes) | `FRM-F5` : pas variable par défaut, rejeu non reproductible hors pas fixe | test `replay_is_exact_across_rates` (§12) |
| L'attente d'une échéance passe par un sémaphore, sans boucle de cession du cœur ni attente active | `FRM-F6`, `FRM-F13` : sommeil puis cessions de quantum, jusqu'à 2 ms de quasi-attente active par frame sous macOS | banc préparatoire `prep-frame-attente` (précision et CPU), puis `bench/frame-pipeline` (retard des pas sur leur échéance) |
| Pause, ralenti, pas-à-pas et cadence sont des commandes du moteur, sans objet de jeu ni éditeur ; le ralenti ne change jamais la taille du pas, donc ne change pas la simulation | `FRM-F14`, CL-12 | C-8 (parité) ; test `time_scale_does_not_change_results` |
| Plusieurs mondes avancent **en parallèle**, chacun sa piste, sans monde « courant » global | `FRM-F9` | test `tracks_run_concurrently` (horodatages qui se chevauchent) |

## 2. Exigences reprises des specs

### `core-boucle-de-frame.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` ordre des phases documenté, un seul point d'écriture de l'horloge, même delta pour tous | §3.7 : l'ordre d'un pas est fixe et vérifié par test ; le conducteur lit l'horloge monotone **une fois par cycle** et date tout ce qu'il décide ; l'horloge simulée (`SimClock`) est écrite une fois par pas, avant les systèmes, et elle est la même pour tous les systèmes du pas |
| `EX-2` dépendances de lecture et d'écriture déclarées | renvoi `ecs.md` et `ordonnanceur.md` ; ce design ajoute une garantie au niveau des étages : un étage **possède** ce qu'il touche (§3.6), le compilateur refuse que deux étages touchent la même donnée |
| `EX-3` sans changement : ni pas, ni commande de rendu, ni dessin | §3.10 : sommeil de la piste (aucun pas) ; aucune publication ; aucune image demandée à l'étage de sortie |
| `EX-4` avance bornée, réglable, mesurable | §3.6 : `frame.pipeline.slots`, `frame.pipeline.max_pending_ticks` ; l'avance se lit dans `frame.status` et l'historique ; l'étage GPU : P2 (T-LAT-2) |
| `EX-5` pas variable, fixe, plafonné ; découplage dit | §3.3 : pas fixe par défaut, pas variable en option (pas mesuré, borné, relevé pour le rejeu) ; rattrapage borné ; interpolation (§3.9) |
| `EX-6` cadence précise, sans latence ajoutée, méthode documentée | §3.5 : attente par sémaphore jusqu'à l'échéance, méthode choisie par la mesure `[à mesurer : banc préparatoire prep-frame-attente, Q-W1]` ; la cadence d'affichage est celle de P2 |
| `EX-7` pause, arrière-plan, minimisation, sans fenêtre : même structure | §3.7 : une pause est un lot à zéro pas (frontière seule), pas un chemin à part ; arrière-plan et minimisation : l'étage de sortie cesse de demander des images, la simulation suit `frame.background.sim` ; sans fenêtre : pas d'étage de sortie |
| `EX-8` plusieurs mondes sans état global « courant » | §3.4 : une piste par monde, chacune possède son monde ; aucun état global |
| `EX-9` coût attribué par phase, système, monde ; marqueurs de latence | §3.13 et §9 : historique par pas et par image (phases, piste), attribution par système par `ordonnanceur.md` ; marqueurs : échéance, début et fin de chaque phase ; les marqueurs d'entrée et de présentation viennent en P2 |
| `EX-10` aucune allocation dans les phases chaudes | §6 ; C-2 (§12), y compris pendant les passages pause, pas-à-pas, sommeil et réveil |
| `EX-11` rejeu à pas fixe reproductible | §3.11 |
| `EX-12` tout lisible et réglable sans interface | §9 |
| `EX-13` accès déclarés et vérifiés | renvoi `ecs.md`, `ordonnanceur.md` ; au niveau des étages : propriété vérifiée par le compilateur (§3.6) |
| `EX-14` pause, ralenti, pas-à-pas, pas fixe, cadence : actions du moteur | §9 : `frame.pause`, `frame.resume`, `frame.step`, réglages `frame.time_scale`, `frame.sim.rate_hz` |

| Question | Réponse |
|----------|---------|
| `Q-1` unité d'ordonnancement : groupes, graphe, les deux ? | Un graphe de dépendances par données à l'intérieur d'un pas (`ecs.md`, `ordonnanceur.md`), encadré par une suite fixe et courte d'étapes que ce design possède : frontière, systèmes, synchronisation, publication (§3.7). Aucun groupe, aucune barrière qui ne soit une dépendance déclarée |
| `Q-2` comment s'exprime « rien à faire » | Simulation : le pas k n'a rien changé, aucun système « à chaque pas » n'est actif, et l'échéance la plus proche est connue (§3.10). Mise à jour de rendu : aucune publication et aucun objet en mouvement à interpoler. Dessin : aucune image demandée (P2 en tire la présentation) |
| `Q-3` avance tolérée, qui décide | Simulation → préparation : au plus `frame.pipeline.max_pending_ticks` pas publiés non consommés (8 par défaut), d'ordinaire un ; préparation → GPU : P2 (`T-LAT-2`, deux au plus). Les réglages décident, le conducteur fait respecter, sans attente (§3.6) |
| `Q-4` pas fixe ? rattrapage ? interpolation ? | Pas fixe par défaut (§3.3) ; au plus `frame.sim.max_ticks_per_job` pas par lot, retard au-delà de `frame.sim.max_backlog_ticks` abandonné, compté et dit ; interpolation entre les deux derniers pas, avec un pas de retard exactement (§3.9) |
| `Q-5` où est la cadence | Pour la simulation : aux échéances de ses pas, sur l'horloge monotone (§3.5). Pour les images : à la présentation, en P2 ; ce design donne l'instant visé de chaque image comme donnée d'entrée (§3.12) |
| `Q-6` ramasse-miettes | Aucun (D1, `core.md`). Aucun travail périodique caché n'entre dans un pas : ce qui est périodique est un système déclaré, ou une tâche de service hors du graphe |
| `Q-7` monde de simulation parallèle à un monde d'aperçu | Deux pistes, chacune son monde, sa cadence, sa pause ; leurs lots tournent en parallèle sur les workers (§3.4) |
| `Q-8` entrées : échantillonnage tardif, thread de pompe ? | Conçu en P2. Ce design fixe le point où elles entrent : la frontière du pas, juste après les commandes, et leur datation par numéro de pas pour le rejeu (§3.12) |
| `Q-9` commandes aux frontières sans coût sans client | §3.7 : une lecture atomique de file par frontière (`commandes.md`) ; une piste endormie n'est pas réveillée tant qu'aucune commande n'arrive |
| `Q-10` frame qui dépasse son budget | Le rattrapage s'étale sur les lots suivants, au plus `max_ticks_per_job` par lot ; au-delà de `max_backlog_ticks`, le temps est abandonné (la simulation ralentit sur le temps réel), compté, journalisé, et émis (`frame.time_dropped`) ; l'étage de sortie n'attend jamais la simulation, il interpole avec ce qu'il a (§3.6) |

### Ce que le brief et les autres designs demandent ici

| Demande | Prise en compte |
|---------|-----------------|
| Brief P1 : pipelining simulation N+1 ‖ préparation N ‖ GPU N-1, pas fixe, interpolation, scène immobile | §3 entier ; ce que P1 livre et mesure, et ce qui est laissé à P2 : §3.12 |
| Brief P1 (DEC-101) : un module éteint n'a aucun système ordonnancé, aucune mémoire, aucun travail ; l'allumer se fait par commande | §3.2 et §3.8 : allumage et extinction au point de service, sans redémarrer ; ses canaux de publication n'existent que pendant qu'il est allumé |
| Reçu de P0 (DEC-093) : les exceptions de l'instrumentation sont un fait ; dire ce que devient le client du profileur | §3.13 |
| `core.md` §3.9 : temps entiers, tampons de frame, point de service (vidage des caches, entretien et allumage des modules, vidage du journal) | §3.3, §3.6, §3.8 |
| `commandes.md` §13 : frontière au début de chaque pas, frontière « commandes seules » en pause, poignée de réveil sans verrou, indice de frame | §3.7, §3.5 (`WakeHandle`), §3.11 (l'indice est le numéro de pas) |
| Point ouvert entre `core.md` et `commandes.md` : où vivent les arguments d'une commande envoyée par un système | **tranché en §3.7** : dans un tampon de frame **possédé par l'état du système qui envoie**, vidé à la frontière suivante dans un ordre total déterministe ; ni tampon par worker, ni arène |

## 3. Architecture

### 3.1 Vue d'ensemble

```text
                     ┌──────────────── conducteur (un thread, presque toujours endormi) ─────────────┐
 horloge monotone ──►│ lit l'heure une fois │ reprend les étages finis │ point de service │ lance │ dort │◄── réveil :
                     └──────────┬───────────────────────┬─────────────────────────────────────┘        échéance, fin d'étage
                                │ lots de simulation     │ images (P1 : étage de sortie d'essai)          sur demande, commande,
                                ▼                        ▼                                                entrée (P2)
   piste 0 (monde A) : [frontière│pas k│sync│publication] ─► emplacement ─► [applique │ interpole] ─► (P2 : GPU)
   piste 1 (monde B) : [frontière│pas j│sync│publication] ─► emplacement ─► …
                       ── tout s'exécute sur les workers de l'ordonnanceur, chaque lot possède ce qu'il touche ──
```

Quatre idées portent tout le design :

1. **Un conducteur qui ne bloque jamais sur un étage.** Il lance des lots (des tâches de
   l'ordonnanceur) et s'endort ; un lot qui finit rend ce qu'il possédait par une file sans
   verrou et ne réveille le conducteur que si celui-ci l'a demandé (§3.5).
2. **La propriété des données passe d'un étage à l'autre.** Un lot de simulation **possède**
   son monde et son emplacement de frame pendant qu'il tourne ; l'étage de sortie possède les
   emplacements qu'il lit. Il n'y a rien à verrouiller parce que rien n'est partagé : c'est le
   compilateur qui le garantit (§3.6).
3. **La simulation a sa propre horloge, en entiers.** Le pas k d'une piste commence à
   l'instant simulé `⌊k·10⁹ / cadence⌋` ns, exactement ; l'affichage, le ralenti et la pause ne
   changent que **quand** un pas part, jamais **ce qu'il calcule** (§3.3).
4. **Un pas prouvé vide n'est pas joué.** Quand un pas n'a rien changé et qu'aucun système ne
   dépend du passage du temps, la piste s'endort jusqu'à sa prochaine échéance ou au prochain
   événement ; les pas sautés sont équivalents à des pas joués (§3.10).

### 3.2 Module au choix ou socle (DEC-101)

**Socle**, toujours présent (`core.md` §3.2) : sans boucle de frame, aucun hôte ne fait
avancer quoi que ce soit, même un serveur sans fenêtre. Ce qui est au choix dans ce que la
boucle fait tourner, ce sont les modules :

- un module **non choisi** n'a ni systèmes, ni canaux de publication, ni réglages, ni
  commandes : rien de lui n'existe dans la boucle ;
- un module **éteint** n'a aucun système dans le graphe d'aucune piste et aucun canal de
  publication (ses tampons sont rendus à son extinction) ; la boucle ne le visite jamais. Son
  coût par pas est nul : il n'apparaît dans aucune structure parcourue (test « module éteint »,
  §12) ;
- **allumer ou éteindre** se fait par `module.enable` / `module.disable` (`core.md`), sans
  redémarrer : la commande est acceptée à une frontière de pas, et l'étape `start` ou `stop`
  s'exécute au **point de service** suivant, quand tous les mondes concernés sont rentrés au
  conducteur (§3.8). Le seul cas où cela demande d'attendre est un module dont les données
  vivent dans plusieurs étages (P2 et au-delà) : le conducteur cesse alors de lancer de
  nouveaux lots jusqu'à ce que les étages en vol soient rentrés — au plus la durée d'un lot de
  chaque étage —, sans bloquer aucun thread, puis applique. Le retard est mesuré et dit dans la
  réponse.

Le jeu de modules actifs par défaut ne concerne pas cette crate : elle est du socle.

### 3.3 Le temps : réel, simulé, pas

**Trois temps, trois types.** Aucun temps n'est un flottant accumulé (`core.md` §3.3).

| Temps | Type | Qui l'écrit | Qui le lit |
|-------|------|-------------|------------|
| réel | `Nanos` (horloge monotone, `core.md`) | le conducteur, une lecture par cycle | le conducteur ; l'étage de sortie (instant de l'image) ; les relevés |
| simulé d'une piste | `SimInstant(u64)` : ns depuis la naissance de la piste | le lot de simulation, une fois par pas | les systèmes, par `SimClock` |
| index | `TickIndex` (pas d'une piste, `core.md`), `FrameIndex` (images produites) | idem | tous |

`SimInstant` vit dans `t3dd_frame` (il ne sert qu'aux systèmes et à ce qui dépend de la
boucle) ; `Nanos`, `NanoDuration`, `TickIndex`, `FrameIndex` viennent de `t3dd_base`.

**L'instant d'un pas, exact.** Une piste garde une **ancre de cadence**
`(k₀, instant₀, cadence_hz)` ; l'instant simulé du pas k vaut
`instant₀ + ⌊(k − k₀) · 10⁹ / cadence_hz⌋` ns, calculé en entiers de 128 bits. À 60 Hz, les pas
durent tour à tour 16 666 666 et 16 666 667 ns, et le pas 60 tombe exactement sur 1 s
(essai compilé du 2026-11-17 : 600 pas, deux durées seulement, aucune dérive). Changer la
cadence pose une nouvelle ancre au pas courant : le temps simulé reste continu.

**Ce que reçoivent les systèmes** (ressources du monde, `[à accorder avec ecs.md]`) :

- `SimClock { tick, instant }` : change à chaque pas. Le lire, c'est **dépendre du passage
  du temps** : un système qui le déclare garde la piste éveillée (§3.10) ;
- `SimStep { duration_ns, seconds: f32, seconds_f64: f64 }` : la durée **nominale** du pas,
  `1 / cadence` calculé une fois au changement de cadence, la même pour tous les pas. Elle ne
  change pas d'un pas à l'autre : la lire ne garde pas la piste éveillée. C'est elle que les
  intégrations utilisent : le résultat d'un pas ne dépend pas de l'alternance des durées en
  nanosecondes ;
- le temps réel **n'est pas** offert aux systèmes de simulation : un système qui le lirait
  rendrait le rejeu faux. Les étages de sortie le reçoivent.

**Quand un pas part : l'ancre réelle.** En mode `realtime`, une piste garde aussi une ancre
réelle `(k_r, réel_r, échelle)` ; le pas k est **dû** à
`réel_r + (instant(k) − instant(k_r)) / échelle`. Seule l'échelle (`frame.time_scale`) est un
réel en virgule flottante : elle ne règle que l'heure de départ des pas, jamais leur contenu.

| Événement | Effet sur l'ancre réelle |
|-----------|--------------------------|
| démarrage, reprise après pause, sortie de sommeil sans échéance, changement d'échelle, de cadence ou de mode | nouvelle ancre : le prochain pas est dû **maintenant** ; aucune rafale de rattrapage après une pause (CL-7) |
| temps abandonné (retard au-delà de `max_backlog_ticks`) | nouvelle ancre au pas courant ; le temps perdu est compté et dit (`frame.time_dropped`) |

**Trois modes d'horloge** (`frame.clock_mode`) : `realtime` (défaut d'un hôte) ;
`as_fast_as_possible` (rejeu, CI, bancs : chaque pas est dû dès que le précédent est fini, et
une piste endormie saute directement à sa prochaine échéance) ; la pause, qui n'est pas un mode
mais un état de piste.

**Deux modes de pas** (`frame.sim.step_mode`) :

| Mode | Ce qu'il fait | Rejeu | Interpolation |
|------|---------------|-------|---------------|
| `fixed` (défaut) | pas de durée nominale constante ; le nombre de pas suit le temps réel | exact sans rien relever d'autre que les commandes et les entrées | oui (§3.9) |
| `variable` | un pas par image ; sa durée est le temps réel écoulé × l'échelle, bornée entre `frame.sim.variable.min_step_us` et `max_step_us` ; `SimStep` change alors à chaque pas | exact aussi : la durée de chaque pas est écrite au relevé de session et le rejeu la rejoue | non : l'image montre le dernier pas |

Le mode variable existe parce que la spec le demande (EX-5) et pour des usages où une cadence
de simulation fixe n'a pas de sens (un outil, une visionneuse) ; il n'est pas recommandé pour
un jeu.

### 3.4 Les pistes de simulation : un monde, une piste

Une **piste** (`SimTrack`) est l'unité qui avance : un monde de l'ECS, son horloge (§3.3),
son état (éveillée, endormie, en pause), sa file de commandes datées, ses emplacements de
frame et ses compteurs. Le conducteur fait avancer toutes les pistes ; leurs lots sont
indépendants et tournent en parallèle sur les workers. Aucun monde « courant » n'existe : un
système reçoit le monde de sa piste, jamais un global (FRM-F9).

Usages : la piste principale du jeu ; un monde d'aperçu (Q-7) ; en P3b, le monde de l'éditeur
(en pause, il n'avance que par commandes) et celui du mode Play ; une piste de test. Chaque
piste a sa cadence, sa pause et son échelle. Leur nombre est borné par `frame.tracks.max`.

Une piste naît avec son monde (création ou chargement, `ecs.md` et `scene.md`) et meurt avec
lui ; la commande qui crée un monde crée sa piste `[à accorder avec ecs.md et scene.md]`.

### 3.5 Le conducteur

**Où il tourne.** Sur le thread qui appelle `Engine::run` (`core.md`) : en P1, le thread
principal de l'hôte. Il n'est pas un worker et n'exécute aucune tâche du graphe ; il ne fait
que des décisions de quelques centaines de nanosecondes et dort le reste du temps. P2 décide
s'il reste sur le thread principal ou passe sur un thread dédié créé par l'ordonnanceur
(§3.12) ; ce design recommande le thread dédié.

**Son cycle**, réveil par réveil :

1. lire l'horloge monotone, **une fois** ; tout ce qui est décidé dans le cycle porte cette
   heure (une seconde lecture, en fin de cycle, ne sert qu'aux relevés de `frame.status` et
   ne décide de rien) ;
2. reprendre ce que les étages finis ont rendu (file `CompletionPort`, sans verrou) : mondes,
   emplacements, relevés ;
3. pour chaque piste dont le monde est rentré, passer au **point de service** si quelque
   chose l'attend (§3.8) ;
4. pour chaque piste dont le monde est rentré, décider : pas dus ? piste endormie ? en pause
   avec une commande en attente ? Puis lancer au plus un lot par piste ;
5. pour l'étage de sortie (P1 : l'étage d'essai ; P2 : la préparation de l'image), lancer une
   image si une image est due **et** qu'il y a quelque chose de nouveau à montrer (§3.10) ;
6. calculer la prochaine échéance (le plus proche des pas dus, des échéances des pistes
   endormies, des images dues) et s'endormir jusqu'à elle, ou sans fin s'il n'y en a aucune.

**Il ne bloque jamais sur un étage.** Lancer un lot, c'est le remettre à l'ordonnanceur et
continuer. Un étage qui n'est pas prêt n'est simplement pas lancé, et le conducteur se rendort.
Aucune attente de fin de lot, aucun jalon, aucune barrière de fin de frame.

**Comment il dort et comment on le réveille.** L'attente passe par une interface,
`ConductorWaiter`, pour que P2 puisse la remplacer :

- en P1, `ParkWaiter` : `std::thread::park_timeout(échéance − maintenant)`, ou `park()` sans
  échéance. Lu dans le source de la bibliothèque standard (1.99.1, `58cf8f9c35`) : sous macOS,
  c'est une attente sur un sémaphore de libdispatch avec un délai relatif ; ni verrou, ni
  allocation, ni boucle de cession du cœur ;
- **le réveil** est `Thread::unpark` sur le thread du conducteur : un échange atomique, et un
  seul signal du sémaphore **si et seulement si** le conducteur dort (même source). C'est la
  poignée `WakeHandle` que `commandes.md` demande : clonée une fois à la mise en place, elle
  s'appelle depuis n'importe quel thread, sans verrou ni allocation ;
- un réveil peut être en avance ou sans motif : le conducteur relit l'heure et la file, et se
  rendort. Rien ne dépend d'un réveil exact.

Pourquoi pas un canal de la bibliothèque standard ou un couple verrou et condition (§11) :
lu dans le même source, l'envoi vers un récepteur qui attend prend un verrou (`SyncWaker`).

**La précision de l'attente.** Elle n'affecte pas ce que calcule un pas (§3.3) ; elle règle
l'heure de départ des pas, donc la régularité de l'échantillonnage des entrées (P2). Apple
conseille d'attendre un signal plutôt que de tourner ou de céder le cœur — une cession « peut
durer jusqu'à 10 ms » (présentation technique 110147, §8). La méthode par défaut est donc
l'attente sur sémaphore seule ; une marge finale de boucle active n'est ajoutée que si la
mesure le justifie `[à mesurer : banc préparatoire prep-frame-attente, Q-W1]`.

**Réveillé seulement quand il le faut.** Chaque étage en vol porte un drapeau « prévenir à la
fin », posé par le conducteur. Un lot de simulation qui finit pousse son résultat dans la file
et n'appelle `unpark` que si le drapeau est levé. Le conducteur le lève quand la fin de ce lot
change ce qu'il ferait avant sa prochaine échéance : une image attend cette publication, un
service attend ce monde, la piste est en rattrapage. À 60 pas par seconde sans image en
attente, la fin d'un lot ne réveille donc personne : le conducteur la reprend à son prochain
réveil, celui du pas suivant. L'essai compilé du 2026-11-17 (ci-dessous) l'implémente en Rust
sûr.

**Alignement des réveils.** Quand la cadence des images est un multiple de celle des pas,
leurs échéances sont mises en phase (`frame.output.align_to_ticks`) : un pas et une image
partent dans le même réveil, et les workers « s'élargissent » une fois au lieu de deux. Apple
recommande de limiter la fréquence de ces élargissements (même présentation).

**Essai compilé** (hors du dépôt, 2026-11-17, édition 2024, toolchain 1.99.1,
`unsafe_code = "forbid"`, `crossbeam-queue` 0.3.14) : un conducteur qui ne fait que
`park_timeout` ; un monde et un emplacement **déplacés** dans un lot qui tourne sur un autre
thread, rendus par une `ArrayQueue` de capacité fixe ; un réveil par `Thread::unpark`
conditionné à un drapeau atomique ; `WakeHandle` et `CompletionPort` sont `Send + Sync`. Il
compile, tourne, et toute tentative de garder le monde au conducteur pendant que le lot
l'utilise est refusée (valeur déplacée). Le même essai vérifie que `std::thread::sleep_until`
est instable sur 1.99.1 (E0658), d'où son absence ici.

### 3.6 Étages, lots et emplacements de frame

**Un lot** (`StageJob`) est une unité `'static + Send` remise à l'ordonnanceur. Il **possède**
tout ce qu'il touche, et le rend à la fin par le `CompletionPort`. À l'intérieur, il peut
s'étendre sur les workers par le graphe de l'ordonnanceur ; vu du conducteur, c'est un seul
objet qui part et qui revient `[à accorder avec ordonnanceur.md : la forme du lancement d'un
lot possédé, son extension sur les workers sans bloquer de thread, la notification de fin]`.

| Étage | Ce que le lot possède pendant qu'il tourne | Ce qu'il rend |
|-------|---------------------------------------------|---------------|
| simulation (une piste) | son monde, un emplacement de frame libre, sa file de commandes datées | le monde, l'emplacement rempli (publié), le relevé des pas |
| sortie (P1 : étage d'essai ; P3 : préparation du rendu) | l'état de l'interpolateur et les emplacements publiés qu'il consomme | les emplacements, vidés (`recycle`), et le relevé de l'image |
| GPU (P2) | ce que `gpu.md` définit | sa fin, signalée par le GPU |

**Un emplacement de frame** (`FrameSlot`) contient ce qui passe de la simulation à la sortie :
les segments par pas (§3.9), les enregistrements des canaux de publication, le relevé du lot.
Chaque tampon est un `FrameBuffer` (`core.md`) : capacité gardée, vidé par `recycle`, jamais
libéré sauf à l'étape `trim`. L'anneau en compte `frame.pipeline.slots` par piste, alloués au
démarrage de la piste.

**Les états d'un emplacement**, tous tenus par le conducteur :

```text
libre ──(lancé avec un lot de simulation)──► en écriture ──(lot rendu)──► publié
  ▲                                                                           │
  └────────(rendu vidé par la sortie)◄── en lecture ◄──(pris par une image)───┘
```

**Aucun étage n'attend l'autre, en régime :**

- la **sortie n'attend jamais la simulation** : une image prend tous les emplacements publiés
  depuis la précédente et interpole avec ce qu'elle a. Si la simulation est en retard,
  l'interpolation reste au dernier pas connu (ou extrapole, si c'est le mode réglé) ;
- la **simulation n'attend pas la sortie** : si aucun emplacement n'est libre, le lot suivant
  **reprend le dernier emplacement publié et pas encore pris** et y ajoute ses pas. C'est
  valide parce que la sortie applique les pas dans l'ordre, segment par segment (§3.9) ;
- la **seule contre-pression** : quand les pas publiés et non pris dépassent
  `frame.pipeline.max_pending_ticks` (la sortie a calé plus de 8 pas, 133 ms à 60 Hz), le lot
  de simulation n'est pas lancé ; le retard s'accumule et, au-delà de `max_backlog_ticks`, le
  temps est abandonné. C'est compté, journalisé et émis (`frame.time_dropped`, cause
  « sortie en retard »). Aucun thread ne bloque : le conducteur se rendort ;
- l'étage GPU (P2) ajoute sa propre borne (T-LAT-2) : une préparation d'image n'est pas
  lancée tant que les images en vol sont au maximum ; la simulation n'en est pas affectée.

**Ce qu'est « N+1 ‖ N ‖ N-1 » ici.** N compte les images. Pendant que le GPU traite l'image
N-1 (P2) et que l'étage de sortie prépare l'image N à partir des emplacements publiés, la
piste calcule les pas que montrera l'image N+1. Les pas ne sont pas liés aux images : à
60 pas et 120 images par seconde, une image sur deux n'a aucune publication nouvelle et se
contente d'avancer l'interpolation.

### 3.7 Un pas de l'intérieur : frontière, systèmes, synchronisation, publication

Un **lot de simulation** joue une suite de `n` pas (0 ≤ n ≤ `frame.sim.max_ticks_per_job`).
Chaque pas k suit le même ordre, vérifié par un test d'ordre (`step_order_is_fixed`) :

| # | Étape | Ce qu'elle fait | Parallèle ? |
|---|-------|-----------------|-------------|
| 1 | **frontière du pas k** | (a) les commandes envoyées par les systèmes au pas k-1, dans l'ordre total déterministe (ci-dessous) ; (b) les commandes venues des surfaces, dans leur ordre d'arrivée, sous le budget `command.boundary_budget_us` (`commandes.md` §5), celles d'un script n'étant prises qu'à leur pas daté ; (c) la mise à jour des réglages résolus (`reglages.md`) ; (d) en P2, les entrées datées de ce pas | lectures en parallèle, écritures l'une après l'autre (`commandes.md`) |
| 2 | écriture de `SimClock` | une fois, avant tout système | — |
| 3 | **systèmes** | le graphe du pas (`ecs.md`, `ordonnanceur.md`) ; un système dont les entrées n'ont pas changé ne tourne pas (D16) | oui, déduit des accès déclarés |
| 4 | **synchronisation** | application des tampons différés de l'ECS (changements de structure, T-CPU-8) ; l'état devient stable | selon `ecs.md` |
| 5 | **publication** | extraction des transformations changées et des canaux de publication des modules, dans le segment du pas k de l'emplacement (§3.9) | oui, par tranches disjointes |
| 6 | bilan du pas | « le pas a-t-il changé quelque chose ? », systèmes « à chaque pas » actifs, échéance la plus proche (§3.10) | — |

En pause, un lot à **zéro pas** ne fait que l'étape 1 : c'est la frontière « commandes
seules » de `commandes.md`. Il n'existe pas de chemin de pause à part (EX-7, FRM-F10) : une
pause est un lot comme un autre, sans pas.

**L'indice d'une commande appliquée est le numéro du pas** qu'elle précède (`TickIndex`), et
non l'indice d'une image : le nombre d'images dépend de l'écran et du temps réel, le numéro de
pas non. L'ordre total est `(piste, pas, rang)` où le rang suit l'ordre ci-dessus. C'est ce qui
rend le rejeu exact (§3.11) `[à accorder avec commandes.md : `applied_at_frame` devient le
numéro de pas, et `BoundaryInput` reçoit `tick` et `track` au lieu de `frame`]`.

**Le budget ne vaut que pour les commandes venues des surfaces.** Une commande envoyée par un
système au pas k-1 est **toujours** appliquée à la frontière du pas k : la différer selon le
temps réel rendrait la simulation dépendante de l'heure, donc deux parties identiques
différentes. Les commandes des surfaces, elles, peuvent attendre la frontière suivante : leur
pas d'application réel est écrit au relevé, et le rejeu le respecte
`[à accorder avec commandes.md]`.

**Où vivent les arguments d'une commande qu'un système envoie** — le point ouvert entre
`core.md` (un tampon de frame par worker) et `commandes.md` (une arène de frame). Ce design
tranche : **dans un `FrameBuffer` possédé par l'état du système qui envoie**, un tampon par
type de commande envoyée, vidé (`recycle`) quand la frontière suivante l'a consommé.

| Forme | Durée de vie | Ordre de vidage | Verdict |
|-------|--------------|-----------------|---------|
| arène de tâche ou « de frame » | la tâche seulement : `core.md` a prouvé par essai qu'une donnée d'arène ne survit pas à la tâche en Rust sûr | — | impossible sans `unsafe` |
| un tampon par worker | jusqu'à la frontière | dépend du worker qui a exécuté le système : avec le vol de travail, il change d'une partie à l'autre ; deux commandes qui ne commutent pas changeraient le résultat | **rejeté** : casse le rejeu, ou demande un tri à chaque frontière |
| **un tampon par système** (et par voie quand le système s'étend sur plusieurs tâches) | jusqu'à la frontière | **(pas, rang du système dans le graphe, voie, numéro d'envoi)** : le même à chaque partie | **retenu** : zéro allocation en régime, aucun tri, déterministe |

Le système reçoit l'accès exclusif à son tampon comme à ses autres données d'état : l'ECS le
garantit déjà pour l'état d'un système. Un système qui s'étend sur plusieurs tâches a une voie
par tranche (indice de tranche, déterministe). Le tampon est typé par la commande envoyée
(`FrameBuffer<C::Args>`) : ni effacement de type, ni sérialisation ; une fonction de vidage
monomorphisée par commande est inscrite à la déclaration. Ce générique est celui d'un
conteneur (justification D14 de `core.md`) `[à accorder avec ecs.md : le paramètre de système
différé qui porte ce tampon ; avec commandes.md : `CommandSender` devient ce paramètre ; avec
core.md : §6.1 « un `FrameBuffer` par worker » devient « par système »]`.

### 3.8 Le point de service

**Ce qu'il est ici.** Le moment, propre à chaque piste, où **le conducteur tient le monde**
entre deux lots : aucun système de cette piste ne tourne, aucun lot ne la touche. C'est le
seul endroit où l'on peut, sans verrou, prendre un accès exclusif à tout ce que la piste et
ses modules possèdent. Il a lieu à chaque retour d'un lot, et ne coûte que quelques lectures
quand rien ne l'attend.

| Service | Déclencheur | Ce qui est fait |
|---------|-------------|-----------------|
| allumage et extinction d'un module | une commande `module.enable` / `module.disable` acceptée à une frontière | `start` ou `stop` du module (`core.md` §3.7) ; ses systèmes entrent dans le graphe de la piste ou en sortent ; ses canaux de publication sont créés ou rendus ; la réponse de la commande part ensuite |
| vidage des caches | `memory.trim`, ou la pression du système lue au cycle (une lecture atomique, `core.md` §6.4) | étape `trim` des modules en marche et des pools du monde ; `release_capacity` des emplacements de frame de la piste |
| vidage du journal | le conducteur regarde si un anneau d'écrivain est non vide (une lecture atomique par anneau) | s'il y en a un, il poste la tâche de service du journal ; sinon rien, et aucun thread n'est réveillé |
| changement de cadence, de mode de pas, d'échelle, d'anneau | un réglage qui a changé à une frontière | nouvelle ancre (§3.3) ; redimensionnement de l'anneau (rare) |
| arrêt | `engine.stop` | plus aucun lot lancé ; quand tous les mondes sont rentrés, arrêt des modules dans l'ordre inverse du tri (`core.md`) |

**Pourquoi ici, et pas à la frontière du pas.** La frontière du pas est **dans** le lot :
elle tient le monde mais pas les modules, que la façade possède. Le point de service est
**entre** les lots, chez le conducteur qui tient tout. Pour un module dont les données
vivent dans le monde (ressources de l'ECS), l'étape `trim` a besoin du monde : elle reçoit un
contexte de service avec un accès exclusif au monde de chaque piste
`[à accorder avec core.md : `RunningModule::trim` reçoit un `ServiceContext` qui donne
`&mut World` ; avec ecs.md]`. Une commande de cycle de vie acceptée au pas k s'applique donc
**entre le pas k et le pas k+1** : c'est la même frontière vue de la simulation, et c'est ce
qui est écrit au relevé.

Le point de service ne dépend pas de `t3dd_module` (même couche, et `t3dd_module` dépend de
cette crate) : la façade le branche par une interface (`ServiceHooks`), qu'elle implémente.

### 3.9 Publication par pas et interpolation des transformations

**Ce que la simulation publie.** À l'étape 5 de chaque pas, un système de publication extrait
les transformations **changées pendant ce pas** (détection de changement de `ecs.md`) et les
écrit dans le segment du pas de l'emplacement : `(entité, transformation, drapeaux)`. Les
entités immobiles ne coûtent rien. Un drapeau **téléportation** coupe l'interpolation pour un
saut voulu (réapparition, chargement). Le remplissage se fait par tranches disjointes : chaque
tâche d'extraction écrit dans sa plage, obtenue par somme préfixe des comptes par tranche
(`split_at_mut`) ; l'ordre des enregistrements est donc le même à chaque partie
`[à accorder avec ecs.md : le type de la transformation (position du monde en f64, rotation et
échelle en f32), le comptage des changements par tranche, le marquage de téléportation]`.

Les modules publient de la même façon leurs propres données (P3 : lumières, caméra ; P6b :
os), par des **canaux de publication** déclarés à leur étape `declare` : un `FrameBuffer<T>`
typé par emplacement, créé à l'allumage, rendu à l'extinction.

**Ce que l'étage de sortie en fait.** L'**interpolateur** (`TransformInterpolator`, dans cette
crate, utilisé par l'étage d'essai de P1 puis par la préparation du rendu de P3) garde, pour
les seules entités **en mouvement**, deux états `(précédent, dernier)` et le numéro du dernier
pas, en tableaux séparés (SoA). Il applique les segments dans l'ordre des pas, avec une seule
règle :

> à la réception de `(k, état)` pour une entité : `précédent ← dernier.état` (ou `état` si
> téléportation), `dernier ← (k, état)`.

Puis, pour l'instant affiché τ (en pas), il rend
`précédent + (dernier − précédent) · clamp(τ − (k − 1), 0, 1)` : position en f64, échelle en
f32, rotation par interpolation normalisée sur le plus court chemin (§11 pour le choix face à
l'interpolation sphérique). La règle est juste même quand l'entité n'a pas bougé à tous les
pas, et même quand un lot joue plusieurs pas : si l'entité n'a pas changé entre deux
publications, son état au pas k-1 **est** son dernier état publié. Vérifié par un test compilé
le 2026-11-17 contre une vérité calculée, avec des pas sans mouvement et des rafales, à trois
instants par pas : écart nul. Une entité dont τ a dépassé le dernier pas est **posée** : sa
valeur finale part une fois, puis elle quitte l'ensemble en mouvement. Une scène immobile a un
ensemble vide : l'interpolateur ne fait rien.

**L'instant affiché.** τ = instant de l'image − un pas nominal : l'image montre l'état d'il y a
exactement un pas, toujours entre deux pas calculés, sans saut. Trois modes
(`frame.interpolation.mode`) :

| Mode | Retard dû à la simulation | Défaut visible |
|------|---------------------------|----------------|
| `interpolate` (défaut) | un pas exactement (16,7 ms à 60 Hz) | aucun |
| `extrapolate` | aucun | dépassements quand un objet change de direction |
| `latest` | entre 0 et un pas, irrégulier | saccades quand la cadence des images n'est pas un multiple de celle des pas |

La caméra et ce que le joueur pilote ne devraient pas payer ce retard : en P2, la caméra est
mise à jour au plus tard depuis l'entrée, au moment de préparer l'image, hors du pas fixe
(T-LAT-3). Ce design en fournit le moyen — un canal de publication « tardif », écrit par la
préparation de l'image et non par le pas — et laisse à `presentation.md` le choix de ce qui y
passe (§3.12).

**Ce que coûte la copie.** Pour la scène dense de CMP-1, de l'ordre de 10⁶ entités en
mouvement, l'extraction copie environ 64 Mo par pas. Le seuil proposé (§12) et la mesure
`bench/frame-pipeline` disent si la copie tient ; sinon, un amendement passe à des colonnes de
transformations à double tampon dans l'ECS, sans copie (§11).

### 3.10 La scène immobile : la simulation s'endort et le dit

**Ce qui décide qu'un pas est vide, sans compter sur la discipline de l'auteur.** Chaque
système a une **activation**, déduite de ce qu'il déclare lire `[à accorder avec ecs.md et
ordonnanceur.md]` :

| Activation | Comment elle est obtenue | Effet sur le sommeil |
|------------|--------------------------|----------------------|
| sur changement (défaut) | le système ne lit que des données dont l'ECS suit les changements | ne garde pas la piste éveillée |
| à chaque pas | le système déclare lire `SimClock` (le temps qui passe) | garde la piste éveillée tant qu'il est actif |
| à une échéance | le système reçoit un paramètre `WakeAt` où il pose le pas où il veut être rappelé (minuteries, délais) | la piste dort jusqu'à la plus proche échéance |

À la fin du pas k (étape 6), la piste **s'endort** si : le pas k n'a rien changé au monde
(compteur de changements du monde inchangé, aucune commande appliquée), aucun système « à
chaque pas » n'est actif, et `frame.idle.sleep` est vrai. Elle connaît alors sa prochaine
échéance d (le plus petit `WakeAt`, ou aucune).

**Pourquoi c'est juste.** Un pas sans entrée changée, sans commande et sans système qui
dépende du temps refait exactement le même calcul que le précédent : il ne change rien.
Sauter les pas k+1 … d-1 revient à les jouer. Le numéro de pas saute, le temps simulé avance
comme s'ils avaient été joués, et le rejeu donne le même monde (§3.11). Une déclaration fausse
— un système qui dépend du temps sans lire `SimClock` — se voit avec `frame.idle.verify` : les
pas sautés sont alors joués pour de vrai et le moteur journalise une erreur si l'un d'eux
change quelque chose, en nommant les systèmes qui ont écrit.

**Ce qui tourne encore, ce qui dort, ce qui réveille, ce que cela coûte.**

| État | Ce qui tourne | Ce qui dort | Ce qui réveille |
|------|---------------|-------------|-----------------|
| piste **endormie** | rien de la simulation ; aucun lot ; aucune image (rien de publié, ensemble en mouvement vide) | le conducteur, jusqu'à l'échéance d ou sans fin ; les workers (`ordonnanceur.md`) ; les threads de `link`, s'il est allumé | une commande (le point d'entrée appelle `WakeHandle`) ; l'échéance d ; la fin d'un travail de fond qui doit écrire dans le monde (il passe par une commande) ; en P2, une entrée ou une demande d'image du système (fenêtre redimensionnée, exposée) |
| piste **en pause** | rien ; une commande arrivée lance un lot à zéro pas | idem | une commande ; `frame.step` lance des pas puis la piste reste en pause |
| piste **éveillée sans rien changer** (sommeil coupé, ou un système « à chaque pas » qui n'écrit rien) | un lot par pas : réveil du conducteur, lancement, graphe dont les systèmes sont sautés, retour | — | — |

Ce qui tourne **hors** de la boucle, et qu'elle ne commande pas : la tâche de service du
journal, relancée toutes les `journal.idle_drain_interval_ms` (100 ms) quand aucun lot ne
passe, et la lecture de la pression mémoire (1 s), tous deux de `core.md`. Ce sont environ
11 réveils par seconde ; ce design propose à `core.md` que l'intervalle de vidage à vide
s'allonge tant que le journal reste vide (100 ms, puis 1 s, puis 10 s, et retour à 100 ms
dès qu'un enregistrement arrive), ce qui ramène le sommeil à environ deux réveils par seconde
`[à accorder avec core.md]`.

| Coût proposé, build livré sans instrumentation, `link` éteint | Seuil |
|----------------------------------------------------------------|-------|
| piste endormie ou en pause, 60 s : temps CPU du **processus** | **≤ 1 ms par seconde** (0,1 % d'un cœur) |
| réveils du processus vus du système | ≤ 15 par seconde (≤ 3 si la proposition au journal est retenue) |
| allocations | 0 |
| piste éveillée sans rien changer, sommeil coupé : CPU de tous les threads par pas | ≤ 25 µs (≤ 1,5 ms par seconde à 60 Hz) |

Les deux premiers chiffres se vérifient contre le coût d'un réveil mesuré par le banc
préparatoire `[à mesurer : prep-frame-attente, Q-W5]`, puis sur `p1-simulation` par le banc
annoncé `bench/scene-immobile-cpu` (§12). Ce sont les seuils de C-5 côté CPU que ce design
propose au mainteneur.

**La boucle le dit.** `frame.status` rend, par piste : l'état (éveillée, endormie, en pause),
depuis quel pas, la prochaine échéance et ce qui l'a posée, **les systèmes qui gardent la piste
éveillée** (ceux « à chaque pas » actifs), le nombre de pas sautés, et pour le conducteur ses
réveils par seconde et leurs motifs. Les sujets `frame.slept` et `frame.woke` portent la même
information au moment où l'état change.

### 3.11 Le rejeu exact

Ce qui doit être identique pour qu'un rejeu donne le même monde, et rien d'autre :

| Doit être identique | Pourquoi c'est le cas ici |
|---------------------|---------------------------|
| le document de départ et les sources d'identifiants | `core.md`, `scene.md` |
| la cadence et ses changements | réglage changé par commande, donc relevé avec son numéro de pas |
| les commandes, chacune à son pas, dans son rang | §3.7 : numéro de pas, ordre total ; les commandes des systèmes sont recalculées, pas relevées |
| les entrées, chacune à son pas (P2) | même mécanisme que les commandes |
| en mode variable, la durée de chaque pas | relevée |
| des systèmes déterministes | aucun système de simulation ne lit le temps réel (§3.3) ; l'ordre des écritures parallèles est fixé par les accès (`ecs.md`) ; d'une machine à l'autre, `math.deterministic` (`core.md`) |

Ce qui **ne** doit **pas** être identique : la cadence d'affichage, l'échelle de temps, le
mode d'horloge, le nombre de workers, l'heure, le sommeil (les pas sautés sont vides). Le test
`replay_is_exact_across_rates` (§12) joue 10 000 pas de `p1-simulation` avec un script de
commandes, en temps réel à l'échelle 1 avec 120 images par seconde, puis le rejoue au plus vite,
sans étage de sortie, sur un seul worker, avec le sommeil coupé : l'empreinte du monde tous les
100 pas doit être la même.

Un script rejoué (`commandes.md` §3.8.2) porte le numéro de pas de chaque appel ; ses commandes
entrent dans la file datée de la piste et ne sont prises qu'à leur pas. En
`as_fast_as_possible`, une piste endormie saute directement au pas de la prochaine commande
datée.

### 3.12 Ce que P1 livre et mesure, ce qui est prévu pour P2

P1 n'a ni fenêtre ni GPU.

| | P1 livre et mesure sur `examples/p1-simulation` | P2 conçoit (`presentation.md`, `gpu.md`) |
|---|---|---|
| étages | la simulation et un **étage de sortie d'essai** : à `frame.output.rate_hz` (120 dans le projet de l'exemple), il applique les emplacements, interpole et calcule une empreinte des transformations interpolées, comme le ferait la préparation d'une image | la préparation réelle (P3), l'étage GPU, ses fins signalées au `CompletionPort`, la borne d'images en vol |
| cadence | celle des pas, en `realtime` ou `as_fast_as_possible` ; la cadence de la sortie d'essai par l'attente du conducteur | la cadence d'affichage, la synchronisation verticale, l'instant de présentation visé (le lien d'affichage Metal de macOS 14 et suivants donne une estimation de l'heure d'affichage de la prochaine image, §8), le démarrage tardif d'une image |
| attente du conducteur | `ParkWaiter` | garder `ParkWaiter` sur un thread dédié (recommandé) ou l'intégrer à la boucle d'événements du système ; sous Windows, une minuterie à haute résolution (la granularité par défaut du minuteur rend `park_timeout` impropre au rythme `[à vérifier en P2]`) |
| entrées | aucune (des commandes seulement) | leur lecture au plus tard, leur datation par numéro de pas à la frontière (§3.7, étape 1d), la caméra mise à jour au moment de préparer l'image par le canal « tardif » (§3.9) |
| mesures | C-2, C-5 côté CPU, recouvrement des étages, retard des pas sur leur échéance, coût de la boucle, rejeu exact, extraction et interpolation à 10³ … 10⁶ entités | C-5 côté GPU, C-6, C-7, et la cadence par défaut des pas revue sur C-7 (§13, question 1) |

### 3.13 Instrumentation (reçu de P0, DEC-093)

Dans un build instrumenté, le conducteur est le **seul** endroit qui pose la marque de fin de
frame du profileur : une par image quand un étage de sortie existe, sinon une par pas de la
piste principale ; les pas des autres pistes portent une marque nommée par piste. Chaque lot,
chaque étape d'un pas et le cycle du conducteur ouvrent une zone. Les exceptions admises par
DEC-093 s'appliquent telles quelles : la marque de frame prend un verrou du client du
profileur, et ses trois threads tournent hors de l'ordonnanceur. Ils réveillent aussi le
processus pendant que la scène dort : **C-5 se mesure sur un build sans instrumentation**
(`05-criteres-chiffres.md`, règle 8). Aucune de ces zones n'existe dans un build sans
l'option `instrumentation` (coût nul prouvé par `t3dd_profiling`).

## 4. API publique

Esquisses. Les génériques publics se limitent aux canaux de publication et aux tampons de
commandes d'un système, qui sont des conteneurs (justification D14 de `core.md`) ; le
conducteur et les pistes n'en ont aucun.

```rust
// t3dd_frame — time
pub struct SimInstant(pub u64);                                   // ns of simulated time since the track began
pub struct SimClock { pub tick: TickIndex, pub instant: SimInstant }   // changes every tick: reading it keeps a track awake
pub struct SimStep { pub duration_ns: u64, pub seconds: f32, pub seconds_f64: f64 } // nominal, constant between rate changes
pub enum StepMode { Fixed, Variable }
pub enum ClockMode { Realtime, AsFastAsPossible }
pub fn tick_instant(anchor: RateAnchor, tick: TickIndex) -> SimInstant;  // exact integer arithmetic

// tracks
pub struct TrackId(u16);
pub enum TrackState { Awake, Asleep { since: TickIndex, until: Option<TickIndex> }, Paused { at: TickIndex } }
pub struct TrackSpec { pub name: NameId, pub rate_hz: u32, pub step_mode: StepMode, pub paused: bool }

// conductor
pub trait ConductorWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause;   // returns early on wake(); spurious returns allowed
    fn wake_handle(&self) -> WakeHandle;
}
pub struct ParkWaiter;                                            // P1: park_timeout on the conductor's thread
#[derive(Clone)] pub struct WakeHandle { /* the conductor's std::thread::Thread */ }
impl WakeHandle { pub fn wake(&self); }                           // lock-free, never allocates, any thread
pub struct CompletionPort { /* fixed-capacity lock-free queue + per-stage notify flags */ }
impl CompletionPort { pub fn finish(&self, done: StageDone) -> Result<(), StageDone>; } // push, unpark only if asked
pub enum StageDone { Simulated(SimJobReturn), Output(OutputJobReturn), Failed(StageFailure) }

pub struct FrameConductor;
impl FrameConductor {
    pub fn new(settings: &FrameSettings, waiter: Box<dyn ConductorWaiter>, services: Box<dyn ServiceHooks>) -> Result<Self, FrameError>;
    pub fn add_track(&mut self, spec: TrackSpec, world: World) -> Result<TrackId, FrameError>;   // World: ecs.md, owned
    pub fn set_output_stage(&mut self, stage: Box<dyn OutputStage>);
    pub fn run(&mut self, scheduler: &JobLauncher) -> Result<RunReport, FrameError>;             // returns at engine.stop
}

/// Implemented by the facade (core.md): the conductor calls it when it holds every world.
pub trait ServiceHooks {
    fn pending(&self) -> ServiceDemand;                               // a few atomic loads
    fn serve(&mut self, demand: ServiceDemand, ctx: &mut ServiceContext<'_>) -> ServiceReport;
}
pub struct ServiceContext<'a> { /* &mut World of each track at home, trim scope, lifecycle requests */ }

/// The output stage (P1 test stage, P3 render preparation): owns its state, never waits for the simulation.
pub trait OutputStage: Send {
    fn image_due(&self, now: Nanos) -> Option<ImageRequest>;          // P2 supplies the target presentation time
    fn run(&mut self, image: ImageInput<'_>) -> ImageReport;          // runs inside an output job
}

// slots and publication
pub struct FrameSlot { /* tick segments, transform records, channel buffers: all FrameBuffer */ }
pub struct PublishChannel<T: Copy + Send + 'static> { /* typed handle, declared at a module's `declare` */ }
pub struct TransformRecord { pub entity: EntityRef, pub transform: Transform, pub flags: RecordFlags } // Transform: ecs.md
pub struct RecordFlags(u8);                                        // TELEPORT, …

// interpolation
pub enum InterpolationMode { Interpolate, Extrapolate, Latest }
pub struct TransformInterpolator { /* SoA: entity, last_tick, previous, last; moving-set index */ }
impl TransformInterpolator {
    pub fn apply(&mut self, slot: &FrameSlot);                        // segments in tick order
    pub fn sample(&mut self, tau: TickFraction, mode: InterpolationMode, out: &mut FrameBuffer<InterpolatedTransform>);
    pub fn moving_count(&self) -> usize;                              // 0 when the scene is still
}

// systems
pub struct WakeAt { /* system parameter: ask to be run again at a given tick */ }
impl WakeAt { pub fn at(&mut self, tick: TickIndex); pub fn after(&mut self, ticks: u32); }

// status (read without lock from any thread)
pub fn status_reader(conductor: &FrameConductor) -> FrameStatusReader;  // over core.md's SequencedRing
```

`World`, `EntityRef`, `Transform`, la forme des paramètres de système et `JobLauncher` sont
ceux que fixeront `ecs.md` et `ordonnanceur.md` ; ce design fixe leur rôle et leurs droits.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| cycle du conducteur | thread qui appelle `Engine::run` (P1) | à chaque réveil | aucune : il est le seul à écrire son état ; il publie son état lisible dans un anneau à lecteurs sans verrou (`SequencedRing`, `core.md`) |
| attente du conducteur | même thread | entre deux réveils | sémaphore du système (`park_timeout`) |
| lot de simulation d'une piste | workers, par l'ordonnanceur | quand un pas est dû et que le monde est rentré | propriété du monde et de l'emplacement : aucun verrou ; fin par `CompletionPort` |
| frontière du pas | dans le lot | avant chaque pas | lectures parallèles, écritures séquentielles (`commandes.md`) |
| systèmes d'un pas | workers | dans le lot | accès déclarés (`ecs.md`, `ordonnanceur.md`) |
| publication | workers, tranches disjointes | fin de chaque pas | aucune : plages disjointes d'un même tampon |
| lot de sortie | workers | quand une image est due et qu'il y a du nouveau | propriété de l'état de l'interpolateur et des emplacements pris |
| point de service | conducteur | au retour d'un lot, seulement si un service attend | accès exclusif : le conducteur tient le monde |
| vidage du journal | tâche de service (`core.md`) | postée par le conducteur si un anneau est non vide | celle de `core.md` |
| réveil par une commande | thread du point d'entrée (`commandes.md`) | après avoir posé un appel | `WakeHandle::wake` : un échange atomique |

**Le recouvrement, sur une frise** (60 pas, 120 images par seconde, P1) :

```text
réel →          0 ms           8,3 ms          16,7 ms         25 ms           33,3 ms
conducteur      ●──────────────●───────────────●───────────────●───────────────●     (● réveil, ── endormi)
piste 0         [F|pas k|S|P]                  [F|pas k+1|S|P]                 [F|pas k+2…
sortie          ·····[image n : applique k, interpole]   [image n+1 : interpole]  [image n+2 : applique k+1…
GPU (P2)                  [GPU n-1]                     [GPU n]                    [GPU n+1]
F frontière · S synchronisation · P publication
```

**Points de synchronisation, et pourquoi chacun existe.** Il n'y en a que deux : la
**frontière du pas**, à l'intérieur du lot, parce que les commandes doivent voir un état
stable et que leurs écritures doivent précéder les systèmes ; et la **synchronisation** de
l'étape 4, parce que les changements de structure de l'ECS ne peuvent pas avoir lieu pendant
que des systèmes parcourent les tables (`ecs.md`). Aucun des deux n'est un rendez-vous entre
étages. Entre étages, il n'y a que des passages de propriété.

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin d'une frame ? |
|--------|------------|--------------|-----------------------------|
| état du conducteur, des pistes, files datées | tas, au démarrage ; capacités fixées par les réglages | session | lu et écrit sans allocation |
| `CompletionPort` | `BoundedQueue` (`core.md`), capacité = lots en vol possibles | session | une poussée, un retrait |
| emplacements de frame | `FrameBuffer`, `frame.pipeline.slots` par piste | piste | remplis et vidés sans allocation passé l'échauffement |
| tampons des commandes envoyées par un système | `FrameBuffer` dans l'état du système | système | idem |
| interpolateur | `RetainedVec` en SoA, plus un `FastMap` entité → rang pour l'ensemble en mouvement | étage de sortie | idem ; sa capacité suit le plus haut niveau |
| historique (`frame.history.read`) | `SequencedRing` de `frame.history.records` enregistrements de taille fixe | session | une écriture par pas et par image |
| état lisible (`frame.status`) | le dernier enregistrement de l'historique, plus des compteurs atomiques alignés (`CacheAligned`) | session | lectures sans verrou |

Aucune durée de vie n'est exprimée par une arène : tout ce qui traverse un lot ou un étage est
un `FrameBuffer` possédé, comme le demande `core.md` §6.1. Les capacités ne baissent qu'à
l'étape `trim` (§3.8).

**Budget par frame en régime établi** : **0 allocation du tas** (C-2), y compris pendant les
passages en pause, en pas-à-pas, en sommeil et au réveil ; 0 verrou ; aucune I/O.

**Ce que coûtent les passages** (seuils proposés, confirmés par `bench/frame-pipeline`) :

| Passage | Ce qu'il fait | Seuil |
|---------|---------------|-------|
| frontière vide | une lecture de « file vide ? » (`commandes.md`, ≤ 50 ns), une lecture « réglages changés ? », un tampon de système vide par système qui envoie | ≤ 100 ns |
| point de service vide | quelques lectures atomiques (demandes de service, numéro de vidage des caches, pression, une par anneau du journal) | ≤ 100 ns |
| lancement d'un lot | remise à l'ordonnanceur `[à accorder avec ordonnanceur.md]` | ≤ 1 µs côté conducteur |
| fin d'un lot | une poussée dans `CompletionPort` ; un `unpark` seulement si demandé | ≤ 200 ns sans réveil ; avec réveil, la mesure `[à mesurer : prep-frame-attente, Q-W3]` |
| cycle du conducteur sans rien à lancer | lire l'heure, regarder la file, se rendormir | ≤ 2 µs de CPU |
| pas où rien ne change, sommeil coupé | réveil, lancement, graphe sauté, retour | ≤ 25 µs de CPU, tous threads |
| pas où rien ne change, sommeil permis | **rien** : le pas n'est pas joué | 0 |

**Disposition** : les compteurs atomiques partagés (drapeaux « prévenir à la fin », état des
pistes) sont alignés sur 128 octets (`CacheAligned`) ; l'interpolateur est en SoA, positions
f64 et rotations f32 en colonnes, pour que les lots de `t3dd_math` (`lanes`) s'y appliquent
(T-CPU-2).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun ramasse-miettes, donc aucun pic périodique ; les données d'un étage sont possédées et déplacées, jamais partagées par `Rc` ou `Arc` ; les entités sont des handles. Le seul compteur de références est interne à `std::thread::Thread` (la poignée de réveil), qui n'est pas une donnée de jeu | revue : aucun `Rc`/`Arc` dans `t3dd_frame` ; histogramme des durées de pas sur 60 s (`bench/frame-pipeline`) sans pic périodique |
| D2 | oui | Le conducteur ne fait que décider ; tout le travail est en lots sur les workers ; les pistes avancent en parallèle | test `tracks_run_concurrently` ; temps CPU du conducteur publié par `bench/frame-pipeline` (≤ 2 µs par cycle) |
| D3 | oui | Conducteur qui ne bloque jamais sur un étage ; propriété transmise ; la sortie n'attend pas la simulation, la simulation reprend un emplacement publié plutôt que d'attendre ; contre-pression seulement au-delà de 8 pas, comptée | `bench/frame-pipeline` : temps bloqué du conducteur = 0 ; recouvrement relevé dans l'historique ; test de calage de la sortie (la simulation ne perd aucun pas sous 8 pas de retard) |
| D4 | oui | Tout ce qui traverse une frame est un `FrameBuffer` à capacité gardée ; aucune arène qui survit à une tâche ; files de capacité fixe | **C-2, test bloquant**, avec passages pause, pas-à-pas, sommeil, réveil, rattrapage |
| D5 | non | Sans objet : aucune réflexion ici ; les commandes passent par les macros de `commandes.md` | — |
| D6 | non | Sans objet : aucun pipeline GPU | — |
| D7 | non | Sans objet : aucun rendu | — |
| D8 | non | Sans objet : aucune synchronisation GPU ; l'étage GPU de P2 rend sa fin au `CompletionPort` | — |
| D9 | non | Sans objet : aucune logique interprétée | — |
| D10 | non | Sans objet : ni compilation ni chargement d'assets ; la petite crate n'alourdit pas le build | — |
| D11 | non | Sans objet en P1 ; en P8, le jeu du mode Play a sa propre piste dans son processus | — |
| D12 | oui | Une piste par monde, sans monde global ; interpolation des positions en f64, juste loin de l'origine | test d'interpolation à 10⁷ m de l'origine (écart relatif ≤ celui de `relative_to` de `core.md`) ; `tracks_run_concurrently` |
| D13 | oui | Aucune I/O dans un pas ni dans le conducteur : historique en mémoire, journal sur fichier écrit par le service de `core.md` | revue ; test : aucun appel au système de fichiers depuis les threads de la frame (sonde du mode de test de C-2) |
| D14 | oui | Une crate, aucune dépendance tierce de plus ; génériques limités aux canaux et tampons typés | mesure « socle » et C-1 au rapport de P1 |
| D15 | oui | Pas fixe et interpolation ; aucune attente bloquante ; attente par sémaphore, sans cession du cœur ; rattrapage étalé et borné ; pas de démarrage en rafale après une pause | `prep-frame-attente` (précision), `bench/frame-pipeline` (retard des pas sur leur échéance, p99) ; C-6 en P2 |
| D16 | oui | Sommeil des pistes, pas sautés prouvés vides, aucune image sans nouveauté, fins de lot qui ne réveillent que sur demande, commandes sans coût sans client | **C-5 CPU**, `bench/scene-immobile-cpu` ; test « module éteint » |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `FRM-F1` frame séquentielle sur un thread principal | aucune phase de travail sur le thread du conducteur ; frontière, systèmes, publication et sortie sur les workers | temps CPU du conducteur ≤ 2 µs par cycle (`bench/frame-pipeline`) |
| `FRM-F2` parallélisme facultatif, une tâche par fonction | renvoi `ecs.md`, `ordonnanceur.md` (parallèle par défaut, déduit des accès) ; ici, un lot par piste et par étage, pas une tâche par système vu du conducteur | C-4 (`ordonnanceur.md`) |
| `FRM-F3` recouvrement lié par des attentes bloquantes ; simulation à la cadence du rendu | §3.5, §3.6 : aucune attente ; cadence de simulation propre | `bench/frame-pipeline` |
| `FRM-F4` travail refait quand rien ne change | §3.10 | C-5 |
| `FRM-F5` pas variable, plafond large, sans interpolation | pas fixe par défaut en temps entier, interpolation, pas variable borné et rejouable | `replay_is_exact_across_rates` ; tests d'interpolation |
| `FRM-F6` attente de cadence peu précise, faite avant le travail | attente sur sémaphore jusqu'à l'échéance de chaque pas ; la cadence des images est celle de P2, à la présentation | `prep-frame-attente` |
| `FRM-F7` allocations de tâches et de contextes par frame | lots et emplacements alloués une fois ; C-2 | C-2 |
| `FRM-F8` ramasse-miettes dans le tick | aucun | histogramme des pas sans pic périodique |
| `FRM-F9` monde courant global, mondes en série | pistes en parallèle, monde possédé par la piste | `tracks_run_concurrently` |
| `FRM-F10` pause et arrière-plan à comportement non uniforme | pause = lot à zéro pas ; arrière-plan = la sortie cesse, la simulation suit `frame.background.sim` | test : une commande en pause passe par la même frontière qu'en marche (même ordre, même relevé) |
| `FRM-F11` entrées sans échantillonnage tardif | point d'entrée à la frontière du pas et canal « tardif » pour la caméra, conçus en P2 | C-7 en P2 |
| `FRM-F12` parallélisme sans contrôle d'accès | entre étages, le compilateur (propriété) ; dans un pas, les accès déclarés (`ecs.md`) | essai compilé (§3.5) ; tests de `ecs.md` |
| `FRM-F13` quasi-attente active sous macOS | aucune cession du cœur ; boucle active finale seulement si la mesure la justifie, bornée par réglage | `prep-frame-attente` Q-W1, Q-W6 |
| `FRM-F14` pause, ralenti, pas-à-pas liés à un objet de jeu ou à l'éditeur | commandes du moteur (§9) | C-8 |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de référence |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-6` pas fixe découplé du rendu, interpolation des transformations | MUST | oui | §3.3, §3.9 | mesurable |
| `T-CPU-5` files sans verrou, pas de mutex sur le chemin d'une frame | MUST | oui | `CompletionPort` (file bornée), réveil par `unpark`, état lisible par anneau sans verrou | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | §3.5 ; aucune I/O, aucune attente | mesurable |
| `T-CPU-3` mimalloc, arènes, pools | MUST | oui (usage) | `FrameBuffer` de `core.md` pour tout ce qui traverse ; aucune arène qui survit | mesurable |
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui | interpolateur en SoA ; compteurs partagés en `CacheAligned` | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes | MUST | oui, par `t3dd_math` | l'interpolation de l'ensemble en mouvement passe par les lots (`lanes`) de `t3dd_math`, si la mesure de `prep-maths` les garde | mesurable (NEON) |
| `T-CPU-4` topologie, placement | MUST | non ici | le conducteur demande la classe de service la plus haute à `ordonnanceur.md` | adaptée |
| `T-CPU-8` changements différés appliqués en lot | SHOULD | oui (place) | étape 4 du pas ; frontière de commandes | mesurable |
| `T-PIL-1`, `T-PIL-2`, `T-PIL-3` | MUST | oui | §9 ; hôte sans fenêtre = aucun étage de sortie | mesurable |
| `T-REG-1`, `T-REG-3` | MUST | oui | §9, réglages déclarés | mesurable |
| `T-LAT-2` deux frames en vol | MUST (P2) | préparé | la borne du GPU s'ajoute au conducteur sans attente (§3.6) | mesurable en P2 |
| `T-LAT-3` entrées au plus tard, caméra tardive | MUST (P2) | préparé | frontière datée, canal « tardif » (§3.9, §3.12) | mesurable en P2 |
| `T-LAT-4` limiteur précis | MUST (P2) | préparé | attente sur sémaphore mesurée en P1 ; le rythme d'affichage est en P2 | mesurable en P2 |

Aucune technique MUST de P1 n'est en écart du fait de ce design.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| pas fixe avec accumulateur et interpolation de l'état affiché | « Fix Your Timestep! », https://gafferongames.com/post/fix_your_timestep/ (2004, toujours la référence) | rejeu exact, mouvement régulier quelle que soit la cadence d'affichage | **oui, dépassé** : temps en entiers, pas de flottant accumulé ; publication des seuls changements | `replay_is_exact_across_rates` |
| interpolation physique d'un moteur ouvert : état précédent gardé par objet, remise à zéro explicite à la téléportation | documentation de Godot, « Using physics interpolation », https://docs.godotengine.org/en/stable/tutorials/physics/interpolation/using_physics_interpolation.html (branche 4.x, lue le 2026-11-17) | — | **dépassé** : aucun état précédent gardé pour un objet immobile ; la règle de §3.9 ne coûte que pour ce qui bouge ; drapeau de téléportation publié avec le pas | tests d'interpolation (§12) |
| rendu en pipeline d'un moteur en Rust : simulation de la frame suivante pendant le rendu de la courante, avec une étape d'extraction où les deux mondes sont tenus ensemble | Bevy 0.10, https://bevy.org/news/bevy-0-10/ (mars 2023) ; extraction comme point de synchronisation, https://bevy.org/news/bevy-0-6/ | — | **dépassé** : aucune étape où les deux étages sont tenus ensemble ; la simulation publie dans un emplacement dont la propriété passe | `bench/frame-pipeline` |
| mode réactif : l'application ne se met à jour que sur événement | Bevy, `WinitSettings::desktop_app`, https://docs.rs/crate/bevy_winit/0.18.1/source/src/winit_config.rs | CPU quasi nul au repos | **dépassé** : le sommeil porte sur la simulation, pas seulement sur l'application ; les pas sautés sont prouvés vides, donc le temps simulé reste juste et le rejeu exact | C-5 |
| rendu à la demande en jeu : moins d'images quand rien ne bouge, la logique continue | Unity, `OnDemandRendering.renderFrameInterval`, https://docs.unity3d.com/ScriptReference/Rendering.OnDemandRendering-renderFrameInterval.html | moins d'images | **dépassé** : aucune image sans publication nouvelle, et la logique elle-même s'endort | C-5 (P1 CPU, P2 GPU) |
| noyau sans tic périodique : le minuteur n'est programmé que pour la prochaine échéance utile | Linux, « NO_HZ: Reducing Scheduling-Clock Ticks », https://docs.kernel.org/timers/no_hz.html | aucun réveil sans travail | **oui**, transposé à la simulation (§3.10) | `bench/scene-immobile-cpu` |
| attendre un signal, ne pas tourner, ne pas céder le cœur (une cession peut durer jusqu'à 10 ms), limiter les élargissements du travail | Apple, présentation technique « Tune CPU job scheduling for Apple silicon games », https://developer.apple.com/videos/play/tech-talks/110147 (2021) | précision et énergie | **oui** : attente sur sémaphore, réveils alignés (§3.5) | `prep-frame-attente` Q-W1, Q-W6 |
| minuteries de haute précision : attente absolue du noyau, thread temps réel ; « ne tournez pas » ; manquer l'échéance de plus de 500 µs sur une machine au repos est une erreur | Apple, note technique TN2169, https://developer.apple.com/library/archive/technotes/tn2169/_index.html (2013, archivée) | précision sous la milliseconde | **plus tard, si la mesure l'exige** : l'attente absolue du noyau demande un appel C (§10) ; `sleep_until` qui l'enveloppe est instable | `prep-frame-attente` Q-W1 |
| tolérance des minuteries : le système décale un peu même une minuterie sans tolérance déclarée | Apple, « Energy Efficiency Guide for Mac Apps », minuteries, https://developer.apple.com/library/archive/documentation/Performance/Conceptual/power_efficiency_guidelines_osx/Timers.html (mise à jour 2016) | — | **pris en compte** : rien ne dépend d'un réveil exact ; la précision se mesure | `prep-frame-attente` |
| lien d'affichage Metal : rappel par image, estimation de l'heure d'affichage de la prochaine image (macOS 14 et suivants) | Apple, `CAMetalDisplayLink`, https://developer.apple.com/documentation/quartzcore/cametaldisplaylink, `Update.targetPresentationTimestamp` (fiches lues le 2026-11-17) | rythme d'affichage exact, démarrage tardif | **plus tard (P2)** : l'instant visé de l'image entre par `OutputStage::image_due` | C-6, C-7 en P2 |
| moteur pensé autour de plusieurs frames en vol, mémoire par frame | « Parallelizing the Naughty Dog Engine Using Fibers », GDC 2015, https://gdcvault.com/play/1022187/Parallelizing-the-Naughty-Dog-Engin | — | **oui, en Rust** : les emplacements de frame et la propriété remplacent les fibres et la mémoire marquée par frame | `bench/frame-pipeline` |

### Notions tirées de Trillion3D

`docs/regles/11-trillion3d.md` n'attache aucune étude à ce design ; trois notions servent,
lues dans les études :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Pas fixe de 1/60 s et rattrapage de 4 pas au plus par image (`trillion3d-export-web.md` §4.4 ; l'étude n'en établit pas l'origine, indice permis, DEC-073) | **retenu comme point de départ** des défauts `frame.sim.rate_hz` et `frame.sim.max_ticks_per_job`, à mesurer ; et la cadence par défaut n'a pas à être convertie à l'export | `bench/frame-pipeline` |
| Ce que la page lit de la physique a 5 pas de retard, 83 ms à 60 Hz (même étude) | **dépassé** : un pas de retard exactement, dû à l'interpolation, et aucun pour la caméra en P2 | C-7 en P2 |
| Une image immobile ne coûte rien, la frame est « tenue » (`trillion3d-lumiere-et-reflets.md`) | **retenu et étendu** : la simulation aussi s'endort, pas seulement le rendu | C-5 |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| pas fixe, cadence | gardée si la cadence est 60 Hz ; réduite sinon | la cible avance par pas de 1/60 s : l'export avertit si la cadence du projet diffère, et dit ce qui change |
| interpolation | réduite | la cible lit la physique avec plusieurs pas de retard (`trillion3d-export-web.md`) : l'export le signale |
| sommeil de la simulation | réduite | la cible ne joue pas le travail d'une scène immobile côté rendu ; la logique, elle, avance à chaque image : l'export le signale |
| pistes multiples | réduite | une seule piste exportée, la principale ; les autres sont signalées perdues |
| pause, ralenti, pas-à-pas | gardée | correspondance avec les actions de la cible, tenue par `export-web.md` |
| mode variable | perdue | l'export refuse un projet en pas variable, avec la raison |
| historique, état lisible | perdue | le SDK de la cible a ses propres relevés |

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3, domaine `frame` (socle). Classe d'effet de
`commandes.md` §3.4. Toutes rendent l'enveloppe `t3dd.result.v1`. L'argument `track` est
facultatif partout : la piste principale par défaut.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `frame.status` | `track?` | par piste : état (éveillée, endormie, en pause), pas, temps simulé, cadence, mode de pas, échelle, retard en pas, temps abandonné, pas sautés, prochaine échéance et sa cause, **systèmes qui gardent la piste éveillée**, emplacements (libres, publiés, en lecture), lots en vol ; conducteur : réveils par seconde par motif, CPU par cycle | `observe`, `immediate` : lu dans l'état publié, sans verrou | non | — |
| `frame.pause` | `track?`, `dry_run?` | pas auquel la piste s'est arrêtée | `control`, `frame_boundary` ; `unchanged` si déjà en pause | non | `frame.paused` |
| `frame.resume` | `track?`, `dry_run?` | pas de reprise | `control` ; nouvelle ancre réelle, aucune rafale | non | `frame.resumed` |
| `frame.step` | `steps` (1 … 100 000), `track?`, `dry_run?` | pas joués, dernier pas, durée | `control` ; exige la pause (`frame.not_paused`) ; joue les pas au plus vite, par lots, puis reste en pause ; réponse `pending` jusqu'à la fin | non | `frame.stepped` |
| `frame.wait` | `track?`, une condition : `until_tick`, `ticks`, `until_asleep`, `until_paused` ; `timeout_ms` | pas atteint, état | `observe` ; la condition est inscrite à la frontière, la réponse part quand elle est vraie ou au délai | non | — |
| `frame.history.read` | `track?`, `after?`, `limit?`, `kind?` (`tick`, `image`) | enregistrements : échéance, début et fin de chaque étape, commandes appliquées, changé ou non, pas sautés avant lui, lot, images et emplacements appliqués | `observe`, `immediate` | non | — |
| `frame.track.list` | — | pistes : nom, monde, état, cadence | `observe`, `immediate` | non | — |
| `frame.track.describe` | `track` | réglages effectifs de la piste, emplacements, file datée, compteurs | `observe`, `immediate` | non | — |
| `frame.idle.check` | `track?`, `ticks` (1 … 10 000) | pour les prochains pas qui seraient sautés : les joue pour de vrai et rend les systèmes qui ont écrit quelque chose (déclaration d'activation fausse) | `control` : joue des pas, ne change rien si les déclarations sont justes | non | — |
| — abonnement | `event.subscribe` sur les sujets ci-dessous | — | aucun coût sans abonné (`commandes.md`) | — | — |

Sujets d'événements : `frame.paused`, `frame.resumed`, `frame.stepped`, `frame.slept`
`{track, tick, until, cause}`, `frame.woke` `{track, tick, cause, skipped_ticks}`,
`frame.time_dropped` `{track, ticks, ns, cause}`, `frame.rate_changed` `{track, rate_hz}`,
`frame.stage_failed` `{track, stage, code}`, et `frame.tick` `{track, tick, durations}` (volume
élevé, sur abonnement explicite seulement).

Codes d'erreur du domaine (`domaine.raison`) : `frame.not_paused`, `frame.unknown_track`,
`frame.track_limit`, `frame.wait_limit`, `frame.stage_failed`.

**Régler le pas fixe** n'est pas une commande à part : c'est le réglage `frame.sim.rate_hz`,
écrit par `setting.set` comme tout réglage. `commandes.md` §9.2 cite `frame.set_fixed_step` : il
n'existe pas, pour qu'il n'y ait qu'un chemin `[à accorder avec commandes.md]`. De même pour
l'échelle de temps (`frame.time_scale`) et le mode d'horloge.

Ce qui ne peut pas être exposé : rien. Le choix de l'attente du conducteur entre `ParkWaiter`
et celle de P2 est un choix de construction de l'hôte ; il se **lit** dans `frame.status`.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `frame.sim.rate_hz` | entier | 60 : indice Trillion3D (pas de 1/60 s, origine non établie, DEC-073), même cadence que la cible web ; revu en P2 sur C-7 (§13, question 1) | 1 à 1 000 | Hz | projet, scène, session | immédiat (point de service, nouvelle ancre) | — |
| `frame.sim.step_mode` | choix : `fixed`, `variable` | `fixed` : rejeu exact (EX-11) | — | — | projet, session | immédiat | — |
| `frame.sim.max_ticks_per_job` | entier | 4 : indice Trillion3D (rattrapage de 4 pas), à mesurer (`bench/frame-pipeline`) | 1 à 64 | pas | projet, session | immédiat | — |
| `frame.sim.max_backlog_ticks` | entier | 8 : deux lots de rattrapage, au-delà le temps est abandonné ; à mesurer | 1 à 4 096 | pas | projet, session | immédiat | — |
| `frame.sim.variable.max_step_us` | entier | 66 667 : quatre pas nominaux à 60 Hz, pour qu'un pas variable n'avance jamais plus qu'un lot de rattrapage du mode fixe | 100 à 1 000 000 | µs | projet | immédiat | — |
| `frame.sim.variable.min_step_us` | entier | 100 : plus court que l'image de tout écran connu ; à mesurer | 1 à 100 000 | µs | projet | immédiat | — |
| `frame.time_scale` | réel | 1,0 | 0,001 à 64 | — | scène, session | immédiat (nouvelle ancre) | — |
| `frame.clock_mode` | choix : `realtime`, `as_fast_as_possible` | `realtime` pour un hôte ; `script.run` sans temps relevé passe en `as_fast_as_possible` | — | — | session | immédiat | — |
| `frame.pipeline.slots` | entier | 3 : un en écriture, un en lecture, un publié en attente ; à mesurer | 2 à 16 | emplacements | moteur, projet | rechargement (à un point de service, anneau rentré) | — |
| `frame.pipeline.max_pending_ticks` | entier | 8 : égal au retard abandonné, pour que la contre-pression et l'abandon se déclenchent ensemble ; à mesurer | 1 à 4 096 | pas | projet | immédiat | — |
| `frame.idle.sleep` | booléen | vrai : C-5, D16 | — | — | projet, session | immédiat | — |
| `frame.idle.verify` | booléen | faux (développement : joue les pas sautés et signale toute écriture) | — | — | session | immédiat | — |
| `frame.interpolation.mode` | choix : `interpolate`, `extrapolate`, `latest` | `interpolate` : sans défaut visible | — | — | projet, utilisateur, session | immédiat | — |
| `frame.interpolation.snap_distance_m` | réel | 0 = coupé : seul le drapeau de téléportation coupe l'interpolation | 0 à 10⁶ | m | projet | immédiat | — |
| `frame.wait.method` | choix : `park`, `park_then_spin` | `park` `[à mesurer : prep-frame-attente, Q-W1]` ; Apple déconseille l'attente active | — | — | plateforme | immédiat | — |
| `frame.wait.spin_margin_us` | entier | 0 `[à mesurer : prep-frame-attente, Q-W1]` | 0 à 2 000 | µs | plateforme | immédiat | — |
| `frame.output.rate_hz` | entier | 0 : un hôte sans fenêtre n'a pas d'étage de sortie ; 120 dans le projet de `p1-simulation` ; en P2, la présentation le remplace | 0 à 1 000 | Hz | projet, session | immédiat | — |
| `frame.output.align_to_ticks` | booléen | vrai : un seul réveil quand un pas et une image tombent ensemble (Apple : limiter les élargissements) | — | — | projet | immédiat | — |
| `frame.background.sim` | choix : `run`, `pause` | `run` : un jeu en réseau ou un serveur ne s'arrête pas ; P2 fournit le signal d'arrière-plan | — | — | projet, utilisateur | immédiat | — |
| `frame.history.records` | entier | 1 024 : 17 s à 60 Hz ; à mesurer | 64 à 65 536 | enregistrements | moteur | démarrage | — |
| `frame.tracks.max` | entier | 4 : jeu, aperçu, éditeur, essai | 1 à 64 | pistes | moteur | démarrage | — |
| `frame.wait_requests.max` | entier | 64 conditions `frame.wait` en attente | 1 à 4 096 | conditions | moteur | démarrage | — |
| `frame.run.stop_after_ticks` | entier | 0 = jamais (bancs, CI) | 0 à 2⁶³ | pas | session | immédiat | — |
| `frame.run.stop_after_ms` | entier | 0 = jamais | 0 à 2⁶³ | ms | session | immédiat | — |

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| nanosecondes par seconde | 10⁹ | constante physique |
| capacité de l'index des segments d'un emplacement | 64 | égale à la borne haute de `frame.sim.max_ticks_per_job` ; invariant de structure (tableau en ligne, jamais alloué) |
| format d'un enregistrement de l'historique | `t3dd.frame.record.v1` | identifiant de format |

### Dans l'éditeur

Sans objet : P1 précède le premier éditeur (P3b, DEC-063). Ce que ce design lui prépare : la
piste de l'éditeur, en pause, n'avance que par commandes ; le redessin à la demande de la vue
3D découle de l'étage de sortie qui ne produit d'image qu'à une nouveauté. Un panneau « frise
de la frame » (pas, images, étages en vol, sommeil) viendra avec P3c ; il n'appellera que
`frame.history.read`, `frame.status` et les sujets ci-dessus.

## 10. Stack et dépendances

**Aucune dépendance tierce nouvelle.** `t3dd_frame` dépend de la bibliothèque standard et des
crates du moteur : `t3dd_base`, `t3dd_alloc`, `t3dd_collections` (dont `BoundedQueue` sur
`crossbeam-queue`, contrôlée par `core.md`), `t3dd_journal`, `t3dd_math`, `t3dd_profiling`
(couche 0) ; `t3dd_tasks`, `t3dd_ecs`, `t3dd_command`, `t3dd_settings` (couche 1, sans cycle :
aucune d'elles ne dépend de `t3dd_frame`). `t3dd_module` dépend de `t3dd_frame`, pas l'inverse
(§3.8). Aucun script de build.

**Les trois critères de DEC-102**, pour les choix de ce design :

| Besoin du moteur (et le chantier où il arrive) | `std` : `park_timeout` / `unpark` | `spin_sleep` 1.3.3 | attente absolue du noyau d'Apple (par `mach2` 0.7.0) | canal de `std` (`sync_channel`) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-----------------------------------|--------------------|-----------------------------------------------------|---------------------------------|-----------------------------------------------|
| attendre une échéance **et** être réveillé par un autre thread (P1) | **offert** | absent : ne se réveille pas | absent : ne se réveille pas | offert (`recv_timeout`) | — |
| réveil sans verrou ni allocation depuis un worker (P1) | **offert** (lu : un échange atomique, un signal si le thread dort) | — | — | **absent** : l'envoi vers un récepteur qui attend prend un verrou (lu dans `SyncWaker`) | — |
| précision sous la milliseconde (P1 bancs, P2 rythme) | à mesurer (Q-W1) | précision supposée 125 µs, puis boucle qui **cède le cœur** par défaut sous macOS | la meilleure selon Apple (TN2169) | à mesurer | une marge de boucle active à nous (W3), sûre, réglable |
| Linux, Windows (spécifié) | même interface : futex sous Linux, attente sur adresse sous Windows (lu dans le même source) ; granularité du minuteur de Windows `[à vérifier en P2]` | minuterie haute résolution sous Windows | macOS seulement | portable | P2 conçoit la minuterie de Windows |
| sans `unsafe` chez nous | **oui** | oui (son `unsafe` est sous Windows) | **non** : fonction déclarée dans un bloc externe `unsafe` (lu dans le source de `mach2` 0.7.0) | oui | une crate-frontière (DEC-083), non demandée |

**Retenue : `std`**, seule à couvrir les deux premiers besoins à la fois, sans dépendance ni
`unsafe` ; sa précision se mesure (Q-W1) et se complète au besoin par une marge active écrite
chez nous. **Ce que changer toucherait** : l'implémentation de `ParkWaiter` et de `WakeHandle`,
derrière l'interface `ConductorWaiter` ; rien d'autre ne voit comment le conducteur dort. C'est
la même interface que P2 utilisera pour une autre attente.

| Autre choix | Ce qu'il sait faire | Ce qui lui manque, et qui le complète | Ce que changer toucherait |
|-------------|---------------------|----------------------------------------|---------------------------|
| file de fin de lot : `BoundedQueue` (`crossbeam-queue`, par `core.md`) | poussée et retrait sans verrou, capacité fixe | le réveil : `unpark` à côté | l'intérieur de `CompletionPort` |
| état lisible : `SequencedRing` (`core.md`) | un écrivain, lecteurs sans verrou depuis tout thread | — | l'intérieur de `frame.status` et de l'historique |
| interpolation : `t3dd_math` | lerp en f64, rotations, lots SIMD | — | rien ici : l'interface est celle de `t3dd_math` |

La licence se contrôle sur toute la chaîne (DEC-061) :

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune dépendance tierce directe | — | — | — | celles des crates du socle, contrôlées par `core.md` | admise |

Pour le banc préparatoire seulement (jamais dans le moteur) : `spin_sleep` 1.3.3 (Apache-2.0 ;
sous Windows, `windows-sys`) et, au choix de l'agent de mesures, `cpu-time` 1.0.0
(MIT/Apache-2.0) ; la chaîne est contrôlée par l'agent de mesures avec le `deny.toml` du dépôt.

### Frontières non Rust

**Aucune crate-frontière demandée par ce design.**

Recherche faite le 2026-11-17 (DEC-083) pour la seule question où un appel C se discutait :
attendre une échéance avec précision sur macOS.

| Piste | Source | Verdict |
|-------|--------|---------|
| `std::thread::park_timeout` | source de `std` au commit de 1.99.1 (`58cf8f9c35`), attente sur sémaphore | **convient**, sans `unsafe` chez nous ; précision à mesurer |
| `std::thread::sleep_until` (attente absolue du noyau) | même source ; https://doc.rust-lang.org/unstable-book/library-features/thread-sleep-until.html ; essai : E0658 | instable sur le canal stable (DEC-045, DEC-097) : non |
| attente absolue du noyau et politique de thread « à contrainte de temps » | TN2169 d'Apple ; source de `mach2` 0.7.0 | appels C déclarés `unsafe` : ne se justifient que si Q-W1 montre que l'attente sûre manque la précision voulue ; la demande se ferait alors ici, par amendement |
| `spin_sleep` 1.3.3 | source lu | interface sûre, mais ne peut pas être réveillée par une commande, et cède le cœur par défaut sous macOS : témoin du banc |
| classe de service du thread du conducteur | `thread-priority` 3.1.1 (source lu : rien pour les classes de macOS) | relève de `ordonnanceur.md` |

Bibliothèques qui contiennent du `unsafe` et dont ce design dépend : la bibliothèque standard
(attente et réveil, sémaphore du système) ; `crossbeam-queue` par `core.md`.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Un thread de jeu, un thread de rendu, un thread de soumission**, reliés par des jalons | la forme répandue, éprouvée | des threads qui portent chacun un étage attendent l'étage voisin (FRM-F3) ; le travail ne se répartit pas sur les workers (FRM-F1) ; un lot sur l'ordonnanceur fait la même chose sans attente ni thread de plus |
| **Le conducteur qui lance un pas puis attend sa fin** (`run_graph` bloquant) | le plus simple à écrire | le conducteur ne pourrait pas lancer la sortie ni servir une autre piste pendant ce temps : un étage en attendrait un autre (D3) |
| **Le monde partagé par `Arc<Mutex<…>>`** entre étages | familier | verrou sur le chemin d'une frame, contention, et rien n'empêche deux étages de s'attendre ; la propriété transmise fait la même chose sans verrou et le compilateur le vérifie |
| **Canal de la bibliothèque standard** pour réveiller le conducteur (`recv_timeout`) | attente et réveil en un seul objet | lu dans le source : l'envoi vers un récepteur qui attend prend un verrou (`SyncWaker`), sur un worker qui finit un lot ; `park`/`unpark` font la même chose sans verrou |
| **Verrou et condition** | classique | un verrou par réveil ; aucun gain |
| **Sommeil puis boucle de cessions du cœur** jusqu'à l'échéance | précision | c'est le défaut FRM-F13 ; Apple : une cession peut durer jusqu'à 10 ms et abaisse la priorité ; énergie |
| **Boucle active seule** | la meilleure précision | un cœur performance brûlé à chaque attente, contraire à C-5 et au conseil d'Apple |
| **Pas variable par défaut** | une seule mise à jour par image, pas de retard d'interpolation | rejeu non reproductible (FRM-F5), physique dépendante de la cadence ; gardé en option, rejouable |
| **Simulation calée sur les images** (un lot de pas par image, au début de l'image) | moins de réveils | les pas partent en paquets : deux pas d'un même lot lisent les entrées au même instant, la cadence réelle des entrées tombe à celle des images ; les pas dus à leur heure gardent l'échantillonnage régulier, et l'alignement des échéances (§3.5) récupère l'essentiel des réveils |
| **Ralenti par multiplication de la durée du pas** | ralenti « continu » à toute échelle | change la simulation (physique, rejeu) selon l'échelle ; ici l'échelle ne change que l'heure de départ des pas, et l'interpolation garde le mouvement fluide |
| **Garder l'état précédent de chaque objet**, copié au début de chaque pas | simple | un coût par objet et par pas, immobiles compris ; la règle de §3.9 ne coûte que pour ce qui a bougé |
| **Copier toutes les transformations à chaque pas** | aucune détection de changement nécessaire | 64 Mo par pas pour 10⁶ objets, même immobiles ; contraire à D16 |
| **Colonnes de transformations à double tampon dans l'ECS** (aucune copie) | supprime la copie de l'extraction | couple la sortie à la disposition interne de l'ECS et double la mémoire de toutes les transformations, mobiles ou non ; gardé comme amendement si `bench/frame-pipeline` montre que la copie des seuls changements ne tient pas son seuil |
| **Interpolation sphérique des rotations** | exacte à vitesse angulaire constante | plus coûteuse et moins vectorisable ; pour une rotation de quelques degrés par pas, l'écart de l'interpolation normalisée est négligeable ; un test borne l'écart angulaire (§12) |
| **Un tampon par worker pour les commandes des systèmes** (`core.md`, première forme) | aucune donnée par système | ordre de vidage dépendant du vol de travail : rejeu faux sans tri (§3.7) |
| **Une arène de frame pour les commandes des systèmes** (`commandes.md`, première forme) | aucune copie | une donnée d'arène ne survit pas à la tâche en Rust sûr (`core.md` §6.1, essai) |
| **Sommeil par simple absence de changement**, sans activation déclarée | rien à déclarer | un système qui dépend du temps sans changement d'entrée (une minuterie) ne se réveillerait jamais ; l'activation se déduit de la lecture de `SimClock`, donc sans discipline à tenir |
| **Une seule horloge pour tous les mondes** | plus simple | un monde d'aperçu ou de l'éditeur ne pourrait pas être en pause pendant que le jeu avance (Q-7) |
| **Le conducteur sur un worker**, comme une tâche qui se replanifie | aucun thread à part | il faudrait une minuterie de l'ordonnanceur pour le réveiller à l'échéance, et un worker occupé retarderait les décisions ; un thread presque toujours endormi coûte moins |
| **Groupes ordonnés de systèmes avec barrière** | familier | l'ordre utile est celui des données (spec §12) ; ici, seule la frontière et la synchronisation sont fixes |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| **C-2** | allocateur de comptage de `core.md`, fenêtre ouverte sur 10⁴ frames de `p1-simulation` après échauffement, avec dans la fenêtre : pause, frontières seules, `frame.step`, sommeil, réveil par commande, rattrapage forcé, changement d'échelle | `bench/alloc-frame` (`core.md`) et test `frame_transitions_allocate_nothing` | 0 |
| **C-5 CPU** | `p1-simulation` chargée, aucune commande : (S1) piste endormie, (S2) en pause, (S3) sommeil coupé, rien ne change, (S4) S1 avec `link` allumé sans client ; 60 s par scénario, build sans instrumentation ; temps CPU du processus, réveils vus du système, réveils du conducteur et leurs motifs (`frame.status`), allocations | banc annoncé `bench/scene-immobile-cpu` | S1, S2 : ≤ 1 ms de CPU par seconde, ≤ 15 réveils par seconde, 0 allocation ; S3 : ≤ 25 µs de CPU par pas ; S4 : écart à S1 dans le bruit (`commandes.md`) |
| recouvrement sans attente | 60 pas et 120 images par seconde, 10⁵ entités dont 10⁴ en mouvement : temps où le conducteur est bloqué hors de son attente, chevauchement des lots de simulation et de sortie (historique), retard entre l'échéance et le début de chaque pas (p50, p99, max) | banc annoncé `bench/frame-pipeline` | conducteur bloqué : 0 ; chevauchement présent ; retard des pas p99 ≤ 0,5 ms (TN2169), à confirmer par Q-W1 |
| coût de la boucle | frontière vide, point de service vide, lancement, fin, cycle sans rien à faire (§6) | `bench/frame-pipeline` | seuils de §6 |
| extraction et interpolation | 10³, 10⁴, 10⁵, 10⁶ entités en mouvement ; 1, 4, 8 workers | `bench/frame-pipeline` | 10⁶ en mouvement : extraction ≤ 1,5 ms et application + interpolation ≤ 2 ms sur 8 workers ; à 0 en mouvement : 0 travail |
| attente du conducteur | méthodes W1 à W4, réveil B1 à B3, coût d'un processus qui dort | banc préparatoire `bench/prep-frame-attente` (demande remise avec ce design) | règles Q-W1 à Q-W6 |
| rejeu exact | §3.11 | test `replay_is_exact_across_rates` | empreintes identiques tous les 100 pas |
| l'échelle ne change pas la simulation | 1 000 pas à l'échelle 0,25, 1 et 8 | test `time_scale_does_not_change_results` | empreintes identiques |
| le sommeil est juste | `frame.idle.verify` sur 10⁴ pas d'une scène qui s'endort et se réveille (minuteries, commandes) | test `skipped_ticks_change_nothing` | aucune écriture dans un pas sauté |
| un système qui lit `SimClock` garde la piste éveillée ; `WakeAt` réveille au bon pas | — | tests `clock_reader_keeps_awake`, `wake_at_wakes_on_tick` | — |
| pistes en parallèle | deux pistes, deux mondes ; horodatages des lots | test `tracks_run_concurrently` | chevauchement présent |
| ordre d'un pas | trace des étapes de §3.7 | test `step_order_is_fixed` | ordre identique, toujours |
| ordre des commandes des systèmes | deux systèmes qui envoient des commandes qui ne commutent pas, 100 parties avec un vol de travail différent | test `system_commands_order_is_total` | même ordre et même monde à chaque partie |
| interpolation | vérité calculée avec pas sans mouvement, rafales, téléportation, posé ; à 10⁷ m de l'origine ; écart angulaire de l'interpolation normalisée face à la sphérique pour des rotations ≤ 30° par pas | tests `interpolation_*` | écart nul sur la règle ; écart angulaire publié, ≤ 0,5° proposé |
| module éteint (DEC-101) | `module.disable` d'un module témoin qui publie un canal | test | aucun système dans le graphe d'aucune piste, canal rendu, aucune visite par la boucle |
| contre-pression | sortie calée artificiellement 5 pas puis 20 pas | test `output_stall_bounded` | 5 : aucun pas perdu ; 20 : temps abandonné compté et émis |
| C-8, C-9 | commandes et réglages de §9 dans les tests de parité et de couverture | `commandes.md`, `reglages.md` | 100 % |

Le banc annoncé `bench/scene-immobile-cpu` se lance par commande, écrit un JSON avec la
machine, la commande et le commit, et enregistre les réglages effectifs ; il se mesure après
l'implémentation, seul sur la machine. Il fournit aussi la ligne « socle » de C-5 que P2
complète côté GPU (`bench/scene-immobile-gpu`).

Exemple : `examples/p1-simulation`, partagé par les designs de P1. Ce design y apporte la
piste principale, l'étage de sortie d'essai, les réglages de projet de l'exemple
(`frame.output.rate_hz` = 120) et un script de commandes pour le rejeu.

## 13. Écarts, risques, questions ouvertes

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| « N+1 ‖ N ‖ N-1 » se lit en images ; la simulation compte des pas, à sa cadence | aucun ; précision de vocabulaire | §3.6 : les pas ne sont pas liés aux images |
| `frame.set_fixed_step` (cité par `commandes.md` §9.2) n'existe pas : c'est le réglage `frame.sim.rate_hz` | une ligne de `commandes.md` | un seul chemin pour une même valeur (règle n°4) |
| L'indice d'application d'une commande est le numéro de pas, pas l'indice d'image | deux champs de `commandes.md` | rejeu exact (§3.7) |
| Les arguments des commandes envoyées par un système vivent dans un tampon **par système**, ni par worker (`core.md`), ni dans une arène (`commandes.md`) | une phrase de chacun des deux designs ; un paramètre de système dans `ecs.md` | ordre déterministe sans tri ; une arène ne survit pas à la tâche (§3.7) |
| C-5 côté CPU se mesure piste endormie : le seuil d'une piste éveillée sans rien changer est publié à côté | aucun | c'est l'état où le moteur se met de lui-même quand rien ne change |

### Risques

- **Activation déclarée fausse** : un système qui dépend du temps sans lire `SimClock` dort à
  tort. La lecture de `SimClock` étant la seule voie vers le temps simulé, le cas restant est un
  état caché hors du monde (interdit par `ecs.md`) ; `frame.idle.verify` et `frame.idle.check`
  le révèlent.
- **Précision de l'attente sous macOS** : si `park_timeout` manque la précision voulue sous
  charge, la marge active coûte du CPU ; au-delà, une crate-frontière (TN2169) serait à
  demander, avec ses trois écrits (DEC-083). Levé par `prep-frame-attente`.
- **La copie de l'extraction** pour 10⁶ objets en mouvement : levé par `bench/frame-pipeline` ;
  amendement prévu (§11).
- **La boucle d'événements de macOS en P2** : si le conducteur restait sur le thread
  principal, une boucle modale du système (redimensionnement, menus) pourrait le priver de
  réveils `[à vérifier en P2]` ; d'où la recommandation d'un thread dédié (§3.12).
- **Un lot qui panique** perd le monde qu'il possédait : l'hôte s'arrête avec
  `frame.stage_failed` (en `release`, `panic = "abort"` arrête de toute façon). La forme du
  signalement est à `ordonnanceur.md`.
- Ce design dépend de cinq designs écrits en même temps ; les points `[à accorder]` ci-dessous
  se règlent avant la porte.

### Attendu de `core.md`

1. Les types `Nanos`, `NanoDuration`, `TickIndex`, `FrameIndex`, `MonotonicClock` : conviennent.
   `SimInstant` vit ici.
2. `FrameBuffer`, `RetainedVec`, `BoundedQueue`, `SequencedRing`, `CacheAligned`, `FastMap` :
   conviennent.
3. **Le point de service** : défini ici comme le moment où le conducteur tient le monde d'une
   piste, entre deux lots (§3.8). `RunningModule::trim` reçoit un `ServiceContext` qui donne
   l'accès exclusif au monde de chaque piste `[à accorder]`.
4. **Allumage et extinction** : acceptés à la frontière d'un pas, exécutés au point de service
   qui suit, entre le pas k et le pas k+1 ; la réponse part ensuite (§3.2, §3.8). `core.md` §3.7
   dit « à la frontière de commandes » : à préciser ainsi `[à accorder]`.
5. **Le journal** : le conducteur fait lui-même la lecture « anneau non vide ? » et ne poste la
   tâche de service que s'il y a quelque chose ; proposition d'un intervalle de vidage à vide qui
   s'allonge tant que le journal reste vide (§3.10) `[à accorder]`.
6. **Les commandes envoyées par un système** : §6.1 « un `FrameBuffer` par worker » devient « un
   `FrameBuffer` par système, et par voie » (§3.7) `[à accorder]`.
7. La façade (`Engine::run`) crée le conducteur, lui donne l'attente de l'hôte et implémente
   `ServiceHooks` ; `engine.stop` passe par le conducteur (§3.8).

Ce que ce design fournit à `core.md` : le point de service et son contexte ; la place exacte de
l'allumage d'un module dans le temps simulé.

### Attendu de `commandes.md`

1. La frontière de commandes est l'étape 1 de chaque pas, **dans** le lot de simulation ; en
   pause, un lot à zéro pas (§3.7) : conforme à son §5.
2. `WakeHandle::wake()` est la poignée de réveil demandée : sans verrou, sans allocation (§3.5).
3. `applied_at_frame` porte le **numéro de pas**, et `BoundaryInput` reçoit `tick: TickIndex` et
   `track: TrackId` au lieu de `frame: FrameIndex` `[à accorder]`.
4. Le budget par frontière ne s'applique qu'aux commandes des surfaces ; celles des systèmes
   passent toujours à la frontière suivante (§3.7) `[à accorder]`.
5. `CommandSender` devient le paramètre de système qui porte le tampon par système (§3.7) ;
   `commandes.md` §6 « aréna de frame » est remplacé `[à accorder]`.
6. Une commande peut porter une **piste** visée ; les commandes globales (réglages, modules) sont
   acceptées à la frontière de la piste principale et exécutées au point de service `[à
   accorder]`.
7. Un script rejoué remet chaque appel avec son numéro de pas ; la file datée de la piste ne le
   prend qu'à son pas (§3.11).
8. `frame.set_fixed_step` disparaît de §9.2 au profit du réglage `frame.sim.rate_hz`.

Ce que ce design fournit à `commandes.md` : la frontière, la poignée de réveil, le numéro de pas,
les commandes `frame.*` de §9 et `frame.wait` pour les agents.

### Attendu de `ordonnanceur.md`

1. **Le lancement d'un lot possédé** : une unité `'static + Send` qui possède ses données,
   s'étend sur les workers sans bloquer de thread, et appelle à sa fin une notification donnée
   par le conducteur (`CompletionPort::finish`) `[à accorder]`.
2. **Le conducteur n'est pas un worker** : il tourne sur le thread de l'hôte (P1) ; les workers
   sont dimensionnés sans lui. En P2, s'il passe sur un thread dédié, ce thread est créé par
   l'ordonnanceur, listé, avec la classe de service la plus haute `[à accorder]`.
3. **La classe de service du thread du conducteur** (interactive pour l'utilisateur) : poser
   la classe demande un appel au système, que `ordonnanceur.md` traite pour tous les threads
   `[à accorder]`.
4. **L'exécution du graphe d'un pas** rend un bilan : « quelque chose a changé ? », les systèmes
   « à chaque pas » actifs (avec leurs noms), la plus proche échéance `WakeAt` (§3.10), et les
   temps par système (EX-9) `[à accorder, avec ecs.md]`.
5. Un lot qui panique est signalé au `CompletionPort` (`StageDone::Failed`).
6. **Qui fait avancer l'anneau des frames en vol** : le conducteur de ce design, pas
   l'ordonnanceur ; **qui possède les étapes d'un pas** : ce design (§3.7) ; **qui possède le
   graphe des systèmes** : `ecs.md` le construit à partir des accès, `ordonnanceur.md`
   l'exécute `[à accorder]`.

### Attendu de `ecs.md`

1. Le **monde est une valeur possédée** (`Send`, déplaçable), sans état global ; plusieurs mondes
   coexistent (une piste chacun) `[à accorder]`.
2. Un **compteur de changements du monde** lisible en fin de pas (« le pas k a-t-il écrit quoi
   que ce soit ? ») et la détection de changement par composant, avec un **compte par tranche**
   pour l'extraction (§3.9) `[à accorder]`.
3. L'**activation des systèmes** déduite des accès : lire `SimClock` = « à chaque pas » ; le
   paramètre `WakeAt` = « à une échéance » ; sinon « sur changement ». `SimClock` est une
   ressource marquée « change à chaque pas » sans que l'ECS dépende de cette crate (§3.10)
   `[à accorder]`.
4. Le **type de la transformation** (position du monde en f64, rotation et échelle en f32) et le
   marquage de téléportation `[à accorder]`.
5. Les **tampons différés** appliqués à l'étape 4 de chaque pas ; le **paramètre de système
   différé** qui porte les tampons de commandes par système et par voie (§3.7) `[à accorder]`.
6. Aucun système de simulation ne reçoit le temps réel (§3.3).
7. L'étape `trim` des pools du monde au point de service (§3.8).

### Attendu de `reglages.md`

1. Les réglages résolus sont mis à jour à l'étape 1c de chaque pas, après les commandes ; les
   systèmes du pas voient la nouvelle valeur (§3.7) `[à accorder]`.
2. Les réglages de §9 ; la portée « scène » pour `frame.sim.rate_hz` et `frame.time_scale` ; un
   changement de `frame.sim.rate_hz` prend effet au point de service (nouvelle ancre).
3. Un réglage « par piste » : `frame.time_scale` et `frame.sim.rate_hz` peuvent différer d'une
   piste à l'autre ; ce design propose une clé suffixée par le nom de la piste
   (`frame.sim.rate_hz@apercu`), à défaut la piste principale `[à accorder]`.

### Attendu de `scene.md`

Le chargement d'un document dans un monde crée sa piste (ou s'applique à un monde existant) ;
l'application d'une projection volumineuse passe par le point de service, pas par la frontière
d'un pas, pour ne pas dépasser son budget `[à accorder]`.

### Laissé à `presentation.md` (P2)

L'instant visé de chaque image (`OutputStage::image_due`), l'attente du conducteur sur un thread
dédié ou dans la boucle du système, la minuterie de Windows, l'entrée datée par numéro de pas,
le canal « tardif » de la caméra, la borne d'images en vol, le signal d'arrière-plan, C-6, C-7,
et la cadence par défaut des pas revue sur C-7.

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu.

1. **À quelle cadence le monde d'un nouveau jeu avance-t-il ?**
   (a) **recommandé** : 60 pas par seconde, la même que la version web, avec un mouvement
   adouci entre deux pas ; en P2, la caméra suit la souris à chaque image, et si la mesure de la
   latence montre que nous faisons moins bien qu'Unreal, le défaut passe à 120 ;
   (b) 120 pas par seconde dès maintenant ;
   (c) la cadence de l'écran.
   *Pour l'auteur d'un jeu* : avec (a), son jeu demande deux fois moins de calcul au processeur
   et se comporte pareil sur le web ; avec (b), il réagit un peu plus vite aux commandes du
   joueur mais calcule deux fois plus ; avec (c), une partie ne se rejoue pas à l'identique sur
   deux écrans différents. Dans les trois cas, il peut changer la valeur pour son jeu.
2. **Quand plus rien ne bouge, le jeu s'endort-il de lui-même ?**
   (a) **recommandé** : oui, par défaut ; il le dit (`frame.status` nomme ce qui le garde
   éveillé), et un mode de vérification pour le développement joue quand même les pas sautés ;
   (b) non par défaut, à activer par projet.
   *Pour l'auteur d'un jeu* : avec (a), un menu ou une scène calme ne fait presque pas chauffer
   la machine ni ne vide la batterie, sans rien à écrire ; la seule règle est qu'un comportement
   qui dépend du temps lit l'horloge du jeu, ce qu'il fait de toute façon. Avec (b), le jeu
   tourne à plein même quand rien ne se passe, comme dans Unreal.
3. **Le ralenti change-t-il la simulation ?**
   (a) **recommandé** : non ; le ralenti espace les pas sans changer leur taille, le mouvement
   reste fluide grâce à l'adoucissement entre deux pas, et une partie se comporte exactement
   pareil à toute vitesse ;
   (b) oui : le ralenti réduit la taille de chaque pas.
   *Pour l'auteur d'un jeu* : avec (a), un saut, une collision ou une partie enregistrée donnent
   le même résultat au ralenti et à vitesse normale ; avec (b), le ralenti peut changer l'issue
   d'une action physique.

### Ce qui n'a pas pu être vérifié

- La précision de `park_timeout` sous macOS et le coût d'un réveil : non mesurés ; demande de
  banc préparatoire remise (`prep-frame-attente`).
- Les seuils de §6 et de C-5 : proposés, non mesurés.
- La classe de service du thread principal d'un programme lancé depuis un terminal : non lue ;
  `ordonnanceur.md`.
- Le comportement de la boucle d'événements de macOS pendant un redimensionnement de fenêtre :
  non vérifié, P2.
- La granularité de l'attente de la bibliothèque standard sous Windows : non lue en détail,
  P2.
- Les détails de `CAMetalDisplayLink` au-delà de sa disponibilité (macOS 14) et de l'estimation
  de l'heure d'affichage : non lus, P2.

## 14. Découpage en lots

Avant le premier lot, l'agent qui conduit le chantier (ou un implémenteur, lot L0) écrit
`crates/t3dd_frame/src/lib.rs` avec la liste des modules et des fichiers de modules vides, et
les dépendances du manifeste : ces deux fichiers n'appartiennent ensuite à aucun lot.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L0 squelette | modules déclarés, manifeste | `crates/t3dd_frame/Cargo.toml`, `crates/t3dd_frame/src/lib.rs` | design validé ; `t3dd_base`, `t3dd_alloc`, `t3dd_collections` fusionnées | `tools/check.sh` passe |
| L1 temps et pistes | `SimInstant`, `SimClock`, `SimStep`, ancres, modes de pas et d'horloge, échelle, pause, rattrapage, abandon, file datée | `crates/t3dd_frame/src/clock/**`, `crates/t3dd_frame/src/track/**` | L0 | tests d'ancre exacte, de rattrapage, d'abandon, de reprise sans rafale, `time_scale_does_not_change_results` (sur un monde factice) |
| L2 conducteur | cycle, `ConductorWaiter`, `ParkWaiter`, `WakeHandle`, `CompletionPort`, lots, anneau d'emplacements, contre-pression, point de service (`ServiceHooks`) | `crates/t3dd_frame/src/conductor/**`, `crates/t3dd_frame/src/ring/**`, `crates/t3dd_frame/src/service/**` | L1 ; `t3dd_tasks` et `t3dd_ecs` fusionnées (designs validés) | `tracks_run_concurrently`, `output_stall_bounded`, `step_order_is_fixed`, C-2 sur les passages |
| L3 publication et interpolation | segments par pas, canaux, système d'extraction, interpolateur, téléportation, modes | `crates/t3dd_frame/src/publish/**`, `crates/t3dd_frame/src/interp/**` | L0 ; `t3dd_ecs`, `t3dd_math` fusionnées | tests `interpolation_*` |
| L4 sommeil | bilan de pas, activations, `WakeAt`, sommeil, réveil, vérification | `crates/t3dd_frame/src/idle/**` | L2 ; activations de `ecs.md` livrées | `skipped_ticks_change_nothing`, `clock_reader_keeps_awake`, `wake_at_wakes_on_tick` |
| L5 commandes, réglages, historique | §9, historique, état lisible, événements, page de manuel | `crates/t3dd_frame/src/commands/**`, `crates/t3dd_frame/src/settings.rs`, `crates/t3dd_frame/src/history/**`, `docs/manual/frame.md` | L2, L3, L4 ; `t3dd_command`, `t3dd_settings` fusionnées | parité C-8, couverture C-9 pour le domaine `frame` |
| L6 exemple et rejeu | piste principale et étage de sortie d'essai dans `p1-simulation`, réglages du projet, script de rejeu, `replay_is_exact_across_rates` | `examples/p1-simulation/src/output_stage.rs`, `examples/p1-simulation/scripts/frame-replay.jsonl`, `examples/p1-simulation/tests/replay.rs` | L5 ; l'exemple créé par le lot qui le porte `[à accorder : quel design crée l'exemple]` ; la façade de `core.md` | rejeu exact ; C-2 sur l'exemple |
| L7 bancs annoncés | `bench/scene-immobile-cpu/`, `bench/frame-pipeline/` (fiche, commande, résultats), par un agent de mesures | `bench/scene-immobile-cpu/**`, `bench/frame-pipeline/**` | L6 | C-5 CPU et seuils de §6 mesurés et publiés |

L1 et L3 partent en parallèle après L0 ; L2 attend L1 ; L4 attend L2 ; L5 attend L2, L3 et L4 ;
L6 attend L5 ; L7 attend L6 et une machine au repos. Aucun fichier n'appartient à deux lots.

## 15. Amendements

Aucun : le design n'est pas validé.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
